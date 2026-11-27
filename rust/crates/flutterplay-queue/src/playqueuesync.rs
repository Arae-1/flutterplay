// SPDX-License-Identifier: GPL-3.0-or-later
//! Sans-IO state machine that keeps the play queue in step with the server and the local store
//! (`playqueuesync.*` of the C++ code).
//!
//! The state machine does not run timers. It does not send network requests.
//! It emits [`SyncOutput`] items. The caller runs the timers and executes the restore and save operations.

use flutterplay_types::{ApiError, ApiResult, ServerPlayQueue};

use crate::playqueue::{PlayQueue, QueueEvent};

/// Default delay after a queue change before writing to the server.
pub const DEFAULT_SAVE_DELAY_MS: i32 = 2000;
/// Default interval between periodic saves while a song plays.
pub const DEFAULT_POSITION_INTERVAL_MS: i32 = 15000;

const LONGEST_INTERVAL_MS: i64 = i32::MAX as i64;

/// Timers owned by [`PlayQueueSync`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncTimer {
    /// Single-shot debounce timer for queue changes.
    Save,
    /// Repeating timer while playback is active.
    Position,
}

/// Timer command emitted by [`PlayQueueSync`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerCommand<T> {
    Start {
        timer: T,
        interval_ms: u64,
        single_shot: bool,
    },
    Stop(T),
}

fn start_command(timer: SyncTimer, interval_ms: i64, single_shot: bool) -> TimerCommand<SyncTimer> {
    if interval_ms < 0 {
        return TimerCommand::Stop(timer);
    }
    TimerCommand::Start {
        timer,
        interval_ms: interval_ms.min(LONGEST_INTERVAL_MS) as u64,
        single_shot,
    }
}

/// Timing settings for [`PlayQueueSync`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayQueueSyncTiming {
    /// Wait after a queue change before the write, in milliseconds.
    pub save_delay_ms: i32,
    /// Interval of writes while a song plays, in milliseconds.
    pub position_interval_ms: i32,
}

impl Default for PlayQueueSyncTiming {
    fn default() -> Self {
        Self {
            save_delay_ms: DEFAULT_SAVE_DELAY_MS,
            position_interval_ms: DEFAULT_POSITION_INTERVAL_MS,
        }
    }
}

/// Data sent to the server or local store when saving the play queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavePayload {
    pub song_ids: Vec<String>,
    pub current_index: i32,
    pub position_ms: i64,
}

/// Command or notification emitted by [`PlayQueueSync`].
#[derive(Debug, Clone, PartialEq)]
pub enum SyncOutput {
    Timer(TimerCommand<SyncTimer>),
    /// Ask the server for the capabilities and the stored queue.
    /// Then call [`PlayQueueSync::on_restore_result`].
    RestoreQueue,
    /// Replace the local queue with this restored queue.
    /// Do not feed the events of this replacement back as user edits.
    Restored(ServerPlayQueue),
    RestoreFailed(ApiError),
    /// Store the local copy of the queue.
    SaveLocal(SavePayload),
    /// Save the queue to the server (or write queue).
    /// Then call [`PlayQueueSync::on_save_finished`].
    SaveRemote(SavePayload),
    SaveFailed(ApiError),
    SaveFinished,
}

/// Sans-IO state machine that synchronizes the play queue with the server and the local copy.
#[derive(Debug, Clone)]
pub struct PlayQueueSync {
    timing: PlayQueueSyncTiming,
    position_ms: i64,
    save_timer_active: bool,
    position_timer_active: bool,
    enabled: bool,
    local_enabled: bool,
    local_change: bool,
    suspended: bool,
    saving: bool,
    restoring: bool,
    save_pending: bool,
    output: Vec<SyncOutput>,
}

impl Default for PlayQueueSync {
    fn default() -> Self {
        Self::new(PlayQueueSyncTiming::default())
    }
}

