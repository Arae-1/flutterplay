// SPDX-License-Identifier: GPL-3.0-or-later
//! Keeps the activity of Discord equal to the playback.
//!
//! The observer builds the activity from the state of the playback (the song, playing or paused, the position, and the speed) and gives it to its
//! `DiscordClient`. The state is read some time after the last event (the delay, see `set_debounce_ms()`): a burst of events, such as a seek with
//! a slider, gives one update. The timestamps are absolute times, so a delay does not make them wrong.
//!
//! The activity shows from the start of a play until the play ends (stop, end of the queue). A song that the application only loads paused, for
//! example at the start with a restored queue, shows nothing.
//!
//! While the settings are off, or hold no valid application ID, the client is stopped: no connection is made. The group playback needs no
//! special case: its songs play on the same playback.

use crate::activity::{PresenceSettings, PresenceState, PresenceStateKind, build_activity};
use crate::client::DiscordClient;
use crate::text::TrackInfo;
use flutterplay_types::Song;
use std::future::pending;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, sleep_until};

/// The Unix time in milliseconds. A test gives its own.
pub trait Clock: Send + Sync + 'static {
    fn now_ms(&self) -> i64;
}

/// The system clock.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |time| time.as_millis() as i64)
    }
}

impl<F: Fn() -> i64 + Send + Sync + 'static> Clock for F {
    fn now_ms(&self) -> i64 {
        self()
    }
}

/// What the observer reads from the playback.
pub trait PlaybackSource: Send + Sync + 'static {
    /// The song that the playback holds now (it plays, it is paused, or the application restored it). `None` when it holds no song.
    fn current_song(&self) -> Option<Song>;
    /// The real duration of the loaded file in milliseconds. 0 when it is not known.
    fn duration_ms(&self) -> i64;
    fn is_playing(&self) -> bool;
    fn position_ms(&self) -> i64;
    fn engine_speed(&self) -> f64;
    /// Optional public HTTPS URL of the current track's album cover art.
    fn cover_art_url(&self) -> Option<String> {
        None
    }
}

/// The events of the playback that the observer needs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlaybackEvent {
    /// A play begins.
    PlayBegan,
    /// A play ends (stop, end of the queue).
    PlayEnded,
    PlayingChanged,
    Seeked,
    CurrentSongChanged,
    DurationChanged,
    /// The speed of the engine changed. The value is the new speed.
    EngineSpeedChanged(f64),
    /// The resolved album cover art URL for the current song changed.
    CoverArtChanged,
}

/// The values of the placeholders for a song.
pub fn track_from_song(song: &Song) -> TrackInfo {
    TrackInfo {
        title: song.title.clone(),
        artist: song.artist_name.clone(),
        album: song.album_name.clone(),
        genre: song.genre.clone(),
        year: song.year,
        track_number: song.track_number,
        duration_ms: song.duration_ms,
    }
}

fn quantized(speed: f64) -> f64 {
    (speed * 100.0).round() / 100.0
}

struct Shared {
    source: Arc<dyn PlaybackSource>,
    /// True from the start of a play until it ends.
    played: AtomicBool,
}

impl Shared {
    fn loaded_track(&self) -> Option<TrackInfo> {
        let song = self.source.current_song()?;
        let mut track = track_from_song(&song);
        let duration = self.source.duration_ms();
        if duration > 0 {
            track.duration_ms = duration;
        }
        Some(track)
    }

    fn current_speed(&self) -> f64 {
        quantized(self.source.engine_speed())
    }

    fn current_state(&self) -> PresenceState {
        let track = self.loaded_track();
        match track {
            Some(track) if self.played.load(Ordering::SeqCst) => PresenceState {
                kind: if self.source.is_playing() {
                    PresenceStateKind::Playing
                } else {
                    PresenceStateKind::Paused
                },
                track,
                position_ms: self.source.position_ms(),
                speed: self.current_speed(),
                cover_art_url: self.source.cover_art_url(),
            },
            _ => PresenceState::default(),
        }
    }
}

enum Command {
    Settings(Box<PresenceSettings>),
    Shutdown(oneshot::Sender<()>),
    DebounceMs(u64),
    Clock(Arc<dyn Clock>),
}

/// The handle of the observer. A task does the work. The task ends when the handle is dropped.
pub struct PresenceObserver {
    shared: Arc<Shared>,
    settings: Mutex<PresenceSettings>,
    client: DiscordClient,
    commands: mpsc::UnboundedSender<Command>,
}

impl PresenceObserver {
    /// Start an observer for a playback. The events come through the receiver. The call needs a running tokio runtime.
    pub fn new(
        source: Arc<dyn PlaybackSource>,
        events: mpsc::UnboundedReceiver<PlaybackEvent>,
    ) -> Self {
        let shared = Arc::new(Shared {
            source,
            played: AtomicBool::new(false),
        });
        let client = DiscordClient::new(DiscordClient::default_socket_directories());
        let (commands, receiver) = mpsc::unbounded_channel();
        let worker = Worker {
            shared: Arc::clone(&shared),
            client: client.clone(),
            events,
            commands: receiver,
            settings: PresenceSettings::default(),
            debounce_ms: 500,
            deadline: None,
            clock: Arc::new(SystemClock),
            running: false,
            speed: 1.0,
        };
        tokio::spawn(worker.run());
        Self {
            shared,
            settings: Mutex::new(PresenceSettings::default()),
            client,
            commands,
        }
    }

