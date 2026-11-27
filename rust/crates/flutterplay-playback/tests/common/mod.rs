// SPDX-License-Identifier: GPL-3.0-or-later
#![allow(dead_code)]

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use flutterplay_platform::{
    AnalysisFrame, AudioPlayer, EngineState, EqSettings, LoadRequest, NextTrack, PlayerCaps,
    PlayerEvents, PositionSample,
};
use flutterplay_playback::{
    ControllerEvent, DeckId, DeckPlayer, EngineEvent, MonotonicClock, PlaybackController,
    PlaybackState, StreamInfo, TransportDelegate,
};
use flutterplay_queue::{PlayQueue, RepeatMode};
use flutterplay_types::Song;

#[derive(Debug, Clone)]
pub enum DeckSideEffect {
    Engine(EngineEvent),
    Duration(Option<i64>),
    Stream(StreamInfo),
}

pub struct DeckEventCollector {
    queue: Mutex<Vec<DeckSideEffect>>,
}

impl DeckEventCollector {
    pub fn new() -> Self {
        Self {
            queue: Mutex::new(Vec::new()),
        }
    }

    pub fn push_duration(&self, duration_ms: Option<i64>) {
        self.queue
            .lock()
            .expect("lock")
            .push(DeckSideEffect::Duration(duration_ms));
    }

    pub fn push_stream_info(&self, info: StreamInfo) {
        self.queue
            .lock()
            .expect("lock")
            .push(DeckSideEffect::Stream(info));
    }

    pub fn take(&self) -> Vec<DeckSideEffect> {
        std::mem::take(&mut *self.queue.lock().expect("lock"))
    }
}

impl PlayerEvents for DeckEventCollector {
    fn position(&self, sample: PositionSample) {
        self.queue
            .lock()
            .expect("lock")
            .push(DeckSideEffect::Engine(EngineEvent::Position(sample)));
    }

    fn state(&self, state: EngineState) {
        self.queue
            .lock()
            .expect("lock")
            .push(DeckSideEffect::Engine(EngineEvent::State(state)));
    }

    fn track_changed(&self, token: u64) {
        self.queue
            .lock()
            .expect("lock")
            .push(DeckSideEffect::Engine(EngineEvent::TrackChanged(token)));
    }

    fn levels(&self, frame: AnalysisFrame) {
        self.queue
            .lock()
            .expect("lock")
            .push(DeckSideEffect::Engine(EngineEvent::Levels(frame)));
    }
}

#[derive(Debug)]
struct FakePlayerInner {
    caps: PlayerCaps,
    state: PlaybackState,
    current_url: Option<String>,
    current_token: u64,
    next: Option<NextTrack>,
    paused: bool,
    position_ms: i64,
    duration_ms: Option<i64>,
    speed: f64,
    pitch_correction: bool,
    volume: f32,
    muted: bool,
    gain_db: f64,
    equalizer: Option<EqSettings>,
    analysis: bool,
    stream_info: StreamInfo,
    seekable_until_ms: Option<i64>,
    loaded_urls: Vec<String>,
    /// The cache key of each load, in the order of `loaded_urls` (a gapless next file has no entry).
    loaded_cache_keys: Vec<String>,
    seek_calls: Vec<u64>,
    failing_urls: HashSet<String>,
    track_durations_ms: HashMap<String, i64>,
    state_history: Vec<PlaybackState>,
    continues_history: Vec<bool>,
}

/// Fake `AudioPlayer` and `DeckPlayer` driven deterministically in tests.
pub struct FakePlayer {
    inner: Mutex<FakePlayerInner>,
    events: Arc<DeckEventCollector>,
}

