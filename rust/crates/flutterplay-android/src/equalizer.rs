// SPDX-License-Identifier: GPL-3.0-or-later
//! The graphic equalizer settings and presets for the Android UI.

use flutterplay_core::equalizer::headroom_db;
use flutterplay_core::{EqSettings, EqualizerPreset, EqualizerState};

/// Settings for the ten-band graphic equalizer.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct EqSettingsView {
    pub enabled: bool,
    pub auto_headroom: bool,
    pub preamp_db: f64,
    pub gains_db: Vec<f64>,
    pub headroom_db: f64,
}

impl From<&EqSettings> for EqSettingsView {
    fn from(settings: &EqSettings) -> Self {
        Self {
            enabled: settings.enabled,
            auto_headroom: settings.auto_headroom,
            preamp_db: settings.preamp_db,
            gains_db: settings.gains_db.to_vec(),
            headroom_db: headroom_db(settings),
        }
    }
}

impl From<EqSettingsView> for EqSettings {
    fn from(view: EqSettingsView) -> Self {
        let mut gains_db = [0.0; EqSettings::BANDS];
        for (slot, gain) in gains_db.iter_mut().zip(view.gains_db) {
            *slot = gain;
        }
        Self {
            enabled: view.enabled,
            auto_headroom: view.auto_headroom,
            preamp_db: view.preamp_db,
            gains_db,
        }
    }
}

/// A built-in or user equalizer preset.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct EqualizerPresetView {
    pub id: String,
    pub name: String,
    pub preamp_db: f64,
    pub gains_db: Vec<f64>,
}

impl From<&EqualizerPreset> for EqualizerPresetView {
    fn from(preset: &EqualizerPreset) -> Self {
        Self {
            id: preset.id.clone(),
            name: preset.name.clone(),
            preamp_db: preset.preamp_db,
            gains_db: preset.gains_db.to_vec(),
        }
    }
}

impl From<EqualizerPresetView> for EqualizerPreset {
    fn from(view: EqualizerPresetView) -> Self {
        let mut gains_db = [0.0; EqSettings::BANDS];
        for (slot, gain) in gains_db.iter_mut().zip(view.gains_db) {
            *slot = gain;
        }
        Self {
            id: view.id,
            name: view.name,
            preamp_db: view.preamp_db,
            gains_db,
        }
    }
}

/// The state of the equalizer.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct EqualizerStateView {
    pub settings: EqSettingsView,
    pub current_preset: Option<String>,
}

impl From<&EqualizerState> for EqualizerStateView {
    fn from(state: &EqualizerState) -> Self {
        Self {
            settings: EqSettingsView::from(&state.settings),
            current_preset: state.current_preset.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_view_round_trips_and_computes_headroom() {
        let settings = EqSettings {
            enabled: true,
            auto_headroom: true,
            preamp_db: -2.0,
            gains_db: [6.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        };
        let view = EqSettingsView::from(&settings);
        assert!(view.enabled);
        assert!(view.auto_headroom);
        assert!((view.preamp_db + 2.0).abs() < f64::EPSILON);
        assert_eq!(view.gains_db.len(), EqSettings::BANDS);
        assert!(view.headroom_db > 5.0);
        assert_eq!(EqSettings::from(view), settings);
    }

    #[test]
    fn short_gain_list_pads_with_zeros() {
        let view = EqSettingsView {
            enabled: true,
            auto_headroom: false,
            preamp_db: 1.5,
            gains_db: vec![3.0, -1.0],
            headroom_db: 0.0,
        };
        let settings = EqSettings::from(view);
        assert_eq!(
            settings.gains_db,
            [3.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]
        );
    }

    #[test]
    fn preset_view_round_trips() {
        let preset = EqualizerPreset {
            id: "user:warm".to_owned(),
            name: "Warm".to_owned(),
            preamp_db: -1.5,
            gains_db: [2.0, 1.0, 0.0, 0.0, 0.0, 0.0, -1.0, -1.0, 0.0, 0.0],
        };
        let view = EqualizerPresetView::from(&preset);
        assert_eq!(EqualizerPreset::from(view), preset);
    }
}
