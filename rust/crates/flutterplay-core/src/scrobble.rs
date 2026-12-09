// SPDX-License-Identifier: GPL-3.0-or-later
//! Scrobbling. It matches `scrobbler.*` of the C++ code.
//!
//! The rule: when the audio of a song runs, the server gets "now playing".
//! When the song has played for at least half of its length or 4 minutes, and the song is longer than 30 seconds, the play counts.
//! The play goes to the server with the time at which it started. It goes through the write queue.
//! It is sent at once when online. Otherwise it goes out later, when the application is offline or the connection fails.
//! The "now playing" call is never kept. Only the time in which the audio runs counts.
//!
//! The user can turn the function off, or turn on the private mode. With either one, the core sends no "now playing".
//! The core also stores no play. The settings apply at the moment of the event.
//!
//! `Scrobbler` holds the rule and has no input or output. `ScrobbleTarget` does the work for one server.

use std::sync::{Arc, RwLock};

use crate::types::TrackerClockHandle;
use flutterplay_api::SubsonicClient;
use flutterplay_offline::{OfflineMode, WriteQueue};
#[cfg(test)]
use flutterplay_playback::SystemTrackerClock as RealTrackerClock;
use flutterplay_playback::{PlayTracker, PlayTrackerEvent, TrackerClock};
use flutterplay_store::PlayHistoryStore;
use flutterplay_types::Song;
use tokio::runtime::Handle;

use crate::library::LibraryDb;

/// The clock of the play tracker. The platform gives the clock (`Platform::tracker_clock`). The real clock is the default.
#[derive(Clone)]
pub(crate) struct SharedTrackerClock(pub(crate) TrackerClockHandle);

impl TrackerClock for SharedTrackerClock {
    fn monotonic_ms(&self) -> i64 {
        self.0.monotonic_ms()
    }

    fn epoch_ms(&self) -> i64 {
        self.0.epoch_ms()
    }
}

/// The system clock. Its monotonic time runs `factor` times faster. The wall-clock time stays real.
/// It exists only for the tests (`cfg(test)`). So the product core has no such clock.
#[cfg(test)]
#[derive(Debug, Clone)]
pub(crate) struct ScaledTrackerClock {
    real: RealTrackerClock,
    factor: i64,
}

#[cfg(test)]
impl ScaledTrackerClock {
    pub(crate) fn new(factor: u32) -> Self {
        Self {
            real: RealTrackerClock::new(),
            factor: i64::from(factor.max(1)),
        }
    }
}

#[cfg(test)]
impl Default for ScaledTrackerClock {
    fn default() -> Self {
        Self::new(1)
    }
}

#[cfg(test)]
impl TrackerClock for ScaledTrackerClock {
    fn monotonic_ms(&self) -> i64 {
        self.real.monotonic_ms().saturating_mul(self.factor)
    }

    fn epoch_ms(&self) -> i64 {
        self.real.epoch_ms()
    }
}

/// What the actor has to do for the rule.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ScrobbleAction {
    /// Tell the server that the song plays now.
    NowPlaying {
        song: Song,
        started_at_ms: i64,
    },
    /// Count the play: history, and the write queue.
    Record {
        song: Song,
        started_at_ms: i64,
        scrobble: bool,
    },
    StartTimer {
        interval_ms: u64,
    },
    StopTimer,
}

pub(crate) struct Scrobbler<C: TrackerClock> {
    tracker: PlayTracker<C>,
    playing: bool,
    loading: bool,
    enabled: bool,
    private_mode: bool,
    actions: Vec<ScrobbleAction>,
}

impl<C: TrackerClock> Scrobbler<C> {
    pub(crate) fn new(clock: C, speed: f64) -> Self {
        let mut tracker = PlayTracker::new(clock);
        tracker.set_speed(speed);
        Self {
            tracker,
            playing: false,
            loading: false,
            enabled: true,
            private_mode: false,
            actions: Vec::new(),
        }
    }

    pub(crate) fn enabled(&self) -> bool {
        self.enabled
    }

    pub(crate) fn private_mode(&self) -> bool {
        self.private_mode
    }

    /// True when plays are recorded now. The function is on and the private mode is off.
    pub(crate) fn is_recording(&self) -> bool {
        self.enabled && !self.private_mode
    }

    pub(crate) fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    pub(crate) fn set_private_mode(&mut self, private_mode: bool) {
        self.private_mode = private_mode;
    }

