// SPDX-License-Identifier: GPL-3.0-or-later
//! Playback controller for two audio decks. It handles gapless transitions, crossfade,
//! ReplayGain, seek offset streams, speed, and queue progression. The file matches `playbackcontroller.*` of the C++ code.

use std::collections::{HashMap, HashSet};
use std::f64::consts::FRAC_PI_2;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use flutterplay_platform::{
    AnalysisFrame, AudioPlayer, EngineState, EqSettings, LoadRequest, NextTrack, PlayerCaps,
    PositionSample,
};
use flutterplay_queue::{PlayQueue, QueueDiff, QueueEvent, RepeatMode};
use flutterplay_types::Song;

use crate::error::PlaybackError;
use crate::log_redaction::redact_url_queries;
use crate::playback_state::PlaybackState;
use crate::replaygain::ReplayGainSettings;
use crate::stream_info::StreamInfo;

const POSITION_STEP_MS: i64 = 250;
const CROSSFADE_STEP_MS: u64 = 40;

/// Identifier of one audio deck inside [`PlaybackController`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeckId {
    Primary,
    Secondary,
}

/// Reason why a file ended on an audio deck.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndReason {
    EndOfFile,
    Stopped,
    Error,
}

/// Timer command for the controller crossfade loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControllerTimerCommand {
    Start { interval_ms: u64, single_shot: bool },
    Stop,
}

/// Event delivered from a platform engine through [`flutterplay_platform::PlayerEvents`].
#[derive(Debug, Clone, PartialEq)]
pub enum EngineEvent {
    Position(PositionSample),
    State(EngineState),
    TrackChanged(u64),
    Levels(AnalysisFrame),
    /// The duration of the file that plays, in milliseconds. `None` means the duration is not known.
    Duration(Option<i64>),
    StreamInfo(StreamInfo),
}

/// Output event emitted by [`PlaybackController`].
#[derive(Debug, Clone, PartialEq)]
pub enum ControllerEvent {
    PlayingChanged(bool),
    LoadingChanged(bool),
    CurrentSongChanged,
    CurrentSongInfoChanged,
    HasNextChanged(bool),
    PositionChanged(i64),
    DurationChanged(i64),
    StreamInfoChanged(StreamInfo),
    VolumeChanged(i32),
    CrossfadeSecondsChanged(i32),
    ActivePlayerChanged(DeckId),
    SpeedChanged(f64),
    PitchCorrectionChanged(bool),
    SpeedLockedChanged(bool),
    EngineSpeedChanged(f64),
    FileLoaded,
    PlaybackRestarted,
    SongFinished {
        song: Song,
        player_continues: bool,
    },
    SongFailed {
        song: Song,
        reason: String,
        player_continues: bool,
    },
    Seeked(i64),
    /// The audio engine reported an error for the song that plays. The query of each address is removed from the text.
    ErrorOccurred(String),
    /// No song at the current row has a stream address or a file. The playback stops.
    NoPlayableStream,
    PlayBegan(Song),
    PlayEnded,
    SongsSkipped(usize),
    NoSongCanPlay,
    MoreSongsNeeded(Song),
    AnalysisLevels(AnalysisFrame),
    CrossfadeTimer(ControllerTimerCommand),
    /// A list diff of the play queue. The diff keeps the order that the queue made.
    QueueDiff(QueueDiff),
}

/// Delegate that intercepts the user transport commands. Group playback uses it.
pub trait TransportDelegate: Send + Sync {
    fn play(&self);
    fn pause(&self);
    fn next(&self);
    fn previous(&self);
    fn seek(&self, position_ms: i64);
    fn play_index(&self, row: usize);
    fn stop(&self);
    fn play_songs(&self, songs: Vec<Song>, start_row: usize);
    fn set_shuffle(&self, shuffle: bool);
    fn set_repeat(&self, repeat: RepeatMode);
}

/// Extended deck control interface used by [`PlaybackController`].
///
/// It extends [`AudioPlayer`] with operations for mute and state inspection.
/// [`AudioPlayer`] has these methods: the live ReplayGain update (`set_gain`), the pitch correction (`set_pitch_correction`),
/// and the seekability check (`can_seek_to`).
pub trait DeckPlayer: AudioPlayer {
    fn set_muted(&self, muted: bool);
    fn audio_pts_ms(&self) -> Option<i64>;
    fn duration_ms(&self) -> Option<i64>;
    fn stream_info(&self) -> StreamInfo;
    fn playback_state(&self) -> PlaybackState;
    fn has_next(&self) -> bool;
    fn time_pos_ms(&self) -> Option<i64>;
}

#[derive(Debug, Default)]
struct AdapterState {
    playback_state: PlaybackState,
    muted: bool,
    volume: f32,
    has_next: bool,
    last_position_ms: Option<i64>,
    stream_info: StreamInfo,
    duration_ms: Option<i64>,
}

/// Adapter that exposes any [`AudioPlayer`] as a [`DeckPlayer`].
pub struct AudioPlayerDeck<P: AudioPlayer> {
    inner: P,
    state: Mutex<AdapterState>,
}

impl<P: AudioPlayer> AudioPlayerDeck<P> {
    /// Wrap an [`AudioPlayer`] implementation as a [`DeckPlayer`].
    pub fn new(inner: P) -> Self {
        Self {
            inner,
            state: Mutex::new(AdapterState {
                volume: 1.0,
                ..AdapterState::default()
            }),
        }
    }

    /// Return a reference to the wrapped player.
    pub fn inner(&self) -> &P {
        &self.inner
    }

    /// Update tracked playback state from an [`EngineState`] event.
    pub fn record_engine_state(&self, state: &EngineState, paused: bool) {
        let mut guard = self.state.lock().expect("deck state lock");
        guard.playback_state = match state {
            EngineState::Idle | EngineState::Ended => {
                if guard.playback_state == PlaybackState::Loading {
                    return;
                }
                PlaybackState::Stopped
            }
            EngineState::Error(_) => PlaybackState::Stopped,
            EngineState::Loading => PlaybackState::Loading,
            EngineState::Ready => {
                if paused {
                    PlaybackState::Paused
                } else {
                    PlaybackState::Playing
                }
            }
        };
    }

    /// Update the tracked duration from a duration event of the engine.
    pub fn record_duration(&self, duration_ms: Option<i64>) {
        self.state.lock().expect("deck state lock").duration_ms = duration_ms;
    }

    /// Update the tracked stream information from a stream information event of the engine.
    pub fn record_stream_info(&self, info: &StreamInfo) {
        self.state.lock().expect("deck state lock").stream_info = info.clone();
    }

    /// Update tracked position from a [`PositionSample`] event.
    pub fn record_position(&self, sample: PositionSample) {
        let mut guard = self.state.lock().expect("deck state lock");
        guard.last_position_ms = Some(sample.media_us / 1000);
    }
}

impl<P: AudioPlayer> AudioPlayer for AudioPlayerDeck<P> {
    fn capabilities(&self) -> PlayerCaps {
        self.inner.capabilities()
    }

    fn load(&self, req: LoadRequest) {
        {
            let mut guard = self.state.lock().expect("deck state lock");
            guard.playback_state = if req.url.is_empty() {
                PlaybackState::Stopped
            } else {
                PlaybackState::Loading
            };
            guard.has_next = req.next.is_some();
            guard.last_position_ms = Some(req.start_position_ms as i64);
            guard.stream_info = StreamInfo::default();
            guard.duration_ms = None;
        }
        self.inner.load(req);
    }

    fn set_paused(&self, paused: bool) {
        {
            let mut guard = self.state.lock().expect("deck state lock");
            if guard.playback_state == PlaybackState::Playing && paused {
                guard.playback_state = PlaybackState::Paused;
            } else if guard.playback_state == PlaybackState::Paused && !paused {
                guard.playback_state = PlaybackState::Playing;
            }
        }
        self.inner.set_paused(paused);
    }

    fn seek(&self, position_ms: u64) {
        {
            let mut guard = self.state.lock().expect("deck state lock");
            guard.last_position_ms = Some(position_ms as i64);
        }
        self.inner.seek(position_ms);
    }

    fn set_speed(&self, speed: f64) {
        self.inner.set_speed(speed);
    }

    fn set_volume(&self, volume: f32) {
        let effective = {
            let mut guard = self.state.lock().expect("deck state lock");
            guard.volume = volume;
            if guard.muted { 0.0 } else { volume }
        };
        self.inner.set_volume(effective);
    }

    fn set_equalizer(&self, eq: Option<EqSettings>) {
        self.inner.set_equalizer(eq);
    }

    fn set_gain(&self, gain_db: f64) {
        self.inner.set_gain(gain_db);
    }

    fn set_pitch_correction(&self, enabled: bool) {
        self.inner.set_pitch_correction(enabled);
    }

    fn can_seek_to(&self, position_ms: u64) -> bool {
        self.inner.can_seek_to(position_ms)
    }

    fn stop(&self) {
        {
            let mut guard = self.state.lock().expect("deck state lock");
            guard.playback_state = PlaybackState::Stopped;
            guard.has_next = false;
            guard.last_position_ms = None;
            guard.stream_info = StreamInfo::default();
            guard.duration_ms = None;
        }
        self.inner.set_paused(true);
        self.inner.stop();
    }

