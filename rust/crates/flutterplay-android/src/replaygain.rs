// SPDX-License-Identifier: GPL-3.0-or-later
//! The ReplayGain settings for the Android UI. The core chooses the gain of each song (`flutterplay_playback::replaygain`).
//! The player of Kotlin only applies the gain that the core gives it.

use flutterplay_core::{ReplayGainMode, ReplayGainSettings};

/// Which gain the core uses for a song.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ReplayGainModeView {
    Off,
    Track,
    Album,
    /// The album gain when the queue plays the album of the song in order, else the track gain.
    Auto,
}

impl From<ReplayGainModeView> for ReplayGainMode {
    fn from(view: ReplayGainModeView) -> Self {
        match view {
            ReplayGainModeView::Off => Self::Off,
            ReplayGainModeView::Track => Self::Track,
            ReplayGainModeView::Album => Self::Album,
            ReplayGainModeView::Auto => Self::Auto,
        }
    }
}

/// The ReplayGain options. The core limits the two gains to -15 dB up to +15 dB.
pub(crate) fn settings_of(
    mode: ReplayGainModeView,
    preamp_db: f64,
    fallback_db: f64,
    prevent_clipping: bool,
) -> ReplayGainSettings {
    ReplayGainSettings {
        mode: mode.into(),
        preamp_db,
        fallback_db,
        prevent_clipping,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_mode_of_the_view_is_a_mode_of_the_core() {
        assert_eq!(
            ReplayGainMode::from(ReplayGainModeView::Off),
            ReplayGainMode::Off
        );
        assert_eq!(
            ReplayGainMode::from(ReplayGainModeView::Track),
            ReplayGainMode::Track
        );
        assert_eq!(
            ReplayGainMode::from(ReplayGainModeView::Album),
            ReplayGainMode::Album
        );
        assert_eq!(
            ReplayGainMode::from(ReplayGainModeView::Auto),
            ReplayGainMode::Auto
        );
    }

    #[test]
    fn the_settings_carry_all_four_values() {
        let settings = settings_of(ReplayGainModeView::Track, 2.5, -3.0, false);
        assert_eq!(settings.mode, ReplayGainMode::Track);
        assert!((settings.preamp_db - 2.5).abs() < f64::EPSILON);
        assert!((settings.fallback_db + 3.0).abs() < f64::EPSILON);
        assert!(!settings.prevent_clipping);
    }
}
