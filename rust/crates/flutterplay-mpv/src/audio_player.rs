// SPDX-License-Identifier: GPL-3.0-or-later
//! The desktop implementation of [`AudioPlayer`] on top of [`MpvPlayer`].
//!
//! The implementation runs one [`MpvPlayer`] in a thread of its own.
//! The calls of the trait send a message to that thread and return at once.
//! The thread reads the events of mpv and pushes them to [`PlayerEvents`].
//!
//! Mapping of the events:
//! - `Loading` of the player gives `EngineState::Loading`.
//! - Each restart of the playback gives `EngineState::Ready`. This happens once after a load and once after a seek.
//!   The end of the load (`FileLoaded`) gives no state.
//!   The controller reads the first `Ready` after a load as the end of the load and as the restart.
//!   C++ sends `fileLoaded` and `playbackRestarted` once each per load.
//! - The end of a file without a next file gives `Ended` (end of file), `Error`, or `Idle` (stop).
//! - The end of a file with a next file gives `track_changed` with the token of the next file.
//! - A change of the time position gives `position` with the audio position and a reading of
//!   `CLOCK_MONOTONIC_RAW`.
//! - `AnalysisReady` gives `levels`.
//! - A change of the duration gives `duration` in milliseconds.
//! - A change of the stream information gives `stream_info`.

#![forbid(unsafe_code)]

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use flutterplay_platform::{
    AudioDeviceInfo, AudioOutputSettings, AudioPlayer, EngineState, EqSettings, LoadRequest,
    NextTrack, PlayerCaps, PlayerEvents, PositionSample,
};
use flutterplay_playback::{EndReason, PlaybackState};

use crate::ffi::monotonic_raw_ns;
use crate::player::{MpvPlayer, Options, PlayerEvent, SeekState};

/// The time between two reads of the seek state while the position changes.
const SEEK_STATE_INTERVAL: Duration = Duration::from_millis(500);

/// What the thread of the engine tells the calling threads.
/// `can_seek_to` shall answer at once. The player of mpv is in the thread of the engine.
/// So the thread publishes the seek state here.
#[derive(Default)]
struct Published {
    /// The number of loads that the calls have made.
    /// A load gives the default seek state at once. A later publication of an older load is dropped.
    generation: u64,
    seek: SeekState,
    output_settings: AudioOutputSettings,
}

type SharedState = Arc<Mutex<Published>>;

enum Command {
    /// mpv has new events.
    Wake,
    /// The load and its generation (see [`Published`]).
    Load(LoadRequest, u64),
    SetPaused(bool),
    Seek(u64),
    SetSpeed(f64),
    SetPitchCorrection(bool),
    /// Read the pitch correction of mpv. The answer goes to the sender.
    ReadPitchCorrection(Sender<Option<bool>>),
    SetVolume(f32),
    SetEqualizer(Option<EqSettings>),
    SetGain(f64),
    SetNext(Option<NextTrack>),
    SetAnalysisEnabled(bool),
    RequestAnalysis,
    ListAudioDevices(Sender<Vec<AudioDeviceInfo>>),
    SetAudioDevice(String),
    SetAudioExclusive(bool),
    SetGaplessAudio(bool),
    Quit,
}

/// The state of the thread that owns the player.
struct Worker {
    player: MpvPlayer,
    events: Arc<dyn PlayerEvents>,
    /// The token of the file that plays now.
    current_token: u64,
    /// The position where the file that loads shall start, in milliseconds.
    pending_start_ms: u64,
    /// The text of the newest error of the player. The end of a file with an error uses it.
    last_error: String,
    shared: SharedState,
    /// The generation of the newest load that the thread has run.
    generation: u64,
    /// The time of the last read of the seek state.
    seek_read: Option<Instant>,
    /// True when the engine shall hold the playback paused. A load starts with the value of `start_paused`.
    hold_paused: bool,
    /// The target of the last seek that came while the engine was to be paused, in microseconds.
    /// mpv counts the audio that the output has taken in, but has not played, in the position of such a seek.
    /// The paused file then shows a position before the target. The engine reports the target instead.
    /// The target ends with the next change of the pause state and with the next load.
    paused_seek_us: Option<i64>,
}

