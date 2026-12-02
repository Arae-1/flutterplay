// SPDX-License-Identifier: GPL-3.0-or-later
//! Guest WebSocket transport with CPace handshake and AEAD channel (`groupguesttransport.*`).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use flutterplay_group_crypto::cpace::{ID_SIZE, PROTOCOL_VERSION};
use flutterplay_group_crypto::{AeadChannel, CpaceSession, GroupRole, Parameters};
use flutterplay_group_sync::peerwatchdog::{PeerWatchdog, PeerWatchdogConfig, WatchdogAction};
use flutterplay_group_wire::Blob;
use flutterplay_group_wire::frames::{
    CloseCode, HandshakeType, Join, MAX_FRAME_SIZE, MAX_HANDSHAKE_FRAME_SIZE, decode_handshake,
    decode_hello, encode_handshake, encode_join, plaintext_of_message,
};
use futures_util::{SinkExt, StreamExt};
use thiserror::Error;
use tokio::net::TcpStream;
use tokio::runtime::Handle;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_tungstenite::client_async_with_config;
use tokio_tungstenite::tungstenite::Error as WsError;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode as WsCloseCode;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, WebSocketConfig};

use crate::host_transport::{monotonic_now_ns, random_bytes};
use crate::log::group_warn;

/// Connection state of [`GroupGuestTransport`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuestTransportState {
    Idle,
    Connecting,
    Handshaking,
    Connected,
    Closed,
}

/// Reason why the guest transport connection ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuestTransportError {
    None,
    WrongKey,
    HostFull,
    Kicked,
    SessionEnded,
    ConnectionLost,
    HandshakeTimeout,
    VersionMismatch,
    HostBusy,
    JoinClosed,
    HandshakeFailed,
    HostUnreachable,
}

impl GuestTransportError {
    fn as_name(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::WrongKey => "WrongKey",
            Self::HostFull => "HostFull",
            Self::Kicked => "Kicked",
            Self::SessionEnded => "SessionEnded",
            Self::ConnectionLost => "ConnectionLost",
            Self::HandshakeTimeout => "HandshakeTimeout",
            Self::VersionMismatch => "VersionMismatch",
            Self::HostBusy => "HostBusy",
            Self::JoinClosed => "JoinClosed",
            Self::HandshakeFailed => "HandshakeFailed",
            Self::HostUnreachable => "HostUnreachable",
        }
    }
}

/// Errors returned when constructing [`GroupGuestTransport`].
#[derive(Debug, Error)]
pub enum GuestTransportInitError {
    #[error("failed to generate random bytes")]
    RandomFailure,
}

/// Events emitted by [`GroupGuestTransport`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GuestTransportEvent {
    Connected,
    MessageReceived { msg_type: u8, payload: Vec<u8> },
    Disconnected(GuestTransportError),
}

/// Configuration for [`GroupGuestTransport`].
#[derive(Clone, Debug)]
pub struct GuestTransportConfig {
    /// Random 16-byte install identifier. Empty creates a new random identifier.
    pub guest_id: Vec<u8>,
    /// Timeout for TCP connect and CPace handshake together.
    pub handshake_timeout_ms: u64,
    pub liveness: PeerWatchdogConfig,
}

