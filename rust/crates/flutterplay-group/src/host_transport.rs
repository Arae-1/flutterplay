// SPDX-License-Identifier: GPL-3.0-or-later
//! Host WebSocket transport with CPace handshake and AEAD channel (`grouphosttransport.*`).

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use flutterplay_group_crypto::cpace::{ID_SIZE, PROTOCOL_VERSION, SID_SIZE};
use flutterplay_group_crypto::{AeadChannel, CpaceSession, GroupRole, Parameters, join_key};
use flutterplay_group_sync::peerwatchdog::{PeerWatchdog, PeerWatchdogConfig, WatchdogAction};
use flutterplay_group_wire::Blob;
use flutterplay_group_wire::frames::{
    CloseCode, HandshakeType, Hello, MAX_FRAME_SIZE, MAX_HANDSHAKE_FRAME_SIZE, decode_handshake,
    decode_join, encode_handshake, encode_hello, plaintext_of_message,
};
use futures_util::{SinkExt, StreamExt};
use thiserror::Error;
use tokio::io::AsyncReadExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::runtime::Handle;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio_tungstenite::accept_async_with_config;
use tokio_tungstenite::tungstenite::Error as WsError;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode as WsCloseCode;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, WebSocketConfig};

use crate::log::group_warn;

/// Numeric identifier assigned by [`GroupHostTransport`] to each joined member.
pub type MemberId = u32;

/// Configuration for [`GroupHostTransport`].
#[derive(Clone, Debug)]
pub struct HostTransportConfig {
    /// Random 16-byte host identifier. Empty creates a new random identifier.
    pub host_id: Vec<u8>,
    /// Random 16-byte group identifier. Empty creates a new random identifier.
    pub group_id: Vec<u8>,
    pub handshake_timeout_ms: u64,
    pub max_members: usize,
    pub max_failed_attempts: usize,
    pub liveness: PeerWatchdogConfig,
}

impl Default for HostTransportConfig {
    fn default() -> Self {
        Self {
            host_id: Vec::new(),
            group_id: Vec::new(),
            handshake_timeout_ms: 5000,
            max_members: 64,
            max_failed_attempts: 5,
            liveness: PeerWatchdogConfig::default(),
        }
    }
}

/// Errors returned by [`GroupHostTransport`].
#[derive(Debug, Error)]
pub enum HostTransportError {
    #[error("failed to bind TCP listener: {0}")]
    Listen(#[from] std::io::Error),
    #[error("failed to generate random bytes")]
    RandomFailure,
}

/// Events emitted by [`GroupHostTransport`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostTransportEvent {
    MemberJoined(MemberId),
    MessageReceived {
        member: MemberId,
        msg_type: u8,
        payload: Vec<u8>,
    },
    MemberLeft(MemberId),
    JoinKeyRotated(String),
    FailedAttemptsChanged(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(clippy::enum_variant_names)]
enum Step {
    WaitJoin,
    WaitPake,
    WaitConfirm,
}

impl Step {
    fn stage_name(self) -> &'static str {
        match self {
            Self::WaitJoin => "join",
            Self::WaitPake => "key exchange",
            Self::WaitConfirm => "key confirmation",
        }
    }