impl FakePlayer {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(FakePlayerInner {
                caps: PlayerCaps {
                    equalizer: true,
                    analysis: true,
                    replaygain: true,
                    crossfade: true,
                    gapless: true,
                    exact_position: true,
                    speed_steps: 0.01,
                },
                state: PlaybackState::Stopped,
                current_url: None,
                current_token: 0,
                next: None,
                paused: false,
                position_ms: 0,
                duration_ms: None,
                speed: 1.0,
                pitch_correction: true,
                volume: 1.0,
                muted: false,
                gain_db: 0.0,
                equalizer: None,
                analysis: false,
                stream_info: StreamInfo::default(),
                seekable_until_ms: None,
                loaded_urls: Vec::new(),
                loaded_cache_keys: Vec::new(),
                seek_calls: Vec::new(),
                failing_urls: HashSet::new(),
                track_durations_ms: HashMap::new(),
                state_history: Vec::new(),
                continues_history: Vec::new(),
            }),
            events: Arc::new(DeckEventCollector::new()),
        }
    }

    pub fn set_failing_url(&self, url: &str) {
        self.inner
            .lock()
            .expect("lock")
            .failing_urls
            .insert(url.to_owned());
    }

    pub fn set_track_duration_ms(&self, url: &str, duration_ms: i64) {
        self.inner
            .lock()
            .expect("lock")
            .track_durations_ms
            .insert(url.to_owned(), duration_ms);
    }

    pub fn set_seekable_until_ms(&self, limit: Option<i64>) {
        self.inner.lock().expect("lock").seekable_until_ms = limit;
    }

    pub fn volume_percent(&self) -> f64 {
        f64::from(self.inner.lock().expect("lock").volume) * 100.0
    }

    pub fn gain(&self) -> f64 {
        self.inner.lock().expect("lock").gain_db
    }

    pub fn speed(&self) -> f64 {
        self.inner.lock().expect("lock").speed
    }

    pub fn pitch_correction(&self) -> bool {
        self.inner.lock().expect("lock").pitch_correction
    }

    /// True while the measurement filter of the deck is on.
    pub fn analysis_enabled(&self) -> bool {
        self.inner.lock().expect("lock").analysis
    }

    pub fn muted(&self) -> bool {
        self.inner.lock().expect("lock").muted
    }

    pub fn current_url(&self) -> Option<String> {
        self.inner.lock().expect("lock").current_url.clone()
    }

    pub fn next_track(&self) -> Option<NextTrack> {
        self.inner.lock().expect("lock").next.clone()
    }

    pub fn loaded_urls(&self) -> Vec<String> {
        self.inner.lock().expect("lock").loaded_urls.clone()
    }

    pub fn loaded_cache_keys(&self) -> Vec<String> {
        self.inner.lock().expect("lock").loaded_cache_keys.clone()
    }

    pub fn seek_calls(&self) -> Vec<u64> {
        self.inner.lock().expect("lock").seek_calls.clone()
    }

    pub fn state_history(&self) -> Vec<PlaybackState> {
        self.inner.lock().expect("lock").state_history.clone()
    }

    pub fn continues_history(&self) -> Vec<bool> {
        self.inner.lock().expect("lock").continues_history.clone()
    }

    pub fn clear_histories(&self) {
        let mut inner = self.inner.lock().expect("lock");
        inner.state_history.clear();
        inner.continues_history.clear();
    }

    pub fn take_side_effects(&self) -> Vec<DeckSideEffect> {
        self.events.take()
    }

    fn is_failing_url(inner: &FakePlayerInner, url: &str) -> bool {
        inner.failing_urls.contains(url)
            || url.contains("missing")
            || url.contains("gone")
            || url.contains("/bad/")
    }

    /// Complete the pending load on this fake deck.
    pub fn finish_load(&self) {
        let mut inner = self.inner.lock().expect("lock");
        if inner.state != PlaybackState::Loading {
            return;
        }
        let Some(url) = inner.current_url.clone() else {
            return;
        };
        if Self::is_failing_url(&inner, &url) {
            inner.state = PlaybackState::Stopped;
            inner.state_history.push(PlaybackState::Stopped);
            inner.current_url = None;
            inner.stream_info = StreamInfo::default();
            drop(inner);
            self.events
                .state(EngineState::Error(format!("Failed to open {url}")));
            return;
        }
        let new_state = if inner.paused {
            PlaybackState::Paused
        } else {
            PlaybackState::Playing
        };
        inner.state = new_state;
        inner.state_history.push(new_state);
        let dur = inner.track_durations_ms.get(&url).copied().or(Some(30_000));
        inner.duration_ms = dur;
        let info = StreamInfo {
            codec: "pcm_s16le".to_owned(),
            bit_rate: 128_000,
            sample_rate: 8000,
            channels: 1,
        };
        inner.stream_info = info.clone();
        let pos_ms = inner.position_ms;
        drop(inner);
        self.events.push_duration(dur);
        self.events.push_stream_info(info);
        self.events.state(EngineState::Ready);
        self.events.position(PositionSample {
            media_us: pos_ms * 1000,
            clock_ns: pos_ms * 1_000_000,
        });
    }

    /// Emit a position sample from the fake deck.
    pub fn emit_position_ms(&self, pos_ms: i64) {
        {
            let mut inner = self.inner.lock().expect("lock");
            inner.position_ms = pos_ms;
        }
        self.events.position(PositionSample {
            media_us: pos_ms * 1000,
            clock_ns: pos_ms * 1_000_000,
        });
    }

    /// Simulate the current file reaching end-of-file.
    pub fn finish_track(&self) {
        let next = {
            let mut inner = self.inner.lock().expect("lock");
            if inner.state == PlaybackState::Stopped {
                return;
            }
            inner.next.take()
        };
        if let Some(next_track) = next {
            let failing = {
                let mut inner = self.inner.lock().expect("lock");
                inner.continues_history.push(true);
                inner.current_url = Some(next_track.url.clone());
                inner.current_token = next_track.token;
                inner.gain_db = next_track.replaygain_db.unwrap_or(0.0);
                inner.position_ms = 0;
                inner.loaded_urls.push(next_track.url.clone());
                Self::is_failing_url(&inner, &next_track.url)
            };
            self.events.track_changed(next_track.token);
            if failing {
                {
                    let mut inner = self.inner.lock().expect("lock");
                    inner.state = PlaybackState::Stopped;
                    inner.state_history.push(PlaybackState::Stopped);
                    inner.current_url = None;
                    inner.stream_info = StreamInfo::default();
                }
                self.events.state(EngineState::Error(format!(
                    "Failed to open {}",
                    next_track.url
                )));
            } else {
                let (dur, info) = {
                    let mut inner = self.inner.lock().expect("lock");
                    let dur = inner
                        .track_durations_ms
                        .get(&next_track.url)
                        .copied()
                        .or(Some(30_000));
                    inner.duration_ms = dur;
                    let info = StreamInfo {
                        codec: "pcm_s16le".to_owned(),
                        bit_rate: 128_000,
                        sample_rate: 8000,
                        channels: 1,
                    };
                    inner.stream_info = info.clone();
                    (dur, info)
                };
                self.events.push_duration(dur);
                self.events.push_stream_info(info);
            }
        } else {
            {
                let mut inner = self.inner.lock().expect("lock");
                inner.continues_history.push(false);
                inner.state = PlaybackState::Stopped;
                inner.state_history.push(PlaybackState::Stopped);
                inner.current_url = None;
                inner.stream_info = StreamInfo::default();
            }
            self.events.state(EngineState::Ended);
        }
    }
}

