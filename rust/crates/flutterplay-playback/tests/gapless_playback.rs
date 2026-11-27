// SPDX-License-Identifier: GPL-3.0-or-later

mod common;

use common::{FakeControllerRig, make_songs};
use flutterplay_playback::{ControllerEvent, DeckPlayer, PlaybackState};
use flutterplay_queue::{RepeatMode, ShuffleStyle};

fn has_gap(states: &[PlaybackState]) -> bool {
    states.contains(&PlaybackState::Stopped) || states.contains(&PlaybackState::Loading)
}

#[test]
fn the_next_song_starts_without_a_stop() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["t1", "t2", "t3"], 2000)));
    rig.play_and_load();
    rig.primary.clear_histories();

    rig.finish_active_track();
    rig.finish_active_track();
    assert_eq!(rig.controller.queue().current_index(), Some(2));
    rig.emit_active_position(400);
    assert!(!has_gap(&rig.primary.state_history()));
    assert!(rig.controller.is_playing());
    assert!(!rig.controller.is_loading());
    assert_eq!(rig.primary.continues_history(), vec![true, true]);

    rig.finish_active_track();
    assert!(!rig.controller.is_playing());
    assert_eq!(rig.primary.playback_state(), PlaybackState::Stopped);
    assert_eq!(rig.primary.continues_history(), vec![true, true, false]);
    assert!(!rig.primary.has_next());
}

#[test]
fn every_song_of_a_gapless_change_is_a_play() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["t1", "t2"], 2000)));
    rig.play_and_load();
    rig.primary.clear_histories();

    rig.finish_active_track();
    assert_eq!(rig.controller.queue().current_index(), Some(1));
    let began: Vec<String> = rig
        .events
        .iter()
        .filter_map(|e| match e {
            ControllerEvent::PlayBegan(song) => Some(song.id.clone()),
            _ => None,
        })
        .collect();
    let ended = rig
        .events
        .iter()
        .filter(|e| matches!(e, ControllerEvent::PlayEnded))
        .count();
    assert_eq!(began, vec!["t1", "t2"]);
    assert_eq!(ended, 0);
    assert!(!has_gap(&rig.primary.state_history()));

    rig.finish_active_track();
    let ended = rig
        .events
        .iter()
        .filter(|e| matches!(e, ControllerEvent::PlayEnded))
        .count();
    assert_eq!(ended, 1);
    assert_eq!(began.len(), 2);
}

#[test]
fn a_gapless_repeat_is_a_new_play_of_the_same_song() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["t1", "t2"], 2000)));
    rig.play_and_load();
    rig.primary.clear_histories();
    rig.controller.set_repeat(RepeatMode::One);

    rig.finish_active_track();
    rig.finish_active_track();
    let began: Vec<String> = rig
        .events
        .iter()
        .filter_map(|e| match e {
            ControllerEvent::PlayBegan(song) => Some(song.id.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(began, vec!["t1", "t1", "t2"]);
    assert!(!has_gap(&rig.primary.state_history()));
}

#[test]
fn the_next_file_is_set_for_the_song_that_follows() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["t1"], 2000)));
    rig.play_and_load();
    assert!(!rig.primary.has_next());

    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["t2"], 2000)));
    assert!(rig.primary.has_next());

    rig.controller.mutate_queue(|q| q.remove_at(1));
    assert!(!rig.primary.has_next());
}

#[test]
fn removing_the_next_song_sets_the_song_after_it() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["t1", "t2", "t3"], 2000)));
    rig.play_and_load();
    rig.primary.clear_histories();
    assert!(rig.primary.has_next());

    rig.controller.mutate_queue(|q| q.remove_at(1));
    assert!(rig.primary.has_next());
    rig.finish_active_track();
    assert_eq!(rig.controller.current_song().expect("song").id, "t3");
    assert_eq!(rig.controller.queue().current_index(), Some(1));
    assert!(!has_gap(&rig.primary.state_history()));
    assert!(rig.controller.is_playing());
}

#[test]
fn moving_the_next_song_sets_the_new_next_song() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["t1", "t2", "t3"], 2000)));
    rig.play_and_load();
    rig.primary.clear_histories();

    rig.controller.mutate_queue(|q| q.move_entry(2, 1));
    rig.finish_active_track();
    assert_eq!(rig.controller.current_song().expect("song").id, "t3");
    assert!(!has_gap(&rig.primary.state_history()));
}

#[test]
fn play_next_sets_the_new_next_song() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["t1", "t2"], 2000)));
    rig.play_and_load();
    rig.primary.clear_histories();

    rig.controller
        .mutate_queue(|q| q.play_next(make_songs(&["t4"], 2000)));
    rig.finish_active_track();
    assert_eq!(rig.controller.current_song().expect("song").id, "t4");
    assert!(!has_gap(&rig.primary.state_history()));
}