    pub(crate) fn begin(&mut self, song: Song) {
        self.tracker.begin(song);
        self.collect();
    }

    pub(crate) fn end(&mut self) {
        self.tracker.end();
        self.collect();
    }

    /// Set the play state. `at_ms` is the time of the request, when the request has one (see `Actor::transport_ms`). `None` means now.
    pub(crate) fn set_playing(&mut self, playing: bool, at_ms: Option<i64>) {
        self.playing = playing;
        self.update_running(at_ms);
    }

    pub(crate) fn set_loading(&mut self, loading: bool) {
        self.loading = loading;
        self.update_running(None);
    }

    pub(crate) fn set_speed(&mut self, speed: f64) {
        self.tracker.set_speed(speed);
        self.collect();
    }

    /// The check timer ticks.
    pub(crate) fn check(&mut self) {
        self.tracker.check();
        self.collect();
    }

    pub(crate) fn take_actions(&mut self) -> Vec<ScrobbleAction> {
        std::mem::take(&mut self.actions)
    }

    /// The audio runs when the user wants it and the player has loaded the file.
    fn update_running(&mut self, at_ms: Option<i64>) {
        let running = self.playing && !self.loading;
        match at_ms {
            Some(at_ms) => self.tracker.set_running_at(running, at_ms),
            None => self.tracker.set_running(running),
        }
        self.collect();
    }

    fn collect(&mut self) {
        let scrobbling = self.is_recording();
        let record_history = !self.private_mode;
        for event in self.tracker.take_events() {
            match event {
                PlayTrackerEvent::PlayStarted {
                    song,
                    started_at_ms,
                } if scrobbling && !song.is_radio() => {
                    self.actions.push(ScrobbleAction::NowPlaying {
                        song,
                        started_at_ms,
                    });
                }
                PlayTrackerEvent::PlayCounted {
                    song,
                    started_at_ms,
                } if record_history && !song.is_radio() => {
                    self.actions.push(ScrobbleAction::Record {
                        song,
                        started_at_ms,
                        scrobble: scrobbling,
                    });
                }
                PlayTrackerEvent::StartCheckTimer { interval_ms } => {
                    self.actions
                        .push(ScrobbleAction::StartTimer { interval_ms });
                }
                PlayTrackerEvent::StopCheckTimer => self.actions.push(ScrobbleAction::StopTimer),
                PlayTrackerEvent::PlayStarted { .. } | PlayTrackerEvent::PlayCounted { .. } => {}
            }
        }
    }
}

/// The parts of one server that the plays need.
pub(crate) struct ScrobbleTarget {
    pub subsonic: Arc<SubsonicClient>,
    pub extra_clients: Arc<RwLock<Vec<Arc<SubsonicClient>>>>,
    pub offline: Arc<OfflineMode>,
    pub writes: Arc<WriteQueue>,
    pub library: Arc<LibraryDb>,
    pub handle: Handle,
    /// Called after a change of the library cache, so that the UI reads its pages again.
    pub touched: Arc<dyn Fn() + Send + Sync>,
}

impl ScrobbleTarget {
    fn scrobble_extra(&self, song_id: &str, started_at_ms: i64, submission: bool) {
        let clients = self
            .extra_clients
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        for client in clients {
            let call = client.scrobble(song_id, started_at_ms, submission);
            self.handle.spawn(async move {
                if let Err(err) = call.await {
                    eprintln!("[scrobble] extra account scrobble failed (submission={submission}): {err}");
                }
            });
        }
    }

    /// The server shows the song as "now playing". The call is never kept for later. Offline, the next song replaces it anyway.
    /// A failed call is not retried.
    pub(crate) fn now_playing(&self, song: &Song, started_at_ms: i64) {
        if self.offline.is_offline() {
            return;
        }
        let call = self.subsonic.scrobble(&song.id, started_at_ms, false);
        self.handle.spawn(async move {
            let _ = call.await;
        });
        self.scrobble_extra(&song.id, started_at_ms, false);
    }

    /// Write the play to the history, and send it or queue it when `scrobble` is true.
    pub(crate) fn record(&self, song: &Song, started_at_ms: i64, scrobble: bool) {
        let (library, touched, song_copy) = (
            Arc::clone(&self.library),
            Arc::clone(&self.touched),
            song.clone(),
        );
        self.handle.spawn(async move {
            let _ = library
                .run(move |store| PlayHistoryStore::new(store).add(&song_copy, started_at_ms))
                .await;
            touched();
        });
        if scrobble {
            self.writes
                .scrobble(song.id.clone(), started_at_ms, |_| {});
            if !self.offline.is_offline() {
                self.scrobble_extra(&song.id, started_at_ms, true);
            }
        }
    }

