// SPDX-License-Identifier: GPL-3.0-or-later

use flutterplay_playback::{
    AnalysisFrame, AnalysisMetadata, BarLevels, WaveformColumn, WaveformHistory,
    analysis_filter_spec, analysis_property, band_frequency, parse_analysis,
};

fn metadata_with(band_db: f32, minimum: f32, maximum: f32) -> AnalysisMetadata {
    let mut metadata = AnalysisMetadata::new();
    metadata.insert("lavfi.astats.1.Min_level".to_owned(), minimum.to_string());
    metadata.insert("lavfi.astats.1.Max_level".to_owned(), maximum.to_string());
    for band in 0..AnalysisFrame::BANDS {
        metadata.insert(
            format!("lavfi.astats.{}.RMS_level", band + 2),
            band_db.to_string(),
        );
    }
    metadata
}

fn frame_with_band(band: usize, db: f32) -> AnalysisFrame {
    let mut frame = AnalysisFrame::silent();
    frame.band_db[band] = db;
    frame
}

#[test]
fn there_are_32_bands_from_40hz_to_16khz() {
    assert_eq!(AnalysisFrame::BANDS, 32);
    assert!(band_frequency(0) > AnalysisFrame::LOW_HZ);
    assert!(band_frequency(31) < AnalysisFrame::HIGH_HZ);
    let expected_ratio =
        (AnalysisFrame::HIGH_HZ / AnalysisFrame::LOW_HZ).powf(1.0 / AnalysisFrame::BANDS as f64);
    for band in 1..AnalysisFrame::BANDS {
        let ratio = band_frequency(band) / band_frequency(band - 1);
        assert!((ratio - expected_ratio).abs() < 1e-9);
    }
}

#[test]
fn the_filter_entry_has_its_own_label_and_one_band_pass_for_each_band() {
    let spec = analysis_filter_spec();
    assert!(spec.starts_with("@viz:lavfi=["));
    assert!(spec.ends_with(']'));
    assert_eq!(analysis_property(), "af-metadata/viz");
    assert_eq!(spec.matches("bandpass=").count(), 2 * AnalysisFrame::BANDS);
    assert_eq!(spec.matches("astats=").count(), 1);
    assert_eq!(spec.matches('[').count(), spec.matches(']').count());
    assert!(spec.contains("pan=stereo|c0=c33|c1=c34"));
}

#[test]
fn the_filter_entry_has_no_locale_dependent_numbers() {
    let spec = analysis_filter_spec();
    for part in spec.split(';') {
        if let Some(after) = part.split("bandpass=f=").nth(1) {
            let freq = after.split(':').next().expect("freq field");
            assert!(!freq.contains(','));
            assert!(freq.contains('.'));
        }
    }
}

#[test]
fn parses_the_metadata_of_one_block() {
    let frame = parse_analysis(&metadata_with(-30.0, -0.25, 0.5)).expect("valid frame");
    for &band_db in &frame.band_db {
        assert_eq!(band_db, -30.0);
    }
    assert_eq!(frame.minimum, -0.25);
    assert_eq!(frame.maximum, 0.5);
}

#[test]
fn the_empty_metadata_gives_no_frame() {
    assert!(parse_analysis(&AnalysisMetadata::new()).is_none());
}

#[test]
fn metadata_with_a_missing_band_gives_no_frame() {
    let mut metadata = metadata_with(-30.0, -0.5, 0.5);
    metadata.remove("lavfi.astats.17.RMS_level");
    assert!(parse_analysis(&metadata).is_none());
    let mut metadata = metadata_with(-30.0, -0.5, 0.5);
    metadata.remove("lavfi.astats.1.Max_level");
    assert!(parse_analysis(&metadata).is_none());
}