#[test]
fn shuffle_changes_the_next_song() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.mutate_queue(|q| {
        q.seed_random(2);
        q.append(make_songs(&["t1", "t2", "t3", "t4"], 2000));
    });
    rig.play_and_load();
    rig.primary.clear_histories();

    rig.controller.set_shuffle(true);
    assert!(rig.primary.has_next());
    let expected = rig
        .controller
        .queue()
        .song_at(rig.controller.queue().next_index().expect("next"))
        .expect("song")
        .id
        .clone();
    rig.finish_active_track();
    assert_eq!(rig.controller.current_song().expect("song").id, expected);
    assert!(!has_gap(&rig.primary.state_history()));

    rig.controller.set_shuffle(false);
    let row_order_next = rig
        .controller
        .queue()
        .song_at(rig.controller.queue().next_index().expect("next"))
        .expect("song")
        .id
        .clone();
    rig.finish_active_track();
    assert_eq!(
        rig.controller.current_song().expect("song").id,
        row_order_next
    );
    assert!(!has_gap(&rig.primary.state_history()));
}

#[test]
fn another_shuffle_style_changes_the_next_song() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.mutate_queue(|q| {
        q.seed_random(3);
        q.append(make_songs(&["t1", "t2", "t3", "t4"], 2000));
        q.set_shuffle(true);
    });
    rig.play_and_load();
    rig.primary.clear_histories();

    rig.controller
        .mutate_queue(|q| q.set_shuffle_style(ShuffleStyle::ByAlbum));
    let expected = rig
        .controller
        .queue()
        .song_at(rig.controller.queue().next_index().expect("next"))
        .expect("song")
        .id
        .clone();
    rig.finish_active_track();
    assert_eq!(rig.controller.current_song().expect("song").id, expected);
    assert!(!has_gap(&rig.primary.state_history()));
}

#[test]
fn repeat_one_repeats_without_a_stop() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["t1", "t2"], 2000)));
    rig.play_and_load();
    rig.primary.clear_histories();
    rig.controller.set_repeat(RepeatMode::One);
    assert!(rig.primary.has_next());

    rig.finish_active_track();
    assert_eq!(rig.controller.queue().current_index(), Some(0));
    assert_eq!(rig.controller.queue().repeat(), RepeatMode::One);

    rig.finish_active_track();
    assert_eq!(rig.controller.queue().current_index(), Some(1));
    assert_eq!(rig.controller.queue().repeat(), RepeatMode::Off);
    assert!(!has_gap(&rig.primary.state_history()));
}

#[test]
fn repeat_count_changes_the_prefetched_repeats() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.mutate_queue(|q| {
        q.append(make_songs(&["t1", "t2"], 2000));
        q.set_repeat(RepeatMode::One);
    });
    rig.play_and_load();
    rig.primary.clear_histories();
    rig.controller.mutate_queue(|q| q.set_repeat_count(2));

    rig.finish_active_track();
    rig.finish_active_track();
    assert_eq!(rig.controller.queue().current_index(), Some(0));

    rig.finish_active_track();
    assert_eq!(rig.controller.queue().current_index(), Some(1));
    assert_eq!(rig.controller.queue().repeat(), RepeatMode::Off);
    assert!(!has_gap(&rig.primary.state_history()));
}

#[test]
fn repeat_all_with_one_song_repeats_without_a_stop() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["t1"], 2000)));
    rig.play_and_load();
    rig.primary.clear_histories();
    assert!(!rig.primary.has_next());

    rig.controller.set_repeat(RepeatMode::All);
    assert!(rig.primary.has_next());
    rig.finish_active_track();
    rig.finish_active_track();
    assert_eq!(rig.controller.queue().current_index(), Some(0));
    assert!(rig.controller.is_playing());
    assert!(!has_gap(&rig.primary.state_history()));
}

#[test]
fn repeat_all_goes_back_to_the_first_song_without_a_stop() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.mutate_queue(|q| {
        q.append(make_songs(&["t1", "t2"], 2000));
        q.set_repeat(RepeatMode::All);
        q.set_current_index(1);
    });
    rig.play_and_load();
    rig.primary.clear_histories();
    assert!(rig.primary.has_next());

    rig.finish_active_track();
    assert_eq!(rig.controller.queue().current_index(), Some(0));
    assert!(!has_gap(&rig.primary.state_history()));
}

#[test]
fn stop_after_current_removes_the_next_file() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["t1", "t2"], 2000)));
    rig.play_and_load();
    assert!(rig.primary.has_next());

    rig.controller
        .mutate_queue(|q| q.set_stop_after_current(true));
    assert!(!rig.primary.has_next());

    rig.finish_active_track();
    assert!(!rig.controller.is_playing());
    assert_eq!(rig.controller.queue().current_index(), Some(1));
    assert!(!rig.controller.queue().modes().stop_after_current());
    assert_eq!(rig.primary.continues_history(), vec![false]);
}

#[test]
fn clearing_stop_after_current_sets_the_next_file_again() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.mutate_queue(|q| {
        q.append(make_songs(&["t1", "t2"], 2000));
        q.set_stop_after_current(true);
    });
    rig.play_and_load();
    rig.primary.clear_histories();
    assert!(!rig.primary.has_next());

    rig.controller
        .mutate_queue(|q| q.set_stop_after_current(false));
    assert!(rig.primary.has_next());
    rig.finish_active_track();
    assert_eq!(rig.controller.queue().current_index(), Some(1));
    assert!(!has_gap(&rig.primary.state_history()));
}

