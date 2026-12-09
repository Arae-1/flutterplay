// SPDX-License-Identifier: GPL-3.0-or-later
//! HTTP/WebSocket server lifecycle, configuration, and connection loop.

use std::net::TcpListener as StdTcpListener;
use std::sync::{Arc, Mutex, RwLock};

use bytes::Bytes;
use flutterplay_core::{Core, Update};
use http::header::{CONNECTION, CONTENT_LENGTH, UPGRADE};
use http::{HeaderMap, HeaderName, HeaderValue, Method, Request, StatusCode, Uri};
use tokio::io::AsyncReadExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::runtime::Handle;
use tokio::sync::{broadcast, watch};
use tokio::task::JoinHandle;

use crate::auth::json_error;
use crate::routes::{RouterContext, handle_http_request};
use crate::state::{ApiSnapshot, WsEvent};
use crate::ws::{handle_ws_upgrade, write_http_response};

const MAX_HEADER_BYTES: usize = 64 * 1024;
const MAX_BODY_BYTES: usize = 16 * 1024 * 1024;
const WS_BROADCAST_CAPACITY: usize = 256;

/// Static asset resolver for optional WebUI serving.
///
/// Maps a normalized relative asset path (for example `"index.html"` or `"app.js"`)
/// to `(content_type, bytes)`.
#[derive(Clone)]
pub struct WebUiAssets(
    pub Arc<dyn Fn(&str) -> Option<(&'static str, &'static [u8])> + Send + Sync>,
);

impl WebUiAssets {
    /// Wrap a static asset lookup function.
    pub fn new(
        resolver: impl Fn(&str) -> Option<(&'static str, &'static [u8])> + Send + Sync + 'static,
    ) -> Self {
        Self(Arc::new(resolver))
    }

    /// Look up an asset by normalized relative path.
    pub fn get(&self, path: &str) -> Option<(&'static str, &'static [u8])> {
        (self.0)(path)
    }
}

impl std::fmt::Debug for WebUiAssets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("WebUiAssets").field(&"<resolver>").finish()
    }
}

impl PartialEq for WebUiAssets {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for WebUiAssets {}

/// Configuration for the local HTTP/WebSocket server.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HttpServerConfig {
    pub enabled: bool,
    pub lan: bool,
    pub port: u16,
    pub token: String,
    pub cors_enabled: bool,
    pub webui_assets: Option<WebUiAssets>,
}

/// Current runtime status of the HTTP/WebSocket server.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HttpServerStatus {
    pub running: bool,
    pub bound_address: String,
    pub last_error: String,
}

struct RunningServer {
    bind_spec: (bool, u16),
    shutdown_tx: watch::Sender<bool>,
    task: JoinHandle<()>,
}

/// Handle managing the HTTP/WebSocket server, state snapshot, and WebSocket broadcast channel.
pub struct HttpServerHandle {
    core: Core,
    runtime: Handle,
    snapshot: Arc<RwLock<ApiSnapshot>>,
    ws_tx: broadcast::Sender<WsEvent>,
    token: Arc<RwLock<String>>,
    cors_enabled: Arc<RwLock<bool>>,
    webui_assets: Arc<RwLock<Option<WebUiAssets>>>,
    status: Arc<RwLock<HttpServerStatus>>,
    running: Mutex<Option<RunningServer>>,
}

impl HttpServerHandle {
    /// Create a new [`HttpServerHandle`] attached to `core` and running tasks on `handle`.
    pub fn new(core: Core, handle: Handle) -> Self {
        let (ws_tx, _) = broadcast::channel(WS_BROADCAST_CAPACITY);
        Self {
            core,
            runtime: handle,
            snapshot: Arc::new(RwLock::new(ApiSnapshot::default())),
            ws_tx,
            token: Arc::new(RwLock::new(String::new())),
            cors_enabled: Arc::new(RwLock::new(false)),
            webui_assets: Arc::new(RwLock::new(None)),
            status: Arc::new(RwLock::new(HttpServerStatus::default())),
            running: Mutex::new(None),
        }
    }

    /// Apply a core [`Update`] to the cached snapshot and broadcast any resulting [`WsEvent`].
    pub fn apply_update(&self, update: &Update) {
        let event = {
            let mut guard = self.snapshot.write().unwrap_or_else(|e| e.into_inner());
            guard.apply_update(update)
        };
        if let Some(event) = event {
            let _ = self.ws_tx.send(event);
        }
    }