impl Default for GuestTransportConfig {
    fn default() -> Self {
        Self {
            guest_id: Vec::new(),
            handshake_timeout_ms: 5000,
            liveness: PeerWatchdogConfig::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(clippy::enum_variant_names)]
enum Step {
    WaitHello,
    WaitPake,
    WaitConfirm,
}

impl Step {
    fn expected_type(self) -> HandshakeType {
        match self {
            Self::WaitHello => HandshakeType::Hello,
            Self::WaitPake => HandshakeType::Pake,
            Self::WaitConfirm => HandshakeType::Confirm,
        }
    }
}

enum OutboundCmd {
    SendBinary(Vec<u8>),
    SendPing,
    Close { code: u16, reason: String },
    Abort,
}

struct GuestInner {
    config: GuestTransportConfig,
    runtime: Handle,
    state: GuestTransportState,
    error: GuestTransportError,
    step: Step,
    join_key: String,
    host_name: String,
    host_port: u16,
    received: bool,
    attempt_id: u64,
    session: Option<CpaceSession>,
    channel: Option<AeadChannel>,
    watchdog: PeerWatchdog,
    out_tx: Option<mpsc::UnboundedSender<OutboundCmd>>,
    handshake_timer: Option<JoinHandle<()>>,
    watchdog_timer: Option<JoinHandle<()>>,
    conn_task: Option<JoinHandle<()>>,
    subscribers: Vec<mpsc::UnboundedSender<GuestTransportEvent>>,
}

impl GuestInner {
    fn emit(&mut self, event: GuestTransportEvent) {
        self.subscribers.retain(|tx| tx.send(event.clone()).is_ok());
    }

    fn stage(&self) -> &'static str {
        match self.state {
            GuestTransportState::Connecting => "connect",
            GuestTransportState::Handshaking => match self.step {
                Step::WaitHello => "hello",
                Step::WaitPake => "key exchange",
                Step::WaitConfirm => "key confirmation",
            },
            GuestTransportState::Connected => {
                if self.received {
                    "session"
                } else {
                    "first message"
                }
            }
            GuestTransportState::Idle | GuestTransportState::Closed => "none",
        }
    }

    fn finish(&mut self, reason: GuestTransportError, close_code: u16, detail: &str) {
        if self.state == GuestTransportState::Idle || self.state == GuestTransportState::Closed {
            return;
        }
        if reason != GuestTransportError::None && reason != GuestTransportError::SessionEnded {
            group_warn(&format!(
                "Guest: the connection to {}:{} ended at the stage {} - {} - {}",
                self.host_name,
                self.host_port,
                self.stage(),
                reason.as_name(),
                detail
            ));
        }
        self.state = GuestTransportState::Closed;
        self.error = reason;
        if let Some(handle) = self.handshake_timer.take() {
            handle.abort();
        }
        if let Some(handle) = self.watchdog_timer.take() {
            handle.abort();
        }
        self.watchdog.stop();
        self.session = None;
        self.channel = None;
        if let Some(out_tx) = self.out_tx.take() {
            let _ = out_tx.send(OutboundCmd::Close {
                code: close_code,
                reason: String::new(),
            });
        }
        self.emit(GuestTransportEvent::Disconnected(reason));
    }

    fn abort_connection(&mut self, reason: GuestTransportError, detail: &str) {
        if self.state == GuestTransportState::Idle || self.state == GuestTransportState::Closed {
            return;
        }
        if reason != GuestTransportError::None && reason != GuestTransportError::SessionEnded {
            group_warn(&format!(
                "Guest: the connection to {}:{} ended at the stage {} - {} - {}",
                self.host_name,
                self.host_port,
                self.stage(),
                reason.as_name(),
                detail
            ));
        }
        self.state = GuestTransportState::Closed;
        self.error = reason;
        if let Some(handle) = self.handshake_timer.take() {
            handle.abort();
        }
        if let Some(handle) = self.watchdog_timer.take() {
            handle.abort();
        }
        self.watchdog.stop();
        self.session = None;
        self.channel = None;
        if let Some(out_tx) = self.out_tx.take() {
            let _ = out_tx.send(OutboundCmd::Abort);
        }
        self.emit(GuestTransportEvent::Disconnected(reason));
    }
}

/// Encrypted WebSocket client transport for one group member.
#[derive(Clone)]
pub struct GroupGuestTransport {
    inner: Arc<Mutex<GuestInner>>,
}

impl GroupGuestTransport {
    /// Create a guest transport using the current Tokio runtime handle.
    pub fn new(config: GuestTransportConfig) -> Result<Self, GuestTransportInitError> {
        Self::with_runtime(config, Handle::current())
    }