    fn set_next(&self, next: Option<NextTrack>) {
        self.state.lock().expect("deck state lock").has_next = next.is_some();
        self.inner.set_next(next);
    }

    fn set_analysis_enabled(&self, enabled: bool) {
        self.inner.set_analysis_enabled(enabled);
    }

    fn request_analysis(&self) {
        self.inner.request_analysis();
    }
}

impl<P: AudioPlayer> DeckPlayer for AudioPlayerDeck<P> {
    fn set_muted(&self, muted: bool) {
        let effective = {
            let mut guard = self.state.lock().expect("deck state lock");
            guard.muted = muted;
            if muted { 0.0 } else { guard.volume }
        };
        self.inner.set_volume(effective);
    }

    fn audio_pts_ms(&self) -> Option<i64> {
        let guard = self.state.lock().expect("deck state lock");
        guard.last_position_ms
    }

    fn duration_ms(&self) -> Option<i64> {
        self.state.lock().expect("deck state lock").duration_ms
    }

    fn stream_info(&self) -> StreamInfo {
        self.state
            .lock()
            .expect("deck state lock")
            .stream_info
            .clone()
    }

    fn playback_state(&self) -> PlaybackState {
        self.state.lock().expect("deck state lock").playback_state
    }

    fn has_next(&self) -> bool {
        self.state.lock().expect("deck state lock").has_next
    }

    fn time_pos_ms(&self) -> Option<i64> {
        self.state.lock().expect("deck state lock").last_position_ms
    }
}

/// Return the stream URL for a song. Return an empty string when no URL is available.
pub type StreamUrlProvider = Box<dyn Fn(&Song) -> String + Send + Sync>;
/// Return the local file path for a song. Return an empty string when no path is available.
pub type LocalFileProvider = Box<dyn Fn(&Song) -> String + Send + Sync>;
/// Return the offset stream URL that starts at `offset_seconds`. Return an empty string when no URL is available.
pub type SeekUrlProvider = Box<dyn Fn(&Song, i32) -> String + Send + Sync>;
/// Return the key of the audio cache for the plain stream of a song. Return an empty string when the player shall not cache the stream.
pub type CacheKeyProvider = Box<dyn Fn(&Song) -> String + Send + Sync>;
/// Monotonic clock. It returns milliseconds from a fixed origin.
pub type MonotonicClock = Arc<dyn Fn() -> i64 + Send + Sync>;

#[derive(Debug, Clone, Default)]
struct StreamStart {
    url: String,
    offset_ms: i64,
    local: bool,
    /// The key of the audio cache. It is empty for a local file and for a stream that starts at an offset.
    cache_key: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ContinuationKind {
    Stop,
    Again,
    Next,
}

#[derive(Debug, Clone, Copy)]
struct Continuation {
    kind: ContinuationKind,
    row: Option<usize>,
}

struct PrefetchTarget {
    song: Song,
    gain_db: f64,
    valid: bool,
}

impl Default for PrefetchTarget {
    fn default() -> Self {
        Self {
            song: Song::default(),
            gain_db: 0.0,
            valid: false,
        }
    }
}

/// Play the songs of a [`PlayQueue`]. It uses one or two audio decks.
pub struct PlaybackController {
    primary: Arc<dyn DeckPlayer>,
    secondary: Option<Arc<dyn DeckPlayer>>,
    active_deck: DeckId,
    outgoing_deck: Option<DeckId>,
    queue: PlayQueue,
    delegate: Option<Arc<dyn TransportDelegate>>,
    clock: MonotonicClock,

    external_sequencing: bool,
    upcoming: Option<Song>,
    followed_song_id: String,
    last_player_error: String,
    stream_url: Option<StreamUrlProvider>,
    local_file: Option<LocalFileProvider>,
    seek_url: Option<SeekUrlProvider>,
    cache_key: Option<CacheKeyProvider>,

    active: bool,
    want_playing: bool,
    position_ms: i64,
    duration_ms: i64,
    pending_seek_ms: i64,
    /// Logical position of the last seek. The engine has not confirmed this seek yet.
    /// Engine samples before this position are stale. They do not move the position.
    seek_target_ms: Option<i64>,
    loaded_local: bool,
    offset_ms: i64,
    consecutive_errors: usize,
    repeats_done: i32,
    waiting_for_songs: bool,
    volume: i32,
    volume_scale: f64,
    muted: bool,

    crossfade_seconds: i32,
    crossfading: bool,
    crossfade_duration_ms: i64,
    crossfade_elapsed_ms: i64,
    crossfade_last_tick_ms: i64,

    speed: f64,
    pitch_correction: bool,
    sync_speed: f64,
    engine_speed: f64,
    engine_pitch_correction: bool,

    equalizer: Option<EqSettings>,
    analysis_enabled: bool,
    has_next: bool,
    was_loading: bool,
    replay_gain: ReplayGainSettings,
    prefetched_song_id: String,
    /// The songs whose fill of the core ended. A song that waits for a fill is armed after the fill ends.
    settled_bare: HashSet<String>,
    /// The songs that the core fills after a queue change. A song that the rule accepts waits for its fill.
    fill_rule: fn(&Song) -> bool,
    prefetched_gain_db: f64,
    prefetched_local: bool,
    prefetch_locked: bool,
    following_player: bool,

    next_token: u64,
    token_songs: HashMap<u64, String>,
    /// True for each deck. The value is true while a non-empty load is sent and `EngineState::Ready` has not arrived.
    deck_awaiting_ready: [bool; 2],
    /// Next-track tokens that are armed on each deck since its latest load. Stale `TrackChanged` events from earlier loads are dropped.
    deck_next_tokens: [HashSet<u64>; 2],
    events: Vec<ControllerEvent>,
}

impl PlaybackController {
    /// Playback time threshold of a song. Above this time, `previous()` restarts the current song.
    pub const RESTART_THRESHOLD_MS: i64 = 3000;
    /// Maximum crossfade duration in seconds.
    pub const MAX_CROSSFADE_SECONDS: i32 = 12;
    /// Volume change for each user command, in percent.
    pub const VOLUME_STEP: i32 = 5;
    /// Minimum playback speed.
    pub const MIN_SPEED: f64 = 0.25;
    /// Maximum playback speed.
    pub const MAX_SPEED: f64 = 4.0;
    /// Speed change for each user command.
    pub const SPEED_STEP: f64 = 0.05;

    /// Create a controller with a [`DeckPlayer`] and the system monotonic clock.
    pub fn new(primary: Arc<dyn DeckPlayer>, queue: PlayQueue) -> Self {
        let origin = Instant::now();
        let clock: MonotonicClock = Arc::new(move || origin.elapsed().as_millis() as i64);
        Self::with_clock(primary, queue, clock)
    }

    /// Create a controller from any [`AudioPlayer`] wrapped in [`AudioPlayerDeck`].
    pub fn from_audio_player<P: AudioPlayer + 'static>(player: P, queue: PlayQueue) -> Self {
        Self::new(Arc::new(AudioPlayerDeck::new(player)), queue)
    }

    /// Create a controller with an explicit monotonic clock for deterministic tests.
    pub fn with_clock(
        primary: Arc<dyn DeckPlayer>,
        mut queue: PlayQueue,
        clock: MonotonicClock,
    ) -> Self {
        let _ = queue.take_events();
        let duration_ms = queue.current_song().map_or(0, |song| song.duration_ms);
        primary.set_volume(1.0);
        let mut controller = Self {
            primary,
            secondary: None,
            active_deck: DeckId::Primary,
            outgoing_deck: None,
            queue,
            delegate: None,
            clock,
            external_sequencing: false,
            upcoming: None,
            followed_song_id: String::new(),
            last_player_error: String::new(),
            stream_url: None,
            local_file: None,
            seek_url: None,
            cache_key: None,
            active: false,
            want_playing: false,
            position_ms: 0,
            duration_ms,
            pending_seek_ms: 0,
            seek_target_ms: None,
            loaded_local: false,
            offset_ms: 0,
            consecutive_errors: 0,
            repeats_done: 0,
            waiting_for_songs: false,
            volume: 100,
            volume_scale: 1.0,
            muted: false,
            crossfade_seconds: 0,
            crossfading: false,
            crossfade_duration_ms: 0,
            crossfade_elapsed_ms: 0,
            crossfade_last_tick_ms: 0,
            speed: 1.0,
            pitch_correction: true,
            sync_speed: 1.0,
            engine_speed: 1.0,
            engine_pitch_correction: true,
            equalizer: None,
            analysis_enabled: false,
            has_next: false,
            was_loading: false,
            replay_gain: ReplayGainSettings::default(),
            prefetched_song_id: String::new(),
            settled_bare: HashSet::new(),
            fill_rule: Self::fills_nothing,
            prefetched_gain_db: 0.0,
            prefetched_local: false,
            prefetch_locked: false,
            following_player: false,
            next_token: 1,
            token_songs: HashMap::new(),
            deck_awaiting_ready: [false, false],
            deck_next_tokens: [HashSet::new(), HashSet::new()],
            events: Vec::new(),
        };
        controller.update_has_next();
        controller
    }