    /// Reconfigure the server (starting, stopping, or restarting the listener as needed).
    pub fn reconfigure(&self, config: HttpServerConfig) -> HttpServerStatus {
        *self.token.write().unwrap_or_else(|e| e.into_inner()) = config.token.clone();
        *self.cors_enabled.write().unwrap_or_else(|e| e.into_inner()) = config.cors_enabled;
        *self.webui_assets.write().unwrap_or_else(|e| e.into_inner()) = config.webui_assets.clone();

        let mut running_guard = self.running.lock().unwrap_or_else(|e| e.into_inner());

        if !config.enabled {
            stop_running(&mut running_guard);
            let next = HttpServerStatus::default();
            *self.status.write().unwrap_or_else(|e| e.into_inner()) = next.clone();
            return next;
        }

        let target_spec = (config.lan, config.port);
        if let Some(active) = running_guard.as_ref()
            && active.bind_spec == target_spec
            && config.port != 0
            && !active.task.is_finished()
        {
            return self.status();
        }

        stop_running(&mut running_guard);

        let host = if config.lan { "0.0.0.0" } else { "127.0.0.1" };
        let bind_addr = format!("{host}:{}", config.port);
        let std_listener = match StdTcpListener::bind(&bind_addr) {
            Ok(l) => l,
            Err(err) => {
                let next = HttpServerStatus {
                    running: false,
                    bound_address: String::new(),
                    last_error: err.to_string(),
                };
                *self.status.write().unwrap_or_else(|e| e.into_inner()) = next.clone();
                return next;
            }
        };

        if let Err(err) = std_listener.set_nonblocking(true) {
            let next = HttpServerStatus {
                running: false,
                bound_address: String::new(),
                last_error: err.to_string(),
            };
            *self.status.write().unwrap_or_else(|e| e.into_inner()) = next.clone();
            return next;
        }

        let _enter = self.runtime.enter();
        let listener = match TcpListener::from_std(std_listener) {
            Ok(l) => l,
            Err(err) => {
                let next = HttpServerStatus {
                    running: false,
                    bound_address: String::new(),
                    last_error: err.to_string(),
                };
                *self.status.write().unwrap_or_else(|e| e.into_inner()) = next.clone();
                return next;
            }
        };

        let bound_address = listener
            .local_addr()
            .map(|a| a.to_string())
            .unwrap_or(bind_addr);

        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        let ctx = RouterContext {
            core: self.core.clone(),
            snapshot: Arc::clone(&self.snapshot),
            token: Arc::clone(&self.token),
            cors_enabled: Arc::clone(&self.cors_enabled),
            webui_assets: Arc::clone(&self.webui_assets),
        };
        let ws_tx = self.ws_tx.clone();
        let task = self
            .runtime
            .spawn(accept_loop(listener, ctx, ws_tx, shutdown_rx));

        *running_guard = Some(RunningServer {
            bind_spec: target_spec,
            shutdown_tx,
            task,
        });

        let next = HttpServerStatus {
            running: true,
            bound_address,
            last_error: String::new(),
        };
        *self.status.write().unwrap_or_else(|e| e.into_inner()) = next.clone();
        next
    }

    /// Return the current server status.
    pub fn status(&self) -> HttpServerStatus {
        self.status
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Return a clone of the current [`ApiSnapshot`].
    pub fn snapshot(&self) -> ApiSnapshot {
        self.snapshot
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Gracefully shut down the HTTP/WebSocket listener if running.
    pub fn shutdown(&self) {
        let mut running_guard = self.running.lock().unwrap_or_else(|e| e.into_inner());
        stop_running(&mut running_guard);
        *self.status.write().unwrap_or_else(|e| e.into_inner()) = HttpServerStatus::default();
    }
}

impl Drop for HttpServerHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn stop_running(slot: &mut Option<RunningServer>) {
    if let Some(active) = slot.take() {
        let _ = active.shutdown_tx.send(true);
        active.task.abort();
    }
}

async fn accept_loop(
    listener: TcpListener,
    ctx: RouterContext,
    ws_tx: broadcast::Sender<WsEvent>,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    loop {
        tokio::select! {
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    break;
                }
            }
            accepted = listener.accept() => {
                match accepted {
                    Ok((stream, _)) => {
                        let ctx = ctx.clone();
                        let ws_tx = ws_tx.clone();
                        let shutdown_rx = shutdown_rx.clone();
                        tokio::spawn(handle_connection(stream, ctx, ws_tx, shutdown_rx));
                    }
                    Err(_) => break,
                }
            }
        }
    }
}