impl PlayQueueSync {
    /// Create a sync state machine with the given timing settings.
    pub fn new(timing: PlayQueueSyncTiming) -> Self {
        Self {
            timing,
            position_ms: 0,
            save_timer_active: false,
            position_timer_active: false,
            enabled: false,
            local_enabled: false,
            local_change: false,
            suspended: false,
            saving: false,
            restoring: false,
            save_pending: false,
            output: Vec::new(),
        }
    }

    /// Take all pending outputs produced since the last call.
    pub fn take_output(&mut self) -> Vec<SyncOutput> {
        std::mem::take(&mut self.output)
    }

    /// Return the current timing configuration.
    pub fn timing(&self) -> PlayQueueSyncTiming {
        self.timing
    }

    /// True when the sync writes the queue to the server (restore succeeded or was skipped).
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// True when writes are paused because the queue is not the user's own queue.
    pub fn is_suspended(&self) -> bool {
        self.suspended
    }

    /// True while a write is in flight to the server.
    pub fn is_saving(&self) -> bool {
        self.saving
    }

    /// Start reading the stored queue from the server.
    /// Do nothing while a read is already running.
    pub fn restore(&mut self) {
        if self.restoring {
            return;
        }
        self.restoring = true;
        self.output.push(SyncOutput::RestoreQueue);
    }

    /// Complete a restore that [`Self::restore`] started and that is still running.
    pub fn on_restore_result(&mut self, result: ApiResult<ServerPlayQueue>) {
        self.restoring = false;
        let stored = match result {
            Ok(queue) => queue,
            Err(error) => {
                self.output.push(SyncOutput::RestoreFailed(error));
                return;
            }
        };
        self.enabled = true;
        if self.local_change {
            self.local_change = false;
            self.start_save_timer();
            return;
        }
        if stored.songs.is_empty() {
            return;
        }
        self.output.push(SyncOutput::Restored(stored.clone()));
        // Keep the local copy equal to the restored server queue.
        if !self.suspended {
            let song_ids = stored.songs.iter().map(|song| song.id.clone()).collect();
            self.output.push(SyncOutput::SaveLocal(SavePayload {
                song_ids,
                current_index: stored.current_index,
                position_ms: stored.position_ms,
            }));
        }
    }

    /// Use the local copy of the queue when the restore failed.
    pub fn use_local_copy(&mut self, copy: ServerPlayQueue) {
        if self.enabled || self.local_enabled {
            return;
        }
        self.local_enabled = true;
        if self.local_change {
            // The user changed the queue before the local copy arrived. The user changes take priority.
            self.start_save_timer();
            return;
        }
        if copy.songs.is_empty() {
            return;
        }
        self.output.push(SyncOutput::Restored(copy));
    }

    /// Do not read the stored queue. Enable writes after the first local change.
    pub fn skip_restore(&mut self) {
        self.enabled = true;
    }

    /// Change the interval of periodic saves while a song plays.
    /// Restart the timer when it is active.
    pub fn set_position_interval_ms(&mut self, interval_ms: i32) {
        self.timing.position_interval_ms = interval_ms;
        if self.position_timer_active {
            self.output.push(SyncOutput::Timer(start_command(
                SyncTimer::Position,
                i64::from(interval_ms),
                false,
            )));
        }
    }

    /// Set the playback position of the current song in milliseconds.
    pub fn set_position_ms(&mut self, position_ms: i64) {
        self.position_ms = position_ms;
    }

    /// Tell the sync whether a song is playing. Stopping playback saves immediately.
    pub fn set_playing(&mut self, playing: bool, queue: &PlayQueue) {
        if playing == self.position_timer_active {
            return;
        }
        if playing {
            self.position_timer_active = true;
            self.output.push(SyncOutput::Timer(start_command(
                SyncTimer::Position,
                i64::from(self.timing.position_interval_ms),
                false,
            )));
        } else {
            self.position_timer_active = false;
            self.output
                .push(SyncOutput::Timer(TimerCommand::Stop(SyncTimer::Position)));
            self.save_now(queue);
        }
    }