#[test]
fn silence_is_minus_infinity() {
    let mut metadata = metadata_with(-30.0, 0.0, 0.0);
    metadata.insert("lavfi.astats.5.RMS_level".to_owned(), "-inf".to_owned());
    metadata.insert("lavfi.astats.6.RMS_level".to_owned(), "-1000".to_owned());
    let frame = parse_analysis(&metadata).expect("valid frame");
    assert_eq!(frame.band_db[3], AnalysisFrame::SILENCE_DB);
    assert_eq!(frame.band_db[4], AnalysisFrame::SILENCE_DB);
}

#[test]
fn a_value_that_is_not_a_number_gives_no_frame() {
    let mut metadata = metadata_with(-30.0, -0.5, 0.5);
    metadata.insert("lavfi.astats.3.RMS_level".to_owned(), "text".to_owned());
    assert!(parse_analysis(&metadata).is_none());
}

#[test]
fn the_extreme_samples_stay_in_the_range() {
    let frame = parse_analysis(&metadata_with(-6.0, -4.0, 7.0)).expect("valid frame");
    assert_eq!(frame.minimum, -1.0);
    assert_eq!(frame.maximum, 1.0);
}

#[test]
fn the_height_follows_the_scale_of_db() {
    assert_eq!(BarLevels::height_from_db(BarLevels::FLOOR_DB), 0.0);
    assert_eq!(BarLevels::height_from_db(BarLevels::CEILING_DB), 1.0);
    assert_eq!(
        BarLevels::height_from_db((BarLevels::FLOOR_DB + BarLevels::CEILING_DB) / 2.0),
        0.5
    );
    assert_eq!(BarLevels::height_from_db(AnalysisFrame::SILENCE_DB), 0.0);
    assert_eq!(BarLevels::height_from_db(0.0), 1.0);
    assert_eq!(BarLevels::height_from_db(12.0), 1.0);
    assert_eq!(BarLevels::height_from_db(f32::NAN), 0.0);
}

#[test]
fn silence_gives_bars_of_height_zero() {
    let mut bars = BarLevels::new();
    assert!(bars.is_silent());
    bars.update(&AnalysisFrame::silent(), 0.033);
    assert!(bars.is_silent());
}

#[test]
fn a_tone_raises_only_its_bar() {
    let mut bars = BarLevels::new();
    for _ in 0..30 {
        bars.update(&frame_with_band(10, -20.0), 0.033);
    }
    assert!(bars.heights()[10] > 0.8);
    for bar in 0..BarLevels::BARS {
        if bar != 10 {
            assert_eq!(bars.heights()[bar], 0.0);
        }
    }
}

#[test]
fn two_tones_raise_two_bars() {
    let mut bars = BarLevels::new();
    let mut frame = frame_with_band(5, -25.0);
    frame.band_db[20] = -35.0;
    for _ in 0..30 {
        bars.update(&frame, 0.033);
    }
    assert!(bars.heights()[5] > bars.heights()[20]);
    assert!(bars.heights()[20] > 0.4);
    assert_eq!(bars.heights()[12], 0.0);
}

#[test]
fn a_level_above_the_ceiling_clips_at_one() {
    let mut bars = BarLevels::new();
    for _ in 0..60 {
        bars.update(&frame_with_band(3, 6.0), 0.033);
    }
    assert!(bars.heights()[3] <= 1.0);
    assert!(bars.heights()[3] > 0.99);
}

#[test]
fn a_bar_rises_faster_than_it_falls() {
    let mut rising = BarLevels::new();
    rising.update(&frame_with_band(0, -15.0), 0.033);
    let after_one_step = rising.heights()[0];
    assert!(after_one_step > 0.6);

    let mut falling = BarLevels::new();
    for _ in 0..60 {
        falling.update(&frame_with_band(0, -15.0), 0.033);
    }
    assert_eq!(falling.heights()[0], 1.0);
    falling.update(&AnalysisFrame::silent(), 0.033);
    let after_fall = falling.heights()[0];
    assert!(after_fall < 1.0);
    assert!(after_fall > 0.7);
}