    /// Create a guest transport bound to an explicit Tokio runtime handle.
    pub fn with_runtime(
        mut config: GuestTransportConfig,
        runtime: Handle,
    ) -> Result<Self, GuestTransportInitError> {
        if config.guest_id.is_empty() {
            config.guest_id =
                random_bytes(ID_SIZE).ok_or(GuestTransportInitError::RandomFailure)?;
        }
        let liveness = config.liveness;
        Ok(Self {
            inner: Arc::new(Mutex::new(GuestInner {
                config,
                runtime,
                state: GuestTransportState::Idle,
                error: GuestTransportError::None,
                step: Step::WaitHello,
                join_key: String::new(),
                host_name: String::new(),
                host_port: 0,
                received: false,
                attempt_id: 0,
                session: None,
                channel: None,
                watchdog: PeerWatchdog::new(liveness),
                out_tx: None,
                handshake_timer: None,
                watchdog_timer: None,
                conn_task: None,
                subscribers: Vec::new(),
            })),
        })
    }

    /// Subscribe to guest transport events.
    pub fn subscribe(&self) -> mpsc::UnboundedReceiver<GuestTransportEvent> {
        let (tx, rx) = mpsc::unbounded_channel();
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.subscribers.push(tx);
        rx
    }

    /// Connect to `host:port` and start the CPace handshake with `join_key`.
    pub fn connect_to_host(&self, host: &str, port: u16, join_key: &str) {
        let inner_ref = Arc::clone(&self.inner);
        let host_owned = host.to_owned();
        let join_key_owned = join_key.to_owned();

        let (attempt_id, runtime, timeout_ms, guest_id) = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if guard.state != GuestTransportState::Idle
                && guard.state != GuestTransportState::Closed
            {
                return;
            }
            guard.state = GuestTransportState::Connecting;
            guard.error = GuestTransportError::None;
            guard.step = Step::WaitHello;
            guard.join_key = join_key_owned;
            guard.host_name = host_owned.clone();
            guard.host_port = port;
            guard.received = false;
            guard.session = None;
            guard.channel = None;
            guard.attempt_id += 1;
            let attempt_id = guard.attempt_id;
            let runtime = guard.runtime.clone();
            let timeout_ms = guard.config.handshake_timeout_ms;
            let guest_id = guard.config.guest_id.clone();

            let inner_timer = Arc::clone(&inner_ref);
            guard.handshake_timer = Some(runtime.spawn(async move {
                tokio::time::sleep(Duration::from_millis(timeout_ms)).await;
                let mut guard = inner_timer.lock().unwrap_or_else(|e| e.into_inner());
                if guard.attempt_id == attempt_id {
                    guard.finish(
                        GuestTransportError::HandshakeTimeout,
                        CloseCode::HandshakeTimeout as u16,
                        &format!("no answer in {timeout_ms} ms"),
                    );
                }
            }));
            (attempt_id, runtime, timeout_ms, guest_id)
        };

        let _ = timeout_ms;
        let conn_task = runtime.spawn(async move {
            run_guest_connection(inner_ref, attempt_id, host_owned, port, guest_id).await;
        });

        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.attempt_id == attempt_id {
            guard.conn_task = Some(conn_task);
        } else {
            conn_task.abort();
        }
    }

    /// Close the connection cleanly with `GuestTransportError::None`.
    pub fn disconnect_from_host(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.finish(
            GuestTransportError::None,
            u16::from(WsCloseCode::Normal),
            "",
        );
    }

    /// Encrypt and send one message to the host. Return `false` when disconnected
    /// or when the payload exceeds `MAX_PAYLOAD_SIZE`.
    pub fn send(&self, msg_type: u8, payload: &[u8]) -> bool {
        let Some(plaintext) = plaintext_of_message(msg_type, payload) else {
            return false;
        };
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.state != GuestTransportState::Connected {
            return false;
        }
        let frame = guard
            .channel
            .as_mut()
            .and_then(|channel| channel.seal(&plaintext));
        if let Some(frame) = frame {
            if let Some(out_tx) = &guard.out_tx {
                let _ = out_tx.send(OutboundCmd::SendBinary(frame));
                return true;
            }
            return false;
        }
        guard.finish(
            GuestTransportError::ConnectionLost,
            u16::from(WsCloseCode::Normal),
            "the message counter reached its limit",
        );
        false
    }

