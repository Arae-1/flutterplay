// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of the tests of `tst_equalizer.cpp` that run mpv.
//! The tests of the filter string, the headroom, and the presets are in the crate `flutterplay_playback`.

mod common;

use std::collections::BTreeMap;
use std::time::Duration;

use common::{Harness, is_ended, is_error, is_loaded, rms, write_sine};
use flutterplay_mpv::{Options, PlayerEvent};
use flutterplay_platform::EqSettings;
use flutterplay_playback::PlaybackState;
use tempfile::TempDir;

const WAIT: Duration = Duration::from_millis(20_000);
const RATE: u32 = 44100;

struct Files {
    dir: TempDir,
    renders: u32,
}

fn with_band(band: usize, gain_db: f64) -> EqSettings {
    let mut settings = EqSettings {
        enabled: true,
        auto_headroom: false,
        ..EqSettings::default()
    };
    settings.gains_db[band] = gain_db;
    settings
}

fn is_applied(event: &PlayerEvent) -> bool {
    matches!(event, PlayerEvent::EqualizerUpdated { .. })
}

fn last_applied_live(h: &Harness) -> bool {
    h.events
        .iter()
        .rev()
        .find_map(|event| match event {
            PlayerEvent::EqualizerUpdated { live } => Some(*live),
            _ => None,
        })
        .expect("an equalizer update")
}

fn states_since(h: &Harness, mark: usize) -> Vec<PlaybackState> {
    h.events[mark..]
        .iter()
        .filter_map(|event| match event {
            PlayerEvent::StateChanged(state) => Some(*state),
            _ => None,
        })
        .collect()
}

impl Files {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
            renders: 0,
        }
    }

    fn sine(&self, name: &str, hz: f64, seconds: f64, sample_rate: u32) -> String {
        write_sine(&self.dir.path().join(name), hz, seconds, sample_rate)
    }

    /// Play a file through the equalizer with the output "pcm".
    /// This output is faster than real time. Measure the level.
    fn rendered_level(&mut self, settings: &EqSettings, input: &str) -> f64 {
        let output = self.dir.path().join(format!("out-{}.wav", self.renders));
        self.renders += 1;
        let mut extra_options = BTreeMap::new();
        extra_options.insert(
            "ao-pcm-file".to_owned(),
            output.to_str().unwrap().to_owned(),
        );
        // The output has the format of the file: mono, with 16 bit samples.
        extra_options.insert("audio-format".to_owned(), "s16".to_owned());
        extra_options.insert("audio-channels".to_owned(), "mono".to_owned());
        let mut h = Harness::new(&Options {
            audio_output: "pcm".to_owned(),
            audio_device: String::new(),
            extra_options,
            ..Options::default()
        });
        h.player.set_equalizer(settings);
        h.player.load(input, false, 0.0);
        if !h.wait_signal(WAIT, |h| h.count_since(0, is_ended) >= 1) {
            return -1.0;
        }
        // Close the player so that mpv writes the file.
        drop(h);
        rms(&output, 0.5, 1.5, RATE)
    }
}

#[test]
fn mpv_applies_the_gain_of_a_band() {
    let mut files = Files::new();
    let input = files.sine("sine1k.wav", 1000.0, 3.0, RATE);
    let flat = files.rendered_level(&EqSettings::default(), &input);
    assert!(flat > 1000.0);
    // +6 dB at the center frequency of the band doubles the amplitude.
    let boosted = files.rendered_level(&with_band(5, 6.0), &input);
    assert!((boosted / flat - 2.0).abs() < 0.06, "{}", boosted / flat);
    // A band far from the tone does not change it.
    let other = files.rendered_level(&with_band(0, 12.0), &input);
    assert!((other / flat - 1.0).abs() < 0.03, "{}", other / flat);
    // A cut of 6 dB halves the amplitude.
    let cut = files.rendered_level(&with_band(5, -6.0), &input);
    assert!((cut / flat - 0.5).abs() < 0.03, "{}", cut / flat);
}

