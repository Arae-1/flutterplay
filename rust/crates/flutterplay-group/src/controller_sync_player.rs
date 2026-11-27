// SPDX-License-Identifier: GPL-3.0-or-later
//! SyncPlayer adapter and controller interface (`controllersyncplayer.*`).

use std::sync::{Arc, Mutex};

use flutterplay_group_sync::SyncPlayer;
use flutterplay_platform::{
    AudioPlayer, EngineState, LoadRequest, NextTrack, PlayerEvents, PositionSample,
};
use flutterplay_queue::{PlayQueue, QueueEvent, RepeatMode};
use flutterplay_types::Song;
use tokio::sync::mpsc;

use crate::log::sync_debug;

/// Intercepts user transport commands while a group session owns playback.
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

/// Events emitted by a playback controller for [`GroupPlayback`] and sync links.
#[derive(Clone, Debug, PartialEq)]
pub enum ControllerEvent {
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
    PositionChanged(i64),
    QueueDataChanged,
    QueueEvents(Vec<QueueEvent>),
}

/// Playback controller interface driven by [`ControllerSyncPlayer`] and [`GroupPlayback`].
pub trait PlaybackControl: Send + Sync {
    fn local_load_paused(&self);
    fn local_play(&self);
    fn local_pause(&self);
    fn local_stop(&self);
    fn local_seek(&self, position_ms: i64);
    fn set_sync_speed(&self, speed: f64);
    fn audio_pts(&self) -> Option<f64>;
    fn can_seek_to(&self, position_ms: i64) -> bool;
    fn reload_start_ms(&self, position_ms: i64) -> Option<i64>;
    fn set_muted(&self, muted: bool);
    fn is_active(&self) -> bool;
    fn is_playing(&self) -> bool;
    fn position_ms(&self) -> i64;
    fn set_external_sequencing(&self, enabled: bool);
    fn set_upcoming(&self, song: Option<Song>);
    fn restore(&self, songs: Vec<Song>, current_row: Option<usize>, position_ms: i64);

    fn queue_songs(&self) -> Vec<Song>;
    fn queue_current_index(&self) -> Option<usize>;
    fn queue_song_at(&self, row: usize) -> Option<Song>;
    fn queue_shuffle(&self) -> bool;
    fn queue_repeat(&self) -> RepeatMode;
    fn queue_clear(&self);
    fn queue_remove_at(&self, row: usize);
    fn queue_append(&self, songs: Vec<Song>);
    fn queue_move(&self, from: usize, to: usize);
    fn queue_set_current_index(&self, row: Option<usize>);

    fn set_transport_delegate(&self, delegate: Option<Arc<dyn TransportDelegate>>);
    fn subscribe(&self) -> mpsc::UnboundedReceiver<ControllerEvent>;
}

/// [`SyncPlayer`] adapter that drives a [`PlaybackControl`] through its local methods,
/// bypassing any installed [`TransportDelegate`].
pub struct ControllerSyncPlayer {
    controller: Arc<dyn PlaybackControl>,
}

impl ControllerSyncPlayer {
    pub fn new(controller: Arc<dyn PlaybackControl>) -> Self {
        Self { controller }
    }
}

impl SyncPlayer for ControllerSyncPlayer {
    fn load(&mut self, _url: &str, start_paused: bool) {
        if start_paused {
            self.controller.local_load_paused();
        } else {
            self.controller.local_play();
        }
    }

    fn seek(&mut self, seconds: f64) {
        let target_ms = (seconds * 1000.0).round() as i64;
        sync_debug(&format!(
            "guest seek target {target_ms} ms audio-pts {:?} reason sync",
            self.controller.audio_pts()
        ));
        self.controller.local_seek(target_ms);
    }

    fn set_paused(&mut self, paused: bool) {
        if paused {
            self.controller.local_pause();
        } else {
            self.controller.local_play();
        }
    }

    fn set_speed(&mut self, speed: f64) {
        self.controller.set_sync_speed(speed);
    }

    fn audio_pts(&self) -> Option<f64> {
        self.controller.audio_pts()
    }

    fn can_seek_to(&self, seconds: f64) -> bool {
        self.controller
            .can_seek_to((seconds * 1000.0).round() as i64)
    }