    pub fn state(&self) -> GuestTransportState {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.state
    }

    pub fn error(&self) -> GuestTransportError {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.error
    }
}

fn parse_host_port(host: &str, default_port: u16) -> (&str, u16) {
    if let Some(rest) = host.strip_prefix('[')
        && let Some(end) = rest.find(']')
    {
        let bare = &rest[..end];
        let port = rest[end + 1..]
            .strip_prefix(':')
            .and_then(|p| p.parse::<u16>().ok())
            .unwrap_or(default_port);
        return (bare, port);
    }
    if host.matches(':').count() == 1
        && let Some((bare, port_str)) = host.split_once(':')
        && let Ok(parsed_port) = port_str.parse::<u16>()
    {
        return (bare, parsed_port);
    }
    (host, default_port)
}

fn websocket_url(bare_host: &str, port: u16) -> String {
    if bare_host.contains(':') {
        let addr = bare_host.split('%').next().unwrap_or(bare_host);
        format!("ws://[{addr}]:{port}")
    } else {
        format!("ws://{bare_host}:{port}")
    }
}

async fn run_guest_connection(
    inner: Arc<Mutex<GuestInner>>,
    attempt_id: u64,
    host: String,
    port: u16,
    guest_id: Vec<u8>,
) {
    let (connect_host, connect_port) = parse_host_port(&host, port);
    let tcp = match TcpStream::connect((connect_host, connect_port)).await {
        Ok(stream) => stream,
        Err(err) => {
            let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
            if guard.attempt_id == attempt_id {
                guard.finish(
                    GuestTransportError::HostUnreachable,
                    u16::from(WsCloseCode::Normal),
                    &format!("socket error {}: {err}", io_error_label(&err)),
                );
            }
            return;
        }
    };
    if let Err(err) = tcp.set_nodelay(true) {
        let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.attempt_id == attempt_id {
            guard.finish(
                GuestTransportError::HostUnreachable,
                u16::from(WsCloseCode::Normal),
                &format!("socket error {}: {err}", io_error_label(&err)),
            );
        }
        return;
    }

    let url = websocket_url(connect_host, connect_port);
    let ws_config = WebSocketConfig::default()
        .max_frame_size(Some(MAX_FRAME_SIZE))
        .max_message_size(Some(MAX_FRAME_SIZE));
    let mut ws = match client_async_with_config(url, tcp, Some(ws_config)).await {
        Ok((ws, _)) => ws,
        Err(err) => {
            let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
            if guard.attempt_id == attempt_id {
                guard.finish(
                    GuestTransportError::HostUnreachable,
                    u16::from(WsCloseCode::Normal),
                    &format!("websocket handshake error: {err}"),
                );
            }
            return;
        }
    };

    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<OutboundCmd>();
    let accepted = {
        let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.attempt_id != attempt_id || guard.state != GuestTransportState::Connecting {
            false
        } else {
            guard.out_tx = Some(out_tx.clone());
            guard.state = GuestTransportState::Handshaking;
            let join = Join {
                version: Blob::from(PROTOCOL_VERSION),
                guest_id: Blob::from(guest_id),
            };
            let join_frame = encode_handshake(HandshakeType::Join, &encode_join(&join));
            let _ = out_tx.send(OutboundCmd::SendBinary(join_frame));
            true
        }
    };
    if !accepted {
        let _ = ws
            .close(Some(CloseFrame {
                code: WsCloseCode::Normal,
                reason: "".into(),
            }))
            .await;
        return;
    }

    let mut close_code: Option<u16> = None;
    let mut close_reason = String::new();
    let mut socket_error = String::new();

    loop {
        tokio::select! {
            biased;
            cmd = out_rx.recv() => {
                match cmd {
                    Some(OutboundCmd::SendBinary(bytes)) => {
                        if let Err(err) = ws.send(Message::Binary(bytes.into())).await {
                            socket_error = err.to_string();
                            break;
                        }
                    }
                    Some(OutboundCmd::SendPing) => {
                        if let Err(err) = ws.send(Message::Ping(Default::default())).await {
                            socket_error = err.to_string();
                            break;
                        }
                    }
                    Some(OutboundCmd::Close { code, reason }) => {
                        let _ = ws.close(Some(CloseFrame {
                            code: WsCloseCode::from(code),
                            reason: reason.into(),
                        })).await;
                        break;
                    }
                    Some(OutboundCmd::Abort) | None => {
                        break;
                    }
                }
            }
            incoming = ws.next() => {
                match incoming {
                    Some(Ok(Message::Binary(bytes))) => {
                        handle_guest_binary(&inner, attempt_id, &bytes);
                    }
                    Some(Ok(Message::Text(_))) => {
                        let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                        if guard.attempt_id == attempt_id {
                            guard.finish(
                                GuestTransportError::HandshakeFailed,
                                u16::from(WsCloseCode::Unsupported),
                                "the host sent a text message",
                            );
                        }
                        break;
                    }
                    Some(Ok(Message::Ping(_))) => {
                        mark_guest_heard(&inner, attempt_id);
                        let _ = SinkExt::flush(&mut ws).await;
                    }
                    Some(Ok(Message::Pong(_))) => {
                        mark_guest_heard(&inner, attempt_id);
                    }
                    Some(Ok(Message::Close(frame))) => {
                        if let Some(frame) = frame {
                            close_code = Some(u16::from(frame.code));
                            close_reason = frame.reason.to_string();
                        }
                        let _ = SinkExt::flush(&mut ws).await;
                        break;
                    }
                    Some(Ok(Message::Frame(_))) => {}
                    Some(Err(WsError::Capacity(_))) => {
                        close_code = Some(u16::from(WsCloseCode::Size));
                        socket_error = "message too large".to_owned();
                        break;
                    }
                    Some(Err(err)) => {
                        socket_error = err.to_string();
                        break;
                    }
                    None => break,
                }
            }
        }
    }

    let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
    if guard.attempt_id != attempt_id {
        return;
    }
    if guard.state == GuestTransportState::Connecting {
        guard.finish(
            GuestTransportError::HostUnreachable,
            u16::from(WsCloseCode::Normal),
            &socket_error,
        );
        return;
    }
    let code_val = close_code.unwrap_or(0);
    let detail = format!("close code {code_val}, reason \"{close_reason}\"; {socket_error}");
    guard.finish(
        error_for_close_code(code_val),
        u16::from(WsCloseCode::Normal),
        &detail,
    );
}

