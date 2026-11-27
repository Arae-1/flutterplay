// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of `tst_analysisfilter.cpp`: the measurement filter of the visualiser in a real mpv core.

mod common;

use std::sync::Mutex;
use std::time::{Duration, Instant};

use common::{Harness, Tone, is_ended, write_tones};
use flutterplay_mpv::PlayerEvent;
use flutterplay_platform::{AnalysisFrame, EqSettings};
use flutterplay_playback::{AnalysisFrameExt, BarLevels, EndReason};
use tempfile::TempDir;

/// The tests share CPU and real-time audio filter timing, so serialize them like `tst_groupplayback.rs`.
static SERIAL: Mutex<()> = Mutex::new(());

struct Run {
    h: Harness,
}

impl Run {
    fn new() -> Self {
        Self { h: Harness::null() }
    }

    fn frames(&self) -> Vec<AnalysisFrame> {
        self.h
            .events
            .iter()
            .filter_map(|event| match event {
                PlayerEvent::AnalysisReady(frame) => Some(*frame),
                _ => None,
            })
            .collect()
    }

    /// Ask for the levels for `milliseconds`, about 30 times a second.
    fn poll(&mut self, milliseconds: u64) {
        let timer = Instant::now();
        while timer.elapsed() < Duration::from_millis(milliseconds) {
            self.h.player.request_analysis();
            self.h.wait(Duration::from_millis(33));
        }
    }
}

struct Files {
    dir: TempDir,
    count: u32,
}

impl Files {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
            count: 0,
        }
    }

    fn file(&mut self, tones: &[Tone], seconds: f64, square: bool) -> String {
        let path = self.dir.path().join(format!("tone{}.wav", self.count));
        self.count += 1;
        write_tones(&path, tones, seconds, square, 44100, 1)
    }

    /// Play a file with the filter on and give the levels after the first second.
    fn measure(&self, path: &str, equalizer: Option<&EqSettings>) -> Option<AnalysisFrame> {
        let mut session = Run::new();
        if let Some(equalizer) = equalizer {
            session.h.player.set_equalizer(equalizer);
        }
        session.h.player.set_analysis_enabled(true);
        session.h.player.load(path, false, 0.0);
        session.poll(1800);
        session.frames().last().copied()
    }
}

fn tone(band: usize, amplitude: f64) -> Tone {
    Tone {
        hz: AnalysisFrame::band_frequency(band),
        amplitude,
    }
}

fn loudest_band(frame: &AnalysisFrame) -> usize {
    let mut best = 0;
    for (index, level) in frame.band_db.iter().enumerate() {
        if *level > frame.band_db[best] {
            best = index;
        }
    }
    best
}

#[test]
fn a_sine_lands_in_its_bar() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut files = Files::new();
    for band in [3, 12, 20, 29] {
        let path = files.file(&[tone(band, 0.5)], 6.0, false);
        let frame = files
            .measure(&path, None)
            .unwrap_or_else(|| panic!("no levels for band {band}"));
        assert_eq!(loudest_band(&frame), band);
        // The RMS of a sine of the amplitude 0.5 is -9 dB.
        // The file is mono. The change to stereo gives each channel -3 dB.
        // The band-pass filter has no loss at the center.
        assert!(
            (frame.band_db[band] + 12.0).abs() < 1.5,
            "{}",
            frame.band_db[band]
        );
        // The bands that are far away have no part of the tone.
        assert!(frame.band_db[band] - frame.band_db[(band + 16) % 32] > 40.0);
    }
}

#[test]
fn two_tones_give_two_peaks() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut files = Files::new();
    let path = files.file(&[tone(6, 0.4), tone(24, 0.2)], 6.0, false);
    let frame = files.measure(&path, None).expect("levels");
    assert_eq!(loudest_band(&frame), 6);
    // The second tone is 6 dB lower, and it is a clear peak above its neighbours.
    assert!(((frame.band_db[6] - frame.band_db[24]) - 6.0).abs() < 1.5);
    assert!(frame.band_db[24] > frame.band_db[22] + 10.0);
    assert!(frame.band_db[24] > frame.band_db[26] + 10.0);
}

#[test]
fn silence_gives_no_level() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut files = Files::new();
    let path = files.file(&[], 6.0, false);
    let frame = files.measure(&path, None).expect("levels");
    for db in frame.band_db {
        assert_eq!(db, AnalysisFrame::SILENCE_DB);
    }
    assert_eq!(frame.minimum, 0.0);
    assert_eq!(frame.maximum, 0.0);
    let mut bars = BarLevels::default();
    bars.update(&frame, 0.033);
    assert!(bars.is_silent());
}

#[test]
fn a_full_scale_sine_is_at_the_top_of_the_scale() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut files = Files::new();
    let path = files.file(&[tone(14, 1.0)], 6.0, false);
    let frame = files.measure(&path, None).expect("levels");
    assert_eq!(loudest_band(&frame), 14);
    // The RMS of a full scale sine is -3 dB, and -6 dB after the change from mono to stereo. The
    // extreme samples are 0.71 for the same reason.
    assert!(frame.band_db[14] > -6.5, "{}", frame.band_db[14]);
    assert!(frame.maximum > 0.69);
    assert!(frame.minimum < -0.69);
    assert_eq!(BarLevels::height_from_db(frame.band_db[14]), 1.0);
}