    /// The server took a play. Count it in the library cache, so that the weighted shuffle sees it.
    pub(crate) fn count_in_cache(&self, song_id: String) {
        let (library, touched) = (Arc::clone(&self.library), Arc::clone(&self.touched));
        self.handle.spawn(async move {
            let _ = library
                .run(move |store| store.add_song_play(&song_id))
                .await;
            touched();
        });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
    use std::time::Duration;

    use flutterplay_api::ApiTransport;
    use flutterplay_offline::{TokioRuntime, WriteQueueEvent};
    use flutterplay_store::{LibraryStore, SortSpec};
    use flutterplay_types::ServerProfile;

    use super::*;
    use crate::testing::RecordingTransport;

    #[derive(Clone, Default)]
    struct FakeClock(Arc<AtomicI64>);

    impl FakeClock {
        fn advance(&self, ms: i64) {
            self.0.fetch_add(ms, Ordering::SeqCst);
        }
    }

    impl TrackerClock for FakeClock {
        fn monotonic_ms(&self) -> i64 {
            self.0.load(Ordering::SeqCst)
        }
        fn epoch_ms(&self) -> i64 {
            1_000_000 + self.0.load(Ordering::SeqCst)
        }
    }

    fn song(id: &str, duration_ms: i64) -> Song {
        Song {
            id: id.to_owned(),
            title: format!("Title {id}"),
            duration_ms,
            ..Song::default()
        }
    }

    fn playing_scrobbler(clock: &FakeClock) -> Scrobbler<FakeClock> {
        let mut scrobbler = Scrobbler::new(clock.clone(), 1.0);
        scrobbler.set_playing(true, None);
        scrobbler
    }

    #[test]
    fn now_playing_comes_when_the_audio_runs_and_the_play_counts_at_half() {
        let clock = FakeClock::default();
        let mut scrobbler = playing_scrobbler(&clock);
        // The player loads the file. The audio does not run yet.
        scrobbler.set_loading(true);
        scrobbler.begin(song("s1", 60_000));
        let actions = scrobbler.take_actions();
        assert!(
            !actions
                .iter()
                .any(|a| matches!(a, ScrobbleAction::NowPlaying { .. }))
        );
        scrobbler.set_loading(false);
        let actions = scrobbler.take_actions();
        assert!(matches!(
            actions.as_slice(),
            [
                ScrobbleAction::NowPlaying {
                    started_at_ms: 1_000_000,
                    ..
                },
                ScrobbleAction::StartTimer { .. }
            ]
        ));
        clock.advance(29_000);
        scrobbler.check();
        assert!(scrobbler.take_actions().is_empty());
        clock.advance(1_000);
        scrobbler.check();
        let actions = scrobbler.take_actions();
        assert!(matches!(
            actions.as_slice(),
            [
                ScrobbleAction::StopTimer,
                ScrobbleAction::Record {
                    started_at_ms: 1_000_000,
                    ..
                }
            ]
        ));
    }

    #[test]
    fn a_pause_adds_no_time() {
        let clock = FakeClock::default();
        let mut scrobbler = playing_scrobbler(&clock);
        scrobbler.begin(song("s1", 60_000));
        scrobbler.take_actions();
        clock.advance(20_000);
        scrobbler.set_playing(false, None);
        clock.advance(60_000);
        scrobbler.check();
        scrobbler.set_playing(true, None);
        clock.advance(9_000);
        scrobbler.check();
        assert!(
            !scrobbler
                .take_actions()
                .iter()
                .any(|a| matches!(a, ScrobbleAction::Record { .. }))
        );
        clock.advance(1_000);
        scrobbler.check();
        assert!(
            scrobbler
                .take_actions()
                .iter()
                .any(|a| matches!(a, ScrobbleAction::Record { .. }))
        );
    }

    #[test]
    fn the_speed_scales_the_played_time() {
        let clock = FakeClock::default();
        let mut scrobbler = playing_scrobbler(&clock);
        scrobbler.set_speed(2.0);
        scrobbler.begin(song("s1", 60_000));
        scrobbler.take_actions();
        clock.advance(15_000);
        scrobbler.check();
        assert!(
            scrobbler
                .take_actions()
                .iter()
                .any(|a| matches!(a, ScrobbleAction::Record { .. }))
        );
    }

    #[test]
    fn the_end_of_a_play_counts_the_time_that_ran() {
        let clock = FakeClock::default();
        let mut scrobbler = playing_scrobbler(&clock);
        scrobbler.begin(song("s1", 60_000));
        scrobbler.take_actions();
        clock.advance(31_000);
        scrobbler.end();
        assert!(
            scrobbler
                .take_actions()
                .iter()
                .any(|a| matches!(a, ScrobbleAction::Record { .. }))
        );
    }

    #[test]
    fn a_short_song_and_a_radio_item_send_nothing() {
        let clock = FakeClock::default();
        let mut scrobbler = playing_scrobbler(&clock);
        scrobbler.begin(song("short", 30_000));
        let actions = scrobbler.take_actions();
        // The server still learns "now playing" for a short song.
        assert!(
            actions
                .iter()
                .any(|a| matches!(a, ScrobbleAction::NowPlaying { .. }))
        );
        clock.advance(40_000);
        scrobbler.check();
        assert!(
            !scrobbler
                .take_actions()
                .iter()
                .any(|a| matches!(a, ScrobbleAction::Record { .. }))
        );
        let mut radio = song("radio", 0);
        radio.stream_url = "http://radio.example/stream".to_owned();
        scrobbler.begin(radio);
        clock.advance(400_000);
        scrobbler.check();
        scrobbler.end();
        assert!(!scrobbler.take_actions().iter().any(|a| matches!(
            a,
            ScrobbleAction::NowPlaying { .. } | ScrobbleAction::Record { .. }
        )));
    }

    #[test]
    fn the_settings_apply_at_the_moment_of_the_event() {
        let clock = FakeClock::default();
        let mut scrobbler = playing_scrobbler(&clock);
        scrobbler.begin(song("s1", 60_000));
        assert!(
            scrobbler
                .take_actions()
                .iter()
                .any(|a| matches!(a, ScrobbleAction::NowPlaying { .. }))
        );
        // The private mode starts after the start of the song. So the play is not stored.
        scrobbler.set_private_mode(true);
        clock.advance(31_000);
        scrobbler.check();
        let actions = scrobbler.take_actions();
        assert!(
            !actions
                .iter()
                .any(|a| matches!(a, ScrobbleAction::Record { .. }))
        );
        assert!(!scrobbler.is_recording());
        scrobbler.set_private_mode(false);
        scrobbler.set_enabled(false);
        scrobbler.begin(song("s2", 60_000));
        assert!(
            !scrobbler
                .take_actions()
                .iter()
                .any(|a| matches!(a, ScrobbleAction::NowPlaying { .. }))
        );
        clock.advance(31_000);
        scrobbler.check();
        let actions = scrobbler.take_actions();
        assert!(actions.iter().any(|a| matches!(
            a,
            ScrobbleAction::Record {
                scrobble: false,
                ..
            }
        )));
    }

    struct Target {
        target: ScrobbleTarget,
        transport: Arc<RecordingTransport>,
        touched: Arc<AtomicUsize>,
        submitted: Arc<Mutex<Vec<String>>>,
    }

    fn target() -> Target {
        let transport = RecordingTransport::ok();
        let api = ApiTransport::new(transport.clone());
        let subsonic = Arc::new(SubsonicClient::new(
            ServerProfile::new("http://music.example", "user"),
            "password",
            Arc::clone(&api),
        ));
        let handle = Handle::current();
        let runtime = Arc::new(TokioRuntime::new(handle.clone()));
        let mut store = LibraryStore::new();
        store.open_in_memory().expect("memory library");
        let library = Arc::new(LibraryDb::new(store));
        let offline = OfflineMode::new(api, runtime.clone());
        offline.set_client(Some(Arc::clone(&subsonic)));
        let writes = WriteQueue::new(
            library.handle(),
            Arc::clone(&subsonic),
            Arc::clone(&offline),
            runtime,
        );
        let submitted = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&submitted);
        writes.add_listener(Arc::new(move |event| {
            if let WriteQueueEvent::ScrobbleSubmitted { song_id, .. } = event {
                sink.lock().expect("lock").push(song_id);
            }
        }));
        let touched = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&touched);
        Target {
            target: ScrobbleTarget {
                subsonic,
                extra_clients: Arc::new(RwLock::new(Vec::new())),
                offline,
                writes,
                library,
                handle,
                touched: Arc::new(move || {
                    counter.fetch_add(1, Ordering::SeqCst);
                }),
            },
            transport,
            touched,
            submitted,
        }
    }

    async fn until(what: &str, done: impl Fn() -> bool) {
        tokio::time::timeout(Duration::from_secs(5), async {
            while !done() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("timeout: {what}"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn now_playing_sends_a_call_without_submission() {
        let t = target();
        t.target.now_playing(&song("s1", 60_000), 1_234);
        until("the call", || t.transport.queries_of("scrobble").len() == 1).await;
        let query = &t.transport.queries_of("scrobble")[0];
        assert!(
            query.contains("id=s1") && query.contains("time=1234"),
            "{query}"
        );
        assert!(query.contains("submission=false"), "{query}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn now_playing_is_not_sent_while_offline() {
        let t = target();
        assert!(t.target.offline.set_manual_offline(true));
        t.target.now_playing(&song("s1", 60_000), 1_234);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(t.transport.queries_of("scrobble").is_empty());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_counted_play_goes_to_the_history_and_to_the_server() {
        let t = target();
        t.target.record(&song("s1", 60_000), 5_678, true);
        until("the server call", || {
            t.transport.queries_of("scrobble").len() == 1
        })
        .await;
        let query = &t.transport.queries_of("scrobble")[0];
        assert!(
            query.contains("id=s1") && query.contains("time=5678"),
            "{query}"
        );
        assert!(query.contains("submission=true"), "{query}");
        until("the history and the signal", || {
            t.touched.load(Ordering::SeqCst) >= 1
        })
        .await;
        let entries = t
            .target
            .library
            .run(|store| PlayHistoryStore::new(store).entries(&SortSpec::default()))
            .await
            .expect("history");
        assert_eq!(entries.len(), 1);
        assert_eq!(
            (entries[0].song.id.as_str(), entries[0].played_at_ms),
            ("s1", 5_678)
        );
        until("the submitted event", || {
            t.submitted.lock().expect("lock").as_slice() == ["s1"]
        })
        .await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_play_while_offline_waits_in_the_write_queue() {
        let t = target();
        assert!(t.target.offline.set_manual_offline(true));
        t.target.record(&song("s1", 60_000), 5_678, true);
        until("the stored play", || {
            t.target.writes.pending_scrobble_count() == 1
        })
        .await;
        assert!(t.transport.queries_of("scrobble").is_empty());
        // The server answers again. The queue sends the play with the time of the start.
        t.target.offline.go_online();
        until("the probe", || !t.target.offline.is_offline()).await;
        t.target.writes.flush();
        until("the flush", || {
            t.transport.queries_of("scrobble").len() == 1
        })
        .await;
        let query = &t.transport.queries_of("scrobble")[0];
        assert!(
            query.contains("time=5678") && query.contains("submission=true"),
            "{query}"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn extra_clients_receive_now_playing_and_scrobble_when_online() {
        let t = target();
        let extra_transport = RecordingTransport::ok();
        let extra_api = ApiTransport::new(extra_transport.clone());
        let extra_client = Arc::new(SubsonicClient::new(
            ServerProfile::new("https://example.org", "extra"),
            "secret2",
            extra_api,
        ));
        t.target
            .extra_clients
            .write()
            .expect("lock")
            .push(extra_client);

        t.target.now_playing(&song("s1", 60_000), 1_234);
        until("extra now_playing", || {
            extra_transport.queries_of("scrobble").len() == 1
        })
        .await;
        assert!(
            extra_transport.queries_of("scrobble")[0].contains("submission=false"),
            "{:?}",
            extra_transport.queries_of("scrobble")
        );

        t.target.record(&song("s1", 60_000), 1_234, true);
        until("extra scrobble", || {
            extra_transport.queries_of("scrobble").len() == 2
        })
        .await;
        assert!(
            extra_transport.queries_of("scrobble")[1].contains("submission=true"),
            "{:?}",
            extra_transport.queries_of("scrobble")
        );

        // Offline skips extra clients as well.
        assert!(t.target.offline.set_manual_offline(true));
        t.target.now_playing(&song("s2", 60_000), 5_000);
        t.target.record(&song("s2", 60_000), 5_000, true);
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert_eq!(extra_transport.queries_of("scrobble").len(), 2);
    }
}
