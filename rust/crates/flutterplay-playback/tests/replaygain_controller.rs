// SPDX-License-Identifier: GPL-3.0-or-later

mod common;

use common::FakeControllerRig;
use flutterplay_playback::{DeckPlayer, ReplayGainMode, ReplayGainSettings};
use flutterplay_types::Song;

fn rg_song(id: &str, album_id: &str, track_gain: f64, album_gain: f64) -> Song {
    Song {
        id: id.to_owned(),
        title: id.to_owned(),
        album_id: album_id.to_owned(),
        duration_ms: 2000,
        replay_gain_track_gain: track_gain,
        replay_gain_album_gain: album_gain,
        ..Song::default()
    }
}

fn make_rg_rig(mode: ReplayGainMode, songs: Vec<Song>) -> FakeControllerRig {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.set_replay_gain(ReplayGainSettings {
        mode,
        prevent_clipping: false,
        ..ReplayGainSettings::default()
    });
    rig.controller.mutate_queue(|q| q.append(songs));
    rig
}

fn set_mode(rig: &mut FakeControllerRig, mode: ReplayGainMode) {
    let mut settings = *rig.controller.replay_gain();
    settings.mode = mode;
    rig.controller.set_replay_gain(settings);
}

#[test]
fn each_song_plays_with_its_own_gain() {
    let mut rig = make_rg_rig(
        ReplayGainMode::Track,
        vec![rg_song("a", "x", -2.0, 0.0), rg_song("b", "x", -8.0, 0.0)],
    );
    rig.play_and_load();
    assert_eq!(rig.primary.gain(), -2.0);
    rig.finish_active_track();
    assert_eq!(rig.primary.gain(), -8.0);
}

#[test]
fn off_gives_no_gain() {
    let mut rig = make_rg_rig(
        ReplayGainMode::Off,
        vec![rg_song("a", "x", -2.0, -3.0), rg_song("b", "x", -8.0, -9.0)],
    );
    rig.play_and_load();
    assert_eq!(rig.primary.gain(), 0.0);
    rig.finish_active_track();
    assert_eq!(rig.primary.gain(), 0.0);
}

#[test]
fn a_change_of_the_mode_reaches_the_next_song_before_it_starts() {
    let mut rig = make_rg_rig(
        ReplayGainMode::Track,
        vec![rg_song("a", "x", 0.0, 0.0), rg_song("b", "x", 0.0, -6.0)],
    );
    rig.play_and_load();
    set_mode(&mut rig, ReplayGainMode::Album);
    assert_eq!(rig.primary.gain(), 0.0);
    rig.finish_active_track();
    assert_eq!(rig.primary.gain(), -6.0);
}

#[test]
fn a_change_of_the_mode_reaches_the_song_that_plays() {
    let mut rig = make_rg_rig(
        ReplayGainMode::Track,
        vec![rg_song("a", "x", 0.0, -6.0), rg_song("b", "x", 0.0, 0.0)],
    );
    rig.play_and_load();
    assert_eq!(rig.primary.gain(), 0.0);
    set_mode(&mut rig, ReplayGainMode::Album);
    assert_eq!(rig.primary.gain(), -6.0);
    assert_eq!(rig.primary.loaded_urls().len(), 1);
    set_mode(&mut rig, ReplayGainMode::Off);
    assert_eq!(rig.primary.gain(), 0.0);
}

#[test]
fn the_preamp_reaches_the_song_that_plays_and_the_next_song() {
    let mut rig = make_rg_rig(
        ReplayGainMode::Track,
        vec![rg_song("a", "x", -6.0, 0.0), rg_song("b", "x", -4.0, 0.0)],
    );
    rig.play_and_load();
    let mut settings = *rig.controller.replay_gain();
    settings.preamp_db = 3.0;
    rig.controller.set_replay_gain(settings);
    assert_eq!(rig.primary.gain(), -3.0);
    rig.finish_active_track();
    assert_eq!(rig.primary.gain(), -1.0);
}

#[test]
fn a_song_without_data_gets_the_fallback_gain() {
    let mut rig = make_rg_rig(
        ReplayGainMode::Track,
        vec![
            rg_song("a", "x", -6.0, 0.0),
            rg_song("b", "x", f64::NAN, f64::NAN),
        ],
    );
    let mut settings = *rig.controller.replay_gain();
    settings.fallback_db = -5.0;
    settings.preamp_db = 3.0;
    rig.controller.set_replay_gain(settings);
    rig.play_and_load();
    assert_eq!(rig.primary.gain(), -3.0);
    rig.finish_active_track();
    assert_eq!(rig.primary.gain(), -5.0);
}

