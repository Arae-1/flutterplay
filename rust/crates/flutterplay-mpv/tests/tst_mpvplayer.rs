// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of `tst_mpvplayer.cpp`.
//! These tests start a real mpv core with the null audio output. The null output plays in real time.

mod common;

use std::time::{Duration, Instant};

use common::{
    Harness, WAIT, is_ended, is_error, is_loaded, is_restarted, is_stream_info, write_click_track,
};
use flutterplay_mpv::PlayerEvent;
use flutterplay_playback::{EndReason, PlaybackState, StreamInfo};
use tempfile::TempDir;

struct Fixture {
    dir: TempDir,
    track: String,
    short_track: String,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let track = dir.path().join("long.wav");
        let short_track = dir.path().join("short.wav");
        write_click_track(&track, 30);
        write_click_track(&short_track, 2);
        Self {
            track: track.to_str().unwrap().to_owned(),
            short_track: short_track.to_str().unwrap().to_owned(),
            dir,
        }
    }

    fn missing(&self) -> String {
        self.dir
            .path()
            .join("missing.wav")
            .to_str()
            .unwrap()
            .to_owned()
    }
}

fn states(harness: &Harness) -> Vec<PlaybackState> {
    harness
        .events
        .iter()
        .filter_map(|event| match event {
            PlayerEvent::StateChanged(state) => Some(*state),
            _ => None,
        })
        .collect()
}

fn ended_at(harness: &Harness, index: usize) -> (EndReason, bool, String) {
    match harness.since(0, is_ended)[index] {
        PlayerEvent::FileEnded {
            reason,
            continues,
            next_id,
        } => (*reason, *continues, next_id.clone()),
        _ => unreachable!(),
    }
}

fn last_stream_info(harness: &Harness) -> Option<StreamInfo> {
    harness.events.iter().rev().find_map(|event| match event {
        PlayerEvent::StreamInfoChanged(info) => Some(info.clone()),
        _ => None,
    })
}

#[test]
fn starts_stopped() {
    let harness = Harness::null();
    assert_eq!(harness.player.state(), PlaybackState::Stopped);
    assert!(harness.player.audio_pts().is_none());
}

#[test]
fn loads_and_plays() {
    let files = Fixture::new();
    let mut h = Harness::null();
    h.player.load(&files.track, false, 0.0);
    assert!(h.wait_signal_count(0, 1, is_loaded));
    assert!(h.wait_until(WAIT, |h| h.player.state() == PlaybackState::Playing));
    assert!(h.wait_until(WAIT, |h| h.player.duration().is_some()));
    assert!((h.player.duration().unwrap() - 30.0).abs() < 0.01);
}

#[test]
fn loads_held_paused() {
    let files = Fixture::new();
    let mut h = Harness::null();
    h.player.load(&files.track, true, 0.0);
    assert!(h.wait_signal_count(0, 1, is_loaded));
    assert!(h.wait_until(WAIT, |h| h.player.state() == PlaybackState::Paused));
}

#[test]
fn seeks_exactly() {
    let files = Fixture::new();
    let mut h = Harness::null();
    h.player.load(&files.track, true, 0.0);
    assert!(h.wait_signal_count(0, 1, is_loaded));

    let mark = h.events.len();
    h.player.seek(12.345);
    assert!(h.wait_signal_count(mark, 1, is_restarted));
    let position = h.player.time_pos().expect("a position");
    assert!((position - 12.345).abs() < 0.01, "{position}");
}

#[test]
fn pause_stops_position() {
    let files = Fixture::new();
    let mut h = Harness::null();
    h.player.load(&files.track, false, 0.0);
    assert!(h.wait_signal_count(0, 1, is_loaded));
    h.wait(Duration::from_millis(300));

    h.player.set_paused(true);
    assert!(h.wait_until(WAIT, |h| h.player.state() == PlaybackState::Paused));
    let before = h.player.audio_pts();
    h.wait(Duration::from_millis(400));
    let after = h.player.audio_pts();
    let (before, after) = (before.expect("a position"), after.expect("a position"));
    assert!((after - before).abs() < 0.02);

    h.player.set_paused(false);
    assert!(h.wait_until(WAIT, |h| h.player.state() == PlaybackState::Playing));
}

#[test]
fn speed_stays_for_the_next_file() {
    let files = Fixture::new();
    let mut h = Harness::null();
    h.player.load(&files.track, false, 0.0);
    assert!(h.wait_signal_count(0, 1, is_loaded));
    h.player.set_speed(1.5);
    assert!(h.wait_until(WAIT, |h| h.player.speed() == Some(1.5)));
    let mark = h.events.len();
    h.player.load(&files.track, false, 0.0);
    assert!(h.wait_signal_count(mark, 1, is_loaded));
    assert_eq!(h.player.speed(), Some(1.5));
}

#[test]
fn speed_accepts_the_limits_of_the_app() {
    let mut h = Harness::null();
    for speed in [0.25, 0.05 + 0.2, 4.0, 1.0] {
        h.player.set_speed(speed);
        assert!(
            h.wait_until(WAIT, |h| h.player.speed() == Some(speed)),
            "speed {speed}"
        );
    }
}

