// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of `src/group/autotests/tst_grouptransport.cpp`.
#![allow(clippy::type_complexity)]

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use flutterplay_group::log::set_log_sink;
use flutterplay_group::{
    GroupGuestTransport, GroupHostTransport, GuestTransportConfig, GuestTransportError,
    GuestTransportEvent, GuestTransportState, HostTransportConfig, HostTransportEvent, MemberId,
};
use flutterplay_group_crypto::cpace::{ID_SIZE, PROTOCOL_VERSION};
use flutterplay_group_crypto::{AeadChannel, CpaceSession, GroupRole, Parameters, join_key};
use flutterplay_group_wire::Blob;
use flutterplay_group_wire::frames::{
    CloseCode, HandshakeType, Join, MAX_FRAME_SIZE, MAX_HANDSHAKE_FRAME_SIZE, MAX_PAYLOAD_SIZE,
    decode_handshake, decode_hello, encode_handshake, encode_join, plaintext_of_message,
};
use futures_util::{SinkExt, StreamExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::{accept_async, client_async_with_config};

const LOCALHOST: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
const WAIT: Duration = Duration::from_secs(5);

static LOG_LOCK: Mutex<()> = Mutex::new(());

fn localhost_addr(port: u16) -> SocketAddr {
    SocketAddr::new(LOCALHOST, port)
}

fn random_id() -> Vec<u8> {
    let mut id = vec![0u8; ID_SIZE];
    getrandom::fill(&mut id).expect("getrandom works");
    id
}

fn other_key(key: &str) -> String {
    loop {
        let candidate = join_key::generate().expect("generate works");
        if candidate != key {
            return candidate;
        }
    }
}

struct LogCapture {
    lines: Arc<Mutex<Vec<String>>>,
    previous: Option<Arc<dyn Fn(&str) + Send + Sync>>,
    _guard: std::sync::MutexGuard<'static, ()>,
}

impl LogCapture {
    fn new() -> Self {
        let guard = LOG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let lines = Arc::new(Mutex::new(Vec::new()));
        let lines_ref = Arc::clone(&lines);
        let previous = set_log_sink(Some(Arc::new(move |msg| {
            lines_ref
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(msg.to_owned());
        })));
        Self {
            lines,
            previous,
            _guard: guard,
        }
    }

    fn text(&self) -> String {
        self.lines
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .join("\n")
    }
}

impl Drop for LogCapture {
    fn drop(&mut self) {
        set_log_sink(self.previous.take());
    }
}

enum RawCmd {
    Binary(Vec<u8>),
    Text(String),
}

struct RawGuest {
    cmd_tx: mpsc::UnboundedSender<RawCmd>,
    frame_rx: mpsc::UnboundedReceiver<Vec<u8>>,
    close_rx: tokio::sync::oneshot::Receiver<Option<u16>>,
    channel: Option<AeadChannel>,
}

impl RawGuest {
    async fn open(port: u16) -> Self {
        let tcp = TcpStream::connect(("127.0.0.1", port))
            .await
            .expect("tcp connect");
        tcp.set_nodelay(true).expect("nodelay");
        let ws_config = WebSocketConfig::default()
            .max_frame_size(Some(MAX_FRAME_SIZE + 8192))
            .max_message_size(Some(MAX_FRAME_SIZE + 8192));
        let (mut ws, _) =
            client_async_with_config(format!("ws://127.0.0.1:{port}"), tcp, Some(ws_config))
                .await
                .expect("ws connect");

        let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
        let (frame_tx, frame_rx) = mpsc::unbounded_channel();
        let (close_tx, close_rx) = tokio::sync::oneshot::channel();

        tokio::spawn(async move {
            let mut close_code = None;
            loop {
                tokio::select! {
                    biased;
                    cmd = cmd_rx.recv() => {
                        match cmd {
                            Some(RawCmd::Binary(bytes)) => {
                                if ws.send(Message::Binary(bytes.into())).await.is_err() {
                                    break;
                                }
                            }
                            Some(RawCmd::Text(text)) => {
                                if ws.send(Message::Text(text.into())).await.is_err() {
                                    break;
                                }
                            }
                            None => break,
                        }
                    }
                    msg = ws.next() => {
                        match msg {
                            Some(Ok(Message::Binary(bytes))) => {
                                let _ = frame_tx.send(bytes.to_vec());
                            }
                            Some(Ok(Message::Close(frame))) => {
                                close_code = frame.map(|f| u16::from(f.code));
                                let _ = SinkExt::flush(&mut ws).await;
                                break;
                            }
                            Some(Ok(Message::Ping(_))) => {
                                let _ = SinkExt::flush(&mut ws).await;
                            }
                            Some(Ok(_)) => {}
                            Some(Err(_)) | None => break,
                        }
                    }
                }
            }
            let _ = close_tx.send(close_code);
        });

        Self {
            cmd_tx,
            frame_rx,
            close_rx,
            channel: None,
        }
    }

    async fn wait_closed(self) -> Option<u16> {
        timeout(WAIT, self.close_rx)
            .await
            .expect("close timeout")
            .expect("close channel")
    }

    async fn next_frame(&mut self) -> Option<Vec<u8>> {
        timeout(WAIT, self.frame_rx.recv()).await.ok().flatten()
    }

    fn send_binary(&self, data: Vec<u8>) {
        let _ = self.cmd_tx.send(RawCmd::Binary(data));
    }

    fn send_text(&self, text: &str) {
        let _ = self.cmd_tx.send(RawCmd::Text(text.to_owned()));
    }

    fn send_handshake(&self, type_: HandshakeType, body: &[u8]) {
        self.send_binary(encode_handshake(type_, body));
    }

    async fn handshake(&mut self, join_key: &str) -> bool {
        let guest_id = random_id();
        self.send_handshake(
            HandshakeType::Join,
            &encode_join(&Join {
                version: Blob::from(PROTOCOL_VERSION),
                guest_id: Blob::from(guest_id.clone()),
            }),
        );
        let Some(hello_frame) = self.next_frame().await else {
            return false;
        };
        let Some(hello) = decode_handshake(&hello_frame) else {
            return false;
        };
        let Ok(hello_body) = decode_hello(&hello.body) else {
            return false;
        };
        let mut session = CpaceSession::new(Parameters {
            role: GroupRole::Guest,
            join_key: join_key.to_owned(),
            guest_id,
            host_id: hello_body.host_id.bytes().to_vec(),
            group_id: hello_body.group_id.bytes().to_vec(),
            sid: hello_body.sid.bytes().to_vec(),
        });
        let Ok(pake_msg) = session.create_message() else {
            return false;
        };
        self.send_handshake(HandshakeType::Pake, &pake_msg);
        let (Some(pake), Some(confirm)) = (self.next_frame().await, self.next_frame().await) else {
            return false;
        };
        let (Some(pake_body), Some(confirm_body)) =
            (decode_handshake(&pake), decode_handshake(&confirm))
        else {
            return false;
        };
        if session.process_peer_message(&pake_body.body).is_err()
            || session
                .verify_peer_confirmation(&confirm_body.body)
                .is_err()
        {
            return false;
        }
        let Some(local_confirm) = session.local_confirmation() else {
            return false;
        };
        self.send_handshake(HandshakeType::Confirm, &local_confirm);
        let Some(keys) = session.take_session_keys() else {
            return false;
        };
        self.channel = Some(AeadChannel::new(GroupRole::Guest, keys));
        true
    }

    fn seal(&mut self, msg_type: u8, payload: &[u8]) -> Vec<u8> {
        let plaintext = plaintext_of_message(msg_type, payload).expect("plaintext");
        self.channel
            .as_mut()
            .expect("channel")
            .seal(&plaintext)
            .expect("seal")
    }
}

async fn join_guest(
    host: &GroupHostTransport,
    key: &str,
) -> Option<(
    GroupGuestTransport,
    mpsc::UnboundedReceiver<GuestTransportEvent>,
    MemberId,
)> {
    join_guest_with_id(host, key, Vec::new()).await
}

async fn join_guest_with_id(
    host: &GroupHostTransport,
    key: &str,
    guest_id: Vec<u8>,
) -> Option<(
    GroupGuestTransport,
    mpsc::UnboundedReceiver<GuestTransportEvent>,
    MemberId,
)> {
    let mut host_rx = host.subscribe();
    let guest = GroupGuestTransport::new(GuestTransportConfig {
        guest_id,
        ..GuestTransportConfig::default()
    })
    .expect("guest");
    let mut guest_rx = guest.subscribe();
    guest.connect_to_host("127.0.0.1", host.port(), key);

    let mut connected = false;
    let mut joined_id = None;
    let deadline = tokio::time::Instant::now() + WAIT;
    while !connected || joined_id.is_none() {
        let rem = deadline.saturating_duration_since(tokio::time::Instant::now());
        if rem.is_zero() {
            return None;
        }
        tokio::select! {
            ev = timeout(rem, guest_rx.recv()) => {
                match ev {
                    Ok(Some(GuestTransportEvent::Connected)) => connected = true,
                    Ok(Some(GuestTransportEvent::Disconnected(_))) | Ok(None) => return None,
                    _ => {}
                }
            }
            ev = timeout(rem, host_rx.recv()) => {
                if let Ok(Some(HostTransportEvent::MemberJoined(id))) = ev {
                    joined_id = Some(id);
                }
            }
        }
    }
    Some((guest, guest_rx, joined_id.expect("joined")))
}

async fn failed_join(host: &GroupHostTransport, key: &str) -> GuestTransportError {
    let guest = GroupGuestTransport::new(GuestTransportConfig::default()).expect("guest");
    let mut rx = guest.subscribe();
    guest.connect_to_host("127.0.0.1", host.port(), key);
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let rem = deadline.saturating_duration_since(tokio::time::Instant::now());
        match timeout(rem, rx.recv()).await {
            Ok(Some(GuestTransportEvent::Disconnected(err))) => return err,
            Ok(Some(_)) => continue,
            _ => return GuestTransportError::None,
        }
    }
}