fn mark_guest_heard(inner: &Arc<Mutex<GuestInner>>, attempt_id: u64) {
    let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
    if guard.attempt_id == attempt_id {
        guard.watchdog.heard(monotonic_now_ns());
    }
}

fn handle_guest_binary(inner: &Arc<Mutex<GuestInner>>, attempt_id: u64, frame: &[u8]) {
    let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
    if guard.attempt_id != attempt_id {
        return;
    }
    guard.watchdog.heard(monotonic_now_ns());
    match guard.state {
        GuestTransportState::Handshaking => {
            if frame.len() > MAX_HANDSHAKE_FRAME_SIZE {
                guard.finish(
                    GuestTransportError::HandshakeFailed,
                    u16::from(WsCloseCode::Size),
                    "handshake frame exceeds 1024 bytes",
                );
                return;
            }
            handle_handshake_frame(&mut guard, inner, attempt_id, frame);
        }
        GuestTransportState::Connected => {
            handle_connected_frame(&mut guard, frame);
        }
        _ => {}
    }
}

fn handle_handshake_frame(
    guard: &mut GuestInner,
    inner: &Arc<Mutex<GuestInner>>,
    attempt_id: u64,
    frame: &[u8],
) {
    let expected = guard.step.expected_type();
    let Some(parsed) = decode_handshake(frame) else {
        guard.finish(
            GuestTransportError::HandshakeFailed,
            CloseCode::HandshakeFailed as u16,
            &format!(
                "a frame of {} bytes cannot be read as a handshake message",
                frame.len()
            ),
        );
        return;
    };
    if parsed.type_ != expected {
        guard.finish(
            GuestTransportError::HandshakeFailed,
            CloseCode::HandshakeFailed as u16,
            &format!(
                "message type {} while the guest waits for type {}",
                parsed.type_ as u8, expected as u8
            ),
        );
        return;
    }
    match guard.step {
        Step::WaitHello => handle_hello(guard, &parsed.body),
        Step::WaitPake => handle_pake(guard, &parsed.body),
        Step::WaitConfirm => handle_confirm(guard, inner, attempt_id, &parsed.body),
    }
}