#[test]
fn the_bars_fall_to_zero_and_stay_there() {
    let mut bars = BarLevels::new();
    for _ in 0..30 {
        bars.update(&frame_with_band(7, -20.0), 0.033);
    }
    assert!(!bars.is_silent());
    let mut last = bars.heights()[7];
    let mut steps = 0;
    while !bars.is_silent() && steps < 1000 {
        bars.fall(0.033);
        assert!(bars.heights()[7] <= last);
        last = bars.heights()[7];
        steps += 1;
    }
    assert!(bars.is_silent());
    assert!(steps < 150);
}

#[test]
fn a_long_step_needs_no_more_than_one_step() {
    let mut bars = BarLevels::new();
    bars.update(&frame_with_band(2, -15.0), 10.0);
    assert_eq!(bars.heights()[2], 1.0);
    bars.fall(10.0);
    assert_eq!(bars.heights()[2], 0.0);
}

#[test]
fn a_negative_step_changes_nothing() {
    let mut bars = BarLevels::new();
    bars.update(&frame_with_band(2, -15.0), -1.0);
    assert_eq!(bars.heights()[2], 0.0);
}

#[test]
fn reset_clears_the_bars() {
    let mut bars = BarLevels::new();
    bars.update(&frame_with_band(2, -15.0), 1.0);
    bars.reset();
    assert!(bars.is_silent());
    assert_eq!(bars.height_list().len(), BarLevels::BARS);
}

#[test]
fn the_waveform_keeps_the_newest_columns_at_the_end() {
    let mut history = WaveformHistory::new();
    assert!(history.is_silent());
    assert_eq!(history.columns().len(), WaveformHistory::COLUMNS);
    history.push(-0.5, 0.25);
    history.push(-0.1, 0.9);
    let columns = history.columns();
    assert_eq!(columns.len(), WaveformHistory::COLUMNS);
    assert_eq!(columns[columns.len() - 1].maximum, 0.9);
    assert_eq!(columns[columns.len() - 2].minimum, -0.5);
    assert!(!history.is_silent());
}

#[test]
fn the_waveform_clips_and_orders_the_values() {
    let mut history = WaveformHistory::new();
    history.push(3.0, -3.0);
    let column = *history.columns().last().expect("last column");
    assert_eq!(column.minimum, -1.0);
    assert_eq!(column.maximum, 1.0);
    history.push(f32::NAN, f32::NAN);
    assert_eq!(
        *history.columns().last().expect("last column"),
        WaveformColumn::default()
    );
}

#[test]
fn the_waveform_becomes_silent_after_enough_silence() {
    let mut history = WaveformHistory::new();
    history.push(-1.0, 1.0);
    for _ in 0..WaveformHistory::COLUMNS {
        history.push_silence();
    }
    assert!(history.is_silent());
    history.push(-1.0, 1.0);
    history.reset();
    assert!(history.is_silent());
}

#[test]
fn parses_stereo_left_and_right_channels_when_present() {
    let mut metadata = metadata_with(-30.0, -0.25, 0.5);
    metadata.insert("lavfi.astats.34.RMS_level".to_owned(), "-18.5".to_owned());
    metadata.insert("lavfi.astats.35.RMS_level".to_owned(), "-24.0".to_owned());
    let frame = parse_analysis(&metadata).expect("valid frame");
    assert_eq!(frame.left_db, -18.5);
    assert_eq!(frame.right_db, -24.0);
}

#[test]
fn missing_stereo_channels_default_to_silence() {
    let frame = parse_analysis(&metadata_with(-30.0, -0.25, 0.5)).expect("valid frame");
    assert_eq!(frame.left_db, AnalysisFrame::SILENCE_DB);
    assert_eq!(frame.right_db, AnalysisFrame::SILENCE_DB);
}