#[test]
fn files_with_a_low_sample_rate_are_resampled_and_work() {
    let mut files = Files::new();
    // The bands at 8 kHz and 16 kHz are above half of the rate of these files.
    // They shall not break the chain.
    let low = files.sine("sine1k-8k.wav", 1000.0, 3.0, 8000);
    let mid = files.sine("sine1k-32k.wav", 1000.0, 3.0, 32000);
    for input in [low, mid] {
        let flat = files.rendered_level(&EqSettings::default(), &input);
        assert!(flat > 1000.0);
        let boosted = files.rendered_level(&with_band(5, 6.0), &input);
        assert!(
            (boosted / flat - 2.0).abs() < 0.08,
            "{input} {}",
            boosted / flat
        );
        // Bands that are above half of the rate keep a normal gain, and the sound has no break.
        let mut high_bands = with_band(9, 12.0);
        high_bands.gains_db[8] = 12.0;
        assert!((files.rendered_level(&high_bands, &input) / flat - 1.0).abs() < 0.05);
    }
}

#[test]
fn live_changes_of_all_bands_work_with_a_low_sample_rate() {
    let files = Files::new();
    let input = files.sine("sine-low-long.wav", 440.0, 30.0, 8000);
    let mut h = Harness::null();
    let mut settings = EqSettings {
        enabled: true,
        ..EqSettings::default()
    };
    h.player.set_equalizer(&settings);
    assert!(h.wait_until(WAIT, |h| h.count_since(0, is_applied) == 1));
    h.player.load(&input, false, 0.0);
    assert!(h.wait_until(WAIT, |h| h.player.state() == PlaybackState::Playing));
    assert!(h.wait_until(WAIT, |h| h.player.time_pos().unwrap_or(0.0) > 0.3));
    for band in 0..EqSettings::BANDS {
        settings.gains_db[band] = 3.0;
        h.player.set_equalizer(&settings);
        assert!(h.wait_until(WAIT, |h| h.count_since(0, is_applied) == 2 + band));
        assert!(last_applied_live(&h));
    }
    h.wait(Duration::from_millis(500));
    assert_eq!(h.player.state(), PlaybackState::Playing);
}

#[test]
fn an_equalizer_that_is_off_does_not_change_the_sound() {
    let mut files = Files::new();
    let input = files.sine("sine1k-off.wav", 1000.0, 3.0, RATE);
    let flat = files.rendered_level(&EqSettings::default(), &input);
    let mut off = with_band(5, 12.0);
    off.enabled = false;
    assert!((files.rendered_level(&off, &input) / flat - 1.0).abs() < 0.01);
}

#[test]
fn preamp_and_headroom_move_the_level() {
    let mut files = Files::new();
    let input = files.sine("sine1k-preamp.wav", 1000.0, 3.0, RATE);
    let flat = files.rendered_level(&EqSettings::default(), &input);
    let mut preamp = with_band(5, 0.0);
    preamp.preamp_db = -6.0;
    assert!((files.rendered_level(&preamp, &input) / flat - 0.5).abs() < 0.03);
    // With the automatic headroom, a boost of one band does not make the tone louder than the flat curve.
    let mut headroom = with_band(5, 6.0);
    headroom.auto_headroom = true;
    let level = files.rendered_level(&headroom, &input);
    assert!((level / flat - 1.0).abs() < 0.08, "{}", level / flat);
}

