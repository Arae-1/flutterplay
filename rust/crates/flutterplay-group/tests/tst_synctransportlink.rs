// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of `src/group/autotests/tst_synctransportlink.cpp`.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use flutterplay_group::log::set_log_sink;
use flutterplay_group::sync_wire::{
    PingMessage, PongMessage, StateMessage, decode_ping, decode_pong, decode_state, encode_ping,
    encode_pong, encode_state,
};
use flutterplay_group::{
    GroupGuestTransport, GroupHostTransport, GuestTransportConfig, GuestTransportEvent,
    HostTransportConfig, HostTransportEvent, SyncGuestLink, SyncHostLink,
};
use flutterplay_group_sync::syncguest::{SyncGuest, SyncGuestConfig};
use flutterplay_group_sync::synchost::{SyncHost, SyncHostConfig};
use flutterplay_group_sync::testing::clock::SkewedClock;
use flutterplay_group_sync::{Clock, SyncPlayer, Text};
use flutterplay_group_wire::frames::MessageType;
use tokio::time::timeout;

const MS: i64 = 1_000_000;
const SECOND: i64 = 1_000_000_000;
const WAIT: Duration = Duration::from_secs(10);

#[derive(Clone)]
struct RealClock(Arc<Instant>);

impl RealClock {
    fn new() -> Self {
        Self(Arc::new(Instant::now()))
    }
}

impl Clock for RealClock {
    fn now_ns(&self) -> i64 {
        self.0.elapsed().as_nanos().min(i64::MAX as u128) as i64
    }
}

#[derive(Default)]
struct NullSyncPlayer;

impl SyncPlayer for NullSyncPlayer {
    fn load(&mut self, _url: &str, _start_paused: bool) {}
    fn seek(&mut self, _seconds: f64) {}
    fn set_paused(&mut self, _paused: bool) {}
    fn set_speed(&mut self, _speed: f64) {}
    fn audio_pts(&self) -> Option<f64> {
        None
    }
}

