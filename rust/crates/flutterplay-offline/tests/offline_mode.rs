// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of tst_offlinemode.cpp.

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{Fixture, wait_sync};
use flutterplay_api::{Gate, HttpRequest};
use flutterplay_offline::{OfflineMode, OfflineModeEvent, OfflineModeState};
use flutterplay_types::ErrorKind;

struct Setup {
    f: Fixture,
    mode: Arc<OfflineMode>,
    events: Arc<Mutex<Vec<OfflineModeEvent>>>,
}

impl Setup {
    async fn new() -> Self {
        let f = Fixture::new(3, 1).await;
        let mode = OfflineMode::new(Arc::clone(&f.transport), Arc::clone(&f.runtime) as _);
        mode.set_client(Some(Arc::clone(&f.client)));
        mode.set_probe_interval_ms(20);
        let events = Arc::new(Mutex::new(Vec::new()));
        let events_ref = Arc::clone(&events);
        mode.add_listener(Arc::new(move |ev| {
            events_ref.lock().unwrap().push(ev);
        }));
        Self { f, mode, events }
    }

    fn count(&self, pred: impl Fn(&OfflineModeEvent) -> bool) -> usize {
        self.events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| pred(e))
            .count()
    }
}

async fn call_genres(f: &Fixture) -> ErrorKind {
    match f.client.get_genres().await {
        Ok(_) => panic!("expected or checked via match"),
        Err(err) => err.kind,
    }
}

async fn call_genres_opt(f: &Fixture) -> Option<ErrorKind> {
    f.client.get_genres().await.err().map(|e| e.kind)
}

#[tokio::test(flavor = "multi_thread")]
async fn starts_online() {
    let s = Setup::new().await;
    assert_eq!(s.mode.state(), OfflineModeState::Online);
    assert!(!s.mode.is_offline());
    assert!(s.mode.group_available());
    assert!(!s.f.transport.is_blocked());
}