    /// Suspend or resume the queue sync.
    /// Ignore the changes that happen while the sync is suspended.
    /// Clear the pending saves.
    pub fn set_suspended(&mut self, suspended: bool) {
        self.suspended = suspended;
        if suspended {
            self.stop_save_timer();
            self.save_pending = false;
        }
    }

    /// Write the queue now if a debounced save is waiting.
    pub fn flush(&mut self, queue: &PlayQueue) {
        if self.save_timer_active {
            self.save_now(queue);
        }
    }

    /// Notify the sync that queue content changed.
    pub fn on_content_changed(&mut self) {
        self.handle_queue_change();
    }

    /// Notify the sync that the current song changed.
    /// Reset the position to 0.
    pub fn on_current_song_changed(&mut self) {
        self.position_ms = 0;
        self.handle_queue_change();
    }

    /// Feed a slice of [`QueueEvent`] values from [`PlayQueue`] into the sync state machine.
    pub fn handle_queue_events(&mut self, events: &[QueueEvent]) {
        for event in events {
            match event {
                QueueEvent::CurrentSongChanged => self.on_current_song_changed(),
                QueueEvent::ContentChanged => self.on_content_changed(),
                _ => {}
            }
        }
    }

    /// Run a timer callback for `timer`.
    pub fn on_timer(&mut self, timer: SyncTimer, queue: &PlayQueue) {
        match timer {
            SyncTimer::Save => {
                self.save_timer_active = false;
                self.save_now(queue);
            }
            SyncTimer::Position => {
                self.save_now(queue);
            }
        }
    }

    /// Complete a server save that `SyncOutput::SaveRemote` started and that is still running.
    pub fn on_save_finished(&mut self, result: ApiResult<()>, queue: &PlayQueue) {
        self.saving = false;
        if let Err(error) = result {
            self.output.push(SyncOutput::SaveFailed(error));
        }
        self.output.push(SyncOutput::SaveFinished);
        if self.save_pending {
            self.save_pending = false;
            self.save_now(queue);
        }
    }

    fn handle_queue_change(&mut self) {
        if self.suspended {
            return;
        }
        if !self.enabled {
            self.local_change = true;
            if !self.local_enabled {
                return;
            }
        }
        self.start_save_timer();
    }

    fn start_save_timer(&mut self) {
        self.save_timer_active = true;
        self.output.push(SyncOutput::Timer(start_command(
            SyncTimer::Save,
            i64::from(self.timing.save_delay_ms),
            true,
        )));
    }

    fn stop_save_timer(&mut self) {
        if self.save_timer_active {
            self.save_timer_active = false;
            self.output
                .push(SyncOutput::Timer(TimerCommand::Stop(SyncTimer::Save)));
        }
    }

    fn save_now(&mut self, queue: &PlayQueue) {
        self.stop_save_timer();
        if (!self.enabled && !self.local_enabled) || self.suspended {
            return;
        }

        let mut ids = Vec::with_capacity(queue.count());
        let mut current_index: i32 = -1;
        let mut current_is_radio = false;
        let queue_current = queue.current_index();
        for (i, entry) in queue.entries().iter().enumerate() {
            if entry.song.is_radio() {
                if Some(i) == queue_current {
                    current_is_radio = true;
                }
                continue;
            }
            if Some(i) == queue_current {
                current_index = i32::try_from(ids.len()).unwrap_or(i32::MAX);
            }
            ids.push(entry.song.id.clone());
        }

        if queue.count() > 0 && ids.is_empty() {
            return;
        }
        if current_index < 0 && !ids.is_empty() {
            current_index = 0;
        }
        let position_ms = if current_is_radio {
            0
        } else {
            self.position_ms
        };

        self.output.push(SyncOutput::SaveLocal(SavePayload {
            song_ids: ids.clone(),
            current_index,
            position_ms,
        }));
        if !self.enabled {
            return;
        }
        if self.saving {
            self.save_pending = true;
            return;
        }
        self.saving = true;
        self.output.push(SyncOutput::SaveRemote(SavePayload {
            song_ids: ids,
            current_index,
            position_ms,
        }));
    }
}
