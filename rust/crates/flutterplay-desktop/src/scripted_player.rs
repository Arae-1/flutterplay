//! A scripted audio player for the tests of the desktop objects. The tests choose it with `prepare_test_app_scripted` (see `testing.rs`).
//! The application never uses it.
//!
//! It gives the same observable behaviour as the null output of mpv in the C++ tests: a load reports `Loading`, then `Ready` (the start of
//! the playback), and the position. The test plays the part of the engine with the functions below: it finishes the song, fails the
//! song, moves the position, and sets the duration. A next file that the core set with `set_next` starts with `track_changed` when the
//! song finishes (a gapless change), as the engine does.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use flutterplay_core::PlayerFactory;
use flutterplay_platform::{
    AnalysisFrame, AudioPlayer, EngineState, EqSettings, LoadRequest, NextTrack, PlayerCaps,
    PlayerEvents, PositionSample,
};

/// What the script knows about the file that plays.
#[derive(Default)]
struct Script {
    events: Option<Arc<dyn PlayerEvents>>,
    /// The file that plays. None when nothing plays.
    current: Option<LoadRequest>,
    /// The file that follows without a gap.
    next: Option<NextTrack>,
    position_ms: u64,
    paused: bool,
    /// The measurement filter is on (the last call of `set_analysis_enabled`).
    analysis: bool,
    /// The number of calls of `request_analysis`.
    analysis_requests: usize,
}

/// The script of the player that the application made last.
static CURRENT: Mutex<Option<Arc<Mutex<Script>>>> = Mutex::new(None);

/// The output volume that the core set on the player, in percent. The sleep timer tests read it (the volume sink of the tests).
static VOLUME_LOG: Mutex<Vec<f64>> = Mutex::new(Vec::new());

/// The output volume that the core set since the last clear, in percent.
pub fn volume_log() -> Vec<f64> {
    lock(&VOLUME_LOG).clone()
}

/// Clear the output volume log.
pub fn volume_log_clear() {
    lock(&VOLUME_LOG).clear();
}

/// The URLs that the primary player got since the last clear, in order: the URL of each `load` and the URL of each `set_next`.
/// The player never opens a URL. A test reads this log to see which songs the core sent to the engine, and from where.
static URL_LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The URLs that the primary player got since the last clear.
pub fn url_log() -> Vec<String> {
    lock(&URL_LOG).clone()
}