#[test]
fn the_end_of_the_queue_has_no_next_file() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["t1", "t2"], 2000)));
    rig.play_and_load();
    rig.finish_active_track();
    assert_eq!(rig.controller.queue().current_index(), Some(1));
    assert!(!rig.primary.has_next());
    rig.controller.mutate_queue(|q| q.remove_at(0));
    assert!(!rig.primary.has_next());
}

#[test]
fn auto_continue_asks_at_the_end_of_the_queue() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller.mutate_queue(|q| {
        q.append(make_songs(&["t1"], 2000));
        q.set_auto_continue(true);
    });
    rig.play_and_load();
    assert!(!rig.primary.has_next());

    rig.finish_active_track();
    assert!(
        rig.events
            .iter()
            .any(|e| matches!(e, ControllerEvent::MoreSongsNeeded(_)))
    );
    rig.controller.continue_with(make_songs(&["t2"], 2000));
    rig.finish_active_load();
    assert_eq!(rig.controller.queue().current_index(), Some(1));
    assert!(rig.controller.is_playing());
    assert_eq!(rig.primary.playback_state(), PlaybackState::Playing);
}

#[test]
fn a_jump_sets_the_song_after_the_new_song() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["t1", "t2", "t3", "t4"], 2000)));
    rig.play_and_load();
    rig.controller.play_index(2);
    rig.pump();
    assert!(rig.primary.has_next());
    rig.finish_active_load();
    rig.primary.clear_histories();

    rig.finish_active_track();
    assert_eq!(rig.controller.queue().current_index(), Some(3));
    assert!(!has_gap(&rig.primary.state_history()));
    assert!(!rig.primary.has_next());
}

#[test]
fn clearing_the_queue_stops_and_leaves_no_next_file() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["t1", "t2"], 2000)));
    rig.play_and_load();
    assert!(rig.primary.has_next());

    rig.controller.mutate_queue(|q| q.clear());
    rig.pump();
    assert!(!rig.primary.has_next());
    assert!(!rig.controller.is_playing());
}

#[test]
fn pausing_keeps_the_next_file() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["t1", "t2"], 2000)));
    rig.play_and_load();
    rig.controller.pause();
    rig.pump();
    assert!(rig.primary.has_next());

    rig.controller.play();
    rig.pump();
    rig.finish_active_track();
    assert_eq!(rig.controller.queue().current_index(), Some(1));
    assert!(rig.controller.is_playing());
}

#[test]
fn a_song_that_fails_in_the_prefetch_is_skipped() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["t1", "gone", "t3"], 2000)));
    rig.play_and_load();

    // t1 transitions to gone, which fails and steps to t3.
    rig.finish_active_track();
    rig.finish_active_load();
    assert_eq!(rig.controller.queue().current_index(), Some(2));
    assert!(
        rig.events
            .iter()
            .any(|e| matches!(e, ControllerEvent::ErrorOccurred(_)))
    );
    assert!(rig.controller.is_playing());
    assert_eq!(rig.primary.playback_state(), PlaybackState::Playing);
    rig.emit_active_position(400);
    assert!(rig.controller.position_ms() > 300);

    rig.finish_active_track();
    assert!(!rig.controller.is_playing());
}

#[test]
fn a_song_that_fails_at_the_end_of_the_queue_stops() {
    let mut rig = FakeControllerRig::new(false);
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["t1", "gone"], 2000)));
    rig.play_and_load();

    rig.finish_active_track();
    assert!(!rig.controller.is_playing());
    assert_eq!(rig.controller.queue().current_index(), Some(1));
    assert_eq!(rig.primary.playback_state(), PlaybackState::Stopped);
    assert!(!rig.primary.has_next());
}

#[test]
fn a_bare_next_song_is_armed_once_its_fill_ends() {
    let mut rig = FakeControllerRig::new(false);
    // A record without artist and album: the core fills it from the library, and the next song waits for that answer.
    let mut bare = make_songs(&["b"], 2000);
    bare[0].artist_id.clear();
    bare[0].album_id.clear();
    // The core fills the bare songs, so it sets the rule of the fill before the queue changes.
    rig.controller
        .set_fill_rule(flutterplay_types::Song::is_bare);
    rig.controller.mutate_queue(|q| {
        q.append(make_songs(&["t1"], 2000));
        q.append(bare);
    });
    rig.play_and_load();
    assert!(
        rig.primary.next_track().is_none(),
        "a bare song is not armed before its fill ends"
    );

    // The fill ends without the song (the library does not know it). The song is armed once.
    rig.controller.settle_bare_songs(&["b".to_owned()]);
    let armed = rig
        .primary
        .next_track()
        .expect("the bare song is armed when its fill ends");

    // A second settle does not arm the song again: the token stays.
    rig.controller.settle_bare_songs(&["b".to_owned()]);
    assert_eq!(rig.primary.next_track().map(|t| t.token), Some(armed.token));
}
