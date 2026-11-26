// SPDX-License-Identifier: GPL-3.0-or-later
//! The tests of the play modes of the handle, with the fake server. The core has the rules of the modes. These tests check
//! that each call of the handle reaches the core and comes back in the `PlayerView`, and that "Play similar" works as the core says.
//!
//! The fake server answers `getSimilarSongs2` with the last songs of its library (last first) while the control field
//! `similarSongsAvailable` is true, and with an empty answer otherwise.

use araeplay_testserver::{FakeServerOptions, StateUpdate};

use crate::notices::NoticeView;
use crate::playback::{PlayerView, ShuffleStyleView};
use crate::test_support::{Fixture, block_on, wait_for};

/// The last song of the library of `Fixture::start(default options)`: 20 artists, 5 albums, 10 songs.
const LAST_SONG: &str = "s19-4-9";

fn player(fixture: &Fixture) -> PlayerView {
    fixture.collector.last_player().expect("a player state")
}

#[test]
fn each_play_mode_reaches_the_state_of_the_player() {
    let fixture = Fixture::start(FakeServerOptions::default());
    let handle = &fixture.handle;

    handle.set_shuffle_style(ShuffleStyleView::ByAlbum);
    handle.set_repeat_count(5);
    handle.set_stop_after_current(true);
    handle.set_auto_continue(true);
    handle.set_pitch_correction(false);
    wait_for("the modes", || {
        fixture.collector.last_player().is_some_and(|view| {
            view.shuffle_style == ShuffleStyleView::ByAlbum
                && view.repeat_count == 5
                && view.stop_after_current
                && view.auto_continue
                && !view.pitch_correction
        })
    });

    handle.set_shuffle_style(ShuffleStyleView::Weighted);
    handle.set_stop_after_current(false);
    handle.set_auto_continue(false);
    handle.set_pitch_correction(true);
    wait_for("the modes again", || {
        fixture.collector.last_player().is_some_and(|view| {
            view.shuffle_style == ShuffleStyleView::Weighted
                && !view.stop_after_current
                && !view.auto_continue
                && view.pitch_correction
        })
    });
}

#[test]
fn the_core_limits_the_repeat_count_from_1_to_10() {
    let fixture = Fixture::start(FakeServerOptions::default());
    fixture.handle.set_repeat_count(99);
    wait_for("the upper limit", || player(&fixture).repeat_count == 10);
    fixture.handle.set_repeat_count(0);
    wait_for("the lower limit", || player(&fixture).repeat_count == 1);
}

#[test]
fn play_similar_puts_the_song_first_and_the_songs_of_the_server_after_it() {
    let fixture = Fixture::start(FakeServerOptions::default());
    fixture
        .runtime
        .block_on(fixture.server.set_state(&StateUpdate {
            similar_songs_available: Some(true),
            ..StateUpdate::default()
        }))
        .expect("similar songs on");
    let album = fixture.albums(1).remove(0);
    let seed = fixture.song_ids(&album.id).remove(0);
    let before = fixture.player.loads().len();

    block_on(fixture.handle.play_similar(seed.clone()));

    wait_for("the new queue", || {
        fixture.collector.queue_song_ids().len() > 3
    });
    let queue = fixture.collector.queue_song_ids();
    assert_eq!(queue[0], seed);
    assert_eq!(queue[1], LAST_SONG);
    assert!(!queue[2..].contains(&seed));
    wait_for("the load of the seed", || {
        fixture.player.loads().len() > before
            && fixture.player.loads()[before]
                .url
                .contains(&format!("id={seed}"))
    });
}

#[test]
fn play_similar_with_no_similar_song_gives_a_message_and_keeps_the_queue() {
    let fixture = Fixture::start(FakeServerOptions::default());
    let album = fixture.albums(1).remove(0);
    let ids = fixture.song_ids(&album.id);
    fixture.handle.play_songs(ids.clone(), 0);
    wait_for("the queue", || fixture.collector.queue_song_ids() == ids);

    block_on(fixture.handle.play_similar(ids[0].clone()));

    wait_for("the message", || {
        fixture
            .collector
            .notices()
            .contains(&NoticeView::NoSimilarSongs)
    });
    assert_eq!(fixture.collector.queue_song_ids(), ids);
}

#[test]
fn play_similar_in_offline_mode_gives_the_offline_message() {
    let fixture = Fixture::start(FakeServerOptions::default());
    let album = fixture.albums(1).remove(0);
    let seed = fixture.song_ids(&album.id).remove(0);
    fixture.handle.set_offline_mode(true);
    wait_for("the offline mode", || {
        fixture
            .collector
            .last_offline()
            .is_some_and(|state| state.kind == crate::offline::OfflineKindView::Manual)
    });

    block_on(fixture.handle.play_similar(seed));

    wait_for("the message", || {
        fixture
            .collector
            .notices()
            .contains(&NoticeView::OfflineNotPossible)
    });
    assert!(fixture.collector.queue_song_ids().is_empty());
}

#[test]
fn play_similar_for_an_unknown_song_changes_nothing() {
    let fixture = Fixture::start(FakeServerOptions::default());
    block_on(fixture.handle.play_similar(String::new()));
    block_on(fixture.handle.play_similar("s999-9-9".to_owned()));
    assert!(fixture.collector.queue_song_ids().is_empty());
}

#[test]
fn the_pitch_correction_reaches_the_player_while_a_song_plays() {
    let fixture = Fixture::start(FakeServerOptions::default());
    let album = fixture.albums(1).remove(0);
    let ids = fixture.song_ids(&album.id);
    fixture.handle.play_songs(ids, 0);
    wait_for("the load", || !fixture.player.loads().is_empty());
    fixture.handle.set_speed(1.5);
    fixture.handle.set_pitch_correction(false);
    wait_for("the pitch of the player", || {
        fixture.player.pitches().last() == Some(&false)
    });
    fixture.handle.set_pitch_correction(true);
    wait_for("the pitch of the player again", || {
        fixture.player.pitches().last() == Some(&true)
    });
}