impl AudioPlayer for FakePlayer {
    fn capabilities(&self) -> PlayerCaps {
        self.inner.lock().expect("lock").caps
    }

    fn set_gain(&self, gain_db: f64) {
        self.inner.lock().expect("lock").gain_db = gain_db;
    }

    fn can_seek_to(&self, position_ms: u64) -> bool {
        match self.inner.lock().expect("lock").seekable_until_ms {
            Some(limit) => position_ms as i64 <= limit,
            None => true,
        }
    }

    fn load(&self, req: LoadRequest) {
        if req.url.is_empty() {
            self.stop();
            return;
        }
        {
            let mut inner = self.inner.lock().expect("lock");
            inner.current_url = Some(req.url.clone());
            inner.current_token = req.token;
            inner.paused = req.start_paused;
            inner.position_ms = req.start_position_ms as i64;
            inner.gain_db = req.replaygain_db.unwrap_or(0.0);
            inner.next = req.next;
            inner.state = PlaybackState::Loading;
            inner.state_history.push(PlaybackState::Loading);
            inner.stream_info = StreamInfo::default();
            inner.loaded_cache_keys.push(req.cache_key);
            inner.loaded_urls.push(req.url);
        }
        self.events.state(EngineState::Loading);
    }

    fn set_paused(&self, paused: bool) {
        let new_state = {
            let mut inner = self.inner.lock().expect("lock");
            inner.paused = paused;
            match inner.state {
                PlaybackState::Playing if paused => {
                    inner.state = PlaybackState::Paused;
                    inner.state_history.push(PlaybackState::Paused);
                    Some(EngineState::Ready)
                }
                PlaybackState::Paused if !paused => {
                    inner.state = PlaybackState::Playing;
                    inner.state_history.push(PlaybackState::Playing);
                    Some(EngineState::Ready)
                }
                _ => None,
            }
        };
        if let Some(state) = new_state {
            self.events.state(state);
        }
    }