    fn reload_start(&self, seconds: f64) -> Option<f64> {
        let target_ms = (seconds * 1000.0).round() as i64;
        let start = self.controller.reload_start_ms(target_ms);
        if let Some(start_ms) = start {
            sync_debug(&format!(
                "guest reload target {target_ms} ms offset {start_ms} ms audio-pts {:?}",
                self.controller.audio_pts()
            ));
        }
        start.map(|ms| ms as f64 / 1000.0)
    }
}

pub type StreamUrlProvider = Arc<dyn Fn(&Song) -> String + Send + Sync>;
pub type UpcomingHook = Arc<dyn Fn(Option<NextTrack>) + Send + Sync>;
pub type CanSeekHook = Arc<dyn Fn(i64) -> bool + Send + Sync>;
pub type ReloadStartHook = Arc<dyn Fn(i64) -> Option<i64> + Send + Sync>;

struct ControllerInner {
    player: Arc<dyn AudioPlayer>,
    queue: PlayQueue,
    stream_url: Option<StreamUrlProvider>,
    upcoming_hook: Option<UpcomingHook>,
    can_seek_hook: Option<CanSeekHook>,
    reload_start_hook: Option<ReloadStartHook>,
    delegate: Option<Arc<dyn TransportDelegate>>,
    external_sequencing: bool,
    upcoming: Option<Song>,
    upcoming_token: u64,
    current_song: Option<Song>,
    current_token: u64,
    next_token: u64,
    active: bool,
    want_playing: bool,
    loaded_emitted: bool,
    engine_state: EngineState,
    position_ms: i64,
    audio_pts_s: Option<f64>,
    volume: f32,
    muted: bool,
    user_speed: f64,
    engine_speed: f64,
    subscribers: Vec<mpsc::UnboundedSender<ControllerEvent>>,
}

impl ControllerInner {
    fn emit(&mut self, event: ControllerEvent) {
        self.subscribers.retain(|tx| tx.send(event.clone()).is_ok());
    }

    fn drain_queue_events(&mut self) {
        let events = self.queue.take_events();
        if !events.is_empty() {
            self.emit(ControllerEvent::QueueEvents(events));
        }
    }

    fn resolve_url(&self, song: &Song) -> String {
        if let Some(provider) = &self.stream_url {
            provider(song)
        } else {
            song.stream_url.clone()
        }
    }

    fn build_next_track(&self) -> Option<NextTrack> {
        let song = self.upcoming.as_ref()?;
        let url = self.resolve_url(song);
        if url.is_empty() {
            return None;
        }
        Some(NextTrack {
            token: self.upcoming_token,
            url,
            replaygain_db: None,
            cache_key: String::new(),
        })
    }

    fn prepare_load(
        &mut self,
        start_paused: bool,
        start_position_ms: u64,
    ) -> Option<(Arc<dyn AudioPlayer>, LoadRequest)> {
        let song = self.queue.current_song().cloned()?;
        let url = self.resolve_url(&song);
        if url.is_empty() {
            self.active = false;
            self.want_playing = false;
            self.audio_pts_s = None;
            if self.external_sequencing {
                self.emit(ControllerEvent::SongFailed {
                    song,
                    reason: "missing stream URL".to_owned(),
                    player_continues: false,
                });
            }
            return None;
        }
        let token = self.next_token;
        self.next_token += 1;
        self.current_token = token;
        self.current_song = Some(song);
        self.active = true;
        self.want_playing = !start_paused;
        self.loaded_emitted = false;
        self.engine_state = EngineState::Loading;
        self.position_ms = start_position_ms as i64;
        self.audio_pts_s = None;
        let next = self.build_next_track();
        let req = LoadRequest {
            token,
            url,
            start_paused,
            start_position_ms,
            replaygain_db: None,
            next,
            cache_key: String::new(),
        };
        Some((Arc::clone(&self.player), req))
    }
}

/// Playback controller built on [`AudioPlayer`] and [`PlayQueue`].
pub struct AudioPlayerController {
    inner: Mutex<ControllerInner>,
}

