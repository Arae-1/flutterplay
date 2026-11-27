// SPDX-License-Identifier: GPL-3.0-or-later

use flutterplay_playback::{ReplayGainMode, ReplayGainSettings};
use flutterplay_types::Song;

fn song_with(track_gain: f64, album_gain: f64, track_peak: f64, album_peak: f64) -> Song {
    Song {
        id: "s".to_owned(),
        replay_gain_track_gain: track_gain,
        replay_gain_album_gain: album_gain,
        replay_gain_track_peak: track_peak,
        replay_gain_album_peak: album_peak,
        ..Song::default()
    }
}

fn settings(mode: ReplayGainMode) -> ReplayGainSettings {
    ReplayGainSettings {
        mode,
        ..ReplayGainSettings::default()
    }
}

#[test]
fn off_gives_no_gain() {
    let mut off = settings(ReplayGainMode::Off);
    off.preamp_db = 5.0;
    off.fallback_db = -3.0;
    assert_eq!(off.gain_db(&song_with(-6.0, -7.0, 0.9, 0.9), true), 0.0);
    assert_eq!(
        off.gain_db(&song_with(f64::NAN, f64::NAN, f64::NAN, f64::NAN), false),
        0.0
    );
}

#[test]
fn track_mode_uses_the_track_gain() {
    let song = song_with(-6.5, -9.0, f64::NAN, f64::NAN);
    assert_eq!(settings(ReplayGainMode::Track).gain_db(&song, true), -6.5);
    assert_eq!(settings(ReplayGainMode::Track).gain_db(&song, false), -6.5);
}

#[test]
fn album_mode_uses_the_album_gain_or_the_track_gain() {
    assert_eq!(
        settings(ReplayGainMode::Album).gain_db(&song_with(-6.5, -9.0, f64::NAN, f64::NAN), false),
        -9.0
    );
    assert_eq!(
        settings(ReplayGainMode::Album)
            .gain_db(&song_with(-6.5, f64::NAN, f64::NAN, f64::NAN), false),
        -6.5
    );
}

#[test]
fn track_mode_does_not_use_the_album_gain() {
    let mut track = settings(ReplayGainMode::Track);
    track.fallback_db = -4.0;
    assert_eq!(
        track.gain_db(&song_with(f64::NAN, -9.0, f64::NAN, f64::NAN), false),
        -4.0
    );
}

#[test]
fn auto_mode_follows_the_order_of_the_queue() {
    let song = song_with(-6.5, -9.0, f64::NAN, f64::NAN);
    assert_eq!(settings(ReplayGainMode::Auto).gain_db(&song, true), -9.0);
    assert_eq!(settings(ReplayGainMode::Auto).gain_db(&song, false), -6.5);
}

#[test]
fn preamp_is_added_to_the_gain() {
    let mut track = settings(ReplayGainMode::Track);
    track.preamp_db = 2.5;
    assert_eq!(
        track.gain_db(&song_with(-6.0, f64::NAN, f64::NAN, f64::NAN), false),
        -3.5
    );
}

#[test]
fn a_song_without_data_gets_the_fallback_without_the_preamp() {
    let mut track = settings(ReplayGainMode::Track);
    track.preamp_db = 5.0;
    track.fallback_db = -7.0;
    assert_eq!(
        track.gain_db(&song_with(f64::NAN, f64::NAN, f64::NAN, f64::NAN), false),
        -7.0
    );
    track.fallback_db = 0.0;
    assert_eq!(
        track.gain_db(&song_with(f64::NAN, f64::NAN, f64::NAN, f64::NAN), false),
        0.0
    );
}

#[test]
fn clipping_prevention_limits_the_peak() {
    let mut track = settings(ReplayGainMode::Track);
    let limit = -20.0 * 0.8_f64.log10();
    assert_eq!(
        track.gain_db(&song_with(3.0, f64::NAN, 0.8, f64::NAN), false),
        limit
    );
    assert_eq!(
        track.gain_db(&song_with(1.0, f64::NAN, 0.8, f64::NAN), false),
        1.0
    );
    assert!(track.gain_db(&song_with(0.0, f64::NAN, 2.0, f64::NAN), false) < -6.0);
    assert_eq!(
        track.gain_db(&song_with(3.0, f64::NAN, f64::NAN, f64::NAN), false),
        0.0
    );
    assert_eq!(
        track.gain_db(&song_with(-3.0, f64::NAN, f64::NAN, f64::NAN), false),
        -3.0
    );
    track.preamp_db = 4.0;
    assert_eq!(
        track.gain_db(&song_with(0.0, f64::NAN, 0.8, f64::NAN), false),
        limit
    );
}

#[test]
fn album_gain_uses_the_album_peak() {
    let album = settings(ReplayGainMode::Album);
    assert_eq!(
        album.gain_db(&song_with(8.0, 8.0, 1.0, 0.5), false),
        -20.0 * 0.5_f64.log10()
    );
    assert_eq!(
        album.gain_db(&song_with(8.0, f64::NAN, 0.5, 1.0), false),
        -20.0 * 0.5_f64.log10()
    );
}

#[test]
fn clipping_prevention_can_be_off() {
    let mut track = settings(ReplayGainMode::Track);
    track.prevent_clipping = false;
    assert_eq!(
        track.gain_db(&song_with(3.0, f64::NAN, 0.8, f64::NAN), false),
        3.0
    );
    assert_eq!(
        track.gain_db(&song_with(3.0, f64::NAN, f64::NAN, f64::NAN), false),
        3.0
    );
}

#[test]
fn gain_stays_in_the_range_of_mpv() {
    let mut track = settings(ReplayGainMode::Track);
    track.prevent_clipping = false;
    assert_eq!(
        track.gain_db(&song_with(40.0, f64::NAN, f64::NAN, f64::NAN), false),
        ReplayGainSettings::MAX_GAIN_DB
    );
    assert_eq!(
        track.gain_db(&song_with(-200.0, f64::NAN, f64::NAN, f64::NAN), false),
        ReplayGainSettings::MIN_GAIN_DB
    );
}

#[test]
fn values_are_moved_to_their_ranges() {
    let mut wild = settings(ReplayGainMode::Album);
    wild.preamp_db = 99.0;
    wild.fallback_db = -99.0;
    assert_eq!(wild.clamped().preamp_db, ReplayGainSettings::MAX_PREAMP_DB);
    assert_eq!(
        wild.clamped().fallback_db,
        ReplayGainSettings::MIN_FALLBACK_DB
    );
    wild.preamp_db = f64::NAN;
    assert_eq!(wild.clamped().preamp_db, 0.0);
    assert_eq!(wild.clamped().mode, ReplayGainMode::Album);
}
