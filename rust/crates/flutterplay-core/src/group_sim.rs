// SPDX-License-Identifier: GPL-3.0-or-later
//! The parts of the group tests: a simulated player, a clock, and a discovery backend that does nothing.

use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use flutterplay_group_sync::Clock;
use flutterplay_platform::{
    AudioPlayer, DiscoveredService, DiscoveryBrowser, DiscoveryEvent, EngineState, EqSettings,
    LoadRequest, NextTrack, PlayerCaps, PlayerEvents, PositionSample,
};

/// A clock that counts from its start. All cores of a test share one clock.
#[derive(Clone)]
pub(crate) struct TestClock(Arc<Instant>);

impl TestClock {
    pub(crate) fn new() -> Self {
        Self(Arc::new(Instant::now()))
    }
}

impl Clock for TestClock {
    fn now_ns(&self) -> i64 {
        i64::try_from(self.0.elapsed().as_nanos()).unwrap_or(i64::MAX)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SimState {
    Stopped,
    Loading,
    Playing,
    Paused,
}

struct Inner {
    events: Arc<dyn PlayerEvents>,
    clock: TestClock,
    state: SimState,
    start_paused: bool,
    loading_since: Option<Instant>,
    /// A seek ended. The engine reports a restart, as mpv does.
    restarted: bool,
    position_us: i64,
    speed: f64,
    last_tick: Instant,
    loads: Vec<String>,
    /// The length of each song. `None` means that a song never ends.
    song_length_us: Option<i64>,
    next: Option<NextTrack>,
}

/// A player that plays songs of any length. It reports its position every 10 milliseconds.
#[derive(Clone)]
pub(crate) struct SimPlayer {
    inner: Arc<Mutex<Inner>>,
}

impl SimPlayer {
    pub(crate) fn new(events: Arc<dyn PlayerEvents>, clock: TestClock) -> Self {
        let inner = Arc::new(Mutex::new(Inner {
            events,
            clock,
            state: SimState::Stopped,
            start_paused: false,
            loading_since: None,
            restarted: false,
            position_us: 0,
            speed: 1.0,
            last_tick: Instant::now(),
            loads: Vec::new(),
            song_length_us: None,
            next: None,
        }));
        let weak: Weak<Mutex<Inner>> = Arc::downgrade(&inner);
        std::thread::spawn(move || {
            while let Some(inner) = weak.upgrade() {
                Self::tick(&inner);
                drop(inner);
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        Self { inner }
    }

    fn tick(inner: &Arc<Mutex<Inner>>) {
        let mut ready = false;
        let mut changed_to = None;
        let mut ended = false;
        let (events, sample) = {
            let mut guard = inner.lock().expect("lock");
            let now = Instant::now();
            let elapsed = now.duration_since(guard.last_tick);
            guard.last_tick = now;
            if guard.state == SimState::Loading
                && guard
                    .loading_since
                    .is_some_and(|since| since.elapsed() >= Duration::from_millis(10))
            {
                guard.loading_since = None;
                guard.state = if guard.start_paused {
                    SimState::Paused
                } else {
                    SimState::Playing
                };
                ready = true;
            } else if guard.state == SimState::Playing {
                let delta = elapsed.as_secs_f64() * 1_000_000.0 * guard.speed;
                guard.position_us += delta as i64;
                if guard
                    .song_length_us
                    .is_some_and(|length| guard.position_us >= length)
                {
                    // The song ends: the next song starts without a gap, or the player stops.
                    if let Some(next) = guard.next.take() {
                        guard.position_us = 0;
                        changed_to = Some(next.token);
                    } else {
                        guard.state = SimState::Stopped;
                        ended = true;
                    }
                }
            }
            if std::mem::take(&mut guard.restarted) {
                ready = true;
            }
            let reports = matches!(guard.state, SimState::Playing | SimState::Paused);
            let sample = reports.then(|| PositionSample {
                media_us: guard.position_us,
                clock_ns: guard.clock.now_ns(),
            });
            (Arc::clone(&guard.events), sample)
        };
        if let Some(token) = changed_to {
            events.track_changed(token);
        }
        if ended {
            events.state(EngineState::Ended);
        }
        if ready {
            events.state(EngineState::Ready);
        }
        if let Some(sample) = sample {
            events.position(sample);
        }
    }

    /// Set the length of each song. The song ends after this length. The player then starts the next song, or reports the end.
    pub(crate) fn set_song_length(&self, length: Duration) {
        self.inner.lock().expect("lock").song_length_us =
            Some(i64::try_from(length.as_micros()).unwrap_or(i64::MAX));
    }

    pub(crate) fn state(&self) -> SimState {
        self.inner.lock().expect("lock").state
    }

    pub(crate) fn position_ms(&self) -> i64 {
        self.inner.lock().expect("lock").position_us / 1000
    }

    pub(crate) fn speed(&self) -> f64 {
        self.inner.lock().expect("lock").speed
    }

    /// The addresses of the loads, in the order of the calls. A stop is an empty address.
    pub(crate) fn loads(&self) -> Vec<String> {
        self.inner.lock().expect("lock").loads.clone()
    }
}

impl AudioPlayer for SimPlayer {
    fn capabilities(&self) -> PlayerCaps {
        PlayerCaps {
            gapless: true,
            exact_position: true,
            ..PlayerCaps::default()
        }
    }

    fn load(&self, req: LoadRequest) {
        let mut guard = self.inner.lock().expect("lock");
        guard.loads.push(req.url.clone());
        guard.next = req.next;
        if req.url.is_empty() {
            guard.state = SimState::Stopped;
            guard.loading_since = None;
            guard.position_us = 0;
            return;
        }
        guard.state = SimState::Loading;
        guard.start_paused = req.start_paused;
        guard.loading_since = Some(Instant::now());
        guard.position_us = i64::try_from(req.start_position_ms).unwrap_or(0) * 1000;
        guard.last_tick = Instant::now();
    }

    fn set_paused(&self, paused: bool) {
        let mut guard = self.inner.lock().expect("lock");
        match (guard.state, paused) {
            (SimState::Playing, true) => guard.state = SimState::Paused,
            (SimState::Paused, false) => guard.state = SimState::Playing,
            (SimState::Loading, _) => guard.start_paused = paused,
            _ => {}
        }
        guard.last_tick = Instant::now();
    }

    fn seek(&self, position_ms: u64) {
        let mut guard = self.inner.lock().expect("lock");
        guard.position_us = i64::try_from(position_ms).unwrap_or(0) * 1000;
        guard.last_tick = Instant::now();
        guard.restarted = matches!(guard.state, SimState::Playing | SimState::Paused);
    }

    fn set_next(&self, next: Option<NextTrack>) {
        self.inner.lock().expect("lock").next = next;
    }

    fn set_speed(&self, speed: f64) {
        self.inner.lock().expect("lock").speed = speed;
    }

    fn set_volume(&self, _: f32) {}

    fn set_equalizer(&self, _: Option<EqSettings>) {}
}

type BrowserListener = Arc<dyn Fn(DiscoveryEvent) + Send + Sync>;

/// A discovery backend that finds the services that a test gives it.
#[derive(Default)]
pub(crate) struct FakeBrowser {
    listener: Mutex<Option<BrowserListener>>,
    running: std::sync::atomic::AtomicBool,
}

impl FakeBrowser {
    pub(crate) fn running(&self) -> bool {
        self.running.load(std::sync::atomic::Ordering::SeqCst)
    }

    pub(crate) fn find(&self, service: DiscoveredService) {
        let listener = self.listener.lock().expect("lock").clone();
        if let Some(listener) = listener {
            listener(DiscoveryEvent::ServiceResolved(service));
        }
    }

    /// Remove the service with `key` from the network.
    pub(crate) fn remove(&self, key: &str) {
        let listener = self.listener.lock().expect("lock").clone();
        if let Some(listener) = listener {
            listener(DiscoveryEvent::ServiceRemoved(key.to_owned()));
        }
    }
}

impl DiscoveryBrowser for FakeBrowser {
    fn start(&self) -> bool {
        self.running
            .store(true, std::sync::atomic::Ordering::SeqCst);
        true
    }

    fn stop(&self) {
        self.running
            .store(false, std::sync::atomic::Ordering::SeqCst);
    }

    fn set_listener(&self, listener: Option<BrowserListener>) {
        *self.listener.lock().expect("lock") = listener;
    }
}