async fn wait_for_host_event<F>(
    rx: &mut mpsc::UnboundedReceiver<HostTransportEvent>,
    mut pred: F,
) -> HostTransportEvent
where
    F: FnMut(&HostTransportEvent) -> bool,
{
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let rem = deadline.saturating_duration_since(tokio::time::Instant::now());
        let ev = timeout(rem, rx.recv())
            .await
            .expect("host event timeout")
            .expect("host event channel");
        if pred(&ev) {
            return ev;
        }
    }
}

async fn wait_for_guest_event<F>(
    rx: &mut mpsc::UnboundedReceiver<GuestTransportEvent>,
    mut pred: F,
) -> GuestTransportEvent
where
    F: FnMut(&GuestTransportEvent) -> bool,
{
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let rem = deadline.saturating_duration_since(tokio::time::Instant::now());
        let ev = timeout(rem, rx.recv())
            .await
            .expect("guest event timeout")
            .expect("guest event channel");
        if pred(&ev) {
            return ev;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn join_and_exchange_messages() {
    let host = GroupHostTransport::new(HostTransportConfig::default()).expect("host");
    host.listen(localhost_addr(0)).expect("listen");
    assert_ne!(host.port(), 0);
    let mut host_rx = host.subscribe();

    let (guest, mut guest_rx, id) = join_guest(&host, &host.join_key())
        .await
        .expect("guest joined");
    assert_eq!(guest.state(), GuestTransportState::Connected);
    assert_eq!(host.member_count(), 1);
    assert_eq!(host.members(), vec![id]);
    assert_eq!(host.failed_attempts(), 0);

    assert!(guest.send(7, b"from guest"));
    let ev = wait_for_host_event(&mut host_rx, |e| {
        matches!(e, HostTransportEvent::MessageReceived { .. })
    })
    .await;
    assert_eq!(
        ev,
        HostTransportEvent::MessageReceived {
            member: id,
            msg_type: 7,
            payload: b"from guest".to_vec(),
        }
    );

    assert!(host.send(id, 9, b"from host"));
    let ev = wait_for_guest_event(&mut guest_rx, |e| {
        matches!(e, GuestTransportEvent::MessageReceived { .. })
    })
    .await;
    assert_eq!(
        ev,
        GuestTransportEvent::MessageReceived {
            msg_type: 9,
            payload: b"from host".to_vec(),
        }
    );

    host.send_to_all(10, b"");
    let ev = wait_for_guest_event(&mut guest_rx, |e| {
        matches!(e, GuestTransportEvent::MessageReceived { .. })
    })
    .await;
    assert_eq!(
        ev,
        GuestTransportEvent::MessageReceived {
            msg_type: 10,
            payload: Vec::new(),
        }
    );

    assert!(!host.send(id + 100, 1, b"nobody"));
    assert!(!host.send(id, 1, &vec![b'x'; MAX_PAYLOAD_SIZE + 1]));
    assert!(!guest.send(1, &vec![b'x'; MAX_PAYLOAD_SIZE + 1]));
}

#[tokio::test(flavor = "multi_thread")]
async fn guest_leaves_the_group() {
    let host = GroupHostTransport::new(HostTransportConfig::default()).expect("host");
    host.listen(localhost_addr(0)).expect("listen");
    let mut host_rx = host.subscribe();

    let (guest, mut guest_rx, id) = join_guest(&host, &host.join_key()).await.expect("joined");
    guest.disconnect_from_host();
    let ev = wait_for_guest_event(&mut guest_rx, |e| {
        matches!(e, GuestTransportEvent::Disconnected(_))
    })
    .await;
    assert_eq!(
        ev,
        GuestTransportEvent::Disconnected(GuestTransportError::None)
    );

    let left = wait_for_host_event(&mut host_rx, |e| {
        matches!(e, HostTransportEvent::MemberLeft(_))
    })
    .await;
    assert_eq!(left, HostTransportEvent::MemberLeft(id));
    assert_eq!(host.member_count(), 0);
    assert_eq!(host.failed_attempts(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn wrong_key_is_refused() {
    let host = GroupHostTransport::new(HostTransportConfig::default()).expect("host");
    host.listen(localhost_addr(0)).expect("listen");
    let mut host_rx = host.subscribe();

    let wrong = other_key(&host.join_key());
    assert_eq!(
        failed_join(&host, &wrong).await,
        GuestTransportError::WrongKey
    );
    wait_for_host_event(&mut host_rx, |e| {
        matches!(e, HostTransportEvent::FailedAttemptsChanged(1))
    })
    .await;
    assert_eq!(host.failed_attempts(), 1);
    assert_eq!(host.member_count(), 0);

    assert!(join_guest(&host, &host.join_key()).await.is_some());
    assert_eq!(host.failed_attempts(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn five_failures_rotate_the_key() {
    let host = GroupHostTransport::new(HostTransportConfig::default()).expect("host");
    host.listen(localhost_addr(0)).expect("listen");
    let old_key = host.join_key();
    let mut host_rx = host.subscribe();

    let mut rotated_key = None;
    for i in 1..=5 {
        assert_eq!(
            failed_join(&host, &other_key(&old_key)).await,
            GuestTransportError::WrongKey
        );
        wait_for_host_event(
            &mut host_rx,
            |e| matches!(e, HostTransportEvent::FailedAttemptsChanged(c) if *c == i),
        )
        .await;
    }
    // The rotation follows the 5th count, so wait for it.
    if let HostTransportEvent::JoinKeyRotated(k) = wait_for_host_event(&mut host_rx, |e| {
        matches!(e, HostTransportEvent::JoinKeyRotated(_))
    })
    .await
    {
        rotated_key = Some(k);
    }
    let new_key = rotated_key.expect("key rotated on 5th failure");
    assert_eq!(host.join_key(), new_key);
    assert_ne!(new_key, old_key);
    assert_eq!(host.failed_attempts(), 0);

    assert_eq!(
        failed_join(&host, &old_key).await,
        GuestTransportError::WrongKey
    );
    wait_for_host_event(&mut host_rx, |e| {
        matches!(e, HostTransportEvent::FailedAttemptsChanged(1))
    })
    .await;
    assert!(join_guest(&host, &new_key).await.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn ninth_member_is_refused() {
    let host = GroupHostTransport::new(HostTransportConfig {
        max_members: 8,
        ..HostTransportConfig::default()
    })
    .expect("host");
    host.listen(localhost_addr(0)).expect("listen");
    let mut guests = Vec::new();
    for _ in 0..8 {
        guests.push(join_guest(&host, &host.join_key()).await.expect("joined"));
    }
    assert_eq!(host.member_count(), 8);
    assert_eq!(
        failed_join(&host, &host.join_key()).await,
        GuestTransportError::HostFull
    );
    assert_eq!(host.member_count(), 8);
    assert_eq!(host.failed_attempts(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn closed_join_window_refuses_guests() {
    let host = GroupHostTransport::new(HostTransportConfig::default()).expect("host");
    host.listen(localhost_addr(0)).expect("listen");
    host.set_join_window_open(false);
    assert_eq!(
        failed_join(&host, &host.join_key()).await,
        GuestTransportError::JoinClosed
    );
    host.set_join_window_open(true);
    assert!(join_guest(&host, &host.join_key()).await.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn kick_removes_the_member_and_rotates_the_key() {
    let host = GroupHostTransport::new(HostTransportConfig::default()).expect("host");
    host.listen(localhost_addr(0)).expect("listen");
    let old_key = host.join_key();
    let (_kicked, mut kicked_rx, kicked_id) =
        join_guest(&host, &old_key).await.expect("kicked joined");
    let (_stays, mut stays_rx, _) = join_guest(&host, &old_key).await.expect("stays joined");
    let mut host_rx = host.subscribe();

    host.kick(kicked_id);
    assert_eq!(
        wait_for_host_event(&mut host_rx, |e| matches!(
            e,
            HostTransportEvent::MemberLeft(_)
        ))
        .await,
        HostTransportEvent::MemberLeft(kicked_id)
    );
    assert!(matches!(
        wait_for_host_event(&mut host_rx, |e| matches!(
            e,
            HostTransportEvent::JoinKeyRotated(_)
        ))
        .await,
        HostTransportEvent::JoinKeyRotated(_)
    ));
    assert_ne!(host.join_key(), old_key);
    assert_eq!(host.member_count(), 1);
    assert_eq!(
        wait_for_guest_event(&mut kicked_rx, |e| matches!(
            e,
            GuestTransportEvent::Disconnected(_)
        ))
        .await,
        GuestTransportEvent::Disconnected(GuestTransportError::Kicked)
    );
    assert!(stays_rx.try_recv().is_err());

    assert_eq!(
        failed_join(&host, &old_key).await,
        GuestTransportError::WrongKey
    );
    wait_for_host_event(&mut host_rx, |e| {
        matches!(e, HostTransportEvent::FailedAttemptsChanged(1))
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn host_close_ends_the_session() {
    let host = GroupHostTransport::new(HostTransportConfig::default()).expect("host");
    host.listen(localhost_addr(0)).expect("listen");
    let mut host_rx = host.subscribe();

    let (_first, mut first_rx, _) = join_guest(&host, &host.join_key()).await.expect("first");
    let (_second, mut second_rx, _) = join_guest(&host, &host.join_key()).await.expect("second");

    host.close();
    assert!(!host.is_listening());
    let mut left_count = 0;
    while left_count < 2 {
        if let HostTransportEvent::MemberLeft(_) = wait_for_host_event(&mut host_rx, |e| {
            matches!(e, HostTransportEvent::MemberLeft(_))
        })
        .await
        {
            left_count += 1;
        }
    }
    assert_eq!(
        wait_for_guest_event(&mut first_rx, |e| matches!(
            e,
            GuestTransportEvent::Disconnected(_)
        ))
        .await,
        GuestTransportEvent::Disconnected(GuestTransportError::SessionEnded)
    );
    assert_eq!(
        wait_for_guest_event(&mut second_rx, |e| matches!(
            e,
            GuestTransportEvent::Disconnected(_)
        ))
        .await,
        GuestTransportEvent::Disconnected(GuestTransportError::SessionEnded)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn silent_client_runs_into_the_timeout() {
    let host = GroupHostTransport::new(HostTransportConfig {
        handshake_timeout_ms: 300,
        ..HostTransportConfig::default()
    })
    .expect("host");
    host.listen(localhost_addr(0)).expect("listen");
    let raw = RawGuest::open(host.port()).await;
    assert_eq!(
        raw.wait_closed().await,
        Some(CloseCode::HandshakeTimeout as u16)
    );
    assert_eq!(host.failed_attempts(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn guest_timeout_when_the_host_is_silent() {
    let listener = TcpListener::bind(localhost_addr(0)).await.expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let _server = tokio::spawn(async move {
        let mut sockets = Vec::new();
        while let Ok((stream, _)) = listener.accept().await {
            if let Ok(ws) = accept_async(stream).await {
                sockets.push(ws);
            }
        }
    });

    let guest = GroupGuestTransport::new(GuestTransportConfig {
        handshake_timeout_ms: 300,
        ..GuestTransportConfig::default()
    })
    .expect("guest");
    let mut rx = guest.subscribe();
    guest.connect_to_host("127.0.0.1", port, &join_key::generate().expect("key"));
    assert_eq!(
        wait_for_guest_event(&mut rx, |e| matches!(
            e,
            GuestTransportEvent::Disconnected(_)
        ))
        .await,
        GuestTransportEvent::Disconnected(GuestTransportError::HandshakeTimeout)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_connection_gives_host_unreachable() {
    let listener = TcpListener::bind(localhost_addr(0)).await.expect("bind");
    let port = listener.local_addr().expect("addr").port();
    drop(listener);

    let guest = GroupGuestTransport::new(GuestTransportConfig::default()).expect("guest");
    let mut rx = guest.subscribe();
    guest.connect_to_host("127.0.0.1", port, &join_key::generate().expect("key"));
    assert_eq!(
        wait_for_guest_event(&mut rx, |e| matches!(
            e,
            GuestTransportEvent::Disconnected(_)
        ))
        .await,
        GuestTransportEvent::Disconnected(GuestTransportError::HostUnreachable)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_connection_is_logged_at_the_stage_connect() {
    let listener = TcpListener::bind(localhost_addr(0)).await.expect("bind");
    let port = listener.local_addr().expect("addr").port();
    drop(listener);

    let log = LogCapture::new();
    let guest = GroupGuestTransport::new(GuestTransportConfig::default()).expect("guest");
    let mut rx = guest.subscribe();
    guest.connect_to_host("127.0.0.1", port, &join_key::generate().expect("key"));
    wait_for_guest_event(&mut rx, |e| {
        matches!(e, GuestTransportEvent::Disconnected(_))
    })
    .await;
    let text = log.text();
    assert!(
        text.contains(
            "ended at the stage connect - HostUnreachable - socket error ConnectionRefusedError"
        ),
        "{text}"
    );
    assert!(text.contains(&format!("127.0.0.1:{port}")), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_key_is_logged_on_both_sides_without_the_keys() {
    let host = GroupHostTransport::new(HostTransportConfig::default()).expect("host");
    host.listen(localhost_addr(0)).expect("listen");
    let mut host_rx = host.subscribe();
    let wrong = other_key(&host.join_key());
    let log = LogCapture::new();

    assert_eq!(
        failed_join(&host, &wrong).await,
        GuestTransportError::WrongKey
    );
    wait_for_host_event(&mut host_rx, |e| {
        matches!(e, HostTransportEvent::FailedAttemptsChanged(1))
    })
    .await;

    let text = log.text();
    assert!(
        text.contains("Guest: ") && text.contains("ended at the stage key confirmation - WrongKey"),
        "{text}"
    );
    assert!(
        text.contains("Host: the guest 127.0.0.1:")
            && text.contains("left at the stage key confirmation - close code 4000"),
        "{text}"
    );
    assert!(!text.contains(&host.join_key()), "{text}");
    assert!(!text.contains(&wrong), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn oversized_message_closes_the_connection() {
    let host = GroupHostTransport::new(HostTransportConfig::default()).expect("host");
    host.listen(localhost_addr(0)).expect("listen");
    let mut host_rx = host.subscribe();

    let mut raw = RawGuest::open(host.port()).await;
    assert!(raw.handshake(&host.join_key()).await);
    wait_for_host_event(&mut host_rx, |e| {
        matches!(e, HostTransportEvent::MemberJoined(_))
    })
    .await;

    raw.send_binary(vec![b'x'; MAX_FRAME_SIZE + 1024]);
    assert_eq!(raw.wait_closed().await, Some(1009));
    wait_for_host_event(&mut host_rx, |e| {
        matches!(e, HostTransportEvent::MemberLeft(_))
    })
    .await;
    assert!(!matches!(
        host_rx.try_recv(),
        Ok(HostTransportEvent::MessageReceived { .. })
    ));
}

#[tokio::test(flavor = "multi_thread")]
async fn largest_message_is_accepted() {
    let host = GroupHostTransport::new(HostTransportConfig::default()).expect("host");
    host.listen(localhost_addr(0)).expect("listen");
    let mut host_rx = host.subscribe();
    let (guest, _guest_rx, _) = join_guest(&host, &host.join_key()).await.expect("joined");

    assert!(guest.send(1, &vec![b'x'; MAX_PAYLOAD_SIZE]));
    let ev = wait_for_host_event(&mut host_rx, |e| {
        matches!(e, HostTransportEvent::MessageReceived { .. })
    })
    .await;
    match ev {
        HostTransportEvent::MessageReceived { payload, .. } => {
            assert_eq!(payload.len(), MAX_PAYLOAD_SIZE);
        }
        _ => panic!("unexpected event"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn changed_frame_closes_the_connection() {
    let host = GroupHostTransport::new(HostTransportConfig::default()).expect("host");
    host.listen(localhost_addr(0)).expect("listen");
    let mut host_rx = host.subscribe();

    let mut raw = RawGuest::open(host.port()).await;
    assert!(raw.handshake(&host.join_key()).await);
    wait_for_host_event(&mut host_rx, |e| {
        matches!(e, HostTransportEvent::MemberJoined(_))
    })
    .await;

    let mut frame = raw.seal(1, b"payload");
    frame[2] ^= 0x01;
    raw.send_binary(frame);
    assert_eq!(raw.wait_closed().await, Some(1002));
    wait_for_host_event(&mut host_rx, |e| {
        matches!(e, HostTransportEvent::MemberLeft(_))
    })
    .await;
    assert!(!matches!(
        host_rx.try_recv(),
        Ok(HostTransportEvent::MessageReceived { .. })
    ));
}

#[tokio::test(flavor = "multi_thread")]
async fn repeated_frame_closes_the_connection() {
    let host = GroupHostTransport::new(HostTransportConfig::default()).expect("host");
    host.listen(localhost_addr(0)).expect("listen");
    let mut host_rx = host.subscribe();

    let mut raw = RawGuest::open(host.port()).await;
    assert!(raw.handshake(&host.join_key()).await);
    wait_for_host_event(&mut host_rx, |e| {
        matches!(e, HostTransportEvent::MemberJoined(_))
    })
    .await;

    let frame = raw.seal(1, b"payload");
    raw.send_binary(frame.clone());
    wait_for_host_event(&mut host_rx, |e| {
        matches!(e, HostTransportEvent::MessageReceived { .. })
    })
    .await;

    raw.send_binary(frame);
    assert_eq!(raw.wait_closed().await, Some(1002));
    wait_for_host_event(&mut host_rx, |e| {
        matches!(e, HostTransportEvent::MemberLeft(_))
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn text_frame_closes_the_connection() {
    let host = GroupHostTransport::new(HostTransportConfig::default()).expect("host");
    host.listen(localhost_addr(0)).expect("listen");
    let raw = RawGuest::open(host.port()).await;
    raw.send_text("join");
    assert_eq!(raw.wait_closed().await, Some(1003));
    assert_eq!(host.failed_attempts(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn host_refuses_a_wrong_protocol_version() {
    let host = GroupHostTransport::new(HostTransportConfig::default()).expect("host");
    host.listen(localhost_addr(0)).expect("listen");
    let raw = RawGuest::open(host.port()).await;
    raw.send_handshake(
        HandshakeType::Join,
        &encode_join(&Join {
            version: Blob::from(&b"flutterplay/0"[..]),
            guest_id: Blob::from(random_id()),
        }),
    );
    assert_eq!(
        raw.wait_closed().await,
        Some(CloseCode::VersionMismatch as u16)
    );
    assert_eq!(host.failed_attempts(), 0);
    assert_eq!(host.member_count(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn host_refuses_a_guest_with_the_protocol_version_of_the_last_release() {
    let host = GroupHostTransport::new(HostTransportConfig::default()).expect("host");
    host.listen(localhost_addr(0)).expect("listen");
    let raw = RawGuest::open(host.port()).await;
    raw.send_handshake(
        HandshakeType::Join,
        &encode_join(&Join {
            version: Blob::from(
                &b"flutterplay/3 cpace-ristretto255-sha512 draft-irtf-cfrg-cpace-21"[..],
            ),
            guest_id: Blob::from(random_id()),
        }),
    );
    assert_eq!(
        raw.wait_closed().await,
        Some(CloseCode::VersionMismatch as u16)
    );
    assert_eq!(host.member_count(), 0);
    assert!(PROTOCOL_VERSION.starts_with(b"flutterplay/4 "));
}

#[tokio::test(flavor = "multi_thread")]
async fn guest_refuses_a_host_with_a_wrong_protocol_version() {
    let listener = TcpListener::bind(localhost_addr(0)).await.expect("bind");
    let port = listener.local_addr().expect("addr").port();
    tokio::spawn(async move {
        if let Ok((stream, _)) = listener.accept().await
            && let Ok(mut ws) = accept_async(stream).await
        {
            while let Some(Ok(msg)) = ws.next().await {
                if matches!(msg, Message::Binary(_)) {
                    let hello = flutterplay_group_wire::frames::Hello {
                        version: Blob::from(&b"flutterplay/0"[..]),
                        host_id: Blob::from(random_id()),
                        group_id: Blob::from(random_id()),
                        sid: Blob::from(random_id()),
                    };
                    let _ = ws
                        .send(Message::Binary(
                            encode_handshake(
                                HandshakeType::Hello,
                                &flutterplay_group_wire::frames::encode_hello(&hello),
                            )
                            .into(),
                        ))
                        .await;
                    let _ = SinkExt::flush(&mut ws).await;
                }
            }
        }
    });

    let guest = GroupGuestTransport::new(GuestTransportConfig::default()).expect("guest");
    let mut rx = guest.subscribe();
    guest.connect_to_host("127.0.0.1", port, &join_key::generate().expect("key"));
    assert_eq!(
        wait_for_guest_event(&mut rx, |e| matches!(
            e,
            GuestTransportEvent::Disconnected(_)
        ))
        .await,
        GuestTransportEvent::Disconnected(GuestTransportError::VersionMismatch)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn rotating_the_key_ends_a_running_handshake_without_count() {
    let host = GroupHostTransport::new(HostTransportConfig::default()).expect("host");
    host.listen(localhost_addr(0)).expect("listen");
    let mut raw = RawGuest::open(host.port()).await;
    raw.send_handshake(
        HandshakeType::Join,
        &encode_join(&Join {
            version: Blob::from(PROTOCOL_VERSION),
            guest_id: Blob::from(random_id()),
        }),
    );
    assert!(raw.next_frame().await.is_some());
    host.rotate_join_key();
    assert!(raw.wait_closed().await.is_some());
    assert_eq!(host.failed_attempts(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn pre_pake_failures_do_not_count_or_rotate_the_key() {
    let host = GroupHostTransport::new(HostTransportConfig {
        handshake_timeout_ms: 150,
        ..HostTransportConfig::default()
    })
    .expect("host");
    host.listen(localhost_addr(0)).expect("listen");
    let old_key = host.join_key();

    // Wrong protocol versions before PAKE do not count.
    for _ in 0..3 {
        let raw = RawGuest::open(host.port()).await;
        raw.send_handshake(
            HandshakeType::Join,
            &encode_join(&Join {
                version: Blob::from(&b"flutterplay/0"[..]),
                guest_id: Blob::from(random_id()),
            }),
        );
        assert_eq!(
            raw.wait_closed().await,
            Some(CloseCode::VersionMismatch as u16)
        );
    }

    // Silent timeouts before PAKE (both WaitJoin and WaitPake) do not count.
    for _ in 0..2 {
        let raw = RawGuest::open(host.port()).await;
        assert_eq!(
            raw.wait_closed().await,
            Some(CloseCode::HandshakeTimeout as u16)
        );
    }
    {
        let mut raw = RawGuest::open(host.port()).await;
        raw.send_handshake(
            HandshakeType::Join,
            &encode_join(&Join {
                version: Blob::from(PROTOCOL_VERSION),
                guest_id: Blob::from(random_id()),
            }),
        );
        assert!(raw.next_frame().await.is_some());
        assert_eq!(
            raw.wait_closed().await,
            Some(CloseCode::HandshakeTimeout as u16)
        );
    }

    // Oversized pre-PAKE frame does not count.
    {
        let raw = RawGuest::open(host.port()).await;
        raw.send_binary(vec![b'x'; MAX_HANDSHAKE_FRAME_SIZE + 1]);
        assert_eq!(raw.wait_closed().await, Some(1009));
    }

    assert_eq!(host.failed_attempts(), 0);
    assert_eq!(host.join_key(), old_key);
}

#[tokio::test(flavor = "multi_thread")]
async fn pake_and_post_pake_failures_count_and_rotate_the_key() {
    let host = GroupHostTransport::new(HostTransportConfig {
        handshake_timeout_ms: 150,
        ..HostTransportConfig::default()
    })
    .expect("host");
    host.listen(localhost_addr(0)).expect("listen");
    let old_key = host.join_key();
    let mut host_rx = host.subscribe();

    // 2 invalid PAKE points count.
    for i in 1..=2 {
        let mut raw = RawGuest::open(host.port()).await;
        raw.send_handshake(
            HandshakeType::Join,
            &encode_join(&Join {
                version: Blob::from(PROTOCOL_VERSION),
                guest_id: Blob::from(random_id()),
            }),
        );
        assert!(raw.next_frame().await.is_some());
        raw.send_handshake(HandshakeType::Pake, &[0u8; 32]);
        assert_eq!(
            raw.wait_closed().await,
            Some(CloseCode::HandshakeFailed as u16)
        );
        wait_for_host_event(
            &mut host_rx,
            |e| matches!(e, HostTransportEvent::FailedAttemptsChanged(c) if *c == i),
        )
        .await;
    }

    // 2 clients reaching WaitConfirm (after sending PAKE) and stopping early count.
    for i in 3..=4 {
        let mut raw = RawGuest::open(host.port()).await;
        raw.send_handshake(
            HandshakeType::Join,
            &encode_join(&Join {
                version: Blob::from(PROTOCOL_VERSION),
                guest_id: Blob::from(random_id()),
            }),
        );
        assert!(raw.next_frame().await.is_some());
        let valid_point = {
            let mut s = CpaceSession::new(Parameters {
                role: GroupRole::Guest,
                join_key: old_key.clone(),
                guest_id: random_id(),
                host_id: random_id(),
                group_id: random_id(),
                sid: random_id(),
            });
            s.create_message().unwrap()
        };
        raw.send_handshake(HandshakeType::Pake, &valid_point);
        assert!(raw.next_frame().await.is_some());
        assert!(raw.next_frame().await.is_some());
        assert_eq!(
            raw.wait_closed().await,
            Some(CloseCode::HandshakeTimeout as u16)
        );
        wait_for_host_event(
            &mut host_rx,
            |e| matches!(e, HostTransportEvent::FailedAttemptsChanged(c) if *c == i),
        )
        .await;
    }

    // 5th attempt: client drops after sending PAKE, rotating the key.
    {
        let mut raw = RawGuest::open(host.port()).await;
        raw.send_handshake(
            HandshakeType::Join,
            &encode_join(&Join {
                version: Blob::from(PROTOCOL_VERSION),
                guest_id: Blob::from(random_id()),
            }),
        );
        assert!(raw.next_frame().await.is_some());
        let valid_point = {
            let mut s = CpaceSession::new(Parameters {
                role: GroupRole::Guest,
                join_key: old_key.clone(),
                guest_id: random_id(),
                host_id: random_id(),
                group_id: random_id(),
                sid: random_id(),
            });
            s.create_message().unwrap()
        };
        raw.send_handshake(HandshakeType::Pake, &valid_point);
        assert!(raw.next_frame().await.is_some());
        drop(raw);
    }

    wait_for_host_event(&mut host_rx, |e| {
        matches!(e, HostTransportEvent::JoinKeyRotated(_))
    })
    .await;
    assert_ne!(host.join_key(), old_key);
    assert_eq!(host.failed_attempts(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn same_guest_id_replaces_existing_member() {
    let host = GroupHostTransport::new(HostTransportConfig::default()).expect("host");
    host.listen(localhost_addr(0)).expect("listen");
    let guest_id = random_id();
    let key = host.join_key();

    let (_first, mut first_rx, first_id) = join_guest_with_id(&host, &key, guest_id.clone())
        .await
        .expect("first joined");
    let (second, _second_rx, second_id) = join_guest_with_id(&host, &key, guest_id)
        .await
        .expect("second joined");

    assert_ne!(first_id, second_id);
    assert_eq!(host.member_count(), 1);
    assert_eq!(host.members(), vec![second_id]);
    assert_eq!(
        wait_for_guest_event(&mut first_rx, |e| matches!(
            e,
            GuestTransportEvent::Disconnected(_)
        ))
        .await,
        GuestTransportEvent::Disconnected(GuestTransportError::ConnectionLost)
    );
    assert_eq!(second.state(), GuestTransportState::Connected);
}