#[test]
fn auto_mode_uses_the_album_gain_in_the_order_of_the_album() {
    let mut rig = make_rg_rig(
        ReplayGainMode::Auto,
        vec![rg_song("a", "x", 0.0, -1.0), rg_song("b", "x", 0.0, -6.0)],
    );
    rig.play_and_load();
    assert_eq!(rig.primary.gain(), -1.0);
    rig.finish_active_track();
    assert_eq!(rig.primary.gain(), -6.0);
}

#[test]
fn auto_mode_uses_the_track_gain_for_a_song_that_is_alone_in_its_album() {
    let mut rig = make_rg_rig(
        ReplayGainMode::Auto,
        vec![rg_song("a", "x", 0.0, -1.0), rg_song("b", "y", -2.0, -6.0)],
    );
    rig.play_and_load();
    assert_eq!(rig.primary.gain(), 0.0);
    rig.finish_active_track();
    assert_eq!(rig.primary.gain(), -2.0);
}

#[test]
fn shuffle_during_the_prefetch_changes_the_gain_of_the_next_song() {
    let mut rig = make_rg_rig(
        ReplayGainMode::Auto,
        vec![rg_song("a", "x", 0.0, 0.0), rg_song("b", "x", -2.0, -6.0)],
    );
    rig.play_and_load();
    rig.controller.set_shuffle(true);
    assert_eq!(rig.controller.queue().next_index(), Some(1));
    rig.finish_active_track();
    assert_eq!(rig.primary.gain(), -2.0);
}

#[test]
fn a_song_inserted_as_next_replaces_the_loaded_next_song() {
    let mut rig = make_rg_rig(
        ReplayGainMode::Auto,
        vec![rg_song("a", "x", 0.0, 0.0), rg_song("b", "x", -1.0, -6.0)],
    );
    rig.play_and_load();
    rig.controller
        .mutate_queue(|q| q.play_next(vec![rg_song("c", "y", -4.0, 0.0)]));
    assert_eq!(rig.controller.queue().count(), 3);
    rig.finish_active_track();
    assert_eq!(rig.primary.gain(), -4.0);
    rig.finish_active_track();
    assert_eq!(rig.primary.gain(), -1.0);
}

#[test]
fn new_data_of_the_song_that_plays_reaches_the_gain_without_a_load() {
    let mut rig = make_rg_rig(
        ReplayGainMode::Track,
        vec![
            rg_song("a", "x", f64::NAN, f64::NAN),
            rg_song("b", "x", f64::NAN, f64::NAN),
        ],
    );
    rig.play_and_load();
    assert_eq!(rig.primary.gain(), 0.0);

    rig.controller.mutate_queue(|q| {
        q.update_song("a", |song| song.replay_gain_track_gain = -5.0);
    });
    assert_eq!(rig.primary.gain(), -5.0);
    assert_eq!(rig.primary.loaded_urls().len(), 1);

    rig.controller.mutate_queue(|q| {
        q.update_song("b", |song| song.replay_gain_track_gain = -7.0);
    });
    rig.finish_active_track();
    assert_eq!(rig.primary.gain(), -7.0);
}

#[test]
fn a_jump_of_the_user_loads_the_song_with_its_gain() {
    let mut rig = make_rg_rig(
        ReplayGainMode::Track,
        vec![rg_song("a", "x", -2.0, 0.0), rg_song("b", "x", -8.0, 0.0)],
    );
    rig.play_and_load();
    rig.controller.next();
    rig.pump();
    rig.finish_active_load();
    assert_eq!(rig.primary.gain(), -8.0);
    rig.controller.previous();
    rig.pump();
    rig.finish_active_load();
    assert_eq!(rig.primary.gain(), -2.0);
}

#[test]
fn a_song_that_ends_the_queue_needs_no_next_gain() {
    let mut rig = make_rg_rig(ReplayGainMode::Track, vec![rg_song("a", "x", -2.0, 0.0)]);
    rig.play_and_load();
    assert!(!rig.primary.has_next());
    set_mode(&mut rig, ReplayGainMode::Album);
    assert!(!rig.primary.has_next());
}