fn handle_hello(guard: &mut GuestInner, body: &[u8]) {
    let Ok(hello) = decode_hello(body) else {
        guard.finish(
            GuestTransportError::HandshakeFailed,
            CloseCode::HandshakeFailed as u16,
            "the hello message cannot be read",
        );
        return;
    };
    if hello.version.bytes() != PROTOCOL_VERSION {
        let host_ver = String::from_utf8_lossy(hello.version.bytes());
        let host_short: String = host_ver.chars().take(64).collect();
        let our_ver = String::from_utf8_lossy(PROTOCOL_VERSION);
        guard.finish(
            GuestTransportError::VersionMismatch,
            CloseCode::VersionMismatch as u16,
            &format!("the host uses \"{host_short}\", this app uses \"{our_ver}\""),
        );
        return;
    }
    let params = Parameters {
        role: GroupRole::Guest,
        join_key: guard.join_key.clone(),
        guest_id: guard.config.guest_id.clone(),
        host_id: hello.host_id.bytes().to_vec(),
        group_id: hello.group_id.bytes().to_vec(),
        sid: hello.sid.bytes().to_vec(),
    };
    let mut session = CpaceSession::new(params);
    let Ok(message) = session.create_message() else {
        guard.finish(
            GuestTransportError::HandshakeFailed,
            CloseCode::HandshakeFailed as u16,
            "the IDs of the host or the join key are not valid",
        );
        return;
    };
    guard.session = Some(session);
    guard.step = Step::WaitPake;
    if let Some(out_tx) = &guard.out_tx {
        let _ = out_tx.send(OutboundCmd::SendBinary(encode_handshake(
            HandshakeType::Pake,
            &message,
        )));
    }
}

fn handle_pake(guard: &mut GuestInner, body: &[u8]) {
    let ok = guard
        .session
        .as_mut()
        .is_some_and(|session| session.process_peer_message(body).is_ok());
    if !ok {
        guard.finish(
            GuestTransportError::HandshakeFailed,
            CloseCode::HandshakeFailed as u16,
            "the key exchange message of the host is not valid",
        );
        return;
    }
    guard.step = Step::WaitConfirm;
}