    fn expected_type(self) -> HandshakeType {
        match self {
            Self::WaitJoin => HandshakeType::Join,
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

struct ActiveHandshake {
    conn_id: u64,
    peer_addr: SocketAddr,
    step: Step,
    reached_peer_message: bool,
    guest_id: Vec<u8>,
    session: Option<CpaceSession>,
    out_tx: mpsc::UnboundedSender<OutboundCmd>,
    timeout_handle: Option<JoinHandle<()>>,
}

impl Drop for ActiveHandshake {
    fn drop(&mut self) {
        if let Some(handle) = self.timeout_handle.take() {
            handle.abort();
        }
    }
}

struct ActiveMember {
    conn_id: u64,
    peer_addr: SocketAddr,
    guest_id: Vec<u8>,
    channel: AeadChannel,
    watchdog: PeerWatchdog,
    out_tx: mpsc::UnboundedSender<OutboundCmd>,
    watchdog_handle: Option<JoinHandle<()>>,
}

impl Drop for ActiveMember {
    fn drop(&mut self) {
        if let Some(handle) = self.watchdog_handle.take() {
            handle.abort();
        }
    }
}

struct HostInner {
    config: HostTransportConfig,
    runtime: Handle,
    listening: bool,
    port: u16,
    accept_handle: Option<JoinHandle<()>>,
    shutdown_tx: Option<oneshot::Sender<()>>,
    join_key: String,
    failed_attempts: usize,
    join_window_open: bool,
    next_member_id: MemberId,
    next_conn_id: u64,
    handshakes: BTreeMap<u64, ActiveHandshake>,
    members: BTreeMap<MemberId, ActiveMember>,
    subscribers: Vec<mpsc::UnboundedSender<HostTransportEvent>>,
}

impl HostInner {
    fn emit(&mut self, event: HostTransportEvent) {
        self.subscribers.retain(|tx| tx.send(event.clone()).is_ok());
    }

    fn member_with_guest_id(&self, guest_id: &[u8]) -> Option<MemberId> {
        self.members
            .iter()
            .find_map(|(&id, member)| (member.guest_id == guest_id).then_some(id))
    }

    fn member_by_conn(&self, conn_id: u64) -> Option<MemberId> {
        self.members
            .iter()
            .find_map(|(&id, member)| (member.conn_id == conn_id).then_some(id))
    }

    fn remove_member(&mut self, id: MemberId) {
        if self.members.remove(&id).is_some() {
            self.emit(HostTransportEvent::MemberLeft(id));
        }
    }

    fn abort_all_handshakes(&mut self, close_code: u16, reason: &str) {
        let handshakes = std::mem::take(&mut self.handshakes);
        for (_, mut handshake) in handshakes {
            if let Some(handle) = handshake.timeout_handle.take() {
                handle.abort();
            }
            let _ = handshake.out_tx.send(OutboundCmd::Close {
                code: close_code,
                reason: reason.to_owned(),
            });
        }
    }

    fn fail_handshake(&mut self, conn_id: u64, close_code: u16, reason: &str) {
        let Some(mut handshake) = self.handshakes.remove(&conn_id) else {
            return;
        };
        group_warn(&format!(
            "Host: the handshake with {} failed at the stage {} - {} - close code {}",
            handshake.peer_addr,
            handshake.step.stage_name(),
            reason,
            close_code
        ));
        if let Some(handle) = handshake.timeout_handle.take() {
            handle.abort();
        }
        let _ = handshake.out_tx.send(OutboundCmd::Close {
            code: close_code,
            reason: reason.to_owned(),
        });
        if handshake.reached_peer_message {
            self.register_failed_attempt();
        }
    }

    fn register_failed_attempt(&mut self) {
        self.failed_attempts += 1;
        self.emit(HostTransportEvent::FailedAttemptsChanged(
            self.failed_attempts,
        ));
        if self.failed_attempts >= self.config.max_failed_attempts {
            self.rotate_join_key();
        }
    }

    fn rotate_join_key(&mut self) {
        // Any active handshake uses the old key and stops without a count.
        self.abort_all_handshakes(CloseCode::HandshakeFailed as u16, "join key changed");
        if let Some(new_key) = join_key::generate() {
            self.join_key = new_key;
        }
        if self.failed_attempts != 0 {
            self.failed_attempts = 0;
            self.emit(HostTransportEvent::FailedAttemptsChanged(0));
        }
        let key = self.join_key.clone();
        self.emit(HostTransportEvent::JoinKeyRotated(key));
    }

    fn drop_silent_member(&mut self, id: MemberId) {
        let Some(member) = self.members.get(&id) else {
            return;
        };
        let peer_addr = member.peer_addr;
        let out_tx = member.out_tx.clone();
        group_warn(&format!(
            "Host: the member {} from {} sent no frame for {} ms - the connection ends",
            id, peer_addr, self.config.liveness.dead_timeout_ms
        ));
        self.remove_member(id);
        let _ = out_tx.send(OutboundCmd::Abort);
    }
}

/// Encrypted WebSocket server transport for the group host.
#[derive(Clone)]
pub struct GroupHostTransport {
    inner: Arc<Mutex<HostInner>>,
}

impl GroupHostTransport {
    /// Create a host transport using the current Tokio runtime handle.
    pub fn new(config: HostTransportConfig) -> Result<Self, HostTransportError> {
        Self::with_runtime(config, Handle::current())
    }

    /// Create a host transport bound to an explicit Tokio runtime handle.
    pub fn with_runtime(
        mut config: HostTransportConfig,
        runtime: Handle,
    ) -> Result<Self, HostTransportError> {
        if config.host_id.is_empty() {
            config.host_id = random_bytes(ID_SIZE).ok_or(HostTransportError::RandomFailure)?;
        }
        if config.group_id.is_empty() {
            config.group_id = random_bytes(ID_SIZE).ok_or(HostTransportError::RandomFailure)?;
        }
        let initial_key = join_key::generate().ok_or(HostTransportError::RandomFailure)?;
        Ok(Self {
            inner: Arc::new(Mutex::new(HostInner {
                config,
                runtime,
                listening: false,
                port: 0,
                accept_handle: None,
                shutdown_tx: None,
                join_key: initial_key,
                failed_attempts: 0,
                join_window_open: true,
                next_member_id: 1,
                next_conn_id: 1,
                handshakes: BTreeMap::new(),
                members: BTreeMap::new(),
                subscribers: Vec::new(),
            })),
        })
    }

    /// Subscribe to host transport events.
    pub fn subscribe(&self) -> mpsc::UnboundedReceiver<HostTransportEvent> {
        let (tx, rx) = mpsc::unbounded_channel();
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.subscribers.push(tx);
        rx
    }

    /// Bind and listen on `addr`. Port `0` selects a free OS port.
    pub fn listen(&self, addr: SocketAddr) -> Result<(), HostTransportError> {
        let std_listener = std::net::TcpListener::bind(addr)?;
        self.listen_std(std_listener)
    }

    /// Bind and listen on dual-stack `[::]:port` (falling back to `0.0.0.0:port` if IPv6 is unavailable).
    pub fn listen_dual_stack(&self, port: u16) -> Result<(), HostTransportError> {
        if let Ok(socket) =
            socket2::Socket::new(socket2::Domain::IPV6, socket2::Type::STREAM, Some(socket2::Protocol::TCP))
            && socket.set_only_v6(false).is_ok()
        {
            let _ = socket.set_reuse_address(true);
            let addr = SocketAddr::from(([0u16; 8], port));
            if socket.bind(&addr.into()).is_ok() && socket.listen(128).is_ok() {
                return self.listen_std(std::net::TcpListener::from(socket));
            }
        }
        let std_listener = std::net::TcpListener::bind(SocketAddr::from(([0, 0, 0, 0], port)))?;
        self.listen_std(std_listener)
    }

    fn listen_std(&self, std_listener: std::net::TcpListener) -> Result<(), HostTransportError> {
        std_listener.set_nonblocking(true)?;
        let port = std_listener.local_addr()?.port();
        let runtime = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.runtime.clone()
        };
        let _entered = runtime.enter();
        let listener = TcpListener::from_std(std_listener)?;
        let (shutdown_tx, mut shutdown_rx) = oneshot::channel();

        let inner_ref = Arc::clone(&self.inner);
        let accept_handle = runtime.spawn(async move {
            loop {
                tokio::select! {
                    _ = &mut shutdown_rx => break,
                    accepted = listener.accept() => {
                        match accepted {
                            Ok((stream, peer_addr)) => {
                                spawn_connection(Arc::clone(&inner_ref), stream, peer_addr);
                            }
                            Err(err) => {
                                group_warn(&format!("Host: accept error: {err}"));
                                tokio::select! {
                                    _ = &mut shutdown_rx => break,
                                    _ = tokio::time::sleep(Duration::from_millis(50)) => {}
                                }
                            }
                        }
                    }
                }
            }
        });

        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(old_tx) = guard.shutdown_tx.take() {
            let _ = old_tx.send(());
        }
        if let Some(old_handle) = guard.accept_handle.take() {
            old_handle.abort();
        }
        guard.listening = true;
        guard.port = port;
        guard.shutdown_tx = Some(shutdown_tx);
        guard.accept_handle = Some(accept_handle);
        Ok(())
    }

    pub fn is_listening(&self) -> bool {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.listening
    }

    pub fn port(&self) -> u16 {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.port
    }

    /// End the session, close all members with `SessionEnded`, and stop listening.
    pub fn close(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.listening = false;
        if let Some(tx) = guard.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = guard.accept_handle.take() {
            handle.abort();
        }
        guard.abort_all_handshakes(CloseCode::SessionEnded as u16, "session ended");
        let ids: Vec<MemberId> = guard.members.keys().copied().collect();
        for id in ids {
            if let Some(member) = guard.members.get(&id) {
                let _ = member.out_tx.send(OutboundCmd::Close {
                    code: CloseCode::SessionEnded as u16,
                    reason: "session ended".to_owned(),
                });
            }
            guard.remove_member(id);
        }
    }

    pub fn join_key(&self) -> String {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.join_key.clone()
    }

    pub fn failed_attempts(&self) -> usize {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.failed_attempts
    }

    pub fn set_join_window_open(&self, open: bool) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.join_window_open = open;
    }

    pub fn is_join_window_open(&self) -> bool {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.join_window_open
    }

    /// Generate a new join key and reset the failed-attempt counter to 0.
    pub fn rotate_join_key(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.rotate_join_key();
    }

    pub fn member_count(&self) -> usize {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.members.len()
    }

    pub fn members(&self) -> Vec<MemberId> {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.members.keys().copied().collect()
    }

    /// Encrypt and send one message to `member`. Return `false` if the member does not exist
    /// or the payload exceeds `MAX_PAYLOAD_SIZE`.
    pub fn send(&self, member_id: MemberId, msg_type: u8, payload: &[u8]) -> bool {
        let Some(plaintext) = plaintext_of_message(msg_type, payload) else {
            return false;
        };
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(member) = guard.members.get_mut(&member_id) else {
            return false;
        };
        if let Some(frame) = member.channel.seal(&plaintext) {
            let _ = member.out_tx.send(OutboundCmd::SendBinary(frame));
            true
        } else {
            group_warn(&format!(
                "Host: the message counter of the member {member_id} reached its limit - the connection ends"
            ));
            let _ = member.out_tx.send(OutboundCmd::Close {
                code: CloseCode::SessionEnded as u16,
                reason: "counter limit".to_owned(),
            });
            guard.remove_member(member_id);
            false
        }
    }

    /// Encrypt and send one message to all current members.
    pub fn send_to_all(&self, msg_type: u8, payload: &[u8]) {
        let ids = self.members();
        for id in ids {
            self.send(id, msg_type, payload);
        }
    }

    /// Remove `member` with `Kicked` and rotate the join key.
    pub fn kick(&self, member_id: MemberId) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(member) = guard.members.get(&member_id) else {
            return;
        };
        let _ = member.out_tx.send(OutboundCmd::Close {
            code: CloseCode::Kicked as u16,
            reason: "kicked".to_owned(),
        });
        guard.remove_member(member_id);
        guard.rotate_join_key();
    }
}