#[tokio::test(flavor = "multi_thread")]
async fn manual_offline_blocks_the_requests_and_the_error_does_not_count() {
    let s = Setup::new().await;
    assert!(s.mode.set_manual_offline(true));
    assert_eq!(s.mode.state(), OfflineModeState::OfflineManual);
    assert!(!s.mode.group_available());
    assert_eq!(
        s.count(|e| matches!(e, OfflineModeEvent::ManualOfflineChanged(true))),
        1
    );
    assert!(s.f.transport.is_blocked());

    s.f.server.clear_hits();
    for _ in 0..6 {
        assert_eq!(call_genres(&s.f).await, ErrorKind::Offline);
    }
    assert_eq!(s.f.server.hits("/rest/getGenres"), 0);
    assert_eq!(s.mode.state(), OfflineModeState::OfflineManual);

    let url = s.f.client.cover_art_url("x", 0).unwrap();
    let err =
        s.f.transport
            .fetch(HttpRequest::get(url, None), Gate::Respect)
            .await
            .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Offline);
    assert_eq!(s.f.server.hits("/rest/getCoverArt"), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_ping_passes_the_gate() {
    let s = Setup::new().await;
    assert!(s.mode.set_manual_offline(true));
    s.f.server.clear_hits();
    assert!(s.f.client.ping(None).await.is_ok());
    assert_eq!(s.f.server.hits("/rest/ping"), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn connection_failures_switch_to_offline_and_the_probe_comes_back() {
    let s = Setup::new().await;
    s.f.server.stop();
    for _ in 0..(OfflineMode::FAILURES_BEFORE_OFFLINE - 1) {
        assert_eq!(call_genres(&s.f).await, ErrorKind::Network);
        assert_eq!(s.mode.state(), OfflineModeState::Online);
    }
    assert_eq!(call_genres(&s.f).await, ErrorKind::Network);
    assert_eq!(s.mode.state(), OfflineModeState::OfflineAutomatic);
    assert_eq!(s.count(|e| matches!(e, OfflineModeEvent::WentOffline)), 1);
    assert_eq!(call_genres(&s.f).await, ErrorKind::Offline);

    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(s.mode.state(), OfflineModeState::OfflineAutomatic);

    s.f.server.start().await;
    assert!(wait_sync(|| s.mode.state() == OfflineModeState::Online).await);
    assert_eq!(s.count(|e| matches!(e, OfflineModeEvent::WentOnline)), 1);
    assert!(!s.f.transport.is_blocked());
    assert!(call_genres_opt(&s.f).await.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_success_resets_the_count() {
    let s = Setup::new().await;
    for _ in 0..3 {
        s.f.server.stop();
        for _ in 0..(OfflineMode::FAILURES_BEFORE_OFFLINE - 1) {
            assert_eq!(call_genres(&s.f).await, ErrorKind::Network);
        }
        s.f.server.start().await;
        assert!(call_genres_opt(&s.f).await.is_none());
    }
    assert_eq!(s.mode.state(), OfflineModeState::Online);
}

#[tokio::test(flavor = "multi_thread")]
async fn answers_of_the_server_never_count() {
    let s = Setup::new().await;
    s.f.server.state.lock().unwrap().offline = true;
    for _ in 0..(2 * OfflineMode::FAILURES_BEFORE_OFFLINE) {
        assert_eq!(call_genres(&s.f).await, ErrorKind::Http);
    }
    s.f.server.state.lock().unwrap().offline = false;
    s.f.server.state.lock().unwrap().failing_endpoint = "getGenres".to_owned();
    for _ in 0..(2 * OfflineMode::FAILURES_BEFORE_OFFLINE) {
        assert_eq!(call_genres(&s.f).await, ErrorKind::Server);
    }
    s.f.server.state.lock().unwrap().failing_endpoint.clear();
    assert_eq!(s.mode.state(), OfflineModeState::Online);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_slow_answer_never_counts() {
    let s = Setup::new().await;
    s.f.server.state.lock().unwrap().latency_ms = 300;
    for _ in 0..(2 * OfflineMode::FAILURES_BEFORE_OFFLINE) {
        assert!(call_genres_opt(&s.f).await.is_none());
    }
    assert_eq!(s.mode.state(), OfflineModeState::Online);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_cover_never_counts() {
    let s = Setup::new().await;
    s.f.server.stop();
    for _ in 0..(2 * OfflineMode::FAILURES_BEFORE_OFFLINE) {
        let url = s.f.client.cover_art_url("x", 0).unwrap();
        let err =
            s.f.transport
                .fetch(HttpRequest::get(url, None), Gate::Respect)
                .await
                .unwrap_err();
        assert_eq!(err.kind, ErrorKind::Network);
    }
    assert_eq!(s.mode.state(), OfflineModeState::Online);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_group_never_switches_the_mode_by_itself() {
    let s = Setup::new().await;
    s.mode.set_group_active(true);
    s.f.server.stop();
    for _ in 0..(2 * OfflineMode::FAILURES_BEFORE_OFFLINE) {
        assert_eq!(call_genres(&s.f).await, ErrorKind::Network);
    }
    assert_eq!(s.mode.state(), OfflineModeState::Online);
    assert!(!s.mode.set_manual_offline(true));
    assert_eq!(s.mode.state(), OfflineModeState::Online);

    s.mode.set_group_active(false);
    for _ in 0..OfflineMode::FAILURES_BEFORE_OFFLINE {
        let _ = call_genres_opt(&s.f).await;
    }
    assert_eq!(s.mode.state(), OfflineModeState::OfflineAutomatic);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_start_with_the_server_down_goes_offline() {
    let s = Setup::new().await;
    s.f.server.stop();
    s.mode.start();
    assert!(wait_sync(|| s.mode.state() == OfflineModeState::OfflineAutomatic).await);
    assert_eq!(
        s.count(|e| matches!(e, OfflineModeEvent::StartedOffline)),
        1
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_start_with_the_server_up_sends_went_online() {
    let s = Setup::new().await;
    s.mode.start();
    assert!(wait_sync(|| s.count(|e| matches!(e, OfflineModeEvent::WentOnline)) == 1).await);
    assert_eq!(s.mode.state(), OfflineModeState::Online);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_start_keeps_a_manual_choice() {
    let s = Setup::new().await;
    s.mode.set_manual_offline(true);
    s.f.server.clear_hits();
    s.mode.start();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(s.mode.state(), OfflineModeState::OfflineManual);
    assert_eq!(s.f.server.hits("/rest/ping"), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn go_online_leaves_the_manual_choice_and_probes() {
    let s = Setup::new().await;
    s.mode.set_manual_offline(true);
    s.mode.go_online();
    assert!(wait_sync(|| s.mode.state() == OfflineModeState::Online).await);
    assert_eq!(s.count(|e| matches!(e, OfflineModeEvent::WentOnline)), 1);
    assert_eq!(
        s.count(|e| matches!(e, OfflineModeEvent::ManualOfflineChanged(false))),
        1
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_probe_of_the_user_keeps_the_offline_state() {
    let s = Setup::new().await;
    s.mode.set_probe_interval_ms(60_000);
    s.mode.set_manual_offline(true);
    s.f.server.stop();
    s.mode.go_online();
    assert!(wait_sync(|| s.count(|e| matches!(e, OfflineModeEvent::GoOnlineFailed(_))) == 1).await);
    assert!(s.mode.is_offline());
    assert_eq!(s.mode.state(), OfflineModeState::OfflineAutomatic);
}

#[tokio::test(flavor = "multi_thread")]
async fn no_client_means_no_probe() {
    let s = Setup::new().await;
    s.f.server.stop();
    for _ in 0..OfflineMode::FAILURES_BEFORE_OFFLINE {
        let _ = call_genres_opt(&s.f).await;
    }
    assert_eq!(s.mode.state(), OfflineModeState::OfflineAutomatic);
    s.mode.set_client(None);
    assert_eq!(s.mode.state(), OfflineModeState::Online);
    assert!(!s.mode.is_probing());
}