    /// Take all events that the controller emitted since the last call.
    pub fn take_events(&mut self) -> Vec<ControllerEvent> {
        std::mem::take(&mut self.events)
    }

    /// Return a read-only reference to the play queue.
    pub fn queue(&self) -> &PlayQueue {
        &self.queue
    }

    /// Mutate the play queue and process all resulting queue events.
    pub fn mutate_queue<R>(&mut self, f: impl FnOnce(&mut PlayQueue) -> R) -> R {
        let result = f(&mut self.queue);
        self.process_queue_events();
        result
    }

    /// Return the id of the active deck.
    pub fn active_deck_id(&self) -> DeckId {
        self.active_deck
    }

    /// Return a reference to the active deck.
    pub fn active_deck(&self) -> &dyn DeckPlayer {
        self.deck(self.active_deck)
    }

    /// Return a reference to the given deck, when the deck exists.
    pub fn deck_ref(&self, id: DeckId) -> Option<&dyn DeckPlayer> {
        match id {
            DeckId::Primary => Some(self.primary.as_ref()),
            DeckId::Secondary => self.secondary.as_deref(),
        }
    }

    fn deck_slot(id: DeckId) -> usize {
        match id {
            DeckId::Primary => 0,
            DeckId::Secondary => 1,
        }
    }

    fn deck(&self, id: DeckId) -> &dyn DeckPlayer {
        match id {
            DeckId::Primary => self.primary.as_ref(),
            DeckId::Secondary => self.secondary.as_deref().unwrap_or(self.primary.as_ref()),
        }
    }

    fn standby_deck_id(&self) -> Option<DeckId> {
        self.secondary.as_ref().map(|_| match self.active_deck {
            DeckId::Primary => DeckId::Secondary,
            DeckId::Secondary => DeckId::Primary,
        })
    }

    /// Install or remove the standby deck used for crossfading.
    pub fn set_secondary_player(&mut self, secondary: Option<Arc<dyn DeckPlayer>>) {
        if self.crossfading {
            self.end_crossfade();
        }
        if self.secondary.is_some() && self.active_deck == DeckId::Secondary {
            self.halt();
            self.active_deck = DeckId::Primary;
            self.apply_analysis();
            self.events
                .push(ControllerEvent::ActivePlayerChanged(self.active_deck));
            self.events.push(ControllerEvent::StreamInfoChanged(
                self.primary.stream_info(),
            ));
        }
        self.secondary = secondary;
        if let Some(sec) = self.secondary.as_ref() {
            sec.set_volume(0.0);
            sec.set_muted(self.muted);
            sec.set_speed(self.engine_speed);
            sec.set_pitch_correction(self.engine_pitch_correction);
            if sec.capabilities().equalizer {
                sec.set_equalizer(self.equalizer);
            }
        }
        self.update_prefetch();
    }

    pub fn crossfade_seconds(&self) -> i32 {
        self.crossfade_seconds
    }

    /// Set crossfade duration in seconds, clamped to `[0, MAX_CROSSFADE_SECONDS]`.
    pub fn set_crossfade_seconds(&mut self, seconds: i32) {
        let clamped = seconds.clamp(0, Self::MAX_CROSSFADE_SECONDS);
        if clamped == self.crossfade_seconds {
            return;
        }
        self.crossfade_seconds = clamped;
        self.events
            .push(ControllerEvent::CrossfadeSecondsChanged(clamped));
        if self.crossfade_seconds == 0 && self.crossfading {
            self.end_crossfade();
        }
        self.update_prefetch();
        if self.crossfade_seconds > 0
            && self.active
            && self.want_playing
            && !self.crossfading
            && self.pending_seek_ms == 0
        {
            let pos = self.active_deck().time_pos_ms();
            let position_ms = pos.map_or(self.position_ms, |p| self.offset_ms + p);
            self.maybe_start_crossfade(position_ms);
        }
    }

    pub fn volume_scale(&self) -> f64 {
        self.volume_scale
    }

    /// Scale the output volume of both decks to a value in `[0.0, 1.0]`. The user volume does not change.
    pub fn set_volume_scale(&mut self, factor: f64) {
        let clamped = if factor.is_nan() {
            1.0
        } else {
            factor.clamp(0.0, 1.0)
        };
        if clamped == self.volume_scale {
            return;
        }
        self.volume_scale = clamped;
        self.apply_volumes();
    }

    pub fn set_stream_url_provider(&mut self, provider: Option<StreamUrlProvider>) {
        self.stream_url = provider;
    }

    pub fn set_local_file_provider(&mut self, provider: Option<LocalFileProvider>) {
        self.local_file = provider;
    }

    pub fn set_seek_url_provider(&mut self, provider: Option<SeekUrlProvider>) {
        self.seek_url = provider;
    }

    pub fn set_cache_key_provider(&mut self, provider: Option<CacheKeyProvider>) {
        self.cache_key = provider;
    }

    /// Ask the providers for the next track address again.
    pub fn refresh_next(&mut self) {
        self.forget_prefetch();
        self.update_prefetch();
    }

    /// Update the ReplayGain settings. Apply them at once to the playing song and the next songs.
    pub fn set_replay_gain(&mut self, settings: ReplayGainSettings) {
        let clamped = settings.clamped();
        if clamped != self.replay_gain {
            self.replay_gain = clamped;
            self.update_prefetch();
        }
    }

    pub fn replay_gain(&self) -> &ReplayGainSettings {
        &self.replay_gain
    }

    /// Apply equalizer settings to decks that advertise equalizer support.
    pub fn set_equalizer(&mut self, settings: Option<EqSettings>) {
        self.equalizer = settings;
        if self.primary.capabilities().equalizer {
            self.primary.set_equalizer(settings);
        }
        if let Some(sec) = self.secondary.as_ref()
            && sec.capabilities().equalizer
        {
            sec.set_equalizer(settings);
        }
    }

    pub fn equalizer(&self) -> Option<EqSettings> {
        self.equalizer
    }

    /// Turn the measurement of the audio levels on or off, on the active deck. The standby deck stays off.
    /// The levels come with [`ControllerEvent::AnalysisLevels`], after [`Self::request_analysis`].
    pub fn set_analysis_enabled(&mut self, enabled: bool) {
        self.analysis_enabled = enabled;
        self.apply_analysis();
    }

    /// Ask the active deck for the newest levels.
    pub fn request_analysis(&self) {
        self.active_deck().request_analysis();
    }

    /// Give the measurement to the active deck. Take it from the other deck.
    fn apply_analysis(&self) {
        let (active, standby) = (self.active_deck, self.standby_deck_id());
        self.deck(active)
            .set_analysis_enabled(self.analysis_enabled);
        if let Some(standby) = standby {
            self.deck(standby).set_analysis_enabled(false);
        }
    }

    pub fn is_playing(&self) -> bool {
        self.active && self.want_playing
    }

    pub fn is_loading(&self) -> bool {
        self.active && self.active_deck().playback_state() == PlaybackState::Loading
    }