impl AudioPlayerController {
    pub fn new(player: Arc<dyn AudioPlayer>) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(ControllerInner {
                player,
                queue: PlayQueue::new(),
                stream_url: None,
                upcoming_hook: None,
                can_seek_hook: None,
                reload_start_hook: None,
                delegate: None,
                external_sequencing: false,
                upcoming: None,
                upcoming_token: 0,
                current_song: None,
                current_token: 0,
                next_token: 1,
                active: false,
                want_playing: false,
                loaded_emitted: false,
                engine_state: EngineState::Idle,
                position_ms: 0,
                audio_pts_s: None,
                volume: 1.0,
                muted: false,
                user_speed: 1.0,
                engine_speed: 1.0,
                subscribers: Vec::new(),
            }),
        })
    }

    pub fn set_stream_url_provider(&self, provider: Option<StreamUrlProvider>) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.stream_url = provider;
    }

    pub fn set_upcoming_hook(&self, hook: Option<UpcomingHook>) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.upcoming_hook = hook;
    }

    pub fn set_can_seek_hook(&self, hook: Option<CanSeekHook>) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.can_seek_hook = hook;
    }

    pub fn set_reload_start_hook(&self, hook: Option<ReloadStartHook>) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.reload_start_hook = hook;
    }

    pub fn transport_delegate(&self) -> Option<Arc<dyn TransportDelegate>> {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.delegate.clone()
    }

    pub fn current_song(&self) -> Option<Song> {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.queue.current_song().cloned()
    }

    pub fn engine_speed(&self) -> f64 {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.engine_speed
    }

    pub fn is_loading(&self) -> bool {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.active && guard.engine_state == EngineState::Loading
    }

    pub fn with_queue<R>(&self, f: impl FnOnce(&PlayQueue) -> R) -> R {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        f(&guard.queue)
    }

    /// Update the metadata of one song in the queue and emit `QueueDataChanged`.
    pub fn update_queue_song(&self, song_id: &str, song: Song) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.queue.update_song(song_id, |s| *s = song.clone());
        guard.drain_queue_events();
        guard.emit(ControllerEvent::QueueDataChanged);
    }

    pub fn play(&self) {
        if let Some(delegate) = self.transport_delegate() {
            delegate.play();
        } else {
            self.local_play();
        }
    }

    pub fn pause(&self) {
        if let Some(delegate) = self.transport_delegate() {
            delegate.pause();
        } else {
            self.local_pause();
        }
    }

    pub fn stop(&self) {
        if let Some(delegate) = self.transport_delegate() {
            delegate.stop();
        } else {
            self.local_stop();
        }
    }

    pub fn next(&self) {
        if let Some(delegate) = self.transport_delegate() {
            delegate.next();
        } else {
            let load = {
                let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                if guard.queue.go_to_next() {
                    guard.drain_queue_events();
                    guard.prepare_load(false, 0)
                } else {
                    None
                }
            };
            if let Some((player, req)) = load {
                player.load(req);
            }
        }
    }

    pub fn previous(&self) {
        if let Some(delegate) = self.transport_delegate() {
            delegate.previous();
        } else {
            let load = {
                let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                if guard.queue.go_to_previous() {
                    guard.drain_queue_events();
                    guard.prepare_load(false, 0)
                } else {
                    None
                }
            };
            if let Some((player, req)) = load {
                player.load(req);
            }
        }
    }

    pub fn seek(&self, position_ms: i64) {
        if let Some(delegate) = self.transport_delegate() {
            delegate.seek(position_ms);
        } else {
            self.local_seek(position_ms);
        }
    }

    pub fn play_index(&self, row: usize) {
        if let Some(delegate) = self.transport_delegate() {
            delegate.play_index(row);
        } else {
            let load = {
                let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                if guard.queue.set_current_index(row) {
                    guard.drain_queue_events();
                    guard.prepare_load(false, 0)
                } else {
                    None
                }
            };
            if let Some((player, req)) = load {
                player.load(req);
            }
        }
    }

    pub fn play_songs(&self, songs: Vec<Song>, start_row: usize) {
        if let Some(delegate) = self.transport_delegate() {
            delegate.play_songs(songs, start_row);
        } else {
            self.restore(songs, Some(start_row), 0);
            self.local_play();
        }
    }

    pub fn set_shuffle(&self, shuffle: bool) {
        if let Some(delegate) = self.transport_delegate() {
            delegate.set_shuffle(shuffle);
        } else {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.queue.set_shuffle(shuffle);
            guard.drain_queue_events();
        }
    }

    pub fn set_repeat(&self, repeat: RepeatMode) {
        if let Some(delegate) = self.transport_delegate() {
            delegate.set_repeat(repeat);
        } else {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.queue.set_repeat(repeat);
            guard.drain_queue_events();
        }
    }
}