fn spawn_connection(inner: Arc<Mutex<HostInner>>, stream: TcpStream, peer_addr: SocketAddr) {
    let runtime = {
        let guard = inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.runtime.clone()
    };
    runtime.spawn(async move {
        if stream.set_nodelay(true).is_err() {
            return;
        }
        let ws_config = WebSocketConfig::default()
            .max_frame_size(Some(MAX_FRAME_SIZE))
            .max_message_size(Some(MAX_FRAME_SIZE));
        let Ok(mut ws) = accept_async_with_config(stream, Some(ws_config)).await else {
            return;
        };

        let (out_tx, mut out_rx) = mpsc::unbounded_channel::<OutboundCmd>();
        enum AcceptDecision {
            Accepted(u64),
            Refused { code: u16, reason: &'static str },
        }

        let decision = {
            let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
            if !guard.listening {
                AcceptDecision::Refused {
                    code: CloseCode::SessionEnded as u16,
                    reason: "session ended",
                }
            } else if !guard.join_window_open {
                group_warn(&format!(
                    "Host: refused a connection from {peer_addr} - the join window is closed"
                ));
                AcceptDecision::Refused {
                    code: CloseCode::JoinClosed as u16,
                    reason: "join window closed",
                }
            } else if guard.members.len() >= guard.config.max_members {
                group_warn(&format!(
                    "Host: refused a connection from {peer_addr} - the group is full"
                ));
                AcceptDecision::Refused {
                    code: CloseCode::Full as u16,
                    reason: "group full",
                }
            } else if guard.handshakes.len() >= 16 {
                group_warn(&format!(
                    "Host: refused a connection from {peer_addr} - too many concurrent handshakes"
                ));
                AcceptDecision::Refused {
                    code: CloseCode::Busy as u16,
                    reason: "host busy",
                }
            } else {
                let conn_id = guard.next_conn_id;
                guard.next_conn_id += 1;
                let timeout_ms = guard.config.handshake_timeout_ms;
                let inner_timeout = Arc::clone(&inner);
                let timeout_handle = guard.runtime.spawn(async move {
                    tokio::time::sleep(Duration::from_millis(timeout_ms)).await;
                    let mut guard = inner_timeout.lock().unwrap_or_else(|e| e.into_inner());
                    if guard.handshakes.contains_key(&conn_id) {
                        guard.fail_handshake(
                            conn_id,
                            CloseCode::HandshakeTimeout as u16,
                            "handshake timeout",
                        );
                    }
                });
                guard.handshakes.insert(
                    conn_id,
                    ActiveHandshake {
                        conn_id,
                        peer_addr,
                        step: Step::WaitJoin,
                        reached_peer_message: false,
                        guest_id: Vec::new(),
                        session: None,
                        out_tx: out_tx.clone(),
                        timeout_handle: Some(timeout_handle),
                    },
                );
                AcceptDecision::Accepted(conn_id)
            }
        };

        let conn_id = match decision {
            AcceptDecision::Accepted(id) => id,
            AcceptDecision::Refused { code, reason } => {
                let _ = ws
                    .close(Some(CloseFrame {
                        code: WsCloseCode::from(code),
                        reason: reason.into(),
                    }))
                    .await;
                wait_peer_close(&mut ws).await;
                return;
            }
        };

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
                            wait_peer_close(&mut ws).await;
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
                            handle_binary_frame(&inner, conn_id, &bytes);
                        }
                        Some(Ok(Message::Text(_))) => {
                            handle_text_frame(&inner, conn_id);
                        }
                        Some(Ok(Message::Ping(_))) => {
                            mark_heard(&inner, conn_id);
                            let _ = SinkExt::flush(&mut ws).await;
                        }
                        Some(Ok(Message::Pong(_))) => {
                            mark_heard(&inner, conn_id);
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
                            let _ = ws.close(Some(CloseFrame {
                                code: WsCloseCode::Size,
                                reason: "message too large".into(),
                            })).await;
                            drain_until_peer_closes(&mut ws).await;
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

        on_socket_disconnected(&inner, conn_id, peer_addr, close_code, &close_reason, &socket_error);
    });
}

/// Reads and drops the bytes of the peer until it closes the socket. A close with unread bytes would reset
/// the connection, and the peer would lose the close frame (code 1009).
async fn drain_until_peer_closes(ws: &mut tokio_tungstenite::WebSocketStream<TcpStream>) {
    let _ = tokio::time::timeout(Duration::from_millis(200), async {
        let mut buf = [0u8; 8192];
        while let Ok(n) = ws.get_mut().read(&mut buf).await {
            if n == 0 {
                break;
            }
        }
    })
    .await;
}

async fn wait_peer_close(ws: &mut tokio_tungstenite::WebSocketStream<TcpStream>) {
    let _ = tokio::time::timeout(Duration::from_millis(200), async {
        while let Some(item) = ws.next().await {
            match item {
                Ok(Message::Close(_)) | Err(_) => break,
                _ => {}
            }
        }
    })
    .await;
}

fn mark_heard(inner: &Arc<Mutex<HostInner>>, conn_id: u64) {
    let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(member_id) = guard.member_by_conn(conn_id)
        && let Some(member) = guard.members.get_mut(&member_id)
    {
        member.watchdog.heard(monotonic_now_ns());
    }
}

fn handle_text_frame(inner: &Arc<Mutex<HostInner>>, conn_id: u64) {
    let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
    if guard.handshakes.contains_key(&conn_id) {
        guard.fail_handshake(conn_id, u16::from(WsCloseCode::Unsupported), "binary only");
        return;
    }
    if let Some(member_id) = guard.member_by_conn(conn_id)
        && let Some(member) = guard.members.get_mut(&member_id)
    {
        member.watchdog.heard(monotonic_now_ns());
        let _ = member.out_tx.send(OutboundCmd::Close {
            code: u16::from(WsCloseCode::Unsupported),
            reason: "binary only".to_owned(),
        });
        guard.remove_member(member_id);
    }
}

fn handle_binary_frame(inner: &Arc<Mutex<HostInner>>, conn_id: u64, frame: &[u8]) {
    let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
    if guard.handshakes.contains_key(&conn_id) {
        if frame.len() > MAX_HANDSHAKE_FRAME_SIZE {
            guard.fail_handshake(
                conn_id,
                u16::from(WsCloseCode::Size),
                "handshake frame too large",
            );
            return;
        }
        handle_handshake_frame(&mut guard, inner, conn_id, frame);
        return;
    }
    if let Some(member_id) = guard.member_by_conn(conn_id) {
        handle_member_frame(&mut guard, member_id, frame);
    }
}

fn handle_handshake_frame(
    guard: &mut HostInner,
    inner: &Arc<Mutex<HostInner>>,
    conn_id: u64,
    frame: &[u8],
) {
    let step = guard.handshakes.get(&conn_id).map(|h| h.step);
    let Some(step) = step else {
        return;
    };
    let parsed = decode_handshake(frame);
    if !parsed
        .as_ref()
        .is_some_and(|f| f.type_ == step.expected_type())
    {
        guard.fail_handshake(
            conn_id,
            CloseCode::HandshakeFailed as u16,
            "unexpected message",
        );
        return;
    }
    let body = parsed.expect("checked above").body;
    match step {
        Step::WaitJoin => handle_join(guard, conn_id, &body),
        Step::WaitPake => handle_pake(guard, conn_id, &body),
        Step::WaitConfirm => handle_confirm(guard, inner, conn_id, &body),
    }
}

fn handle_join(guard: &mut HostInner, conn_id: u64, body: &[u8]) {
    let Ok(join) = decode_join(body) else {
        guard.fail_handshake(conn_id, CloseCode::HandshakeFailed as u16, "bad join");
        return;
    };
    if join.version.bytes() != PROTOCOL_VERSION {
        guard.fail_handshake(conn_id, CloseCode::VersionMismatch as u16, "version mismatch");
        return;
    }
    let Some(sid) = random_bytes(SID_SIZE) else {
        guard.fail_handshake(conn_id, CloseCode::HandshakeFailed as u16, "rng failure");
        return;
    };
    let params = Parameters {
        role: GroupRole::Host,
        join_key: guard.join_key.clone(),
        guest_id: join.guest_id.bytes().to_vec(),
        host_id: guard.config.host_id.clone(),
        group_id: guard.config.group_id.clone(),
        sid: sid.clone(),
    };
    let session = CpaceSession::new(params);
    if session.has_failed() {
        guard.fail_handshake(conn_id, CloseCode::HandshakeFailed as u16, "bad join");
        return;
    }
    let hello = Hello {
        version: Blob::from(PROTOCOL_VERSION),
        host_id: Blob::from(guard.config.host_id.clone()),
        group_id: Blob::from(guard.config.group_id.clone()),
        sid: Blob::from(sid),
    };
    let hello_frame = encode_handshake(HandshakeType::Hello, &encode_hello(&hello));
    if let Some(handshake) = guard.handshakes.get_mut(&conn_id) {
        handshake.guest_id = join.guest_id.bytes().to_vec();
        handshake.session = Some(session);
        handshake.step = Step::WaitPake;
        let _ = handshake.out_tx.send(OutboundCmd::SendBinary(hello_frame));
    }
}

fn handle_pake(guard: &mut HostInner, conn_id: u64, body: &[u8]) {
    let mut err_reason: Option<&str> = None;
    if let Some(handshake) = guard.handshakes.get_mut(&conn_id) {
        if let Some(session) = handshake.session.as_mut() {
            if let Ok(message) = session.create_message() {
                handshake.reached_peer_message = true;
                if session.process_peer_message(body).is_err() {
                    err_reason = Some("bad key exchange");
                } else if let Some(local_confirm) = session.local_confirmation() {
                    handshake.step = Step::WaitConfirm;
                    let _ = handshake
                        .out_tx
                        .send(OutboundCmd::SendBinary(encode_handshake(
                            HandshakeType::Pake,
                            &message,
                        )));
                    let _ = handshake
                        .out_tx
                        .send(OutboundCmd::SendBinary(encode_handshake(
                            HandshakeType::Confirm,
                            &local_confirm,
                        )));
                } else {
                    err_reason = Some("bad key exchange");
                }
            } else {
                err_reason = Some("bad key exchange");
            }
        } else {
            err_reason = Some("bad key exchange");
        }
    }
    if let Some(reason) = err_reason {
        guard.fail_handshake(conn_id, CloseCode::HandshakeFailed as u16, reason);
    }
}

fn handle_confirm(
    guard: &mut HostInner,
    inner: &Arc<Mutex<HostInner>>,
    conn_id: u64,
    body: &[u8],
) {
    let verify_ok = {
        let Some(handshake) = guard.handshakes.get_mut(&conn_id) else {
            return;
        };
        let Some(session) = handshake.session.as_mut() else {
            guard.fail_handshake(conn_id, CloseCode::HandshakeFailed as u16, "wrong key");
            return;
        };
        session.verify_peer_confirmation(body).is_ok()
    };
    if !verify_ok {
        guard.fail_handshake(conn_id, CloseCode::HandshakeFailed as u16, "wrong key");
        return;
    }
    let keys = guard
        .handshakes
        .get_mut(&conn_id)
        .and_then(|h| h.session.as_mut())
        .and_then(|s| s.take_session_keys());
    let Some(keys) = keys else {
        guard.fail_handshake(conn_id, CloseCode::HandshakeFailed as u16, "no keys");
        return;
    };

    let mut handshake = guard.handshakes.remove(&conn_id).expect("checked above");
    if let Some(handle) = handshake.timeout_handle.take() {
        handle.abort();
    }

    if let Some(old_id) = guard.member_with_guest_id(&handshake.guest_id) {
        group_warn(&format!(
            "Host: the member {} joined again from {} - the old connection is closed",
            old_id, handshake.peer_addr
        ));
        if let Some(old_member) = guard.members.get(&old_id) {
            let _ = old_member.out_tx.send(OutboundCmd::Close {
                code: CloseCode::Replaced as u16,
                reason: "replaced".to_owned(),
            });
        }
        guard.remove_member(old_id);
    }

    let id = guard.next_member_id;
    guard.next_member_id += 1;

    let mut watchdog = PeerWatchdog::new(guard.config.liveness);
    watchdog.start(monotonic_now_ns());

    let ping_interval_ms = guard.config.liveness.ping_interval_ms;
    let out_tx = handshake.out_tx.clone();
    let watchdog_handle = if ping_interval_ms > 0 {
        let inner_ref = Arc::clone(inner);
        Some(guard.runtime.spawn(async move {
            let mut interval =
                tokio::time::interval(Duration::from_millis(ping_interval_ms as u64));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            // Skip immediate first tick.
            interval.tick().await;
            loop {
                interval.tick().await;
                let mut guard = inner_ref.lock().unwrap_or_else(|e| e.into_inner());
                let action = guard
                    .members
                    .get_mut(&id)
                    .and_then(|m| m.watchdog.on_tick(monotonic_now_ns()));
                match action {
                    Some(WatchdogAction::SendPing) => {
                        let _ = out_tx.send(OutboundCmd::SendPing);
                    }
                    Some(WatchdogAction::TimedOut) => {
                        guard.drop_silent_member(id);
                        break;
                    }
                    None => break,
                }
            }
        }))
    } else {
        None
    };

    guard.members.insert(
        id,
        ActiveMember {
            conn_id: handshake.conn_id,
            peer_addr: handshake.peer_addr,
            guest_id: handshake.guest_id.clone(),
            channel: AeadChannel::new(GroupRole::Host, keys),
            watchdog,
            out_tx: handshake.out_tx.clone(),
            watchdog_handle,
        },
    );
    guard.emit(HostTransportEvent::MemberJoined(id));
}

fn handle_member_frame(guard: &mut HostInner, id: MemberId, frame: &[u8]) {
    let out_tx = {
        let Some(member) = guard.members.get_mut(&id) else {
            return;
        };
        member.watchdog.heard(monotonic_now_ns());
        if frame.len() > MAX_FRAME_SIZE {
            group_warn(&format!(
                "Host: a frame of {} bytes from the member {} exceeds the maximum frame size - the connection ends",
                frame.len(),
                id
            ));
            let _ = member.out_tx.send(OutboundCmd::Close {
                code: u16::from(WsCloseCode::Size),
                reason: "message too large".to_owned(),
            });
            guard.remove_member(id);
            return;
        }
        match member.channel.open(frame) {
            Some(plaintext) if !plaintext.is_empty() => {
                let msg_type = plaintext[0];
                let payload = plaintext[1..].to_vec();
                guard.emit(HostTransportEvent::MessageReceived {
                    member: id,
                    msg_type,
                    payload,
                });
                return;
            }
            _ => member.out_tx.clone(),
        }
    };
    group_warn(&format!(
        "Host: a frame of {} bytes from the member {} cannot be opened - the connection ends",
        frame.len(),
        id
    ));
    let _ = out_tx.send(OutboundCmd::Close {
        code: u16::from(WsCloseCode::Protocol),
        reason: "bad frame".to_owned(),
    });
    guard.remove_member(id);
}

fn on_socket_disconnected(
    inner: &Arc<Mutex<HostInner>>,
    conn_id: u64,
    peer_addr: SocketAddr,
    close_code: Option<u16>,
    close_reason: &str,
    socket_error: &str,
) {
    let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
    let code_val = close_code.unwrap_or(0);
    if let Some(mut handshake) = guard.handshakes.remove(&conn_id) {
        let stage = handshake.step.stage_name();
        group_warn(&format!(
            "Host: the guest {peer_addr} left at the stage {stage} - close code {code_val}, reason \"{close_reason}\"; socket error: {socket_error}"
        ));
        if let Some(handle) = handshake.timeout_handle.take() {
            handle.abort();
        }
        if handshake.reached_peer_message {
            guard.register_failed_attempt();
        }
        return;
    }
    if let Some(id) = guard.member_by_conn(conn_id) {
        if close_code != Some(u16::from(WsCloseCode::Normal)) {
            group_warn(&format!(
                "Host: the connection of the member {id} from {peer_addr} ended - close code {code_val}, reason \"{close_reason}\"; socket error: {socket_error}"
            ));
        }
        guard.remove_member(id);
    }
}

pub(crate) fn random_bytes(len: usize) -> Option<Vec<u8>> {
    let mut bytes = vec![0u8; len];
    getrandom::fill(&mut bytes).ok()?;
    Some(bytes)
}

pub(crate) fn monotonic_now_ns() -> i64 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    let epoch = EPOCH.get_or_init(Instant::now);
    epoch.elapsed().as_nanos().min(i64::MAX as u128) as i64
}