    pub fn has_song(&self) -> bool {
        self.queue.current_index().is_some()
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn has_next(&self) -> bool {
        self.has_next
    }

    pub fn current_song(&self) -> Option<&Song> {
        self.queue.current_song()
    }

    pub fn stream_info(&self) -> StreamInfo {
        self.active_deck().stream_info()
    }

    pub fn position_ms(&self) -> i64 {
        self.position_ms
    }

    pub fn duration_ms(&self) -> i64 {
        self.duration_ms
    }

    pub fn volume(&self) -> i32 {
        self.volume
    }

    pub fn set_volume(&mut self, percent: i32) {
        let clamped = percent.clamp(0, 100);
        if clamped != self.volume {
            self.volume = clamped;
            self.apply_volumes();
            self.events.push(ControllerEvent::VolumeChanged(clamped));
        }
    }

    pub fn is_muted(&self) -> bool {
        self.muted
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        self.primary.set_muted(muted);
        if let Some(sec) = self.secondary.as_ref() {
            sec.set_muted(muted);
        }
    }

    pub fn step_volume(&mut self, steps: i32) {
        self.set_volume(self.volume + steps * Self::VOLUME_STEP);
    }

    pub fn set_transport_delegate(&mut self, delegate: Option<Arc<dyn TransportDelegate>>) {
        self.delegate = delegate;
    }

    pub fn has_transport_delegate(&self) -> bool {
        self.delegate.is_some()
    }

    pub fn external_sequencing(&self) -> bool {
        self.external_sequencing
    }

    pub fn set_external_sequencing(&mut self, enabled: bool) {
        if enabled == self.external_sequencing {
            return;
        }
        if enabled && self.crossfading {
            self.end_crossfade();
        }
        self.external_sequencing = enabled;
        self.sync_speed = 1.0;
        self.apply_engine_speed();
        self.events
            .push(ControllerEvent::SpeedLockedChanged(enabled));
        self.upcoming = None;
        self.followed_song_id.clear();
        if self.active && self.active_deck().has_next() {
            self.active_deck().set_next(None);
        }
        self.forget_prefetch();
        self.update_prefetch();
    }

    pub fn set_upcoming(&mut self, song: Option<Song>) {
        if !self.external_sequencing {
            return;
        }
        self.upcoming = song;
        self.update_prefetch();
    }

    pub fn play(&mut self) {
        if let Some(delegate) = self.delegate.as_ref() {
            delegate.play();
        } else {
            self.local_play();
        }
    }

    pub fn pause(&mut self) {
        if let Some(delegate) = self.delegate.as_ref() {
            delegate.pause();
        } else {
            self.local_pause();
        }
    }

    pub fn toggle_play_pause(&mut self) {
        if self.is_playing() {
            self.pause();
        } else {
            self.play();
        }
    }

    pub fn stop(&mut self) {
        if let Some(delegate) = self.delegate.as_ref() {
            delegate.stop();
        } else {
            self.local_stop();
        }
    }

    pub fn next(&mut self) {
        if let Some(delegate) = self.delegate.as_ref() {
            delegate.next();
        } else {
            self.local_next();
        }
    }

    pub fn previous(&mut self) {
        if let Some(delegate) = self.delegate.as_ref() {
            delegate.previous();
        } else {
            self.local_previous();
        }
    }

    pub fn seek(&mut self, position_ms: i64) {
        if let Some(delegate) = self.delegate.as_ref() {
            delegate.seek(position_ms);
        } else {
            self.local_seek(position_ms);
        }
    }

    pub fn play_index(&mut self, row: usize) {
        if let Some(delegate) = self.delegate.as_ref() {
            delegate.play_index(row);
        } else {
            self.local_play_index(row);
        }
    }

    pub fn play_songs(&mut self, songs: Vec<Song>, start_row: usize) {
        if let Some(delegate) = self.delegate.as_ref() {
            delegate.play_songs(songs, start_row);
        } else {
            self.local_play_songs(songs, start_row);
        }
    }

    /// Turn the shuffle mode on, replace the queue with the songs, and play a random song of them.
    /// The play order is built after the shuffle mode is on, so the random song is the first song of the order.
    pub fn play_songs_shuffled(&mut self, songs: Vec<Song>) {
        self.set_shuffle(true);
        let start_row = self.queue.random_row(songs.len());
        self.play_songs(songs, start_row);
    }

    pub fn set_shuffle(&mut self, shuffle: bool) {
        if let Some(delegate) = self.delegate.as_ref() {
            delegate.set_shuffle(shuffle);
        } else {
            self.queue.set_shuffle(shuffle);
            self.process_queue_events();
        }
    }

    pub fn set_repeat(&mut self, repeat: RepeatMode) {
        if let Some(delegate) = self.delegate.as_ref() {
            delegate.set_repeat(repeat);
        } else {
            self.queue.set_repeat(repeat);
            self.process_queue_events();
        }
    }

    pub fn local_play(&mut self) {
        if self.active {
            self.set_want_playing(true);
            self.active_deck().set_paused(false);
            if self.crossfading {
                if let Some(outgoing) = self.outgoing_deck {
                    self.deck(outgoing).set_paused(false);
                }
                self.crossfade_last_tick_ms = (self.clock)();
                self.events.push(ControllerEvent::CrossfadeTimer(
                    ControllerTimerCommand::Start {
                        interval_ms: CROSSFADE_STEP_MS,
                        single_shot: false,
                    },
                ));
            }
            return;
        }
        if !self.has_song() {
            return;
        }
        self.set_want_playing(true);
        self.load_current();
    }

    pub fn local_pause(&mut self) {
        if self.active {
            self.set_want_playing(false);
            self.active_deck().set_paused(true);
            if self.crossfading {
                let now = (self.clock)();
                self.crossfade_elapsed_ms += (now - self.crossfade_last_tick_ms).max(0);
                self.events.push(ControllerEvent::CrossfadeTimer(
                    ControllerTimerCommand::Stop,
                ));
                if let Some(outgoing) = self.outgoing_deck {
                    self.deck(outgoing).set_paused(true);
                }
            }
        }
    }

    pub fn local_stop(&mut self) {
        self.halt();
    }

    pub fn local_next(&mut self) {
        self.step(true);
    }

    pub fn local_previous(&mut self) {
        if !self.has_song() {
            return;
        }
        if self.position_ms > Self::RESTART_THRESHOLD_MS || self.queue.previous_index().is_none() {
            self.local_seek(0);
            return;
        }
        self.step(false);
    }

    pub fn local_seek(&mut self, position_ms: i64) {
        if !self.has_song() {
            return;
        }
        if self.crossfading {
            self.end_crossfade();
        }
        let clamped = if self.duration_ms > 0 {
            position_ms.clamp(0, self.duration_ms)
        } else {
            position_ms.max(0)
        };
        let state = self.active_deck().playback_state();
        self.seek_target_ms = Some(clamped);
        self.pending_seek_ms = clamped;
        if self.active && (state == PlaybackState::Playing || state == PlaybackState::Paused) {
            self.apply_pending_seek();
        }
        self.set_position(clamped);
        self.events.push(ControllerEvent::Seeked(clamped));
    }

    pub fn local_play_index(&mut self, row: usize) {
        if row >= self.queue.count() {
            return;
        }
        if self.crossfading {
            self.end_crossfade();
        }
        self.followed_song_id.clear();
        self.pending_seek_ms = 0;
        self.seek_target_ms = None;
        self.repeats_done = 0;
        self.set_want_playing(true);
        if Some(row) == self.queue.current_index() {
            self.load_current();
            return;
        }
        self.set_active(true);
        let was_locked = self.prefetch_locked;
        self.prefetch_locked = true;
        self.queue.set_current_index(row);
        self.process_queue_events();
        self.prefetch_locked = was_locked;
    }

    pub fn local_play_songs(&mut self, songs: Vec<Song>, start_row: usize) {
        if songs.is_empty() {
            return;
        }
        if self.crossfading {
            self.end_crossfade();
        }
        self.followed_song_id.clear();
        self.pending_seek_ms = 0;
        self.seek_target_ms = None;
        self.set_want_playing(true);
        self.set_active(true);
        let was_locked = self.prefetch_locked;
        self.prefetch_locked = true;
        self.replace_queue(songs, start_row);
        self.process_queue_events();
        self.prefetch_locked = was_locked;
    }

    pub fn local_load_paused(&mut self) {
        if !self.has_song() {
            return;
        }
        self.set_want_playing(false);
        self.load_current();
    }

    pub fn speed(&self) -> f64 {
        self.speed
    }

    pub fn set_speed(&mut self, speed: f64) {
        if self.external_sequencing || speed.is_nan() {
            return;
        }
        let rounded = (speed.clamp(Self::MIN_SPEED, Self::MAX_SPEED) * 100.0).round() / 100.0;
        if rounded == self.speed {
            return;
        }
        self.speed = rounded;
        self.apply_engine_speed();
        self.events.push(ControllerEvent::SpeedChanged(rounded));
    }

    pub fn step_speed(&mut self, steps: i32) {
        self.set_speed(self.speed + f64::from(steps) * Self::SPEED_STEP);
    }

    pub fn pitch_correction(&self) -> bool {
        self.pitch_correction
    }

    pub fn set_pitch_correction(&mut self, enabled: bool) {
        if self.external_sequencing || enabled == self.pitch_correction {
            return;
        }
        self.pitch_correction = enabled;
        self.apply_engine_speed();
        self.events
            .push(ControllerEvent::PitchCorrectionChanged(enabled));
    }

    pub fn speed_locked(&self) -> bool {
        self.external_sequencing
    }

    pub fn engine_speed(&self) -> f64 {
        self.engine_speed
    }

    pub fn set_sync_speed(&mut self, speed: f64) {
        if !self.external_sequencing || speed.is_nan() {
            return;
        }
        self.sync_speed = speed;
        self.apply_engine_speed();
    }

    /// Return the audio presentation timestamp, in seconds. The stream offset is added.
    pub fn audio_pts(&self) -> Option<f64> {
        self.active_deck()
            .audio_pts_ms()
            .map(|ms| (ms + self.offset_ms) as f64 / 1000.0)
    }

    /// Return `true` when the active deck can seek directly to `position_ms`.
    pub fn can_seek_to(&self, position_ms: i64) -> bool {
        let local_ms = (position_ms - self.offset_ms).max(0) as u64;
        self.active_deck().can_seek_to(local_ms)
    }

    /// Return the start offset in milliseconds for a reload seek. Return `None` when no offset is needed or none is available.
    pub fn reload_start_ms(&self, position_ms: i64) -> Option<i64> {
        if position_ms <= 0
            || self.stream_url.is_none()
            || self.seek_url.is_none()
            || !self.has_song()
            || self.can_seek_to(position_ms)
        {
            return None;
        }
        let start_ms = (position_ms + 999) / 1000 * 1000;
        let song = self.queue.current_song()?;
        let seek_provider = self.seek_url.as_ref()?;
        if seek_provider(song, (start_ms / 1000) as i32).is_empty() {
            return None;
        }
        Some(start_ms)
    }

    /// Supply additional songs after [`ControllerEvent::MoreSongsNeeded`].
    pub fn continue_with(&mut self, songs: Vec<Song>) {
        if !self.waiting_for_songs {
            return;
        }
        self.waiting_for_songs = false;
        if songs.is_empty() {
            self.halt();
            return;
        }
        self.queue.append(songs);
        self.process_queue_events();
        if self.queue.next_index().is_none() {
            self.halt();
            return;
        }
        self.step(true);
    }

    /// Replace the queue. Restore the current song and position. Do not start playback.
    pub fn restore(&mut self, songs: Vec<Song>, current_row: usize, position_ms: i64) {
        self.halt();
        self.replace_queue(songs, current_row);
        self.process_queue_events();
        self.pending_seek_ms = if self.has_song() {
            position_ms.max(0)
        } else {
            0
        };
        // The restored position is a seek. The samples of the file before it are stale.
        self.seek_target_ms = self.has_song().then_some(self.pending_seek_ms);
        self.set_position(self.pending_seek_ms);
    }

    /// Advance the crossfade volume ramp on each timer tick.
    pub fn on_crossfade_tick(&mut self) {
        if !self.crossfading {
            self.events.push(ControllerEvent::CrossfadeTimer(
                ControllerTimerCommand::Stop,
            ));
            return;
        }
        if !self.is_playing() {
            return;
        }
        let now = (self.clock)();
        self.crossfade_elapsed_ms += (now - self.crossfade_last_tick_ms).max(0);
        self.crossfade_last_tick_ms = now;
        if self.crossfade_elapsed_ms >= self.crossfade_duration_ms {
            self.end_crossfade();
            self.update_prefetch();
            return;
        }
        self.apply_volumes();
    }

    /// Handle an [`EngineEvent`]. The deck pushes it through [`flutterplay_platform::PlayerEvents`].
    pub fn on_engine_event(&mut self, deck: DeckId, event: EngineEvent) {
        match event {
            EngineEvent::Position(sample) => {
                self.on_position_ms(deck, sample.media_us / 1000);
            }
            EngineEvent::State(state) => match state {
                EngineState::Idle | EngineState::Loading => {
                    self.on_state_changed(deck);
                }
                EngineState::Ready => {
                    self.deck_awaiting_ready[Self::deck_slot(deck)] = false;
                    let was_loading = self.was_loading;
                    self.on_state_changed(deck);
                    if deck == self.active_deck {
                        // The file is loaded once for each load. The playback restarts after the load and after each seek.
                        // The sync of the group waits for the restart.
                        // The restart of the load does not confirm a seek. The seek that the load starts confirms later.
                        if was_loading {
                            self.on_file_loaded(deck);
                        } else {
                            self.seek_target_ms = None;
                        }
                        self.on_playback_restarted(deck);
                    }
                }
                EngineState::Ended => {
                    if self.deck_awaiting_ready[Self::deck_slot(deck)] {
                        return;
                    }
                    self.on_state_changed(deck);
                    self.on_file_ended(deck, EndReason::EndOfFile, false, "");
                }
                EngineState::Error(message) => {
                    self.deck_awaiting_ready[Self::deck_slot(deck)] = false;
                    self.on_state_changed(deck);
                    self.on_error(deck, &message);
                    self.on_file_ended(deck, EndReason::Error, false, "");
                }
            },
            EngineEvent::TrackChanged(token) => {
                let slot = Self::deck_slot(deck);
                if !self.deck_next_tokens[slot].contains(&token) {
                    return;
                }
                self.deck_next_tokens[slot].clear();
                let next_id = self.token_songs.get(&token).cloned().unwrap_or_default();
                self.on_file_ended(deck, EndReason::EndOfFile, true, &next_id);
            }
            EngineEvent::Levels(frame) => {
                if deck == self.active_deck {
                    self.events.push(ControllerEvent::AnalysisLevels(frame));
                }
            }
            EngineEvent::Duration(duration_ms) => self.on_duration_ms(deck, duration_ms),
            EngineEvent::StreamInfo(info) => self.on_stream_info(deck, info),
        }
    }

    pub fn on_file_loaded(&mut self, deck: DeckId) {
        if deck != self.active_deck {
            return;
        }
        self.consecutive_errors = 0;
        if self.pending_seek_ms > 0 {
            self.apply_pending_seek();
        }
        self.update_loading();
        self.events.push(ControllerEvent::FileLoaded);
    }

    pub fn on_playback_restarted(&mut self, deck: DeckId) {
        if deck == self.active_deck {
            self.events.push(ControllerEvent::PlaybackRestarted);
        }
    }

    pub fn on_file_ended(
        &mut self,
        deck: DeckId,
        reason: EndReason,
        continues: bool,
        next_id: &str,
    ) {
        if Some(deck) == self.outgoing_deck && self.crossfading {
            if reason != EndReason::Stopped {
                self.outgoing_deck = None;
            }
            return;
        }
        if deck != self.active_deck || !self.active || reason == EndReason::Stopped {
            return;
        }
        if self.crossfading {
            self.end_crossfade();
        }
        let was_locked = self.prefetch_locked;
        self.prefetch_locked = true;
        if self.external_sequencing {
            self.process_external_end(reason, continues, next_id);
        } else {
            self.process_song_end(reason, continues, next_id);
        }
        self.prefetch_locked = was_locked;
        self.update_prefetch();
    }

    pub fn on_error(&mut self, deck: DeckId, message: &str) {
        if deck != self.active_deck {
            return;
        }
        let redacted = redact_url_queries(message);
        self.last_player_error = redacted.clone();
        self.events.push(ControllerEvent::ErrorOccurred(redacted));
    }

    pub fn on_state_changed(&mut self, deck: DeckId) {
        if deck == self.active_deck {
            self.update_loading();
        }
    }

    pub fn on_position_ms(&mut self, deck: DeckId, position_ms: i64) {
        if deck != self.active_deck || !self.active {
            return;
        }
        let logical_ms = self.offset_ms + position_ms;
        if let Some(target_ms) = self.seek_target_ms {
            if logical_ms < target_ms {
                // A sample from before the seek. The engine has not moved yet.
                return;
            }
            self.seek_target_ms = None;
        }
        if logical_ms < self.position_ms || logical_ms - self.position_ms >= POSITION_STEP_MS {
            self.set_position(logical_ms);
        }
        self.maybe_start_crossfade(logical_ms);
    }

    pub fn on_duration_ms(&mut self, deck: DeckId, duration_ms: Option<i64>) {
        if deck != self.active_deck || !self.active {
            return;
        }
        let server_ms = self.queue.current_song().map_or(0, |song| song.duration_ms);
        // A stream that starts at an offset still reports the length of the whole song.
        let new_duration = if server_ms > 0 {
            server_ms
        } else {
            duration_ms.unwrap_or(server_ms)
        };
        if new_duration != self.duration_ms {
            self.duration_ms = new_duration;
            self.events
                .push(ControllerEvent::DurationChanged(new_duration));
            self.update_prefetch();
        }
    }

    pub fn on_stream_info(&mut self, deck: DeckId, info: StreamInfo) {
        if deck == self.active_deck {
            self.events.push(ControllerEvent::StreamInfoChanged(info));
        }
    }

    /// Process the pending events of the owned [`PlayQueue`].
    pub fn process_queue_events(&mut self) {
        let events = self.queue.take_events();
        if events.is_empty() {
            return;
        }
        let mut repeat_changed = false;
        let mut current_song_changed = false;
        let mut current_data_changed = false;
        let mut update_next = false;
        let mut update_prefetch_only = false;

        for event in events {
            match event {
                QueueEvent::RepeatChanged(_) => {
                    repeat_changed = true;
                    update_next = true;
                }
                QueueEvent::CurrentSongChanged => {
                    current_song_changed = true;
                }
                QueueEvent::CurrentSongDataChanged => {
                    current_data_changed = true;
                }
                QueueEvent::ContentChanged
                | QueueEvent::ShuffleChanged(_)
                | QueueEvent::CurrentIndexChanged(_)
                | QueueEvent::PlayableChanged => {
                    update_next = true;
                }
                QueueEvent::ModesChanged(_) => {
                    update_prefetch_only = true;
                }
                QueueEvent::Diff(diff) => {
                    if matches!(diff, QueueDiff::EntryChanged { .. }) {
                        update_prefetch_only = true;
                    }
                    self.events.push(ControllerEvent::QueueDiff(diff));
                }
                QueueEvent::CountChanged(_) => {}
            }
        }

        if repeat_changed {
            self.repeats_done = 0;
        }
        if current_data_changed {
            self.events.push(ControllerEvent::CurrentSongInfoChanged);
        }
        if current_song_changed {
            self.handle_queue_song_changed();
        }
        if update_next {
            self.update_has_next();
        }
        if update_next || update_prefetch_only {
            self.update_prefetch();
        }
    }

    fn alloc_token(&mut self, song_id: &str) -> u64 {
        let token = self.next_token;
        self.next_token += 1;
        if self.token_songs.len() > 256 {
            let cutoff = token.saturating_sub(64);
            self.token_songs.retain(|&key, _| key >= cutoff);
        }
        self.token_songs.insert(token, song_id.to_owned());
        token
    }

    fn update_loading(&mut self) {
        let loading = self.is_loading();
        if loading != self.was_loading {
            self.was_loading = loading;
            self.events.push(ControllerEvent::LoadingChanged(loading));
        }
    }

    fn apply_volumes(&mut self) {
        let base_volume = f64::from(self.volume) * self.volume_scale;
        if self.crossfading {
            let progress = (self.crossfade_elapsed_ms as f64
                / self.crossfade_duration_ms.max(1) as f64)
                .clamp(0.0, 1.0);
            let outgoing_factor = (progress * FRAC_PI_2).cos();
            let incoming_factor = (progress * FRAC_PI_2).sin();
            if let Some(outgoing) = self.outgoing_deck {
                self.deck(outgoing)
                    .set_volume((base_volume * outgoing_factor / 100.0) as f32);
            }
            self.active_deck()
                .set_volume((base_volume * incoming_factor / 100.0) as f32);
            return;
        }
        self.active_deck().set_volume((base_volume / 100.0) as f32);
        if let Some(standby) = self.standby_deck_id() {
            self.deck(standby).set_volume(0.0);
        }
    }

    fn apply_engine_speed(&mut self) {
        let speed = if self.external_sequencing {
            self.sync_speed
        } else {
            self.speed
        };
        let pitch_correction = self.external_sequencing || self.pitch_correction;
        if pitch_correction != self.engine_pitch_correction {
            self.engine_pitch_correction = pitch_correction;
            self.primary.set_pitch_correction(pitch_correction);
            if let Some(sec) = self.secondary.as_ref() {
                sec.set_pitch_correction(pitch_correction);
            }
        }
        if speed != self.engine_speed {
            self.engine_speed = speed;
            self.primary.set_speed(speed);
            if let Some(sec) = self.secondary.as_ref() {
                sec.set_speed(speed);
            }
            self.events.push(ControllerEvent::EngineSpeedChanged(speed));
        }
    }

    fn local_file_for(&self, song: &Song) -> String {
        if self.external_sequencing || song.id.is_empty() {
            return String::new();
        }
        self.local_file
            .as_ref()
            .map_or_else(String::new, |provider| provider(song))
    }

    /// The key of the audio cache for the plain stream of a song. The key is empty when no provider is set.
    fn cache_key_for(&self, song: &Song) -> String {
        self.cache_key
            .as_ref()
            .map_or_else(String::new, |provider| provider(song))
    }

    fn plays_album_in_order(&self, row: usize) -> bool {
        let Some(song) = self.queue.song_at(row) else {
            return false;
        };
        if self.queue.shuffle() || song.album_id.is_empty() {
            return false;
        }
        let prev_matches = row
            .checked_sub(1)
            .and_then(|prev| self.queue.song_at(prev))
            .is_some_and(|prev| prev.album_id == song.album_id);
        let next_matches = self
            .queue
            .song_at(row + 1)
            .is_some_and(|next| next.album_id == song.album_id);
        prev_matches || next_matches
    }

    fn gain_for_row(&self, row: usize) -> f64 {
        let Some(song) = self.queue.song_at(row) else {
            return 0.0;
        };
        self.gain_for_song(song, self.plays_album_in_order(row))
    }

    fn gain_for_song(&self, song: &Song, album_in_order: bool) -> f64 {
        self.replay_gain.gain_db(song, album_in_order)
    }

    fn set_position(&mut self, position_ms: i64) {
        if self.position_ms != position_ms {
            self.position_ms = position_ms;
            self.events
                .push(ControllerEvent::PositionChanged(position_ms));
        }
    }

    fn set_active(&mut self, active: bool) {
        if self.active != active {
            let was_playing = self.is_playing();
            self.active = active;
            let now_playing = self.is_playing();
            if was_playing != now_playing {
                self.events
                    .push(ControllerEvent::PlayingChanged(now_playing));
            }
        }
    }

    fn set_want_playing(&mut self, want_playing: bool) {
        if self.want_playing != want_playing {
            let was_playing = self.is_playing();
            self.want_playing = want_playing;
            let now_playing = self.is_playing();
            if was_playing != now_playing {
                self.events
                    .push(ControllerEvent::PlayingChanged(now_playing));
            }
        }
    }

    fn update_has_next(&mut self) {
        let has_next = self.queue.next_index().is_some();
        if has_next != self.has_next {
            self.has_next = has_next;
            self.events.push(ControllerEvent::HasNextChanged(has_next));
        }
    }

    fn stream_start_at(&self, song: &Song, start_ms: i64) -> StreamStart {
        if song.id.is_empty() {
            return StreamStart::default();
        }
        let file = self.local_file_for(song);
        if !file.is_empty() {
            return StreamStart {
                url: file,
                offset_ms: 0,
                local: true,
                cache_key: String::new(),
            };
        }
        let Some(stream_provider) = self.stream_url.as_ref() else {
            return StreamStart::default();
        };
        let seconds = (start_ms / 1000) as i32;
        if seconds > 0
            && let Some(seek_provider) = self.seek_url.as_ref()
        {
            let url = seek_provider(song, seconds);
            if !url.is_empty() {
                return StreamStart {
                    url,
                    offset_ms: i64::from(seconds) * 1000,
                    local: false,
                    cache_key: String::new(),
                };
            }
        }
        StreamStart {
            url: stream_provider(song),
            offset_ms: 0,
            local: false,
            cache_key: self.cache_key_for(song),
        }
    }

    fn load_stream(&mut self, start: &StreamStart) {
        self.offset_ms = start.offset_ms;
        self.loaded_local = start.local;
        self.forget_prefetch();
        let current_row = self.queue.current_index().unwrap_or(0);
        let gain_db = self.gain_for_row(current_row);
        let song_id = self
            .queue
            .current_song()
            .map_or_else(String::new, |song| song.id.clone());
        let token = self.alloc_token(&song_id);
        let start_paused = !self.want_playing;
        let slot = Self::deck_slot(self.active_deck);
        self.deck_awaiting_ready[slot] = !start.url.is_empty();
        self.deck_next_tokens[slot].clear();
        self.active_deck().load(LoadRequest {
            token,
            url: start.url.clone(),
            start_paused,
            start_position_ms: 0,
            replaygain_db: Some(gain_db),
            next: None,
            cache_key: start.cache_key.clone(),
        });
        self.apply_volumes();
        self.update_loading();
        self.events
            .push(ControllerEvent::StreamInfoChanged(StreamInfo::default()));
        self.update_prefetch();
    }

    fn skip_current_song(&mut self) {
        let (row, skipped) = self.queue.next_index_counting_skipped();
        if row.is_none() {
            self.halt();
            self.events.push(ControllerEvent::NoSongCanPlay);
            return;
        }
        self.events.push(ControllerEvent::SongsSkipped(skipped + 1));
        self.set_active(true);
        let was_locked = self.prefetch_locked;
        self.prefetch_locked = true;
        self.queue.go_to_next();
        self.process_queue_events();
        self.prefetch_locked = was_locked;
    }

    fn load_current(&mut self) {
        if !self.external_sequencing
            && let Some(row) = self.queue.current_index()
            && !self.queue.is_playable(row)
        {
            self.skip_current_song();
            return;
        }
        let Some(song) = self.queue.current_song().cloned() else {
            self.halt();
            self.events.push(ControllerEvent::NoPlayableStream);
            return;
        };
        let start = self.stream_start_at(&song, self.pending_seek_ms);
        if start.url.is_empty() {
            self.halt();
            let reason = PlaybackError::NoPlayableStream.to_string();
            self.events.push(ControllerEvent::NoPlayableStream);
            if self.external_sequencing && self.queue.current_index().is_some() {
                self.events.push(ControllerEvent::SongFailed {
                    song,
                    reason,
                    player_continues: false,
                });
            }
            return;
        }
        self.set_active(true);
        self.followed_song_id.clear();
        self.duration_ms = song.duration_ms;
        self.events
            .push(ControllerEvent::DurationChanged(self.duration_ms));
        self.set_position(self.pending_seek_ms);
        if start.offset_ms > 0 {
            self.pending_seek_ms = 0;
        }
        self.load_stream(&start);
        self.events.push(ControllerEvent::PlayBegan(song));
    }

    fn apply_pending_seek(&mut self) {
        let position_ms = std::mem::take(&mut self.pending_seek_ms);
        let Some(song) = self.queue.current_song().cloned() else {
            return;
        };
        let start = self.stream_start_at(&song, position_ms);
        let stream_changes =
            start.offset_ms > 0 || self.offset_ms > 0 || start.local != self.loaded_local;
        if stream_changes && (!self.external_sequencing || !self.can_seek_to(position_ms)) {
            if start.url.is_empty() {
                return;
            }
            self.pending_seek_ms = if start.offset_ms > 0 { 0 } else { position_ms };
            self.load_stream(&start);
            return;
        }
        let target_ms = (position_ms - self.offset_ms).max(0) as u64;
        self.active_deck().seek(target_ms);
    }

    fn continuation(&self) -> Continuation {
        let modes = self.queue.modes();
        let repeat_limit = modes.repeat_count();
        if self.queue.repeat() == RepeatMode::One
            && (repeat_limit == 0 || self.repeats_done < repeat_limit)
        {
            return Continuation {
                kind: ContinuationKind::Again,
                row: self.queue.current_index(),
            };
        }
        if modes.stop_after_current() {
            return Continuation {
                kind: ContinuationKind::Stop,
                row: None,
            };
        }
        let Some(row) = self.queue.next_index() else {
            return Continuation {
                kind: ContinuationKind::Stop,
                row: None,
            };
        };
        let kind = if Some(row) == self.queue.current_index() {
            ContinuationKind::Again
        } else {
            ContinuationKind::Next
        };
        Continuation {
            kind,
            row: Some(row),
        }
    }

    fn forget_prefetch(&mut self) {
        self.prefetched_song_id.clear();
        self.prefetched_gain_db = 0.0;
        self.prefetched_local = false;
    }

    /// The default rule: no song waits for a fill. A controller without a core arms every song.
    fn fills_nothing(_song: &Song) -> bool {
        false
    }

    /// True while a song waits for the fill of the core. The rule accepts the song, and its fill has not ended.
    fn waits_for_fill(&self, song: &Song) -> bool {
        (self.fill_rule)(song) && !self.settled_bare.contains(&song.id)
    }

    /// Replace the songs of the queue. A bare song of the new queue waits for its own fill. The settled ids of the old queue are cleared.
    fn replace_queue(&mut self, songs: Vec<Song>, row: usize) {
        self.settled_bare.clear();
        self.queue.replace(songs, row);
    }

    /// Set the rule of the songs that the core fills. The core sets it once, when it makes the controller.
    pub fn set_fill_rule(&mut self, rule: fn(&Song) -> bool) {
        self.fill_rule = rule;
        self.update_prefetch();
    }

    /// The core ended the fill of these songs, found or missing. A song that stays bare is armed now.
    pub fn settle_bare_songs(&mut self, ids: &[String]) {
        self.settled_bare.extend(ids.iter().cloned());
        self.update_prefetch();
    }

    fn prefetch_target(&self) -> PrefetchTarget {
        // A song that waits for its fill is not armed.
        // The fill runs the prefetch again, with the gain of the data. An arm before the fill would set the song a second time.
        // When the fill ends, the core settles the song. Then the song is armed.
        if self.external_sequencing {
            let Some(song) = self.upcoming.as_ref() else {
                return PrefetchTarget::default();
            };
            // The core fills only the songs of the queue. An upcoming song of the group is not in the queue. So it is armed at once.
            if song.id.is_empty() {
                return PrefetchTarget::default();
            }
            return PrefetchTarget {
                song: song.clone(),
                gain_db: self.gain_for_song(song, false),
                valid: true,
            };
        }
        // The gain of the next song depends on the album of the current song, when the album plays in order.
        // So the next song waits for the fill of the current song too.
        let current_waits = self
            .queue
            .current_index()
            .and_then(|row| self.queue.song_at(row))
            .is_some_and(|song| self.waits_for_fill(song));
        if current_waits {
            return PrefetchTarget::default();
        }
        let next = self.continuation();
        if next.kind == ContinuationKind::Stop {
            return PrefetchTarget::default();
        }
        let Some(row) = next.row else {
            return PrefetchTarget::default();
        };
        let Some(song) = self.queue.song_at(row) else {
            return PrefetchTarget::default();
        };
        if song.id.is_empty() || self.waits_for_fill(song) {
            return PrefetchTarget::default();
        }
        PrefetchTarget {
            song: song.clone(),
            gain_db: self.gain_for_row(row),
            valid: true,
        }
    }

    fn update_prefetch(&mut self) {
        if self.prefetch_locked
            || !self.active
            || (self.stream_url.is_none() && self.local_file.is_none())
        {
            return;
        }
        if let Some(current_row) = self.queue.current_index() {
            let current_gain = self.gain_for_row(current_row);
            self.active_deck().set_gain(current_gain);
        }

        if self.can_crossfade() {
            if !self.prefetched_song_id.is_empty() || self.active_deck().has_next() {
                self.forget_prefetch();
                self.active_deck().set_next(None);
            }
            return;
        }

        let target = self.prefetch_target();
        let file = if target.valid {
            self.local_file_for(&target.song)
        } else {
            String::new()
        };
        let url = if !file.is_empty() {
            file.clone()
        } else if target.valid
            && let Some(provider) = self.stream_url.as_ref()
        {
            provider(&target.song)
        } else {
            String::new()
        };
        let cache_key = if file.is_empty() && !url.is_empty() {
            self.cache_key_for(&target.song)
        } else {
            String::new()
        };
        let song_id = if url.is_empty() {
            String::new()
        } else {
            target.song.id
        };
        let gain_db = if url.is_empty() { 0.0 } else { target.gain_db };
        if song_id != self.prefetched_song_id || gain_db != self.prefetched_gain_db {
            self.prefetched_song_id = song_id.clone();
            self.prefetched_gain_db = gain_db;
            self.prefetched_local = !file.is_empty();
            if url.is_empty() {
                self.active_deck().set_next(None);
            } else {
                let token = self.alloc_token(&song_id);
                let slot = Self::deck_slot(self.active_deck);
                self.deck_next_tokens[slot].insert(token);
                self.active_deck().set_next(Some(NextTrack {
                    token,
                    url,
                    replaygain_db: Some(gain_db),
                    cache_key,
                }));
            }
        }
    }

    fn stop_deck(&mut self, id: DeckId) {
        let slot = Self::deck_slot(id);
        self.deck_awaiting_ready[slot] = false;
        self.deck_next_tokens[slot].clear();
        self.deck(id).stop();
    }

    fn halt(&mut self) {
        let was_playing = self.is_playing();
        self.events.push(ControllerEvent::CrossfadeTimer(
            ControllerTimerCommand::Stop,
        ));
        self.crossfading = false;
        if let Some(outgoing) = self.outgoing_deck.take() {
            self.deck(outgoing).set_volume(0.0);
            self.stop_deck(outgoing);
        }
        self.active = false;
        self.want_playing = false;
        self.waiting_for_songs = false;
        self.pending_seek_ms = 0;
        self.seek_target_ms = None;
        self.followed_song_id.clear();
        self.forget_prefetch();
        self.stop_deck(self.active_deck);
        self.apply_volumes();
        self.set_position(0);
        if was_playing {
            self.events.push(ControllerEvent::PlayingChanged(false));
        }
        if self.was_loading {
            self.was_loading = false;
            self.events.push(ControllerEvent::LoadingChanged(false));
        }
        self.events
            .push(ControllerEvent::StreamInfoChanged(StreamInfo::default()));
        self.events.push(ControllerEvent::PlayEnded);
    }

    fn halt_at_next(&mut self) {
        self.halt();
        self.queue.go_to_next();
        self.process_queue_events();
    }

    fn step(&mut self, forward: bool) {
        let (row_opt, skipped) = if forward {
            self.queue.next_index_counting_skipped()
        } else {
            self.queue.previous_index_counting_skipped()
        };
        let Some(row) = row_opt else {
            return;
        };
        if self.crossfading {
            self.end_crossfade();
        }
        if skipped > 0 {
            self.events.push(ControllerEvent::SongsSkipped(skipped));
        }
        self.followed_song_id.clear();
        self.pending_seek_ms = 0;
        self.seek_target_ms = None;
        if Some(row) == self.queue.current_index() {
            self.set_position(0);
            if self.active {
                self.load_current();
            }
            self.events.push(ControllerEvent::Seeked(0));
            return;
        }
        let was_locked = self.prefetch_locked;
        self.prefetch_locked = true;
        if forward {
            self.queue.go_to_next();
        } else {
            self.queue.go_to_previous();
        }
        self.process_queue_events();
        self.prefetch_locked = was_locked;
        if !self.active {
            self.update_prefetch();
        }
    }

    fn follow_player(&mut self) {
        let was_following = self.following_player;
        self.following_player = true;
        self.queue.go_to_next();
        self.process_queue_events();
        self.following_player = was_following;
    }

    fn handle_queue_song_changed(&mut self) {
        self.repeats_done = 0;
        self.waiting_for_songs = false;
        self.update_has_next();
        self.events.push(ControllerEvent::CurrentSongChanged);
        self.events.push(ControllerEvent::CurrentSongInfoChanged);
        if !self.has_song() {
            self.halt();
            self.duration_ms = 0;
            self.events.push(ControllerEvent::DurationChanged(0));
            return;
        }
        let current_id = self
            .queue
            .current_song()
            .map_or("", |song| song.id.as_str());
        let followed = !self.followed_song_id.is_empty() && self.followed_song_id == current_id;
        self.followed_song_id.clear();
        if self.active && !self.following_player && !followed {
            if self.crossfading {
                self.end_crossfade();
            }
            let was_locked = self.prefetch_locked;
            self.prefetch_locked = false;
            self.load_current();
            self.prefetch_locked = was_locked;
            return;
        }
        self.pending_seek_ms = 0;
        self.seek_target_ms = None;
        self.set_position(0);
        self.duration_ms = self.queue.current_song().map_or(0, |song| song.duration_ms);
        self.events
            .push(ControllerEvent::DurationChanged(self.duration_ms));
    }

    fn process_song_end(&mut self, reason: EndReason, continues: bool, next_id: &str) {
        let failed = reason == EndReason::Error;
        if failed {
            self.consecutive_errors += 1;
            if self.consecutive_errors >= self.queue.count() || self.queue.next_index().is_none() {
                self.halt();
                return;
            }
        } else {
            self.consecutive_errors = 0;
            let repeat_limit = self.queue.modes().repeat_count();
            if self.queue.repeat() == RepeatMode::One
                && repeat_limit > 0
                && self.repeats_done >= repeat_limit
            {
                self.queue.set_repeat(RepeatMode::Off);
                self.process_queue_events();
            }
        }

        let next = if failed {
            Continuation {
                kind: ContinuationKind::Next,
                row: self.queue.next_index(),
            }
        } else {
            self.continuation()
        };
        let player_follows = continues
            && next.kind != ContinuationKind::Stop
            && next
                .row
                .and_then(|row| self.queue.song_at(row))
                .is_some_and(|song| song.id == next_id);
        if player_follows {
            self.loaded_local = self.prefetched_local;
        }
        self.forget_prefetch();
        self.offset_ms = 0;
        if continues && !player_follows {
            self.stop_deck(self.active_deck);
        }

        match next.kind {
            ContinuationKind::Again => {
                if self.queue.repeat() == RepeatMode::One {
                    self.repeats_done += 1;
                }
                self.pending_seek_ms = 0;
                self.seek_target_ms = None;
                self.set_position(0);
                if player_follows {
                    if let Some(song) = self.queue.current_song().cloned() {
                        self.events.push(ControllerEvent::PlayBegan(song));
                    }
                } else {
                    self.load_current();
                }
                return;
            }
            ContinuationKind::Next => {
                if player_follows {
                    let (_, skipped) = self.queue.next_index_counting_skipped();
                    if skipped > 0 {
                        self.events.push(ControllerEvent::SongsSkipped(skipped));
                    }
                    self.follow_player();
                    if let Some(song) = self.queue.current_song().cloned() {
                        self.events.push(ControllerEvent::PlayBegan(song));
                    }
                } else {
                    self.step(true);
                }
                return;
            }
            ContinuationKind::Stop => {}
        }

        if self.queue.modes().stop_after_current() {
            self.queue.set_stop_after_current(false);
            self.process_queue_events();
            self.halt_at_next();
        } else if self.queue.modes().auto_continue() {
            self.waiting_for_songs = true;
            self.events.push(ControllerEvent::PlayEnded);
            if let Some(song) = self.queue.current_song().cloned() {
                self.events.push(ControllerEvent::MoreSongsNeeded(song));
            }
        } else {
            self.halt();
        }
    }

    fn process_external_end(&mut self, reason: EndReason, continues: bool, next_id: &str) {
        let finished = self.queue.current_song().cloned().unwrap_or_default();
        let error = std::mem::take(&mut self.last_player_error);
        let upcoming = self.upcoming.take();
        let player_follows = continues && upcoming.as_ref().is_some_and(|song| song.id == next_id);
        self.forget_prefetch();
        self.offset_ms = 0;
        self.pending_seek_ms = 0;
        self.seek_target_ms = None;
        if player_follows {
            let next_song = upcoming.expect("upcoming is present when player follows");
            self.followed_song_id = next_id.to_owned();
            self.set_position(0);
            self.duration_ms = next_song.duration_ms;
            self.events
                .push(ControllerEvent::DurationChanged(self.duration_ms));
            self.events.push(ControllerEvent::PlayBegan(next_song));
        } else {
            if continues {
                self.stop_deck(self.active_deck);
            }
            self.halt();
        }
        if reason == EndReason::Error {
            let reason_text = if error.is_empty() {
                PlaybackError::SongCannotPlay.to_string()
            } else {
                error
            };
            self.events.push(ControllerEvent::SongFailed {
                song: finished,
                reason: reason_text,
                player_continues: player_follows,
            });
        } else {
            self.events.push(ControllerEvent::SongFinished {
                song: finished,
                player_continues: player_follows,
            });
        }
    }

    fn can_crossfade(&self) -> bool {
        if self.crossfade_seconds <= 0
            || self.secondary.is_none()
            || self.external_sequencing
            || !self.active
        {
            return false;
        }
        if self.stream_url.is_none() && self.local_file.is_none() {
            return false;
        }
        if self.queue.modes().stop_after_current() || self.queue.repeat() == RepeatMode::One {
            return false;
        }
        if self.continuation().kind == ContinuationKind::Stop {
            return false;
        }
        let crossfade_ms = i64::from(self.crossfade_seconds) * 1000;
        self.duration_ms > crossfade_ms * 2
    }

    fn maybe_start_crossfade(&mut self, position_ms: i64) {
        if self.crossfading
            || !self.want_playing
            || self.pending_seek_ms > 0
            || !self.can_crossfade()
        {
            return;
        }
        if self.active_deck().playback_state() != PlaybackState::Playing {
            return;
        }
        let remaining_ms = self.duration_ms - position_ms;
        if remaining_ms <= 0 {
            return;
        }
        let wall_remaining_ms = (remaining_ms as f64 / self.engine_speed) as i64;
        let crossfade_ms = i64::from(self.crossfade_seconds) * 1000;
        if wall_remaining_ms <= crossfade_ms {
            self.start_crossfade(crossfade_ms.min(wall_remaining_ms));
        }
    }

    fn start_crossfade(&mut self, fade_ms: i64) -> bool {
        let next = self.continuation();
        if next.kind == ContinuationKind::Stop {
            return false;
        }
        let Some(next_row) = next.row else {
            return false;
        };
        let Some(next_song) = self.queue.song_at(next_row).cloned() else {
            return false;
        };
        let next_start = self.stream_start_at(&next_song, 0);
        if next_start.url.is_empty() {
            return false;
        }

        let (_, skipped) = self.queue.next_index_counting_skipped();
        if skipped > 0 {
            self.events.push(ControllerEvent::SongsSkipped(skipped));
        }

        let outgoing_id = self.active_deck;
        let incoming_id = match outgoing_id {
            DeckId::Primary => DeckId::Secondary,
            DeckId::Secondary => DeckId::Primary,
        };
        if self.deck(outgoing_id).has_next() {
            self.deck(outgoing_id).set_next(None);
        }
        self.forget_prefetch();

        let gain_db = self.gain_for_row(next_row);
        let token = self.alloc_token(&next_song.id);
        let incoming_slot = Self::deck_slot(incoming_id);
        self.deck_awaiting_ready[incoming_slot] = true;
        self.deck_next_tokens[incoming_slot].clear();
        {
            let incoming = self.deck(incoming_id);
            incoming.set_volume(0.0);
            incoming.set_muted(self.muted);
            incoming.set_speed(self.engine_speed);
            incoming.set_pitch_correction(self.engine_pitch_correction);
            incoming.load(LoadRequest {
                token,
                url: next_start.url,
                start_paused: false,
                start_position_ms: 0,
                replaygain_db: Some(gain_db),
                next: None,
                cache_key: next_start.cache_key,
            });
        }

        self.outgoing_deck = Some(outgoing_id);
        self.active_deck = incoming_id;
        self.crossfading = true;
        self.crossfade_duration_ms = fade_ms.max(1);
        self.crossfade_elapsed_ms = 0;
        self.offset_ms = next_start.offset_ms;
        self.loaded_local = next_start.local;
        self.crossfade_last_tick_ms = (self.clock)();
        self.events.push(ControllerEvent::CrossfadeTimer(
            ControllerTimerCommand::Start {
                interval_ms: CROSSFADE_STEP_MS,
                single_shot: false,
            },
        ));
        self.apply_volumes();

        self.events.push(ControllerEvent::PlayEnded);
        let was_locked = self.prefetch_locked;
        self.prefetch_locked = true;
        if next.kind == ContinuationKind::Next {
            self.follow_player();
        } else {
            self.pending_seek_ms = 0;
            self.seek_target_ms = None;
            self.set_position(0);
            self.duration_ms = next_song.duration_ms;
            self.events
                .push(ControllerEvent::DurationChanged(self.duration_ms));
        }
        self.prefetch_locked = was_locked;

        self.apply_analysis();
        self.events
            .push(ControllerEvent::ActivePlayerChanged(self.active_deck));
        self.update_loading();
        self.events.push(ControllerEvent::StreamInfoChanged(
            self.active_deck().stream_info(),
        ));
        self.events.push(ControllerEvent::PlayBegan(next_song));
        self.update_prefetch();
        true
    }

    fn end_crossfade(&mut self) {
        self.events.push(ControllerEvent::CrossfadeTimer(
            ControllerTimerCommand::Stop,
        ));
        if !self.crossfading {
            return;
        }
        self.crossfading = false;
        if let Some(outgoing) = self.outgoing_deck.take() {
            self.deck(outgoing).set_volume(0.0);
            self.stop_deck(outgoing);
        }
        self.apply_volumes();
    }
}