    fn seek(&self, position_ms: u64) {
        {
            let mut inner = self.inner.lock().expect("lock");
            inner.seek_calls.push(position_ms);
            inner.position_ms = position_ms as i64;
        }
        // Like mpv, the engine reports the new position later. The tests emit it with `emit_position_ms`.
    }

    fn set_speed(&self, speed: f64) {
        self.inner.lock().expect("lock").speed = speed;
    }

    fn set_volume(&self, volume: f32) {
        self.inner.lock().expect("lock").volume = volume;
    }

    fn set_equalizer(&self, eq: Option<EqSettings>) {
        self.inner.lock().expect("lock").equalizer = eq;
    }

    fn set_analysis_enabled(&self, enabled: bool) {
        self.inner.lock().expect("lock").analysis = enabled;
    }

    fn stop(&self) {
        {
            let mut inner = self.inner.lock().expect("lock");
            inner.state = PlaybackState::Stopped;
            inner.state_history.push(PlaybackState::Stopped);
            inner.current_url = None;
            inner.next = None;
            inner.position_ms = 0;
            inner.stream_info = StreamInfo::default();
        }
        self.events.state(EngineState::Idle);
    }

    fn set_next(&self, next: Option<NextTrack>) {
        self.inner.lock().expect("lock").next = next;
    }

    fn set_pitch_correction(&self, enabled: bool) {
        self.inner.lock().expect("lock").pitch_correction = enabled;
    }
}

impl DeckPlayer for FakePlayer {
    fn set_muted(&self, muted: bool) {
        self.inner.lock().expect("lock").muted = muted;
    }

    fn audio_pts_ms(&self) -> Option<i64> {
        let inner = self.inner.lock().expect("lock");
        if inner.state == PlaybackState::Playing || inner.state == PlaybackState::Paused {
            Some(inner.position_ms)
        } else {
            None
        }
    }

    fn duration_ms(&self) -> Option<i64> {
        self.inner.lock().expect("lock").duration_ms
    }

    fn stream_info(&self) -> StreamInfo {
        self.inner.lock().expect("lock").stream_info.clone()
    }

    fn playback_state(&self) -> PlaybackState {
        self.inner.lock().expect("lock").state
    }

    fn has_next(&self) -> bool {
        self.inner.lock().expect("lock").next.is_some()
    }

    fn time_pos_ms(&self) -> Option<i64> {
        let inner = self.inner.lock().expect("lock");
        if inner.state == PlaybackState::Stopped {
            None
        } else {
            Some(inner.position_ms)
        }
    }
}

pub struct RecordingDelegate {
    pub calls: Mutex<Vec<String>>,
}

impl RecordingDelegate {
    pub fn new() -> Self {
        Self {
            calls: Mutex::new(Vec::new()),
        }
    }

    pub fn take_calls(&self) -> Vec<String> {
        std::mem::take(&mut *self.calls.lock().expect("lock"))
    }
}

impl TransportDelegate for RecordingDelegate {
    fn play(&self) {
        self.calls.lock().expect("lock").push("play".to_owned());
    }

    fn pause(&self) {
        self.calls.lock().expect("lock").push("pause".to_owned());
    }

    fn next(&self) {
        self.calls.lock().expect("lock").push("next".to_owned());
    }

    fn previous(&self) {
        self.calls.lock().expect("lock").push("previous".to_owned());
    }

    fn seek(&self, position_ms: i64) {
        self.calls
            .lock()
            .expect("lock")
            .push(format!("seek {position_ms}"));
    }

    fn play_index(&self, row: usize) {
        self.calls
            .lock()
            .expect("lock")
            .push(format!("playIndex {row}"));
    }

    fn stop(&self) {
        self.calls.lock().expect("lock").push("stop".to_owned());
    }

    fn play_songs(&self, songs: Vec<Song>, start_row: usize) {
        self.calls
            .lock()
            .expect("lock")
            .push(format!("playSongs {} {start_row}", songs.len()));
    }

    fn set_shuffle(&self, shuffle: bool) {
        self.calls
            .lock()
            .expect("lock")
            .push(format!("shuffle {}", usize::from(shuffle)));
    }

