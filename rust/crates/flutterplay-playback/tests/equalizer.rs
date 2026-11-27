// SPDX-License-Identifier: GPL-3.0-or-later

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use flutterplay_platform::{AudioPlayer, LoadRequest, PlayerCaps};
use flutterplay_playback::{
    EqSettings, EqualizerSettings, EqualizerSettingsExt, PlaybackController,
    built_in_equalizer_presets,
};
use flutterplay_queue::PlayQueue;

fn with_band(band: usize, gain_db: f64) -> EqualizerSettings {
    EqualizerSettings {
        enabled: true,
        auto_headroom: false,
        preamp_db: 0.0,
        gains_db: {
            let mut gains = [0.0; EqSettings::BANDS];
            gains[band] = gain_db;
            gains
        },
    }
}

#[test]
fn there_are_ten_bands_from_31hz_to_16khz() {
    assert_eq!(EqSettings::BANDS, 10);
    assert_eq!(EqSettings::FREQUENCIES_HZ[0], 31.25);
    assert_eq!(EqSettings::FREQUENCIES_HZ[9], 16000.0);
    for band in 1..EqSettings::BANDS {
        assert_eq!(
            EqSettings::FREQUENCIES_HZ[band],
            EqSettings::FREQUENCIES_HZ[band - 1] * 2.0
        );
    }
}

#[test]
fn filter_string_for_flat_gains() {
    let settings = EqualizerSettings {
        enabled: true,
        ..EqualizerSettings::default()
    };
    assert_eq!(
        settings.filter_spec(),
        "@eq:lavfi=[aformat=sample_rates=44100|48000|88200|96000|176400|192000,volume@pre=volume=0.00dB,\
         equalizer@b0=f=31.25:t=o:w=1:g=0.00,equalizer@b1=f=62.5:t=o:w=1:g=0.00,\
         equalizer@b2=f=125:t=o:w=1:g=0.00,equalizer@b3=f=250:t=o:w=1:g=0.00,\
         equalizer@b4=f=500:t=o:w=1:g=0.00,equalizer@b5=f=1000:t=o:w=1:g=0.00,\
         equalizer@b6=f=2000:t=o:w=1:g=0.00,equalizer@b7=f=4000:t=o:w=1:g=0.00,\
         equalizer@b8=f=8000:t=o:w=1:g=0.00,equalizer@b9=f=16000:t=o:w=1:g=0.00]"
    );
}

#[test]
fn filter_string_for_given_gains() {
    let mut settings = with_band(0, 3.5);
    settings.gains_db[9] = -12.0;
    settings.preamp_db = -2.0;
    let spec = settings.filter_spec();
    assert!(spec.starts_with(
        "@eq:lavfi=[aformat=sample_rates=44100|48000|88200|96000|176400|192000,volume@pre=volume=-2.00dB,"
    ));
    assert!(spec.contains("equalizer@b0=f=31.25:t=o:w=1:g=3.50,"));
    assert!(spec.contains("equalizer@b9=f=16000:t=o:w=1:g=-12.00]"));
}

#[test]
fn an_equalizer_that_is_off_has_no_filter_chain() {
    let mut settings = with_band(3, 6.0);
    settings.enabled = false;
    assert!(settings.filter_spec().is_empty());
    for value in settings.filter_values() {
        assert_eq!(value, 0.0);
    }
}

#[test]
fn values_out_of_range_are_moved_to_the_range() {
    let mut settings = EqualizerSettings {
        preamp_db: 40.0,
        ..EqualizerSettings::default()
    };
    settings.gains_db[2] = -30.0;
    settings.gains_db[3] = 30.0;
    let clamped = settings.clamped();
    assert_eq!(clamped.preamp_db, EqSettings::MAX_PREAMP_DB);
    assert_eq!(clamped.gains_db[2], EqSettings::MIN_GAIN_DB);
    assert_eq!(clamped.gains_db[3], EqSettings::MAX_GAIN_DB);
}

#[test]
fn headroom_is_the_highest_boost_of_the_curve() {
    let flat = EqualizerSettings::default();
    assert_eq!(flat.headroom_db(), 0.0);
    assert!((with_band(5, 6.0).headroom_db() - 6.0).abs() < 0.15);
    assert_eq!(with_band(5, -9.0).headroom_db(), 0.0);
    let mut wide = with_band(4, 6.0);
    wide.gains_db[5] = 6.0;
    wide.gains_db[6] = 6.0;
    assert!(wide.headroom_db() > 8.0);
    let mut all = EqualizerSettings::default();
    all.gains_db.fill(12.0);
    assert!(all.headroom_db() > 12.0);
}

#[test]
fn output_gain_has_the_preamp_and_the_headroom() {
    let mut settings = with_band(5, 6.0);
    settings.preamp_db = 1.0;
    assert_eq!(settings.output_gain_db(), 1.0);
    settings.auto_headroom = true;
    assert!((settings.output_gain_db() - (1.0 - settings.headroom_db())).abs() < 1e-9);
    assert!(settings.output_gain_db() < -4.0);
}

#[test]
fn built_in_presets_are_valid() {
    let presets = built_in_equalizer_presets();
    assert_eq!(presets[0].id, "flat");
    assert_eq!(presets[0].gains_db, [0.0; EqSettings::BANDS]);
    let mut ids = HashSet::new();
    for preset in presets {
        assert!(preset.is_built_in());
        assert!(ids.insert(preset.id.as_str()));
        for &gain in &preset.gains_db {
            assert!((EqSettings::MIN_GAIN_DB..=EqSettings::MAX_GAIN_DB).contains(&gain));
        }
    }
    assert!(presets.len() >= 5);
}

#[test]
fn controller_forwards_equalizer_only_when_capable() {
    struct EqPlayer {
        equalizer_cap: bool,
        calls: Arc<Mutex<Vec<Option<EqSettings>>>>,
    }
    impl AudioPlayer for EqPlayer {
        fn capabilities(&self) -> PlayerCaps {
            PlayerCaps {
                equalizer: self.equalizer_cap,
                ..PlayerCaps::default()
            }
        }
        fn load(&self, _req: LoadRequest) {}
        fn set_paused(&self, _paused: bool) {}
        fn seek(&self, _position_ms: u64) {}
        fn set_speed(&self, _speed: f64) {}
        fn set_volume(&self, _volume: f32) {}
        fn set_equalizer(&self, eq: Option<EqSettings>) {
            self.calls.lock().expect("lock").push(eq);
        }
    }

    let eq_calls = Arc::new(Mutex::new(Vec::new()));
    let mut capable = PlaybackController::from_audio_player(
        EqPlayer {
            equalizer_cap: true,
            calls: eq_calls.clone(),
        },
        PlayQueue::with_seed(1),
    );
    let settings = with_band(2, 4.0);
    capable.set_equalizer(Some(settings));
    assert_eq!(*eq_calls.lock().expect("lock"), vec![Some(settings)]);

    let no_eq_calls = Arc::new(Mutex::new(Vec::new()));
    let mut incapable = PlaybackController::from_audio_player(
        EqPlayer {
            equalizer_cap: false,
            calls: no_eq_calls.clone(),
        },
        PlayQueue::with_seed(1),
    );
    incapable.set_equalizer(Some(settings));
    assert!(no_eq_calls.lock().expect("lock").is_empty());
}