async fn handle_connection(
    mut stream: TcpStream,
    ctx: RouterContext,
    ws_tx: broadcast::Sender<WsEvent>,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    let mut buf = Vec::with_capacity(4096);
    loop {
        let parsed = tokio::select! {
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    return;
                }
                continue;
            }
            res = read_http_head(&mut stream, &mut buf) => res,
        };

        let Some((method, uri, headers, header_len, minor_version)) = parsed else {
            return;
        };

        if uri.path() == "/api/v1/ws" && is_websocket_upgrade(&headers) {
            let token = ctx.token.read().unwrap_or_else(|e| e.into_inner()).clone();
            let cors_enabled = *ctx.cors_enabled.read().unwrap_or_else(|e| e.into_inner());
            handle_ws_upgrade(
                stream,
                &headers,
                &uri,
                &token,
                cors_enabled,
                Arc::clone(&ctx.snapshot),
                ws_tx.subscribe(),
            )
            .await;
            return;
        }

        let content_length = headers
            .get(CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<usize>().ok())
            .unwrap_or(0);

        if content_length > MAX_BODY_BYTES {
            let resp = json_error(StatusCode::PAYLOAD_TOO_LARGE, "request body too large");
            let _ = write_http_response(&mut stream, &resp).await;
            return;
        }

        buf.drain(..header_len);
        while buf.len() < content_length {
            let mut chunk = [0u8; 4096];
            match stream.read(&mut chunk).await {
                Ok(0) | Err(_) => return,
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
            }
        }

        let body = Bytes::copy_from_slice(&buf[..content_length]);
        buf.drain(..content_length);

        let keep_alive = should_keep_alive(&headers, minor_version);
        let mut req = Request::new(body);
        *req.method_mut() = method;
        *req.uri_mut() = uri;
        *req.headers_mut() = headers;

        let resp = handle_http_request(&ctx, req).await;
        if write_http_response(&mut stream, &resp).await.is_err() {
            return;
        }

        if !keep_alive {
            return;
        }
    }
}

async fn read_http_head(
    stream: &mut TcpStream,
    buf: &mut Vec<u8>,
) -> Option<(Method, Uri, HeaderMap, usize, u8)> {
    loop {
        if !buf.is_empty() {
            let mut raw_headers = [httparse::EMPTY_HEADER; 64];
            let mut req = httparse::Request::new(&mut raw_headers);
            match req.parse(buf) {
                Ok(httparse::Status::Complete(header_len)) => {
                    let method = Method::from_bytes(req.method?.as_bytes()).ok()?;
                    let uri: Uri = req.path?.parse().ok()?;
                    let minor_version = req.version.unwrap_or(1);
                    let mut headers = HeaderMap::new();
                    for h in req.headers {
                        if let (Ok(name), Ok(val)) = (
                            HeaderName::from_bytes(h.name.as_bytes()),
                            HeaderValue::from_bytes(h.value),
                        ) {
                            headers.append(name, val);
                        }
                    }
                    return Some((method, uri, headers, header_len, minor_version));
                }
                Ok(httparse::Status::Partial) => {
                    if buf.len() >= MAX_HEADER_BYTES {
                        return None;
                    }
                }
                Err(_) => return None,
            }
        }

        let mut chunk = [0u8; 4096];
        match stream.read(&mut chunk).await {
            Ok(0) | Err(_) => return None,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
}

fn is_websocket_upgrade(headers: &HeaderMap) -> bool {
    let has_upgrade = headers
        .get(UPGRADE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("websocket"));
    let has_conn_upgrade = headers
        .get(CONNECTION)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            v.split(',')
                .any(|part| part.trim().eq_ignore_ascii_case("upgrade"))
        });
    has_upgrade && has_conn_upgrade
}

fn should_keep_alive(headers: &HeaderMap, minor_version: u8) -> bool {
    if let Some(conn) = headers.get(CONNECTION).and_then(|v| v.to_str().ok()) {
        for part in conn.split(',') {
            let trimmed = part.trim();
            if trimmed.eq_ignore_ascii_case("close") {
                return false;
            }
            if trimmed.eq_ignore_ascii_case("keep-alive") {
                return true;
            }
        }
    }
    minor_version >= 1
}
