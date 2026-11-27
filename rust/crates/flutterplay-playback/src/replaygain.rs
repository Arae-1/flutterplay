// SPDX-License-Identifier: GPL-3.0-or-later
//! ReplayGain options and gain calculation. The file matches `replaygain.*` of the C++ code.

use flutterplay_types::Song;

/// Strategy for choosing ReplayGain track or album gain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReplayGainMode {
    /// No gain.
    Off,
    /// Use track gain.
    Track,
    /// Use album gain, or track gain when album gain is missing.
    Album,
    /// Use album gain when the queue plays the album in order, else use track gain.
    #[default]
    Auto,
}

/// ReplayGain options that choose the playback gain of a song.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReplayGainSettings {
    pub mode: ReplayGainMode,
    /// Gain in dB added to songs that have ReplayGain data.
    pub preamp_db: f64,
    /// Gain in dB used when a song has no ReplayGain value for the selected mode.
    pub fallback_db: f64,
    /// Limit the gain so the signal peak does not exceed full scale.
    pub prevent_clipping: bool,
}

impl Default for ReplayGainSettings {
    fn default() -> Self {
        Self {
            mode: ReplayGainMode::Auto,
            preamp_db: 0.0,
            fallback_db: 0.0,
            prevent_clipping: true,
        }
    }
}

fn clamp_number(value: f64, low: f64, high: f64) -> f64 {
    if value.is_nan() {
        0.0
    } else {
        value.clamp(low, high)
    }
}

fn is_peak(value: f64) -> bool {
    !value.is_nan() && value > 0.0
}

impl ReplayGainSettings {
    pub const MIN_PREAMP_DB: f64 = -15.0;
    pub const MAX_PREAMP_DB: f64 = 15.0;
    pub const MIN_FALLBACK_DB: f64 = -15.0;
    pub const MAX_FALLBACK_DB: f64 = 15.0;
    pub const MIN_GAIN_DB: f64 = -96.0;
    pub const MAX_GAIN_DB: f64 = 12.0;

    /// Clamp `preamp_db` and `fallback_db` into their valid ranges.
    ///
    /// Replace `NaN` with `0.0`.
    pub fn clamped(&self) -> Self {
        let mut result = *self;
        result.preamp_db = clamp_number(self.preamp_db, Self::MIN_PREAMP_DB, Self::MAX_PREAMP_DB);
        result.fallback_db = clamp_number(
            self.fallback_db,
            Self::MIN_FALLBACK_DB,
            Self::MAX_FALLBACK_DB,
        );
        result
    }

    /// Compute the ReplayGain in dB for `song`.
    ///
    /// Set `album_in_order` to `true` when the queue plays the album of `song` in order.
    pub fn gain_db(&self, song: &Song, album_in_order: bool) -> f64 {
        if self.mode == ReplayGainMode::Off {
            return 0.0;
        }
        let wants_album = self.mode == ReplayGainMode::Album
            || (self.mode == ReplayGainMode::Auto && album_in_order);

        let (mut gain, peak) = if wants_album && !song.replay_gain_album_gain.is_nan() {
            (song.replay_gain_album_gain, song.replay_gain_album_peak)
        } else {
            (song.replay_gain_track_gain, song.replay_gain_track_peak)
        };

        if gain.is_nan() {
            return clamp_number(self.fallback_db, Self::MIN_GAIN_DB, Self::MAX_GAIN_DB);
        }

        gain += self.preamp_db;
        if self.prevent_clipping {
            // The gain in dB that brings the peak sample to full scale is -20 * log10(peak).
            let limit = if is_peak(peak) {
                -20.0 * peak.log10()
            } else {
                0.0
            };
            gain = gain.min(limit);
        }
        clamp_number(gain, Self::MIN_GAIN_DB, Self::MAX_GAIN_DB)
    }
}