#[test]
fn pitch_correction_is_on_and_can_change() {
    let mut h = Harness::null();
    assert_eq!(h.player.pitch_correction(), Some(true));
    h.player.set_pitch_correction(false);
    assert!(h.wait_until(WAIT, |h| h.player.pitch_correction() == Some(false)));
    h.player.set_pitch_correction(true);
    assert!(h.wait_until(WAIT, |h| h.player.pitch_correction() == Some(true)));
}

#[test]
fn speed_changes_rate() {
    let files = Fixture::new();
    let mut h = Harness::null();
    h.player.load(&files.track, false, 0.0);
    assert!(h.wait_signal_count(0, 1, is_loaded));
    h.player.set_speed(2.0);
    h.wait(Duration::from_millis(300));
    assert_eq!(h.player.speed(), Some(2.0));

    let start = h.player.audio_pts();
    let timer = Instant::now();
    h.wait(Duration::from_millis(1000));
    let end = h.player.audio_pts();
    let wall = timer.elapsed().as_secs_f64();
    let (start, end) = (start.expect("a position"), end.expect("a position"));
    let rate = (end - start) / wall;
    assert!(rate > 1.9 && rate < 2.1, "{rate}");
}

#[test]
fn reports_end_of_file() {
    let files = Fixture::new();
    let mut h = Harness::null();
    h.player.load(&files.short_track, false, 0.0);
    assert!(h.wait_signal_count(0, 1, is_ended));
    assert_eq!(ended_at(&h, 0).0, EndReason::EndOfFile);
    assert!(h.wait_until(WAIT, |h| h.player.state() == PlaybackState::Stopped));
}

#[test]
fn reports_missing_file() {
    let files = Fixture::new();
    let mut h = Harness::null();
    h.player.load(&files.missing(), false, 0.0);
    assert!(h.wait_signal_count(0, 1, is_ended));
    assert_eq!(ended_at(&h, 0).0, EndReason::Error);
    assert!(h.count_since(0, is_error) > 0);
    assert_eq!(h.player.state(), PlaybackState::Stopped);
}

#[test]
fn plays_the_next_file_without_stopping() {
    let files = Fixture::new();
    let mut h = Harness::null();
    h.player.load(&files.short_track, false, 0.0);
    h.player.set_next(&files.short_track, "second", 0.0);
    assert!(h.player.has_next());
    assert!(h.wait_count(0, 2, is_loaded));
    // The first file ended and mpv went on at once. No stop and no new load show between the files.
    assert_eq!(h.count_since(0, is_ended), 1);
    assert_eq!(
        ended_at(&h, 0),
        (EndReason::EndOfFile, true, "second".to_owned())
    );
    assert!(!h.player.has_next());
    assert_eq!(
        states(&h),
        vec![PlaybackState::Loading, PlaybackState::Playing]
    );
    // The last file ends. Nothing follows.
    assert!(h.wait_count(0, 2, is_ended));
    let (_, continues, next_id) = ended_at(&h, 1);
    assert!(!continues);
    assert!(next_id.is_empty());
    assert!(h.wait_until(WAIT, |h| h.player.state() == PlaybackState::Stopped));
}

#[test]
fn removes_the_next_file() {
    let files = Fixture::new();
    let mut h = Harness::null();
    h.player.load(&files.short_track, false, 0.0);
    h.player.set_next(&files.short_track, "", 0.0);
    h.player.set_next("", "", 0.0);
    assert!(!h.player.has_next());
    assert!(h.wait_count(0, 1, is_ended));
    assert!(!ended_at(&h, 0).1);
    assert!(h.wait_until(WAIT, |h| h.player.state() == PlaybackState::Stopped));
    assert_eq!(h.count_since(0, is_loaded), 1);
}

#[test]
fn replaces_the_next_file() {
    let files = Fixture::new();
    let mut h = Harness::null();
    h.player.load(&files.short_track, false, 0.0);
    h.player.set_next(&files.missing(), "first", 0.0);
    h.player.set_next(&files.short_track, "second", 0.0);
    assert!(h.wait_count(0, 2, is_loaded));
    assert_eq!(h.count_since(0, is_ended), 1);
    assert_eq!(ended_at(&h, 0).2, "second");
}

#[test]
fn a_missing_next_file_ends_with_an_error() {
    let files = Fixture::new();
    let mut h = Harness::null();
    h.player.load(&files.short_track, false, 0.0);
    h.player.set_next(&files.missing(), "", 0.0);
    assert!(h.wait_count(0, 2, is_ended));
    assert!(ended_at(&h, 0).1);
    let (reason, continues, _) = ended_at(&h, 1);
    assert_eq!(reason, EndReason::Error);
    assert!(!continues);
    assert!(h.count_since(0, is_error) > 0);
    assert!(h.wait_until(WAIT, |h| h.player.state() == PlaybackState::Stopped));
}