    fn set_repeat(&self, repeat: RepeatMode) {
        let code = match repeat {
            RepeatMode::Off => 0,
            RepeatMode::All => 1,
            RepeatMode::One => 2,
        };
        self.calls
            .lock()
            .expect("lock")
            .push(format!("repeat {code}"));
    }
}

pub struct FakeControllerRig {
    pub primary: Arc<FakePlayer>,
    pub secondary: Arc<FakePlayer>,
    pub controller: PlaybackController,
    pub clock_ms: Arc<AtomicI64>,
    pub events: Vec<ControllerEvent>,
}

impl FakeControllerRig {
    pub fn new(with_secondary: bool) -> Self {
        let primary = Arc::new(FakePlayer::new());
        let secondary = Arc::new(FakePlayer::new());
        let clock_ms = Arc::new(AtomicI64::new(1000));
        let clock_ref = clock_ms.clone();
        let clock: MonotonicClock = Arc::new(move || clock_ref.load(Ordering::Relaxed));
        let mut controller =
            PlaybackController::with_clock(primary.clone(), PlayQueue::with_seed(1), clock);
        if with_secondary {
            controller.set_secondary_player(Some(secondary.clone()));
        }
        controller
            .set_stream_url_provider(Some(Box::new(|song| format!("mem:///{}.wav", song.id))));
        let _ = controller.take_events();
        Self {
            primary,
            secondary,
            controller,
            clock_ms,
            events: Vec::new(),
        }
    }

    pub fn active_fake(&self) -> &Arc<FakePlayer> {
        match self.controller.active_deck_id() {
            DeckId::Primary => &self.primary,
            DeckId::Secondary => &self.secondary,
        }
    }

    pub fn pump(&mut self) {
        loop {
            let p_effects = self.primary.take_side_effects();
            let s_effects = self.secondary.take_side_effects();
            if p_effects.is_empty() && s_effects.is_empty() {
                break;
            }
            for effect in p_effects {
                self.dispatch(DeckId::Primary, effect);
            }
            for effect in s_effects {
                self.dispatch(DeckId::Secondary, effect);
            }
        }
        self.events.extend(self.controller.take_events());
    }

    fn dispatch(&mut self, deck: DeckId, effect: DeckSideEffect) {
        match effect {
            DeckSideEffect::Engine(ev) => self.controller.on_engine_event(deck, ev),
            DeckSideEffect::Duration(dur) => self.controller.on_duration_ms(deck, dur),
            DeckSideEffect::Stream(info) => self.controller.on_stream_info(deck, info),
        }
    }

    pub fn finish_active_load(&mut self) {
        let active = self.controller.active_deck_id();
        match active {
            DeckId::Primary => self.primary.finish_load(),
            DeckId::Secondary => self.secondary.finish_load(),
        }
        self.pump();
    }

    pub fn finish_deck_load(&mut self, deck: DeckId) {
        match deck {
            DeckId::Primary => self.primary.finish_load(),
            DeckId::Secondary => self.secondary.finish_load(),
        }
        self.pump();
    }

    pub fn finish_active_track(&mut self) {
        let active = self.controller.active_deck_id();
        match active {
            DeckId::Primary => self.primary.finish_track(),
            DeckId::Secondary => self.secondary.finish_track(),
        }
        self.pump();
    }

    pub fn emit_active_position(&mut self, pos_ms: i64) {
        let active = self.controller.active_deck_id();
        match active {
            DeckId::Primary => self.primary.emit_position_ms(pos_ms),
            DeckId::Secondary => self.secondary.emit_position_ms(pos_ms),
        }
        self.pump();
    }

    pub fn advance_crossfade(&mut self, ms: i64) {
        self.clock_ms.fetch_add(ms, Ordering::Relaxed);
        self.controller.on_crossfade_tick();
        self.pump();
    }

    pub fn play_and_load(&mut self) {
        self.controller.play();
        self.pump();
        self.finish_active_load();
    }
}

pub fn make_song(id: &str, duration_ms: i64) -> Song {
    Song {
        id: id.to_owned(),
        title: id.to_owned(),
        // A library song has an artist and an album. A song without them is a bare record (see `Song::is_bare`).
        artist_id: format!("artist-{id}"),
        album_id: format!("album-{id}"),
        duration_ms,
        ..Song::default()
    }
}

pub fn make_songs(ids: &[&str], duration_ms: i64) -> Vec<Song> {
    ids.iter().map(|id| make_song(id, duration_ms)).collect()
}