#[test]
fn a_stereo_file_keeps_its_level() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let files = Files::new();
    // The same tone in both channels: the mono mix has the full level. The RMS of a sine of the
    // amplitude 0.5 is -9 dB.
    let path = write_tones(
        &files.dir.path().join("stereo.wav"),
        &[tone(9, 0.5)],
        6.0,
        false,
        44100,
        2,
    );
    let frame = files.measure(&path, None).expect("levels");
    assert_eq!(loudest_band(&frame), 9);
    assert!((frame.band_db[9] + 9.0).abs() < 1.5, "{}", frame.band_db[9]);
    assert!(frame.maximum > 0.49 && frame.maximum < 0.51);
}

#[test]
fn a_clipped_signal_stays_in_the_ranges() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut files = Files::new();
    // Three loud tones add to a value far above full scale. The file clips.
    let tones = [
        Tone {
            hz: 200.0,
            amplitude: 1.0,
        },
        Tone {
            hz: 1000.0,
            amplitude: 1.0,
        },
        Tone {
            hz: 5000.0,
            amplitude: 1.0,
        },
    ];
    let path = files.file(&tones, 6.0, true);
    let frame = files.measure(&path, None).expect("levels");
    assert!(frame.maximum <= 1.0);
    assert!(frame.minimum >= -1.0);
    let mut bars = BarLevels::default();
    for _ in 0..20 {
        bars.update(&frame, 0.033);
    }
    for height in bars.heights() {
        assert!((0.0..=1.0).contains(height));
    }
}

#[test]
fn the_levels_follow_the_equalizer() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut files = Files::new();
    // The same tone with and without a boost of 12 dB at 1 kHz. The measurement comes after the equalizer.
    let path = files.file(
        &[Tone {
            hz: 1000.0,
            amplitude: 0.1,
        }],
        6.0,
        false,
    );
    let flat = files.measure(&path, None).expect("levels");
    let mut boost = EqSettings {
        enabled: true,
        auto_headroom: false,
        ..EqSettings::default()
    };
    boost.gains_db[5] = 12.0; // The band at 1 kHz.
    let boosted = files.measure(&path, Some(&boost)).expect("levels");
    let band = loudest_band(&flat);
    assert_eq!(loudest_band(&boosted), band);
    assert!(
        ((boosted.band_db[band] - flat.band_db[band]) - 12.0).abs() < 2.5,
        "flat {} boosted {}",
        flat.band_db[band],
        boosted.band_db[band]
    );
}

#[test]
fn a_live_change_of_the_equalizer_works_while_the_filter_is_on() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut files = Files::new();
    let mut session = Run::new();
    let mut settings = EqSettings {
        enabled: true,
        auto_headroom: false,
        ..EqSettings::default()
    };
    session.h.player.set_equalizer(&settings);
    session.h.player.set_analysis_enabled(true);
    let path = files.file(
        &[Tone {
            hz: 1000.0,
            amplitude: 0.1,
        }],
        12.0,
        false,
    );
    session.h.player.load(&path, false, 0.0);
    session.poll(1500);
    let newest = *session.frames().last().expect("levels");
    let band = loudest_band(&newest);
    let before = newest.band_db[band];

    settings.gains_db[5] = 12.0;
    session.h.player.set_equalizer(&settings);
    let mark = session.frames().len();
    session.poll(1500);
    let newest = *session
        .frames()
        .get(mark..)
        .and_then(<[_]>::last)
        .expect("levels");
    assert!(
        ((newest.band_db[band] - before) - 12.0).abs() < 2.5,
        "before {before} after {}",
        newest.band_db[band]
    );
}

#[test]
fn the_filter_is_in_the_chain_only_while_it_is_on() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut files = Files::new();
    let mut session = Run::new();
    assert!(!session.h.player.analysis_enabled());
    let path = files.file(
        &[Tone {
            hz: 1000.0,
            amplitude: 0.3,
        }],
        12.0,
        false,
    );
    session.h.player.load(&path, false, 0.0);
    session.poll(1500);
    assert_eq!(session.frames().len(), 0); // No filter: no data, and no request goes to mpv.

    session.h.player.set_analysis_enabled(true);
    assert!(session.h.player.analysis_enabled());
    session.poll(1500);
    assert!(session.frames().len() > 5);

    session.h.player.set_analysis_enabled(false);
    session.h.wait(Duration::from_millis(300));
    let frames_before = session.frames().len();
    session.poll(1000);
    assert_eq!(session.frames().len(), frames_before);
}

#[test]
fn the_sound_keeps_playing_with_the_filter_on() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut files = Files::new();
    let mut session = Run::new();
    session.h.player.set_analysis_enabled(true);
    let path = files.file(
        &[Tone {
            hz: 440.0,
            amplitude: 0.3,
        }],
        1.0,
        false,
    );
    session.h.player.load(&path, false, 0.0);
    assert!(session.h.wait_until(
        Duration::from_millis(20_000),
        |h| h.count_since(0, is_ended) >= 1
    ));
    let ended = session.h.since(0, is_ended);
    assert!(matches!(
        ended[0],
        PlayerEvent::FileEnded {
            reason: EndReason::EndOfFile,
            ..
        }
    ));
}

#[test]
fn a_source_with_another_sample_rate_works() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let files = Files::new();
    let path = write_tones(
        &files.dir.path().join("rate22.wav"),
        &[tone(10, 0.5)],
        6.0,
        false,
        22050,
        1,
    );
    let frame = files.measure(&path, None).expect("levels");
    assert_eq!(loudest_band(&frame), 10);
}
