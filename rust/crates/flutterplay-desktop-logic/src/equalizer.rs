//! The rules of the equalizer object (`Equalizer` for the page of the settings): the presets, the names, and the changes of the gains.
//! It is the Rust port of the rules of the C++ class `Equalizer` (`src/ui/glue/equalizer.cpp`) that need no Qt. The Qt object is in the
//! crate `flutterplay_desktop` (module `equalizer`). The built-in presets are the rules of `flutterplay_playback`.

use flutterplay_platform::EqSettings;
use flutterplay_playback::{EqualizerPreset, EqualizerSettingsExt, built_in_equalizer_presets};

/// The prefix of the id of a user preset.
pub const USER_PREFIX: &str = "user:";

/// The settings with the preamp and the band gains moved into their ranges.
pub fn clamp(settings: &EqSettings) -> EqSettings {
    settings.clamped()
}

/// The built-in presets, the first one is "flat".
pub fn built_in_presets() -> &'static [EqualizerPreset] {
    built_in_equalizer_presets()
}

/// The highest boost of the curve in dB: how much the automatic headroom lowers the volume.
pub fn headroom(settings: &EqSettings) -> f64 {
    settings.headroom_db()
}

/// The id of a user preset with a name.
pub fn user_preset_id(name: &str) -> String {
    format!("{USER_PREFIX}{name}")
}

/// The preset with an id. A built-in preset comes first, then a user preset. `None` for an unknown id.
pub fn find_preset<'a>(id: &str, user: &'a [EqualizerPreset]) -> Option<&'a EqualizerPreset> {
    let built_in = built_in_equalizer_presets();
    if let Some(preset) = built_in.iter().find(|preset| preset.id == id) {
        return Some(preset);
    }
    user.iter().find(|preset| preset.id == id)
}

/// The id of the preset that has the preamp and the gains of `settings`. A built-in preset wins over a user preset. `None` when no
/// preset has them.
pub fn current_preset(settings: &EqSettings, user: &[EqualizerPreset]) -> Option<String> {
    let same = |preset: &EqualizerPreset| {
        preset.gains_db == settings.gains_db && preset.preamp_db == settings.preamp_db
    };
    if let Some(preset) = built_in_equalizer_presets()
        .iter()
        .find(|preset| same(preset))
    {
        return Some(preset.id.clone());
    }
    user.iter()
        .find(|preset| same(preset))
        .map(|preset| preset.id.clone())
}

/// True when a preset can be saved under `name`: the name is not empty after trimming, and no built-in preset has it (any case).
/// `built_in_names` are the translated names of the built-in presets.
pub fn can_save_name(name: &str, built_in_names: &[String]) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return false;
    }
    !built_in_names
        .iter()
        .any(|built_in| built_in.to_lowercase() == trimmed.to_lowercase())
}

/// The user presets with the gains and the preamp saved under `name` (trimmed). A user preset with the same id is replaced; the new
/// preset is the last one otherwise. The caller checks `can_save_name` first.
pub fn save_user_preset(
    user: &[EqualizerPreset],
    name: &str,
    settings: &EqSettings,
) -> Vec<EqualizerPreset> {
    let name = name.trim().to_owned();
    let preset = EqualizerPreset {
        id: user_preset_id(&name),
        name,
        preamp_db: settings.preamp_db,
        gains_db: settings.gains_db,
    };
    let mut presets = user.to_vec();
    match presets.iter_mut().find(|other| other.id == preset.id) {
        Some(same) => *same = preset,
        None => presets.push(preset),
    }
    presets
}

/// The user presets without the one with `id`. `None` when no user preset has the id (a built-in preset cannot be deleted).
pub fn delete_user_preset(user: &[EqualizerPreset], id: &str) -> Option<Vec<EqualizerPreset>> {
    if !user.iter().any(|preset| preset.id == id) {
        return None;
    }
    Some(
        user.iter()
            .filter(|preset| preset.id != id)
            .cloned()
            .collect(),
    )
}

/// The settings with the preamp and the gains of `preset`. The switch and the auto headroom stay.
pub fn with_preset(settings: &EqSettings, preset: &EqualizerPreset) -> EqSettings {
    EqSettings {
        preamp_db: preset.preamp_db,
        gains_db: preset.gains_db,
        ..*settings
    }
}