impl Worker {
    fn run(mut self, receiver: &Receiver<Command>) {
        self.dispatch();
        loop {
            let command = match self.player.next_deadline() {
                Some(deadline) => {
                    match receiver.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                    {
                        Ok(command) => Some(command),
                        Err(RecvTimeoutError::Timeout) => None,
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                }
                None => match receiver.recv() {
                    Ok(command) => Some(command),
                    Err(_) => break,
                },
            };
            if let Some(command) = command
                && !self.apply(command)
            {
                break;
            }
            self.dispatch();
        }
    }

    /// Run one command. Return false when the thread shall end.
    fn apply(&mut self, command: Command) -> bool {
        match command {
            Command::Wake => {}
            Command::Load(request, generation) => {
                self.generation = generation;
                self.load(request);
            }
            Command::SetPaused(paused) => {
                if paused != self.hold_paused {
                    self.hold_paused = paused;
                    self.paused_seek_us = None;
                }
                self.player.set_paused(paused);
            }
            Command::Seek(position_ms) => {
                self.paused_seek_us = self.hold_paused.then_some(position_ms as i64 * 1000);
                self.player.seek(position_ms as f64 / 1000.0);
            }
            Command::SetSpeed(speed) => self.player.set_speed(speed),
            Command::SetPitchCorrection(enabled) => self.player.set_pitch_correction(enabled),
            Command::ReadPitchCorrection(reply) => {
                // The caller can stop waiting. The answer is then not needed.
                let _ = reply.send(self.player.pitch_correction());
            }
            Command::SetVolume(volume) => self.player.set_volume(f64::from(volume) * 100.0),
            Command::SetEqualizer(settings) => {
                self.player.set_equalizer(&settings.unwrap_or_default());
            }
            Command::SetGain(gain_db) => self.player.set_gain(gain_db),
            Command::SetNext(next) => self.set_next(next),
            Command::SetAnalysisEnabled(enabled) => self.player.set_analysis_enabled(enabled),
            Command::RequestAnalysis => self.player.request_analysis(),
            Command::ListAudioDevices(reply) => {
                let _ = reply.send(self.player.list_audio_devices());
            }
            Command::SetAudioDevice(device) => self.player.set_audio_device(&device),
            Command::SetAudioExclusive(enabled) => self.player.set_audio_exclusive(enabled),
            Command::SetGaplessAudio(enabled) => self.player.set_gapless_audio(enabled),
            Command::Quit => return false,
        }
        true
    }

    fn load(&mut self, request: LoadRequest) {
        if request.url.is_empty() {
            // The core sends an empty address to stop the player.
            self.current_token = 0;
            self.pending_start_ms = 0;
            self.paused_seek_us = None;
            self.player.stop();
            return;
        }
        self.current_token = request.token;
        self.pending_start_ms = request.start_position_ms;
        self.hold_paused = request.start_paused;
        self.paused_seek_us = None;
        self.player.load(
            &request.url,
            request.start_paused,
            request.replaygain_db.unwrap_or(0.0),
        );
        self.set_next(request.next);
    }

    fn set_next(&mut self, next: Option<NextTrack>) {
        match next {
            Some(next) => self.player.set_next(
                &next.url,
                &next.token.to_string(),
                next.replaygain_db.unwrap_or(0.0),
            ),
            None => self.player.set_next("", "", 0.0),
        }
    }

    /// Read the seek state from mpv and publish it, when no newer load is waiting.
    fn publish_seek_state(&mut self) {
        let seek = self.player.seek_state();
        self.seek_read = Some(Instant::now());
        let mut published = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        if published.generation == self.generation {
            published.seek = seek;
        }
    }

    /// Read the events of the player and push them to the sink.
    fn dispatch(&mut self) {
        for (current, event) in self.player.process_tagged_events() {
            if !current {
                match event {
                    PlayerEvent::AnalysisReady(frame) => self.events.levels(frame),
                    PlayerEvent::Warning(text) => eprintln!("flutterplay.player: {text}"),
                    PlayerEvent::ErrorOccurred(message) => {
                        eprintln!("flutterplay.player: error: {message}");
                    }
                    _ => {}
                }
                continue;
            }
            match event {
                PlayerEvent::StateChanged(PlaybackState::Loading) => {
                    self.events.state(EngineState::Loading);
                }
                PlayerEvent::FileLoaded => {
                    self.publish_seek_state();
                    // The file is ready, so a seek to the start position works.
                    let start_ms = std::mem::take(&mut self.pending_start_ms);
                    if start_ms > 0 {
                        self.paused_seek_us = self.hold_paused.then_some(start_ms as i64 * 1000);
                        self.player.seek(start_ms as f64 / 1000.0);
                    }
                }
                PlayerEvent::PlaybackRestarted => {
                    // The state comes first, so that the core sees the seek state of the file when it sees Ready.
                    self.publish_seek_state();
                    self.events.state(EngineState::Ready);
                }
                PlayerEvent::PositionChanged(seconds) => {
                    // The ranges of the demuxer cache of a stream grow while the stream plays.
                    if self
                        .seek_read
                        .is_none_or(|read| read.elapsed() >= SEEK_STATE_INTERVAL)
                    {
                        self.publish_seek_state();
                    }
                    let media_us = self.paused_seek_us.unwrap_or_else(|| {
                        let media_seconds = self.player.audio_pts().unwrap_or(seconds);
                        (media_seconds * 1e6) as i64
                    });
                    self.events.position(PositionSample {
                        media_us,
                        clock_ns: monotonic_raw_ns(),
                    });
                }
                PlayerEvent::ErrorOccurred(message) => {
                    eprintln!("flutterplay.player: error: {message}");
                    self.last_error = message;
                }
                PlayerEvent::FileEnded {
                    reason,
                    continues,
                    next_id,
                } => self.file_ended(reason, continues, &next_id),
                PlayerEvent::AnalysisReady(frame) => self.events.levels(frame),
                PlayerEvent::Warning(text) => eprintln!("flutterplay.player: {text}"),
                PlayerEvent::DurationChanged(seconds) => {
                    self.events
                        .duration(seconds.map(|seconds| (seconds * 1000.0).round() as i64));
                }
                PlayerEvent::StreamInfoChanged(info) => self.events.stream_info(info),
                PlayerEvent::StateChanged(_) | PlayerEvent::EqualizerUpdated { .. } => {}
            }
        }
    }

    fn file_ended(&mut self, reason: EndReason, continues: bool, next_id: &str) {
        let message = std::mem::take(&mut self.last_error);
        if self.current_token == 0 {
            self.events.state(EngineState::Idle);
            return;
        }
        if continues {
            if self.player.is_paused() != self.hold_paused {
                self.player.set_paused(self.hold_paused);
            }
            if let Ok(token) = next_id.parse::<u64>() {
                self.current_token = token;
                self.pending_start_ms = 0;
                self.events.track_changed(token);
            }
            return;
        }
        if reason == EndReason::Stopped {
            return;
        }
        self.events.state(match reason {
            EndReason::EndOfFile => EngineState::Ended,
            EndReason::Error => EngineState::Error(message),
            EndReason::Stopped => EngineState::Idle,
        });
    }
}

/// The desktop audio engine: libmpv in a thread of its own.
pub struct MpvAudioPlayer {
    sender: Sender<Command>,
    shared: SharedState,
    thread: Option<JoinHandle<()>>,
}

impl MpvAudioPlayer {
    /// Start the engine. `events` receives the events of the engine from the thread of the engine.
    ///
    /// # Errors
    ///
    /// Return the error text of mpv when the core does not start.
    pub fn new(options: &Options, events: Arc<dyn PlayerEvents>) -> Result<Self, String> {
        let (sender, receiver) = mpsc::channel();
        let wake = sender.clone();
        let player = MpvPlayer::new(options, move || {
            // The thread of the engine ends first when the receiver is gone. The error is then not important.
            let _ = wake.send(Command::Wake);
        })?;
        let shared = Arc::new(Mutex::new(Published {
            generation: 0,
            seek: SeekState::default(),
            output_settings: player.audio_output_settings(),
        }));
        let worker = Worker {
            player,
            events,
            current_token: 0,
            pending_start_ms: 0,
            last_error: String::new(),
            shared: Arc::clone(&shared),
            generation: 0,
            seek_read: None,
            hold_paused: false,
            paused_seek_us: None,
        };
        let thread = std::thread::Builder::new()
            .name("flutterplay-mpv".to_owned())
            .spawn(move || worker.run(&receiver))
            .map_err(|error| error.to_string())?;
        Ok(Self {
            sender,
            shared,
            thread: Some(thread),
        })
    }

