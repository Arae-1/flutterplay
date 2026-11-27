// SPDX-License-Identifier: GPL-3.0-or-later
//! Sleep timer state machine. It does no I/O. The file matches `sleeptimer.*` of the C++ code.

use flutterplay_queue::PlayQueue;

/// Mode of the sleep timer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SleepTimerMode {
    #[default]
    Off,
    Time,
    EndOfSong,
    EndOfAlbum,
    EndOfQueue,
}

/// Status description for UI formatting. It is not translated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SleepTimerStatus {
    TimeRemaining(String),
    EndOfSong,
    EndOfAlbum,
    EndOfQueue,
}

/// Commands and notifications emitted by [`SleepTimer`].
#[derive(Debug, Clone, PartialEq)]
pub enum SleepTimerOutput {
    ModeChanged(SleepTimerMode),
    RemainingChanged(i32),
    FadingChanged(bool),
    AvailabilityChanged,
    LastMinutesChanged(i32),
    /// The timer ended at its target time or at the end of a scope.
    Finished,
    /// Set controller output volume scale in `[0.0, 1.0]`.
    SetVolumeScale(f64),
    /// Pause playback through the transport command.
    PausePlayback,
    /// Update `stop_after_current` in [`PlayQueue`].
    SetStopAfterCurrent(bool),
    /// Start or restart the single-shot tick timer after `delay_ms`.
    StartTickTimer(u64),
    /// Stop the tick timer.
    StopTickTimer,
    /// Start the single-shot volume restore timer after `delay_ms`.
    StartRestoreTimer(u64),
    /// Stop the volume restore timer.
    StopRestoreTimer,
}

/// Sleep timer state machine. It does no I/O.
///
/// The caller owns the clocks, the timers, the [`PlayQueue`], and the playback controller.
/// The caller sends events to the sleep timer. The caller applies the emitted [`SleepTimerOutput`] actions.
#[derive(Debug, Clone)]
pub struct SleepTimer {
    mode: SleepTimerMode,
    fade_length_ms: i64,
    length_ms: i64,
    started_at_ms: i64,
    remaining_seconds: i32,
    last_minutes: i32,
    fading: bool,
    volume_lowered: bool,
    armed: bool,
    in_group: bool,
    can_control_group: bool,
    outputs: Vec<SleepTimerOutput>,
}

impl Default for SleepTimer {
    fn default() -> Self {
        Self::new()
    }
}

impl SleepTimer {
    /// Default fade-out duration in milliseconds.
    pub const FADE_MS: i64 = 5000;
    /// Delay after pause before restoring volume, in milliseconds.
    pub const RESTORE_DELAY_MS: i64 = 500;
    /// Step interval during volume fade-out, in milliseconds.
    pub const FADE_STEP_MS: i64 = 50;
    /// Maximum tick interval while waiting, in milliseconds.
    pub const SECOND_MS: i64 = 1000;
    /// Default duration in minutes for [`Self::toggle`].
    pub const DEFAULT_MINUTES: i32 = 30;
    /// Minimum duration in minutes.
    pub const MIN_MINUTES: i32 = 1;
    /// Maximum duration in minutes.
    pub const MAX_MINUTES: i32 = 720;

    /// Create an inactive sleep timer.
    pub const fn new() -> Self {
        Self {
            mode: SleepTimerMode::Off,
            fade_length_ms: Self::FADE_MS,
            length_ms: 0,
            started_at_ms: 0,
            remaining_seconds: 0,
            last_minutes: Self::DEFAULT_MINUTES,
            fading: false,
            volume_lowered: false,
            armed: false,
            in_group: false,
            can_control_group: false,
            outputs: Vec::new(),
        }
    }

    /// Take all pending outputs produced since the last call.
    pub fn take_outputs(&mut self) -> Vec<SleepTimerOutput> {
        std::mem::take(&mut self.outputs)
    }

    pub fn mode(&self) -> SleepTimerMode {
        self.mode
    }

    pub fn is_active(&self) -> bool {
        self.mode != SleepTimerMode::Off
    }

    pub fn remaining_seconds(&self) -> i32 {
        self.remaining_seconds
    }

    pub fn is_fading(&self) -> bool {
        self.fading
    }

    pub fn last_minutes(&self) -> i32 {
        self.last_minutes
    }

    pub fn time_available(&self) -> bool {
        !self.in_group || self.can_control_group
    }

    pub fn end_available(&self) -> bool {
        !self.in_group
    }

    /// Return the remaining time formatted as `"m:ss"` or `"h:mm:ss"`.
    ///
    /// Return an empty string when the mode is not [`SleepTimerMode::Time`].
    pub fn remaining_text(&self) -> String {
        if self.mode != SleepTimerMode::Time {
            return String::new();
        }
        let hours = self.remaining_seconds / 3600;
        let minutes = (self.remaining_seconds / 60) % 60;
        let seconds = self.remaining_seconds % 60;
        if hours > 0 {
            format!("{hours}:{minutes:02}:{seconds:02}")
        } else {
            format!("{minutes}:{seconds:02}")
        }
    }

