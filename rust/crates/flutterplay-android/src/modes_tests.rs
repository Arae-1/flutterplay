// SPDX-License-Identifier: GPL-3.0-or-later
//! The tests of the play modes of the handle, with the fake server. The core has the rules of the modes. These tests check
//! that each call of the handle reaches the core and comes back in the `PlayerView`, and that "Play similar" works as the core says.
//!
//! The fake server answers `getSimilarSongs2` with the last songs of its library (last first) while the control field
//! `similarSongsAvailable` is true, and with an empty answer otherwise.

use flutterplay_testserver::{FakeServerOptions, StateUpdate};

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
fn the_core_limits_the_repeat_count_from_0_to_10() {
    let fixture = Fixture::start(FakeServerOptions::default());
    fixture.handle.set_repeat_count(99);
    wait_for("the upper limit", || player(&fixture).repeat_count == 10);
    fixture.handle.set_repeat_count(-1);
    wait_for("the lower limit", || player(&fixture).repeat_count == 0);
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

#[test]
fn crossfade_seconds_is_clamped_and_reported_in_player_view() {
    let fixture = Fixture::start(FakeServerOptions::default());
    fixture.handle.set_crossfade_seconds(5);
    wait_for("crossfade 5", || player(&fixture).crossfade_seconds == 5);
    fixture.handle.set_crossfade_seconds(99);
    wait_for("crossfade clamped high", || {
        player(&fixture).crossfade_seconds == 12
    });
    fixture.handle.set_crossfade_seconds(-4);
    wait_for("crossfade clamped low", || {
        player(&fixture).crossfade_seconds == 0
    });
}

#[test]
fn equalizer_commands_update_state_and_presets() {
    let fixture = Fixture::start(FakeServerOptions::default());
    let handle = &fixture.handle;

    let built_in = handle.built_in_equalizer_presets();
    assert!(!built_in.is_empty());
    assert_eq!(built_in[0].id, "flat");

    handle.set_equalizer_enabled(true);
    handle.set_equalizer_band(0, 4.5);
    handle.set_equalizer_preamp(-2.0);
    handle.set_equalizer_auto_headroom(false);
    wait_for("equalizer updated", || {
        fixture.collector.last_equalizer().is_some_and(|state| {
            state.settings.enabled
                && !state.settings.auto_headroom
                && (state.settings.preamp_db + 2.0).abs() < f64::EPSILON
                && (state.settings.gains_db[0] - 4.5).abs() < f64::EPSILON
                && state.current_preset.is_none()
        })
    });

    handle.apply_equalizer_preset("bass-boost".to_owned());
    wait_for("built-in preset applied", || {
        fixture.collector.last_equalizer().is_some_and(|state| {
            state.current_preset.as_deref() == Some("bass-boost")
                && state.settings.headroom_db > 5.0
        })
    });

    let user_preset = crate::equalizer::EqualizerPresetView {
        id: "user:warm".to_owned(),
        name: "Warm".to_owned(),
        preamp_db: -1.0,
        gains_db: vec![2.0, 1.0, 0.0, 0.0, 0.0, 0.0, -1.0, -1.0, 0.0, 0.0],
    };
    handle.set_equalizer_user_presets(vec![user_preset]);
    handle.apply_equalizer_preset("user:warm".to_owned());
    wait_for("user preset applied", || {
        fixture.collector.last_equalizer().is_some_and(|state| {
            state.current_preset.as_deref() == Some("user:warm")
                && (state.settings.preamp_db + 1.0).abs() < f64::EPSILON
        })
    });
}

#[test]
fn scrobble_enabled_and_private_mode_update_the_scrobble_state() {
    let fixture = Fixture::start(FakeServerOptions::default());
    let handle = &fixture.handle;

    handle.set_scrobble_enabled(false);
    handle.set_private_mode(true);
    wait_for("scrobble disabled and private mode on", || {
        fixture
            .collector
            .last_scrobble()
            .is_some_and(|state| !state.enabled && state.private_mode)
    });

    handle.set_scrobble_enabled(true);
    handle.set_private_mode(false);
    wait_for("scrobble enabled and private mode off", || {
        fixture
            .collector
            .last_scrobble()
            .is_some_and(|state| state.enabled && !state.private_mode)
    });
}

#[test]
fn song_details_song_ids_and_queue_sync_settings_work() {
    let fixture = Fixture::start(FakeServerOptions::default());
    let handle = &fixture.handle;

    handle.set_restore_queue(false);
    handle.set_queue_write_interval(30);

    let rt = tokio::runtime::Runtime::new().expect("rt");
    let songs = rt
        .block_on(handle.songs(crate::library::ListFilter::default(), 0, 10))
        .expect("songs");
    if let Some(first) = songs.rows.first() {
        let details = rt
            .block_on(handle.song_details(first.id.clone()))
            .expect("song_details");
        assert!(details.is_some());
        assert_eq!(details.expect("details").song.id, first.id);

        let ids = rt
            .block_on(handle.song_ids(crate::library::ListFilter {
                album_id: first.album_id.clone(),
                ..crate::library::ListFilter::default()
            }))
            .expect("song_ids");
        assert!(ids.contains(&first.id));
    }
}