/// The settings with one band changed. `None` for a band that does not exist.
pub fn with_gain(settings: &EqSettings, band: i32, db: f64) -> Option<EqSettings> {
    let index = usize::try_from(band)
        .ok()
        .filter(|index| *index < EqSettings::BANDS)?;
    let mut next = *settings;
    next.gains_db[index] = db;
    Some(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(name: &str, gain0: f64) -> EqualizerPreset {
        let mut preset = EqualizerPreset {
            id: user_preset_id(name),
            name: name.to_owned(),
            ..EqualizerPreset::default()
        };
        preset.gains_db[0] = gain0;
        preset
    }

    #[test]
    fn a_built_in_preset_is_found_before_a_user_preset() {
        assert_eq!(
            find_preset("flat", &[]).map(|p| p.id.as_str()),
            Some("flat")
        );
        assert!(find_preset("user:Night", &[]).is_none());
        assert_eq!(
            find_preset("user:Night", &[user("Night", 1.0)]).map(|p| p.gains_db[0]),
            Some(1.0)
        );
    }

    #[test]
    fn the_current_preset_is_the_first_one_with_the_same_gains() {
        let flat = EqSettings::default();
        assert_eq!(current_preset(&flat, &[]).as_deref(), Some("flat"));
        let mut changed = flat;
        changed.gains_db[9] = 3.0;
        assert_eq!(current_preset(&changed, &[]), None);
        assert_eq!(
            current_preset(&changed, &[user("Air", 0.0)]),
            None,
            "a user preset with other gains does not match"
        );
        let mine = save_user_preset(&[], "Air", &changed);
        assert_eq!(current_preset(&changed, &mine).as_deref(), Some("user:Air"));
    }

    #[test]
    fn a_name_needs_text_and_is_not_a_built_in_name_in_any_case() {
        let built_in = vec!["Flat".to_owned(), "Rock".to_owned()];
        assert!(!can_save_name("", &built_in));
        assert!(!can_save_name("   ", &built_in));
        assert!(!can_save_name("flat", &built_in));
        assert!(!can_save_name("ROCK", &built_in));
        assert!(can_save_name("Flat plus", &built_in));
    }

    #[test]
    fn a_saved_name_is_trimmed_and_the_same_name_replaces_the_preset() {
        let settings = EqSettings {
            preamp_db: -1.5,
            ..EqSettings::default()
        };
        let presets = save_user_preset(&[], "  My curve ", &settings);
        assert_eq!(presets.len(), 1);
        assert_eq!(presets[0].id, "user:My curve");
        assert_eq!(presets[0].name, "My curve");
        assert_eq!(presets[0].preamp_db, -1.5);
        let mut changed = settings;
        changed.gains_db[2] = 6.0;
        let replaced = save_user_preset(&presets, "My curve", &changed);
        assert_eq!(replaced.len(), 1);
        assert_eq!(replaced[0].gains_db[2], 6.0);
    }

    #[test]
    fn a_user_preset_is_deleted_and_a_built_in_one_is_not() {
        let presets = vec![user("Air", 0.0)];
        assert!(delete_user_preset(&presets, "flat").is_none());
        assert_eq!(
            delete_user_preset(&presets, "user:Air").map(|p| p.len()),
            Some(0)
        );
    }

    #[test]
    fn a_preset_changes_the_gains_and_the_preamp_and_keeps_the_switches() {
        let settings = EqSettings {
            enabled: true,
            auto_headroom: false,
            ..EqSettings::default()
        };
        let bass = find_preset("bass-boost", &[]).expect("preset");
        let next = with_preset(&settings, bass);
        assert!(next.enabled && !next.auto_headroom);
        assert_eq!(next.gains_db[0], 6.0);
    }

    #[test]
    fn a_band_outside_the_range_does_nothing() {
        let settings = EqSettings::default();
        assert!(with_gain(&settings, -1, 3.0).is_none());
        assert!(with_gain(&settings, EqSettings::BANDS as i32, 3.0).is_none());
        assert_eq!(
            with_gain(&settings, 3, 4.5).map(|s| s.gains_db[3]),
            Some(4.5)
        );
    }
}
