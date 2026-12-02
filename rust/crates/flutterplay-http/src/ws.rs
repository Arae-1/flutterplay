// SPDX-License-Identifier: GPL-3.0-or-later
//! WebSocket upgrade and event streaming for `/api/v1/ws`.

use std::sync::{Arc, RwLock};

use futures_util::{SinkExt, StreamExt};
use http::{HeaderMap, StatusCode, Uri};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::sync::broadcast;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::Role;

use crate::auth::{apply_cors_headers, is_authorized, json_error, unauthorized_response};
use crate::state::{ApiSnapshot, WsEvent};

/// Validate the WebSocket upgrade request and, if valid, upgrade `stream` and stream events.
pub async fn handle_ws_upgrade<S>(
    mut stream: S,
    headers: &HeaderMap,
    uri: &Uri,
    token: &str,
    cors_enabled: bool,
    snapshot: Arc<RwLock<ApiSnapshot>>,
    mut rx: broadcast::Receiver<WsEvent>,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    if !is_authorized(token, headers, uri) {
        let mut resp = unauthorized_response();
        apply_cors_headers(&mut resp, cors_enabled);
        let _ = write_http_response(&mut stream, &resp).await;
        return;
    }

    let Some(ws_key) = headers
        .get("sec-websocket-key")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|v| !v.is_empty())
    else {
        let mut resp = json_error(StatusCode::BAD_REQUEST, "missing sec-websocket-key");
        apply_cors_headers(&mut resp, cors_enabled);
        let _ = write_http_response(&mut stream, &resp).await;
        return;
    };

    let accept = derive_accept_key(ws_key.as_bytes());
    let handshake = format!(
        "HTTP/1.1 101 Switching Protocols\r\n\
         Upgrade: websocket\r\n\
         Connection: Upgrade\r\n\
         Sec-WebSocket-Accept: {accept}\r\n\r\n"
    );
    if stream.write_all(handshake.as_bytes()).await.is_err() || stream.flush().await.is_err() {
        return;
    }

    let mut ws = WebSocketStream::from_raw_socket(stream, Role::Server, None).await;

    let initial = {
        let guard = snapshot.read().unwrap_or_else(|e| e.into_inner());
        guard.to_ws_snapshot()
    };
    if send_ws_event(&mut ws, &initial).await.is_err() {
        return;
    }

    loop {
        tokio::select! {
            recv = rx.recv() => {
                match recv {
                    Ok(event) => {
                        if send_ws_event(&mut ws, &event).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        let snap_event = {
                            let guard = snapshot.read().unwrap_or_else(|e| e.into_inner());
                            guard.to_ws_snapshot()
                        };
                        if send_ws_event(&mut ws, &snap_event).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            incoming = ws.next() => {
                match incoming {
                    Some(Ok(Message::Ping(payload))) => {
                        if ws.send(Message::Pong(payload)).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                    Some(Ok(_)) => {}
                }
            }
        }
    }
}

async fn send_ws_event<S>(
    ws: &mut WebSocketStream<S>,
    event: &WsEvent,
) -> Result<(), tokio_tungstenite::tungstenite::Error>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let text = serde_json::to_string(event).unwrap_or_else(|_| "{}".to_owned());
    ws.send(Message::Text(text.into())).await
}

/// Write an HTTP/1.1 response to an async stream.
pub async fn write_http_response<S>(
    stream: &mut S,
    response: &http::Response<bytes::Bytes>,
) -> std::io::Result<()>
where
    S: AsyncWrite + Unpin,
{
    let status = response.status();
    let reason = status.canonical_reason().unwrap_or("");
    let body = response.body();
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Length: {}\r\n",
        status.as_u16(),
        reason,
        body.len()
    );
    for (name, value) in response.headers() {
        if let Ok(val_str) = value.to_str() {
            head.push_str(name.as_str());
            head.push_str(": ");
            head.push_str(val_str);
            head.push_str("\r\n");
        }
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).await?;
    if !body.is_empty() {
        stream.write_all(body).await?;
    }
    stream.flush().await
}
