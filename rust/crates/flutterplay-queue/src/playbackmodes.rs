// SPDX-License-Identifier: GPL-3.0-or-later
//! The play modes of the queue (`playbackmodes.*` of the C++ code).

/// The minimum repeat count for the single-song repeat mode. `0` means loop indefinitely.
pub const MIN_REPEAT_COUNT: i32 = 0;
/// The default repeat count for the single-song repeat mode.
pub const DEFAULT_REPEAT_COUNT: i32 = 1;
/// The maximum finite repeat count for the single-song repeat mode.
pub const MAX_REPEAT_COUNT: i32 = 10;

/// The way that the shuffle puts the songs in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShuffleStyle {
    /// Every song has the same chance, in any order.
    #[default]
    Random,
    /// The albums are in random order. The songs of an album play in the order of the album.
    ByAlbum,
    /// A song with a higher rating, and a song that played less, comes earlier on average.
    Weighted,
}

/// The play modes of the queue that are not the shuffle switch and not the repeat mode.
///
/// The object only holds values. It does not write them to a file. The application stores the values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaybackModes {
    stop_after_current: bool,
    shuffle_style: ShuffleStyle,
    auto_continue: bool,
    repeat_count: i32,
}

impl Default for PlaybackModes {
    fn default() -> Self {
        Self {
            stop_after_current: false,
            shuffle_style: ShuffleStyle::Random,
            auto_continue: false,
            repeat_count: DEFAULT_REPEAT_COUNT,
        }
    }
}

impl PlaybackModes {
    /// Create play modes with the default values.
    pub fn new() -> Self {
        Self::default()
    }

    /// True when playback stops after the current song ends.
    pub fn stop_after_current(&self) -> bool {
        self.stop_after_current
    }

    /// Set the stop-after-current flag. Return true when the value changed.
    pub fn set_stop_after_current(&mut self, stop: bool) -> bool {
        if self.stop_after_current != stop {
            self.stop_after_current = stop;
            true
        } else {
            false
        }
    }

    /// Return the active shuffle style.
    pub fn shuffle_style(&self) -> ShuffleStyle {
        self.shuffle_style
    }

    /// Set the shuffle style. Return true when the value changed.
    pub fn set_shuffle_style(&mut self, style: ShuffleStyle) -> bool {
        if self.shuffle_style != style {
            self.shuffle_style = style;
            true
        } else {
            false
        }
    }

    /// True when auto-continue adds similar songs at the end of the queue.
    pub fn auto_continue(&self) -> bool {
        self.auto_continue
    }

    /// Set the auto-continue flag. Return true when the value changed.
    pub fn set_auto_continue(&mut self, auto_continue: bool) -> bool {
        if self.auto_continue != auto_continue {
            self.auto_continue = auto_continue;
            true
        } else {
            false
        }
    }

    /// Return how many times the repeat mode "one" plays the current song again.
    pub fn repeat_count(&self) -> i32 {
        self.repeat_count
    }

    /// Set the repeat count. Limit the value to the range from `MIN_REPEAT_COUNT` to `MAX_REPEAT_COUNT`.
    /// Return true when the stored value changed.
    pub fn set_repeat_count(&mut self, count: i32) -> bool {
        let clamped = count.clamp(MIN_REPEAT_COUNT, MAX_REPEAT_COUNT);
        if self.repeat_count != clamped {
            self.repeat_count = clamped;
            true
        } else {
            false
        }
    }
}