    /// Return a compact badge string (`"45s"`, `"2m"`, or `"1h05"`).
    ///
    /// Return an empty string when the mode is not [`SleepTimerMode::Time`].
    pub fn badge_text(&self) -> String {
        if self.mode != SleepTimerMode::Time {
            return String::new();
        }
        if self.remaining_seconds >= 3600 {
            let minutes = (self.remaining_seconds % 3600 + 59) / 60;
            let hours = self.remaining_seconds / 3600 + minutes / 60;
            format!("{hours}h{:02}", minutes % 60)
        } else if self.remaining_seconds >= 60 {
            format!("{}m", (self.remaining_seconds + 59) / 60)
        } else {
            format!("{}s", self.remaining_seconds)
        }
    }

    /// Return structured status information for UI translation.
    pub fn status(&self) -> Option<SleepTimerStatus> {
        match self.mode {
            SleepTimerMode::Off => None,
            SleepTimerMode::Time => Some(SleepTimerStatus::TimeRemaining(self.remaining_text())),
            SleepTimerMode::EndOfSong => Some(SleepTimerStatus::EndOfSong),
            SleepTimerMode::EndOfAlbum => Some(SleepTimerStatus::EndOfAlbum),
            SleepTimerMode::EndOfQueue => Some(SleepTimerStatus::EndOfQueue),
        }
    }

    /// Override the fade-out duration for tests.
    ///
    /// Ignore negative values and values above [`Self::FADE_MS`].
    pub fn set_fade_duration_ms(&mut self, fade_ms: i64) {
        if (0..=Self::FADE_MS).contains(&fade_ms) {
            self.fade_length_ms = fade_ms;
        }
    }

    /// Start a timed sleep timer for `minutes` clamped to `[MIN_MINUTES, MAX_MINUTES]`.
    pub fn start_minutes(&mut self, minutes: i32, now_ms: i64, is_playing: bool) {
        let clamped = minutes.clamp(Self::MIN_MINUTES, Self::MAX_MINUTES);
        if !self.time_available() {
            return;
        }
        if clamped != self.last_minutes {
            self.last_minutes = clamped;
            self.outputs
                .push(SleepTimerOutput::LastMinutesChanged(clamped));
        }
        self.start_ms(i64::from(clamped) * 60_000, now_ms, is_playing);
    }

    /// Start a timed sleep timer for an exact duration in milliseconds.
    pub fn start_ms(&mut self, length_ms: i64, now_ms: i64, is_playing: bool) {
        if length_ms <= 0 || !self.time_available() {
            return;
        }
        self.reset();
        self.length_ms = length_ms;
        self.started_at_ms = now_ms;
        self.set_mode(SleepTimerMode::Time);
        self.tick(now_ms, is_playing);
    }

    /// Start an end-of-scope sleep timer (`EndOfSong`, `EndOfAlbum`, or `EndOfQueue`).
    pub fn start_at_end(&mut self, mode: SleepTimerMode, queue: &PlayQueue) {
        if !matches!(
            mode,
            SleepTimerMode::EndOfSong | SleepTimerMode::EndOfAlbum | SleepTimerMode::EndOfQueue
        ) || !self.end_available()
        {
            return;
        }
        self.reset();
        self.set_mode(mode);
        self.rearm(queue);
    }

    /// Cancel the active timer and restore volume at once.
    pub fn cancel(&mut self) {
        self.reset();
    }

    /// Toggle the sleep timer: cancel if active, or start with `last_minutes()`.
    pub fn toggle(&mut self, now_ms: i64, is_playing: bool) {
        if self.is_active() {
            self.cancel();
        } else {
            self.start_minutes(self.last_minutes, now_ms, is_playing);
        }
    }

    /// Advance the timed sleep timer to `now_ms`.
    pub fn tick(&mut self, now_ms: i64, is_playing: bool) {
        if self.mode != SleepTimerMode::Time {
            return;
        }
        let elapsed = (now_ms - self.started_at_ms).max(0);
        let remaining = self.length_ms - elapsed;
        if remaining <= 0 {
            self.finish(true, is_playing);
            return;
        }
        self.set_remaining_seconds(((remaining + 999) / 1000) as i32);

        if remaining <= self.fade_length_ms && is_playing && self.fade_length_ms > 0 {
            self.set_fading(true);
            self.apply_volume(remaining as f64 / self.fade_length_ms as f64);
            let delay = Self::FADE_STEP_MS.min(remaining).max(1) as u64;
            self.outputs.push(SleepTimerOutput::StartTickTimer(delay));
            return;
        }
        let mut next = (remaining - 1) % 1000 + 1;
        if remaining > self.fade_length_ms {
            next = next.min(remaining - self.fade_length_ms);
        }
        let delay = next.clamp(1, Self::SECOND_MS) as u64;
        self.outputs.push(SleepTimerOutput::StartTickTimer(delay));
    }

    /// Handle expiration of the post-pause volume restore timer.
    pub fn on_restore_timeout(&mut self) {
        if self.volume_lowered {
            self.restore_volume();
        }
    }

