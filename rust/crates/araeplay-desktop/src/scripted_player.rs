//! A scripted audio player for the tests of the desktop objects. The tests choose it with `prepare_test_app_scripted` (see `testing.rs`).
//! The application never uses it.
//!
//! It gives the same observable behaviour as the null output of mpv in the C++ tests: a load reports `Loading`, then `Ready` (the start of
//! the playback), and the position. The test plays the part of the engine with the functions below: it finishes the song, fails the
//! song, moves the position, and sets the duration. A next file that the core set with `set_next` starts with `track_changed` when the
//! song finishes (a gapless change), as the engine does.

use std::sync::{Arc, Mutex};

use araeplay_core::PlayerFactory;
use araeplay_platform::{
    AudioPlayer, EngineState, EqSettings, LoadRequest, NextTrack, PlayerCaps, PlayerEvents,
    PositionSample,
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

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The factory of the scripted player. The core calls it once, when it starts.
pub fn factory() -> PlayerFactory {
    Box::new(|events: Arc<dyn PlayerEvents>| {
        let script = Arc::new(Mutex::new(Script {
            events: Some(events),
            ..Script::default()
        }));
        *lock(&CURRENT) = Some(Arc::clone(&script));
        Arc::new(ScriptedPlayer { script })
    })
}

/// The script of the last player, or None when no scripted player was made.
fn script() -> Option<Arc<Mutex<Script>>> {
    lock(&CURRENT).clone()
}

/// The player. It keeps no state of its own: the script has the state.
pub struct ScriptedPlayer {
    script: Arc<Mutex<Script>>,
}

impl ScriptedPlayer {
    fn events(&self) -> Option<Arc<dyn PlayerEvents>> {
        lock(&self.script).events.clone()
    }
}

impl AudioPlayer for ScriptedPlayer {
    fn capabilities(&self) -> PlayerCaps {
        PlayerCaps {
            gapless: true,
            exact_position: true,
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
        lock(&self.script).position_ms = position_ms;
        if let Some(events) = self.events() {
            events.position(PositionSample {
                media_us: position_ms as i64 * 1000,
                clock_ns: 0,
            });
        }
    }

    fn set_speed(&self, _speed: f64) {}

    fn set_volume(&self, volume: f32) {
        lock(&VOLUME_LOG).push(f64::from(volume) * 100.0);
    }

    fn set_equalizer(&self, _eq: Option<EqSettings>) {}

    fn stop(&self) {
        lock(&self.script).current = None;
        if let Some(events) = self.events() {
            events.state(EngineState::Idle);
        }
    }

    fn set_next(&self, next: Option<NextTrack>) {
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

/// The file that plays now, as the core loaded it: the URL. Empty when nothing plays.
pub fn current_url() -> String {
    script()
        .and_then(|script| lock(&script).current.as_ref().map(|req| req.url.clone()))
        .unwrap_or_default()
}