impl PlaybackControl for AudioPlayerController {
    fn local_load_paused(&self) {
        let load = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.prepare_load(true, 0)
        };
        if let Some((player, req)) = load {
            player.load(req);
        }
    }

    fn local_play(&self) {
        enum Action {
            Unpause(Arc<dyn AudioPlayer>),
            Load(Arc<dyn AudioPlayer>, LoadRequest),
            None,
        }
        let action = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if guard.active {
                if !guard.want_playing {
                    guard.want_playing = true;
                    Action::Unpause(Arc::clone(&guard.player))
                } else {
                    Action::None
                }
            } else {
                let start_pos = guard.position_ms.max(0) as u64;
                match guard.prepare_load(false, start_pos) {
                    Some((p, r)) => Action::Load(p, r),
                    None => Action::None,
                }
            }
        };
        match action {
            Action::Unpause(player) => player.set_paused(false),
            Action::Load(player, req) => player.load(req),
            Action::None => {}
        }
    }

    fn local_pause(&self) {
        let player = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.want_playing = false;
            guard.active.then(|| Arc::clone(&guard.player))
        };
        if let Some(player) = player {
            player.set_paused(true);
        }
    }

    fn local_stop(&self) {
        let (player, hook) = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.active = false;
            guard.want_playing = false;
            guard.loaded_emitted = false;
            guard.engine_state = EngineState::Idle;
            guard.position_ms = 0;
            guard.audio_pts_s = None;
            guard.upcoming = None;
            guard.upcoming_token = 0;
            guard.current_song = None;
            (Arc::clone(&guard.player), guard.upcoming_hook.clone())
        };
        player.set_paused(true);
        if let Some(hook) = hook {
            hook(None);
        }
    }

    fn local_seek(&self, position_ms: i64) {
        let clamped = position_ms.max(0);
        let player = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.position_ms = clamped;
            guard.active.then(|| Arc::clone(&guard.player))
        };
        if let Some(player) = player {
            player.seek(clamped as u64);
        }
    }

    fn set_sync_speed(&self, speed: f64) {
        let player = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.engine_speed = speed;
            Arc::clone(&guard.player)
        };
        player.set_speed(speed);
    }

    fn audio_pts(&self) -> Option<f64> {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.audio_pts_s
    }

    fn can_seek_to(&self, position_ms: i64) -> bool {
        let hook = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.can_seek_hook.clone()
        };
        hook.is_none_or(|f| f(position_ms))
    }

    fn reload_start_ms(&self, position_ms: i64) -> Option<i64> {
        let hook = {
            let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.reload_start_hook.clone()
        };
        hook.and_then(|f| f(position_ms))
    }

    fn set_muted(&self, muted: bool) {
        let (player, vol) = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.muted = muted;
            let vol = if muted { 0.0 } else { guard.volume };
            (Arc::clone(&guard.player), vol)
        };
        player.set_volume(vol);
    }

    fn is_active(&self) -> bool {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.active
    }

    fn is_playing(&self) -> bool {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.active && guard.want_playing
    }

    fn position_ms(&self) -> i64 {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.position_ms
    }

    fn set_external_sequencing(&self, enabled: bool) {
        let (speed_to_restore, hook) = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.external_sequencing = enabled;
            guard.upcoming = None;
            guard.upcoming_token = 0;
            let speed = if !enabled {
                let user_speed = guard.user_speed;
                guard.engine_speed = user_speed;
                Some((Arc::clone(&guard.player), user_speed))
            } else {
                None
            };
            (speed, guard.upcoming_hook.clone())
        };
        if let Some((player, speed)) = speed_to_restore {
            player.set_speed(speed);
        }
        if let Some(hook) = hook {
            hook(None);
        }
    }

    fn set_upcoming(&self, song: Option<Song>) {
        let (next, hook) = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if !guard.external_sequencing {
                return;
            }
            guard.upcoming = song;
            if guard.upcoming.is_some() {
                guard.upcoming_token = guard.next_token;
                guard.next_token += 1;
            } else {
                guard.upcoming_token = 0;
            }
            (guard.build_next_track(), guard.upcoming_hook.clone())
        };
        if let Some(hook) = hook {
            hook(next);
        }
    }

    fn restore(&self, songs: Vec<Song>, current_row: Option<usize>, position_ms: i64) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.active = false;
        guard.want_playing = false;
        guard.audio_pts_s = None;
        guard.engine_state = EngineState::Idle;
        guard.queue.replace(songs, current_row.unwrap_or(0));
        guard.position_ms = position_ms;
        guard.drain_queue_events();
    }

    fn queue_songs(&self) -> Vec<Song> {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.queue.songs()
    }

    fn queue_current_index(&self) -> Option<usize> {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.queue.current_index()
    }

    fn queue_song_at(&self, row: usize) -> Option<Song> {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.queue.song_at(row).cloned()
    }

    fn queue_shuffle(&self) -> bool {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.queue.shuffle()
    }

    fn queue_repeat(&self) -> RepeatMode {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.queue.repeat()
    }

    fn queue_clear(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.queue.clear();
        guard.drain_queue_events();
    }

    fn queue_remove_at(&self, row: usize) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.queue.remove_at(row);
        guard.drain_queue_events();
    }

    fn queue_append(&self, songs: Vec<Song>) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.queue.append(songs);
        guard.drain_queue_events();
    }

    fn queue_move(&self, from: usize, to: usize) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.queue.move_entry(from, to);
        guard.drain_queue_events();
    }

    fn queue_set_current_index(&self, row: Option<usize>) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(row) = row {
            guard.queue.set_current_index(row);
            guard.drain_queue_events();
        }
    }

    fn set_transport_delegate(&self, delegate: Option<Arc<dyn TransportDelegate>>) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.delegate = delegate;
    }

    fn subscribe(&self) -> mpsc::UnboundedReceiver<ControllerEvent> {
        let (tx, rx) = mpsc::unbounded_channel();
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.subscribers.push(tx);
        rx
    }
}