#[test]
fn a_load_drops_the_next_file() {
    let files = Fixture::new();
    let mut h = Harness::null();
    h.player.load(&files.track, false, 0.0);
    assert!(h.wait_signal_count(0, 1, is_loaded));
    h.player.set_next(&files.short_track, "", 0.0);
    h.player.load(&files.short_track, false, 0.0);
    assert!(!h.player.has_next());
    assert!(h.wait_count(0, 2, is_ended));
    assert_eq!(ended_at(&h, 0).0, EndReason::Stopped);
    assert!(!ended_at(&h, 1).1);
    assert!(h.wait_until(WAIT, |h| h.player.state() == PlaybackState::Stopped));
}

#[test]
fn reports_the_stream_information() {
    let files = Fixture::new();
    let mut h = Harness::null();
    assert!(h.player.stream_info().is_empty());
    h.player.load(&files.track, false, 0.0);
    // The click track is 16 bit mono PCM at 8000 Hz: 128 kbit/s.
    assert!(h.wait_until(WAIT, |h| {
        h.player.stream_info().bit_rate > 0 && h.player.stream_info().channels > 0
    }));
    let info = h.player.stream_info().clone();
    assert_eq!(info.codec, "pcm_s16le");
    assert_eq!(info.sample_rate, 8000);
    assert_eq!(info.channels, 1);
    assert_eq!(info.bit_rate_kbps(), 128);
    assert!(h.count_since(0, is_stream_info) > 0);
    assert_eq!(last_stream_info(&h), Some(info));
    // A constant bit rate gives no more reports once the values are known.
    let count = h.count_since(0, is_stream_info);
    h.wait(Duration::from_millis(1500));
    assert_eq!(h.count_since(0, is_stream_info), count);
}

#[test]
fn removes_the_stream_information_at_once_on_load_and_stop() {
    let files = Fixture::new();
    let mut h = Harness::null();
    h.player.load(&files.track, false, 0.0);
    assert!(h.wait_until(WAIT, |h| h.player.stream_info().bit_rate > 0));
    let mark = h.events.len();
    h.player.load(&files.short_track, false, 0.0);
    h.collect();
    // Before mpv starts the new file.
    assert!(h.player.stream_info().is_empty());
    assert_eq!(h.count_since(mark, is_stream_info), 1);
    // The new file has the same codec, rate, and channels. The information shall be complete again.
    assert!(h.wait_until(WAIT, |h| {
        let info = h.player.stream_info();
        info.bit_rate > 0
            && info.channels == 1
            && info.sample_rate == 8000
            && info.codec == "pcm_s16le"
    }));
    h.player.stop();
    h.collect();
    assert!(h.player.stream_info().is_empty());
    // A late report of the old file does not come back.
    h.wait(Duration::from_millis(500));
    assert!(h.player.stream_info().is_empty());
}

#[test]
fn removes_the_stream_information_at_the_end_of_the_last_file() {
    let files = Fixture::new();
    let mut h = Harness::null();
    h.player.load(&files.short_track, false, 0.0);
    assert!(h.wait_until(WAIT, |h| h.player.stream_info().bit_rate > 0));
    assert!(h.wait_until(WAIT, |h| h.player.state() == PlaybackState::Stopped));
    assert!(h.player.stream_info().is_empty());
}

#[test]
fn gapless_next_file_does_not_inherit_prior_pause() {
    let files = Fixture::new();
    let mut h = Harness::null();
    h.player.set_paused(true);
    h.player.load(&files.short_track, false, 0.0);
    h.player.set_next(&files.short_track, "second", 0.0);
    assert!(h.wait_count(0, 2, is_loaded));
    assert_eq!(h.player.state(), PlaybackState::Playing);
    assert!(h.wait_count(0, 2, is_ended));
    assert!(h.wait_until(WAIT, |h| h.player.state() == PlaybackState::Stopped));
}

#[test]
fn async_pause_and_load_keep_latest_pause_intent() {
    let files = Fixture::new();
    let mut h = Harness::null();
    // Paused load immediately followed by unpause must play and continue gaplessly.
    h.player.load(&files.short_track, true, 0.0);
    h.player.set_paused(false);
    h.player.set_next(&files.short_track, "second", 0.0);
    assert!(h.wait_count(0, 2, is_loaded));
    assert_eq!(h.player.state(), PlaybackState::Playing);
    assert!(h.wait_count(0, 2, is_ended));
    assert!(h.wait_until(WAIT, |h| h.player.state() == PlaybackState::Stopped));

    // Pause + stop immediately followed by playing load must play and continue gaplessly.
    let mark = h.events.len();
    h.player.set_paused(true);
    h.player.stop();
    h.player.load(&files.short_track, false, 0.0);
    h.player.set_next(&files.short_track, "third", 0.0);
    assert!(h.wait_count(mark, 2, is_loaded));
    assert_eq!(h.player.state(), PlaybackState::Playing);
    assert!(h.wait_count(mark, 2, is_ended));
    assert!(h.wait_until(WAIT, |h| h.player.state() == PlaybackState::Stopped));
}