#[test]
fn sensitivity_and_tilt_adjust_bar_heights() {
    use flutterplay_playback::BarLevelsConfig;
    let mut flat = BarLevels::new();
    let mut tilted = BarLevels::new();
    tilted.set_config(BarLevelsConfig {
        sensitivity_db: 6.0,
        frequency_tilt_db: 6.0,
        ..BarLevelsConfig::DEFAULT
    });

    let mut frame = AnalysisFrame::silent();
    frame.band_db[0] = -40.0;
    frame.band_db[31] = -40.0;
    flat.update(&frame, 1.0);
    tilted.update(&frame, 1.0);

    // Sensitivity raises band 0; sensitivity + tilt raises band 31 even more.
    assert!(tilted.heights()[0] > flat.heights()[0]);
    assert!(tilted.heights()[31] > tilted.heights()[0]);
}

#[test]
fn peak_hold_stays_above_falling_bar_then_decays() {
    use flutterplay_playback::BarLevelsConfig;
    let mut bars = BarLevels::new();
    bars.set_config(BarLevelsConfig {
        peak_hold_secs: 0.2,
        peak_fall_speed: 2.0,
        ..BarLevelsConfig::DEFAULT
    });
    bars.update(&frame_with_band(4, -15.0), 1.0);
    assert!((bars.heights()[4] - 1.0).abs() < 0.01);
    assert!((bars.peaks()[4] - 1.0).abs() < 0.01);

    // During hold period, peak stays at 1.0 while bar falls.
    bars.fall(0.1);
    assert!(bars.heights()[4] < 0.8);
    assert!((bars.peaks()[4] - 1.0).abs() < 0.01);

    // After hold expires, peak falls to 0.
    for _ in 0..40 {
        bars.fall(0.05);
    }
    assert!(bars.is_silent());
}

#[test]
fn stereo_levels_and_peaks_track_lr_channels() {
    let mut bars = BarLevels::new();
    let mut frame = AnalysisFrame::silent();
    frame.left_db = -20.0;
    frame.right_db = -35.0;
    bars.update(&frame, 1.0);
    assert!(bars.left_level() > bars.right_level());
    assert!(bars.left_peak() >= bars.left_level());
    assert!(bars.right_peak() >= bars.right_level());
    bars.reset();
    assert_eq!(bars.left_level(), 0.0);
    assert_eq!(bars.right_peak(), 0.0);
}

#[test]
fn resample_and_symmetry_work_for_all_modes() {
    use flutterplay_playback::{Symmetry, apply_symmetry, resample_bands};
    let src: Vec<f32> = (0..32).map(|i| i as f32 / 31.0).collect();

    let up = resample_bands(&src, 64);
    assert_eq!(up.len(), 64);
    assert!(up.iter().all(|&v| (0.0..=1.0).contains(&v)));
    assert!(up[0] < 0.05 && up[63] > 0.95);

    let down = resample_bands(&src, 16);
    assert_eq!(down.len(), 16);
    assert!(down[0] < 0.05 && down[15] > 0.95);

    let rev = apply_symmetry(&src, Symmetry::Reversed);
    assert_eq!(rev[0], 1.0);
    assert_eq!(rev[31], 0.0);

    let center_out = apply_symmetry(&src, Symmetry::CenterOut);
    assert!((center_out[0] - center_out[31]).abs() < 1e-4);
    assert!(center_out[15] < center_out[0]);

    let edges_in = apply_symmetry(&src, Symmetry::EdgesIn);
    assert!((edges_in[0] - edges_in[31]).abs() < 1e-4);
    assert!(edges_in[15] > edges_in[0]);
}

#[test]
fn demo_frame_produces_lively_valid_values() {
    use flutterplay_playback::demo_frame;
    let f1 = demo_frame(0.5);
    let f2 = demo_frame(1.25);
    assert_ne!(f1, f2);
    assert!(f1.band_db.iter().all(|&db| db > AnalysisFrame::SILENCE_DB));
    assert!(f1.left_db > AnalysisFrame::SILENCE_DB);
    assert!(f1.right_db > AnalysisFrame::SILENCE_DB);
    assert!(f1.minimum < 0.0 && f1.maximum > 0.0);
}
