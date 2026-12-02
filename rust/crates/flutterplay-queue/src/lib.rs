// SPDX-License-Identifier: GPL-3.0-or-later
//! Play queue logic, playback modes, shuffle order, queue codes, and server queue sync.
//!
//! The crate is sans-IO. It has no Qt types, no fixed paths, and no runtime assumptions.
//! Callers send events, timer ticks, and API results to [`PlayQueueSync`]. Callers also run the emitted commands.

pub mod playbackmodes;
pub mod playqueue;
pub mod playqueuesync;
pub mod queuecode;
pub mod shuffle;

pub use playbackmodes::{
    DEFAULT_REPEAT_COUNT, MAX_REPEAT_COUNT, MIN_REPEAT_COUNT, PlaybackModes, ShuffleStyle,
};
pub use playqueue::{
    PlayOrderEntry, PlayQueue, PlayableFilter, QueueDiff, QueueEntry, QueueEvent, RepeatMode,
    step_in_order,
};
pub use playqueuesync::{
    DEFAULT_POSITION_INTERVAL_MS, DEFAULT_SAVE_DELAY_MS, PlayQueueSync, PlayQueueSyncTiming,
    SavePayload, SyncOutput, SyncTimer, TimerCommand,
};
pub use queuecode::{DecodedQueueCode, QueueCode, QueueCodeError};
pub use shuffle::{shuffle_weight, shuffled_order};