    /// Handle changes in controller playback state (`is_playing`).
    pub fn on_playing_changed(&mut self, is_playing: bool) {
        if is_playing {
            if self.volume_lowered && !self.fading {
                self.restore_volume();
            }
        } else if self.fading {
            self.finish(false, is_playing);
        }
    }

    /// Re-evaluate end-of-scope arming when the queue changes.
    pub fn on_queue_changed(&mut self, queue: &PlayQueue) {
        self.rearm(queue);
    }

    /// Handle external changes to `stop_after_current`.
    pub fn on_stop_after_current_changed(&mut self, stop_after_current: bool, is_playing: bool) {
        if !self.armed || stop_after_current {
            return;
        }
        self.armed = false;
        self.finish(false, is_playing);
    }

    /// Update group availability when group membership or control permissions change.
    pub fn on_group_changed(&mut self, in_group: bool, can_control: bool) {
        if self.in_group == in_group && self.can_control_group == can_control {
            return;
        }
        self.in_group = in_group;
        self.can_control_group = can_control;
        self.outputs.push(SleepTimerOutput::AvailabilityChanged);
        if self.mode != SleepTimerMode::Off
            && ((self.mode == SleepTimerMode::Time && !self.time_available())
                || (self.mode != SleepTimerMode::Time && !self.end_available()))
        {
            self.reset();
        }
    }

    fn finish(&mut self, pause: bool, is_playing: bool) {
        let was_time = self.mode == SleepTimerMode::Time;
        self.outputs.push(SleepTimerOutput::StopTickTimer);
        self.disarm();
        let lowered = self.volume_lowered;
        self.set_fading(false);
        self.set_remaining_seconds(0);
        self.set_mode(SleepTimerMode::Off);
        if pause && was_time && is_playing {
            self.outputs.push(SleepTimerOutput::PausePlayback);
            if lowered {
                self.outputs.push(SleepTimerOutput::StartRestoreTimer(
                    Self::RESTORE_DELAY_MS as u64,
                ));
            }
        } else if lowered {
            self.restore_volume();
        }
        self.outputs.push(SleepTimerOutput::Finished);
    }

    fn reset(&mut self) {
        self.outputs.push(SleepTimerOutput::StopTickTimer);
        self.disarm();
        self.set_fading(false);
        self.set_remaining_seconds(0);
        if self.volume_lowered {
            self.restore_volume();
        }
        self.set_mode(SleepTimerMode::Off);
    }

    fn set_mode(&mut self, mode: SleepTimerMode) {
        if self.mode != mode {
            self.mode = mode;
            self.outputs.push(SleepTimerOutput::ModeChanged(mode));
            self.outputs
                .push(SleepTimerOutput::RemainingChanged(self.remaining_seconds));
        }
    }

    fn set_fading(&mut self, fading: bool) {
        if self.fading != fading {
            self.fading = fading;
            self.outputs.push(SleepTimerOutput::FadingChanged(fading));
        }
    }

    fn set_remaining_seconds(&mut self, seconds: i32) {
        if self.remaining_seconds != seconds {
            self.remaining_seconds = seconds;
            self.outputs
                .push(SleepTimerOutput::RemainingChanged(seconds));
        }
    }

    fn apply_volume(&mut self, factor: f64) {
        self.outputs.push(SleepTimerOutput::StopRestoreTimer);
        self.volume_lowered = true;
        let clamped = factor.clamp(0.0, 1.0);
        self.outputs.push(SleepTimerOutput::SetVolumeScale(clamped));
    }

    fn restore_volume(&mut self) {
        self.outputs.push(SleepTimerOutput::StopRestoreTimer);
        self.volume_lowered = false;
        self.outputs.push(SleepTimerOutput::SetVolumeScale(1.0));
    }

    fn ends_scope(&self, queue: &PlayQueue) -> bool {
        if self.mode == SleepTimerMode::EndOfSong {
            return true;
        }
        let next = queue
            .upcoming_rows()
            .into_iter()
            .find(|&row| queue.is_playable(row));
        let Some(next_row) = next else {
            return true;
        };
        if self.mode == SleepTimerMode::EndOfQueue {
            return false;
        }
        let album = queue
            .current_song()
            .map_or("", |song| song.album_id.as_str());
        let next_album = queue
            .song_at(next_row)
            .map_or("", |song| song.album_id.as_str());
        album.is_empty() || next_album != album
    }

    fn rearm(&mut self, queue: &PlayQueue) {
        if !matches!(
            self.mode,
            SleepTimerMode::EndOfSong | SleepTimerMode::EndOfAlbum | SleepTimerMode::EndOfQueue
        ) {
            return;
        }
        if queue.current_index().is_some() && self.ends_scope(queue) {
            self.armed = true;
            self.outputs
                .push(SleepTimerOutput::SetStopAfterCurrent(true));
        } else if self.armed {
            self.armed = false;
            self.outputs
                .push(SleepTimerOutput::SetStopAfterCurrent(false));
        }
    }

    fn disarm(&mut self) {
        if self.armed {
            self.armed = false;
            self.outputs
                .push(SleepTimerOutput::SetStopAfterCurrent(false));
        }
    }
}