fn handle_confirm(
    guard: &mut GuestInner,
    inner: &Arc<Mutex<GuestInner>>,
    attempt_id: u64,
    body: &[u8],
) {
    let verified = guard
        .session
        .as_mut()
        .is_some_and(|session| session.verify_peer_confirmation(body).is_ok());
    if !verified {
        guard.finish(
            GuestTransportError::WrongKey,
            CloseCode::HandshakeFailed as u16,
            "the confirmation of the host does not fit to the join key",
        );
        return;
    }
    let local_confirm = guard
        .session
        .as_ref()
        .and_then(|session| session.local_confirmation());
    let Some(local_confirm) = local_confirm else {
        guard.finish(
            GuestTransportError::HandshakeFailed,
            CloseCode::HandshakeFailed as u16,
            "the confirmation tag cannot be read",
        );
        return;
    };
    if let Some(out_tx) = &guard.out_tx {
        let _ = out_tx.send(OutboundCmd::SendBinary(encode_handshake(
            HandshakeType::Confirm,
            &local_confirm,
        )));
    }
    let keys = guard
        .session
        .as_mut()
        .and_then(|session| session.take_session_keys());
    let Some(keys) = keys else {
        guard.finish(
            GuestTransportError::HandshakeFailed,
            CloseCode::HandshakeFailed as u16,
            "the session keys cannot be made",
        );
        return;
    };

    guard.session = None;
    guard.channel = Some(AeadChannel::new(GroupRole::Guest, keys));
    if let Some(handle) = guard.handshake_timer.take() {
        handle.abort();
    }
    guard.state = GuestTransportState::Connected;
    guard.watchdog.start(monotonic_now_ns());

    let ping_interval_ms = guard.config.liveness.ping_interval_ms;
    let dead_timeout_ms = guard.config.liveness.dead_timeout_ms;
    if ping_interval_ms > 0 {
        let inner_ref = Arc::clone(inner);
        guard.watchdog_timer = Some(guard.runtime.spawn(async move {
            let mut interval =
                tokio::time::interval(Duration::from_millis(ping_interval_ms as u64));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            interval.tick().await;
            loop {
                interval.tick().await;
                let mut guard = inner_ref.lock().unwrap_or_else(|e| e.into_inner());
                if guard.attempt_id != attempt_id || guard.state != GuestTransportState::Connected {
                    break;
                }
                match guard.watchdog.on_tick(monotonic_now_ns()) {
                    Some(WatchdogAction::SendPing) => {
                        if let Some(out_tx) = &guard.out_tx {
                            let _ = out_tx.send(OutboundCmd::SendPing);
                        }
                    }
                    Some(WatchdogAction::TimedOut) => {
                        guard.abort_connection(
                            GuestTransportError::ConnectionLost,
                            &format!("the host sent no frame for {dead_timeout_ms} ms"),
                        );
                        break;
                    }
                    None => break,
                }
            }
        }));
    }

    guard.emit(GuestTransportEvent::Connected);
}

fn handle_connected_frame(guard: &mut GuestInner, frame: &[u8]) {
    if frame.len() > MAX_FRAME_SIZE {
        guard.finish(
            GuestTransportError::ConnectionLost,
            u16::from(WsCloseCode::Size),
            &format!(
                "a frame of {} bytes exceeds the maximum frame size",
                frame.len()
            ),
        );
        return;
    }
    let opened = guard
        .channel
        .as_mut()
        .and_then(|channel| channel.open(frame));
    let Some(plaintext) = opened else {
        guard.finish(
            GuestTransportError::ConnectionLost,
            u16::from(WsCloseCode::Protocol),
            &format!(
                "a frame of {} bytes cannot be opened (changed, lost, or repeated frame)",
                frame.len()
            ),
        );
        return;
    };
    if plaintext.is_empty() {
        guard.finish(
            GuestTransportError::ConnectionLost,
            u16::from(WsCloseCode::Protocol),
            &format!(
                "a frame of {} bytes cannot be opened (changed, lost, or repeated frame)",
                frame.len()
            ),
        );
        return;
    }
    guard.received = true;
    guard.emit(GuestTransportEvent::MessageReceived {
        msg_type: plaintext[0],
        payload: plaintext[1..].to_vec(),
    });
}

fn error_for_close_code(close_code: u16) -> GuestTransportError {
    match CloseCode::from_u16(close_code) {
        Some(CloseCode::HandshakeFailed) => GuestTransportError::HandshakeFailed,
        Some(CloseCode::VersionMismatch) => GuestTransportError::VersionMismatch,
        Some(CloseCode::Full) => GuestTransportError::HostFull,
        Some(CloseCode::Kicked) => GuestTransportError::Kicked,
        Some(CloseCode::SessionEnded) => GuestTransportError::SessionEnded,
        Some(CloseCode::Busy) => GuestTransportError::HostBusy,
        Some(CloseCode::HandshakeTimeout) => GuestTransportError::HandshakeTimeout,
        Some(CloseCode::JoinClosed) => GuestTransportError::JoinClosed,
        Some(CloseCode::Replaced) | None => GuestTransportError::ConnectionLost,
    }
}

fn io_error_label(err: &std::io::Error) -> &'static str {
    match err.kind() {
        std::io::ErrorKind::ConnectionRefused => "ConnectionRefusedError",
        std::io::ErrorKind::TimedOut => "SocketTimeoutError",
        std::io::ErrorKind::ConnectionReset => "ConnectionResetError",
        _ => "SocketError",
    }
}