#[test]
fn changes_while_a_file_plays_go_to_the_live_filters() {
    let files = Files::new();
    let input = files.sine("sine-long.wav", 440.0, 30.0, RATE);
    let mut h = Harness::null();

    // No equalizer in the chain: the switch on builds it once, with no file loaded.
    let mut settings = EqSettings {
        enabled: true,
        ..EqSettings::default()
    };
    h.player.set_equalizer(&settings);
    assert!(h.wait_until(WAIT, |h| h.count_since(0, is_applied) == 1));
    assert!(!last_applied_live(&h));

    h.player.load(&input, false, 0.0);
    assert!(h.wait_until(WAIT, |h| h.player.state() == PlaybackState::Playing));
    assert!(h.wait_until(WAIT, |h| h.player.time_pos().unwrap_or(0.0) > 0.3));
    assert_eq!(h.count_since(0, is_applied), 1);
    let states_mark = h.events.len();

    // Gains change while the file plays. The filters take them live: no new chain, no restart of the file.
    for step in 1..=5_usize {
        settings.gains_db[step] = step as f64;
        h.player.set_equalizer(&settings);
        assert!(h.wait_until(WAIT, |h| h.count_since(0, is_applied) == 1 + step));
        assert!(last_applied_live(&h));
    }
    settings.preamp_db = -3.0;
    h.player.set_equalizer(&settings);
    assert!(h.wait_until(WAIT, |h| h.count_since(0, is_applied) == 7));
    assert!(last_applied_live(&h));
    // A switch off, and on again, also goes to the live filters.
    settings.enabled = false;
    h.player.set_equalizer(&settings);
    assert!(h.wait_until(WAIT, |h| h.count_since(0, is_applied) == 8));
    assert!(last_applied_live(&h));
    settings.enabled = true;
    h.player.set_equalizer(&settings);
    assert!(h.wait_until(WAIT, |h| h.count_since(0, is_applied) == 9));
    assert!(last_applied_live(&h));
    // The same values again need no command.
    h.player.set_equalizer(&settings);
    h.wait(Duration::from_millis(200));
    assert_eq!(h.count_since(0, is_applied), 9);

    assert_eq!(h.count_since(0, is_loaded), 1);
    assert!(states_since(&h, states_mark).is_empty());
    assert_eq!(h.player.state(), PlaybackState::Playing);
    assert_eq!(h.count_since(0, is_error), 0);
    assert!(h.player.time_pos().unwrap_or(0.0) > 0.3);
}

#[test]
fn a_switch_on_while_a_file_plays_builds_the_chain_once() {
    let files = Files::new();
    let input = files.sine("sine-long2.wav", 440.0, 30.0, RATE);
    let mut h = Harness::null();
    h.player.load(&input, false, 0.0);
    assert!(h.wait_until(WAIT, |h| h.player.state() == PlaybackState::Playing));
    let mut settings = with_band(2, 4.0);
    h.player.set_equalizer(&settings);
    assert!(h.wait_until(WAIT, |h| h.count_since(0, is_applied) == 1));
    assert!(!last_applied_live(&h));
    // The chain is there now. The next change is live.
    settings.gains_db[2] = 5.0;
    h.player.set_equalizer(&settings);
    assert!(h.wait_until(WAIT, |h| h.count_since(0, is_applied) == 2));
    assert!(last_applied_live(&h));
    assert_eq!(h.count_since(0, is_loaded), 1);
}

#[test]
fn a_new_file_gets_the_latest_values() {
    let files = Files::new();
    let first = files.sine("sine-first.wav", 440.0, 2.0, RATE);
    let second = files.sine("sine-second.wav", 440.0, 3.0, RATE);
    let mut h = Harness::null();
    let mut settings = with_band(2, 4.0);
    h.player.set_equalizer(&settings);
    assert!(h.wait_until(WAIT, |h| h.count_since(0, is_applied) == 1));

    h.player.load(&first, false, 0.0);
    h.player.set_next(&second, "", 0.0);
    assert!(h.wait_until(WAIT, |h| h.count_since(0, is_loaded) == 1));
    settings.gains_db[2] = 7.0;
    h.player.set_equalizer(&settings);
    assert!(h.wait_until(WAIT, |h| h.count_since(0, is_applied) == 2));
    assert!(last_applied_live(&h));
    // The chain of the second file comes from the older value of "af". The player writes the new
    // values when the file starts.
    assert!(h.wait_until(WAIT, |h| h.count_since(0, is_loaded) == 2));
    assert!(h.wait_until(WAIT, |h| h.count_since(0, is_applied) == 3));
    assert!(!last_applied_live(&h));
    // Now the value of "af" is up to date. No more writes follow.
    h.wait(Duration::from_millis(300));
    assert_eq!(h.count_since(0, is_applied), 3);
}