impl PlayerEvents for AudioPlayerController {
    fn position(&self, sample: PositionSample) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if !guard.active {
            return;
        }
        let pos_ms = sample.media_us / 1000;
        guard.position_ms = pos_ms;
        if guard.engine_state == EngineState::Ready {
            guard.audio_pts_s = Some(sample.media_us as f64 / 1_000_000.0);
        }
        guard.emit(ControllerEvent::PositionChanged(pos_ms));
    }

    fn state(&self, state: EngineState) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.engine_state = state.clone();
        match state {
            EngineState::Ready => {
                if !guard.loaded_emitted {
                    guard.loaded_emitted = true;
                    guard.emit(ControllerEvent::FileLoaded);
                }
                guard.emit(ControllerEvent::PlaybackRestarted);
            }
            EngineState::Ended => {
                guard.active = false;
                guard.want_playing = false;
                guard.audio_pts_s = None;
                let song = guard.current_song.take().unwrap_or_default();
                guard.emit(ControllerEvent::SongFinished {
                    song,
                    player_continues: false,
                });
            }
            EngineState::Error(reason) => {
                guard.active = false;
                guard.want_playing = false;
                guard.audio_pts_s = None;
                let song = guard.current_song.take().unwrap_or_default();
                guard.emit(ControllerEvent::SongFailed {
                    song,
                    reason,
                    player_continues: false,
                });
            }
            EngineState::Idle | EngineState::Loading => {}
        }
    }

    fn track_changed(&self, token: u64) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if token == guard.current_token {
            return;
        }
        let finished = guard.current_song.take().unwrap_or_default();
        guard.current_token = token;
        guard.current_song = guard.upcoming.take();
        guard.upcoming_token = 0;
        guard.position_ms = 0;
        guard.audio_pts_s = Some(0.0);
        guard.emit(ControllerEvent::SongFinished {
            song: finished,
            player_continues: true,
        });
    }

    fn levels(&self, _frame: flutterplay_platform::AnalysisFrame) {}
}