    fn send(&self, command: Command) {
        // The send fails only when the thread has ended. A call after that has no effect.
        let _ = self.sender.send(command);
    }

    /// Read the pitch correction from mpv.
    /// The thread of the engine answers after the calls that came before. Return `None` when mpv does not answer or the thread has ended.
    pub fn pitch_correction(&self) -> Option<bool> {
        let (reply, answer) = mpsc::channel();
        self.send(Command::ReadPitchCorrection(reply));
        answer.recv().ok().flatten()
    }
}

impl Drop for MpvAudioPlayer {
    fn drop(&mut self) {
        self.send(Command::Quit);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl AudioPlayer for MpvAudioPlayer {
    fn capabilities(&self) -> PlayerCaps {
        PlayerCaps {
            equalizer: true,
            analysis: true,
            replaygain: true,
            crossfade: true,
            gapless: true,
            exact_position: true,
            speed_steps: 0.01,
        }
    }

    fn load(&self, req: LoadRequest) {
        let generation = {
            let mut published = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            published.generation += 1;
            published.seek = SeekState::default();
            published.generation
        };
        self.send(Command::Load(req, generation));
    }

    fn set_paused(&self, paused: bool) {
        self.send(Command::SetPaused(paused));
    }

    fn seek(&self, position_ms: u64) {
        self.send(Command::Seek(position_ms));
    }

    fn set_speed(&self, speed: f64) {
        self.send(Command::SetSpeed(speed));
    }

    fn set_pitch_correction(&self, enabled: bool) {
        self.send(Command::SetPitchCorrection(enabled));
    }

    fn set_volume(&self, volume: f32) {
        self.send(Command::SetVolume(volume));
    }

    fn set_equalizer(&self, eq: Option<EqSettings>) {
        self.send(Command::SetEqualizer(eq));
    }

    fn set_gain(&self, gain_db: f64) {
        self.send(Command::SetGain(gain_db));
    }

    fn set_next(&self, next: Option<NextTrack>) {
        self.send(Command::SetNext(next));
    }

    fn set_analysis_enabled(&self, enabled: bool) {
        self.send(Command::SetAnalysisEnabled(enabled));
    }

    fn request_analysis(&self) {
        self.send(Command::RequestAnalysis);
    }

    /// Answer from the seek state that the thread of the engine published at the last events of the file.
    /// The thread publishes it at the end of the load, at each restart of the playback, and at most every 500 ms while the position changes.
    /// This is not a read of mpv at the time of the call. C++ reads mpv then. The call does not wait for mpv.
    /// A load gives "no" until the file is loaded, as mpv does.
    fn can_seek_to(&self, position_ms: u64) -> bool {
        self.shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .seek
            .allows(position_ms as f64 / 1000.0)
    }

    fn list_audio_devices(&self) -> Vec<AudioDeviceInfo> {
        let (reply, answer) = mpsc::channel();
        self.send(Command::ListAudioDevices(reply));
        answer.recv().unwrap_or_default()
    }

    fn audio_output_settings(&self) -> AudioOutputSettings {
        self.shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .output_settings
            .clone()
    }

    fn set_audio_device(&self, device: &str) {
        let target = if device.is_empty() {
            "auto".to_owned()
        } else {
            device.to_owned()
        };
        {
            let mut published = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            published.output_settings.device = target.clone();
        }
        self.send(Command::SetAudioDevice(target));
    }

    fn set_audio_exclusive(&self, enabled: bool) {
        {
            let mut published = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            published.output_settings.exclusive = enabled;
        }
        self.send(Command::SetAudioExclusive(enabled));
    }

    fn set_gapless_audio(&self, enabled: bool) {
        {
            let mut published = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            published.output_settings.gapless = enabled;
        }
        self.send(Command::SetGaplessAudio(enabled));
    }
}