    pub fn settings(&self) -> PresenceSettings {
        self.settings
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Use the settings. A change of "enabled" or of the application ID starts or stops the client.
    pub fn set_settings(&self, settings: PresenceSettings) {
        *self
            .settings
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = settings.clone();
        let _ = self.commands.send(Command::Settings(Box::new(settings)));
    }

    pub fn client(&self) -> &DiscordClient {
        &self.client
    }

    /// Remove the activity and close the connection. Call this before the application quits. The call returns when this is done.
    pub async fn shutdown(&self) {
        let (done, wait) = oneshot::channel();
        if self.commands.send(Command::Shutdown(done)).is_ok() {
            let _ = wait.await;
        }
    }

    /// The state of the playback as the activity sees it now.
    pub fn current_state(&self) -> PresenceState {
        self.shared.current_state()
    }

    /// The song that the playback holds now (it plays, it is paused, or the application restored it), with the real duration.
    /// `None` when the playback holds no song. The settings page uses this for its previews.
    pub fn loaded_track(&self) -> Option<TrackInfo> {
        self.shared.loaded_track()
    }

    /// The speed of the playback with two decimals.
    pub fn current_speed(&self) -> f64 {
        self.shared.current_speed()
    }

    /// The time between the last event and the update. The default is 500 ms.
    pub fn set_debounce_ms(&self, ms: u64) {
        let _ = self.commands.send(Command::DebounceMs(ms));
    }

    /// The Unix time in milliseconds. The default is the system clock. A test gives its own.
    pub fn set_clock(&self, clock: impl Clock) {
        let _ = self.commands.send(Command::Clock(Arc::new(clock)));
    }
}

struct Worker {
    shared: Arc<Shared>,
    client: DiscordClient,
    events: mpsc::UnboundedReceiver<PlaybackEvent>,
    commands: mpsc::UnboundedReceiver<Command>,
    settings: PresenceSettings,
    debounce_ms: u64,
    deadline: Option<Instant>,
    clock: Arc<dyn Clock>,
    /// True while the client runs: from a start until a stop. The client is in the state Stopped exactly when this is false.
    running: bool,
    /// The speed that the last update used, with two decimals.
    speed: f64,
}

impl Worker {
    async fn run(mut self) {
        let mut events_open = true;
        loop {
            tokio::select! {
                command = self.commands.recv() => match command {
                    Some(command) => self.handle_command(command).await,
                    None => return,
                },
                event = self.events.recv(), if events_open => match event {
                    Some(event) => self.handle_event(event),
                    None => events_open = false,
                },
                () = async {
                    match self.deadline {
                        Some(deadline) => sleep_until(deadline).await,
                        None => pending().await,
                    }
                } => {
                    self.deadline = None;
                    self.update();
                }
            }
        }
    }

    async fn handle_command(&mut self, command: Command) {
        match command {
            Command::Settings(settings) => self.set_settings(*settings).await,
            Command::Shutdown(done) => {
                self.deadline = None;
                self.running = false;
                self.client.stop().await;
                let _ = done.send(());
            }
            Command::DebounceMs(ms) => self.debounce_ms = ms,
            Command::Clock(clock) => self.clock = clock,
        }
    }

    async fn set_settings(&mut self, settings: PresenceSettings) {
        self.settings = settings;
        if !self.settings.enabled || !self.settings.can_enable() {
            self.deadline = None;
            self.running = false;
            self.client.stop().await;
            return;
        }
        self.client.start(&self.settings.application_id);
        self.running = true;
        self.schedule();
    }

    fn handle_event(&mut self, event: PlaybackEvent) {
        match event {
            PlaybackEvent::PlayBegan => {
                self.shared.played.store(true, Ordering::SeqCst);
                self.schedule();
            }
            PlaybackEvent::PlayEnded => {
                self.shared.played.store(false, Ordering::SeqCst);
                self.schedule();
            }
            PlaybackEvent::PlayingChanged
            | PlaybackEvent::Seeked
            | PlaybackEvent::CurrentSongChanged
            | PlaybackEvent::DurationChanged
            | PlaybackEvent::CoverArtChanged => self.schedule(),
            // The speed of a group moves a little all the time. Only a change of two decimals counts.
            PlaybackEvent::EngineSpeedChanged(speed) => {
                if quantized(speed) != self.speed {
                    self.schedule();
                }
            }
        }
    }

    fn schedule(&mut self) {
        if self.running {
            self.deadline = Some(Instant::now() + Duration::from_millis(self.debounce_ms));
        }
    }

    fn update(&mut self) {
        let state = self.shared.current_state();
        self.speed = state.speed;
        self.client
            .set_activity(build_activity(&self.settings, &state, self.clock.now_ms()));
    }
}