/// Clear the log of the URLs.
pub fn url_log_clear() {
    lock(&URL_LOG).clear();
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The equalizer that the secondary player got last: `None` before any call, else the value of the call.
static SECONDARY_EQUALIZER: Mutex<Option<Option<EqSettings>>> = Mutex::new(None);

/// The measurement filter of the secondary player (the last call of `set_analysis_enabled`).
static SECONDARY_ANALYSIS: AtomicBool = AtomicBool::new(false);

/// True while the core has the measurement filter on in the secondary player.
pub fn secondary_analysis_enabled() -> bool {
    SECONDARY_ANALYSIS.load(Ordering::SeqCst)
}

/// The factory of the scripted player. The core calls it once, when it starts.
pub fn factory() -> PlayerFactory {
    Box::new(|events: Arc<dyn PlayerEvents>| {
        let script = Arc::new(Mutex::new(Script {
            events: Some(events),
            ..Script::default()
        }));
        *lock(&CURRENT) = Some(Arc::clone(&script));
        url_log_clear();
        Arc::new(ScriptedPlayer {
            script,
            secondary: false,
        })
    })
}

/// The factory of the secondary player (the second deck for the crossfade). It has no script of its own. It records the equalizer
/// that it gets (`secondary_equalizer_is`).
pub fn secondary_factory() -> PlayerFactory {
    Box::new(|events: Arc<dyn PlayerEvents>| {
        SECONDARY_ANALYSIS.store(false, Ordering::SeqCst);
        let script = Arc::new(Mutex::new(Script {
            events: Some(events),
            ..Script::default()
        }));
        Arc::new(ScriptedPlayer {
            script,
            secondary: true,
        })
    })
}

/// True when the secondary player got these settings last. `None` for the gains means the equalizer was switched off by a call without
/// settings. The call compares the values (a player that got no call answers false).
pub fn secondary_equalizer_is(enabled: bool, preamp_db: f64, gains_db: &[f64]) -> bool {
    match *lock(&SECONDARY_EQUALIZER) {
        Some(Some(settings)) => {
            settings.enabled == enabled
                && settings.preamp_db == preamp_db
                && settings.gains_db.len() == gains_db.len()
                && settings.gains_db.iter().zip(gains_db).all(|(a, b)| a == b)
        }
        _ => false,
    }
}

/// The script of the last player. It is `None` when the code made no scripted player.
fn script() -> Option<Arc<Mutex<Script>>> {
    lock(&CURRENT).clone()
}

/// The player. It keeps no state of its own: the script has the state.
pub struct ScriptedPlayer {
    script: Arc<Mutex<Script>>,
    /// True for the secondary player: it records the equalizer and has no script of the primary.
    secondary: bool,
}

impl ScriptedPlayer {
    fn events(&self) -> Option<Arc<dyn PlayerEvents>> {
        lock(&self.script).events.clone()
    }
}

impl AudioPlayer for ScriptedPlayer {
    fn capabilities(&self) -> PlayerCaps {
        // The equalizer is on, as in the engine. The primary player ignores the settings; the secondary player records them.
        PlayerCaps {
            gapless: true,
            exact_position: true,
            equalizer: true,
            ..PlayerCaps::default()
        }
    }

    fn load(&self, req: LoadRequest) {
        let Some(events) = self.events() else {
            return;
        };
        if req.url.is_empty() {
            lock(&self.script).current = None;
            events.state(EngineState::Idle);
            return;
        }
        if !self.secondary {
            lock(&URL_LOG).push(req.url.clone());
        }
        {
            let mut state = lock(&self.script);
            state.position_ms = req.start_position_ms;
            state.paused = req.start_paused;
            state.current = Some(req.clone());
        }
        events.state(EngineState::Loading);
        events.state(EngineState::Ready);
        events.position(PositionSample {
            media_us: req.start_position_ms as i64 * 1000,
            clock_ns: 0,
        });
    }

    fn set_paused(&self, paused: bool) {
        lock(&self.script).paused = paused;
    }

    fn seek(&self, position_ms: u64) {
        let loaded = {
            let mut state = lock(&self.script);
            state.position_ms = position_ms;
            state.current.is_some()
        };
        if let Some(events) = self.events() {
            if loaded {
                events.state(EngineState::Ready);
            }
            events.position(PositionSample {
                media_us: position_ms as i64 * 1000,
                clock_ns: 0,
            });
        }
    }

    fn set_speed(&self, _speed: f64) {}

    fn set_volume(&self, volume: f32) {
        // The secondary deck is muted and faded on its own. Only the primary deck is the output that the log shows.
        if !self.secondary {
            lock(&VOLUME_LOG).push(f64::from(volume) * 100.0);
        }
    }

    fn set_equalizer(&self, eq: Option<EqSettings>) {
        if self.secondary {
            *lock(&SECONDARY_EQUALIZER) = Some(eq);
        }
    }

    fn stop(&self) {
        lock(&self.script).current = None;
        if let Some(events) = self.events() {
            events.state(EngineState::Idle);
        }
    }

    fn set_analysis_enabled(&self, enabled: bool) {
        lock(&self.script).analysis = enabled;
        if self.secondary {
            SECONDARY_ANALYSIS.store(enabled, Ordering::SeqCst);
        }
    }

    fn request_analysis(&self) {
        lock(&self.script).analysis_requests += 1;
    }

    fn set_next(&self, next: Option<NextTrack>) {
        if let (false, Some(next)) = (self.secondary, &next) {
            lock(&URL_LOG).push(next.url.clone());
        }
        lock(&self.script).next = next;
    }
}

/// The engine finishes the song that plays. With a next file set, the next file starts (`track_changed` with its token). Without one the
/// engine reports `Ended`. Does nothing when no song plays.
pub fn finish_song() {
    let Some(script) = script() else {
        return;
    };
    let (events, next) = {
        let mut state = lock(&script);
        let Some(events) = state.events.clone() else {
            return;
        };
        if state.current.is_none() {
            return;
        }
        (events, state.next.take())
    };
    match next {
        Some(next) => {
            {
                let mut state = lock(&script);
                state.current = Some(LoadRequest {
                    token: next.token,
                    url: next.url.clone(),
                    replaygain_db: next.replaygain_db,
                    ..LoadRequest::default()
                });
                state.position_ms = 0;
            }
            events.track_changed(next.token);
            events.position(PositionSample {
                media_us: 0,
                clock_ns: 0,
            });
        }
        None => {
            lock(&script).current = None;
            events.state(EngineState::Ended);
        }
    }
}

/// The engine fails the song that plays, with the text of the error.
pub fn fail_song(text: &str) {
    let Some(script) = script() else {
        return;
    };
    let events = {
        let mut state = lock(&script);
        state.current = None;
        state.events.clone()
    };
    if let Some(events) = events {
        events.state(EngineState::Error(text.to_owned()));
    }
}

/// The engine reports the position (in milliseconds) of the song that plays.
pub fn set_position(position_ms: u64) {
    let Some(script) = script() else {
        return;
    };
    let events = {
        let mut state = lock(&script);
        state.position_ms = position_ms;
        state.events.clone()
    };
    if let Some(events) = events {
        events.position(PositionSample {
            media_us: position_ms as i64 * 1000,
            clock_ns: 0,
        });
    }
}

/// The engine reports the duration (in milliseconds) of the song that plays.
pub fn set_duration(duration_ms: i64) {
    let Some(script) = script() else {
        return;
    };
    let events = lock(&script).events.clone();
    if let Some(events) = events {
        events.duration(Some(duration_ms));
    }
}

/// True while the core has the measurement filter on in the primary player.
pub fn analysis_enabled() -> bool {
    script().is_some_and(|script| lock(&script).analysis)
}

/// The number of requests for levels that the primary player got.
pub fn analysis_requests() -> usize {
    script().map_or(0, |script| lock(&script).analysis_requests)
}

/// The engine gives the levels of one measurement: the level of one band, and the extreme samples. The other bands are silent.
pub fn push_levels(band: usize, db: f32, minimum: f32, maximum: f32) {
    let Some(script) = script() else {
        return;
    };
    let events = lock(&script).events.clone();
    if let Some(events) = events {
        let mut frame = AnalysisFrame::silent();
        frame.band_db[band.min(AnalysisFrame::BANDS - 1)] = db;
        frame.minimum = minimum;
        frame.maximum = maximum;
        events.levels(frame);
    }
}

/// The file that plays now, as the core loaded it: the URL. Empty when nothing plays.
pub fn current_url() -> String {
    script()
        .and_then(|script| lock(&script).current.as_ref().map(|req| req.url.clone()))
        .unwrap_or_default()
}