#[test]
fn messages_survive_the_encoding() {
    let pong = decode_pong(&encode_pong(&PongMessage {
        t1: 1,
        t2: 2,
        t3: 3,
    }))
    .expect("pong decodes");
    assert_eq!(pong.t1, 1);
    assert_eq!(pong.t2, 2);
    assert_eq!(pong.t3, 3);

    let state = StateMessage {
        seq: 7,
        track_id: Text::from("song-1"),
        position_ns: 5 * SECOND,
        host_time_ns: 9 * SECOND,
        playing: true,
        speed: 0.99,
    };
    let decoded = decode_state(&encode_state(&state)).expect("state decodes");
    assert_eq!(decoded.seq, state.seq);
    assert_eq!(decoded.track_id, state.track_id);
    assert_eq!(decoded.position_ns, state.position_ns);
    assert_eq!(decoded.host_time_ns, state.host_time_ns);
    assert_eq!(decoded.playing, state.playing);
    assert_eq!(decoded.speed, state.speed);

    assert!(decode_ping(b"short").is_err());
    assert!(decode_pong(&encode_ping(&PingMessage { t1: 1 })).is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn clock_sync_runs_over_localhost() {
    let true_offset_ns = 37 * SECOND + 123_456_789;
    let host_clock = RealClock::new();
    let guest_clock = SkewedClock::new(host_clock.clone(), true_offset_ns, 0.0);

    let sync_host = SyncHost::new(host_clock, NullSyncPlayer, SyncHostConfig::default());
    let sync_guest = SyncGuest::new(guest_clock, NullSyncPlayer, SyncGuestConfig::default());

    let host_transport = GroupHostTransport::new(HostTransportConfig::default()).expect("host");
    host_transport
        .listen(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0))
        .expect("listen");
    let _host_link = SyncHostLink::new(sync_host, host_transport.clone());

    let guest_transport = GroupGuestTransport::new(GuestTransportConfig::default()).expect("guest");
    let mut guest_rx = guest_transport.subscribe();
    let guest_link = SyncGuestLink::new(sync_guest, guest_transport.clone(), None);

    guest_transport.connect_to_host(
        "127.0.0.1",
        host_transport.port(),
        &host_transport.join_key(),
    );

    timeout(WAIT, async {
        while let Some(ev) = guest_rx.recv().await {
            if matches!(ev, GuestTransportEvent::Connected) {
                guest_link.start();
                break;
            }
        }
        loop {
            if guest_link.with_guest(|g| g.clock_sync().is_settled()) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("clock sync settles");

    let offset = guest_link.with_guest(|g| g.clock_sync().offset_ns());
    let err = (offset + true_offset_ns).abs();
    assert!(err < 5 * MS, "clock sync error was {err} ns");
}

#[tokio::test(flavor = "multi_thread")]
async fn bad_sync_messages_log_decode_error_reason() {
    let lines = Arc::new(Mutex::new(Vec::<String>::new()));
    let lines_ref = Arc::clone(&lines);
    let previous = set_log_sink(Some(Arc::new(move |msg| {
        lines_ref.lock().unwrap().push(msg.to_owned());
    })));
    type LogSink = Arc<dyn Fn(&str) + Send + Sync>;
    struct ResetSink(Option<LogSink>);
    impl Drop for ResetSink {
        fn drop(&mut self) {
            set_log_sink(self.0.take());
        }
    }
    let _reset = ResetSink(previous);

    let host_clock = RealClock::new();
    let guest_clock = RealClock::new();
    let sync_host = SyncHost::new(host_clock, NullSyncPlayer, SyncHostConfig::default());
    let sync_guest = SyncGuest::new(guest_clock, NullSyncPlayer, SyncGuestConfig::default());

    let host_transport = GroupHostTransport::new(HostTransportConfig::default()).expect("host");
    host_transport
        .listen(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0))
        .expect("listen");
    let mut host_rx = host_transport.subscribe();
    let _host_link = SyncHostLink::new(sync_host, host_transport.clone());

    let guest_transport = GroupGuestTransport::new(GuestTransportConfig::default()).expect("guest");
    let mut guest_rx = guest_transport.subscribe();
    let _guest_link = SyncGuestLink::new(sync_guest, guest_transport.clone(), None);

    guest_transport.connect_to_host(
        "127.0.0.1",
        host_transport.port(),
        &host_transport.join_key(),
    );

    let member_id = timeout(WAIT, async {
        while let Some(ev) = host_rx.recv().await {
            if let HostTransportEvent::MemberJoined(id) = ev {
                return id;
            }
        }
        panic!("no member joined");
    })
    .await
    .expect("join timeout");

    timeout(WAIT, async {
        while let Some(ev) = guest_rx.recv().await {
            if matches!(ev, GuestTransportEvent::Connected) {
                break;
            }
        }
    })
    .await
    .expect("guest connected");

    // Send malformed ping (truncated), pong (trailing bytes), and state (truncated).
    assert!(guest_transport.send(MessageType::Ping as u8, &[1, 2]));
    let mut bad_pong = encode_pong(&PongMessage {
        t1: 1,
        t2: 2,
        t3: 3,
    });
    bad_pong.push(0x99);
    assert!(host_transport.send(member_id, MessageType::Pong as u8, &bad_pong));
    assert!(host_transport.send(member_id, MessageType::State as u8, &[0, 1]));

    let joined_log = timeout(WAIT, async {
        loop {
            let text = lines.lock().unwrap().join("\n");
            if text.contains("kind ping cannot be read")
                && text.contains("kind pong cannot be read")
                && text.contains("kind state cannot be read")
            {
                return text;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("bad sync logs");

    assert!(
        joined_log.contains("the data ends too early"),
        "{joined_log}"
    );
    assert!(
        joined_log.contains("1 bytes are left after the last field"),
        "{joined_log}"
    );
}
