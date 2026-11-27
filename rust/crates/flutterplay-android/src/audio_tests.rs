// SPDX-License-Identifier: GPL-3.0-or-later
//! The tests of the lyrics and of the ReplayGain options of the handle, with the fake server.
//!
//! The fake server gives each generated song the id `s<artist>-<album>-<song>` and these values (`FakeNavidrome::replayGainOf`):
//! track gain `-4.5 - song`, album gain `-6.0 - album`, track peak `0.8 + 0.05 * song`, and album peak `0.95`.
//! A song whose number plus 1 is a multiple of 4 has no values.

use flutterplay_testserver::{FakeServerOptions, LyricsInput, LyricsLineInput};

use crate::library::SongRow;
use crate::lyrics::{LyricLineView, LyricsView};
use crate::replaygain::ReplayGainModeView;
use crate::test_support::{Fixture, block_on, until_plain, wait_for};

/// The numbers of an id like `s3-1-2`: the album and the song.
fn album_and_song(id: &str) -> (i32, i32) {
    let parts: Vec<i32> = id[1..]
        .split('-')
        .map(|part| part.parse().expect("a number"))
        .collect();
    (parts[1], parts[2])
}

/// The gain that the core shall give for the fake song, from the formula of the desktop app (`ReplayGainSettings::gain_db`).
fn expected_gain(
    id: &str,
    album_mode: bool,
    preamp_db: f64,
    fallback_db: f64,
    clipping: bool,
) -> f64 {
    let (album, song) = album_and_song(id);
    if song % 4 == 3 {
        return fallback_db;
    }
    let (gain, peak) = if album_mode {
        (-6.0 - f64::from(album), 0.95)
    } else {
        (-4.5 - f64::from(song), 0.8 + 0.05 * f64::from(song))
    };
    let gain = gain + preamp_db;
    if clipping {
        gain.min(-20.0 * peak.log10())
    } else {
        gain
    }
}

fn the_song(fixture: &Fixture, song_id: &str) -> SongRow {
    let filter = crate::library::ListFilter {
        album_id: album_and_song_album(song_id),
        ..crate::test_support::plain_filter(false)
    };
    block_on(fixture.handle.songs(filter, 0, 50))
        .expect("songs")
        .rows
        .into_iter()
        .find(|row| row.id == song_id)
        .expect("the song")
}

fn album_and_song_album(id: &str) -> String {
    let parts: Vec<&str> = id[1..].split('-').collect();
    format!("al{}-{}", parts[0], parts[1])
}

fn lyrics_of(song_id: &str, synced: bool) -> LyricsInput {
    LyricsInput {
        song_id: song_id.to_owned(),
        synced,
        lines: vec![
            LyricsLineInput {
                start_ms: 1000,
                text: "First line".to_owned(),
            },
            LyricsLineInput {
                start_ms: 4000,
                text: "Second line".to_owned(),
            },
        ],
        ..LyricsInput::default()
    }
}

#[test]
fn the_lyrics_of_the_server_reach_the_app_as_lines() {
    let fixture = Fixture::start(FakeServerOptions::default());
    let album = fixture.albums(1).remove(0);
    let ids = fixture.song_ids(&album.id);
    let runtime = &fixture.runtime;
    runtime
        .block_on(fixture.server.set_lyrics(&lyrics_of(&ids[0], true)))
        .expect("lyrics");
    runtime
        .block_on(fixture.server.set_lyrics(&lyrics_of(&ids[1], false)))
        .expect("lyrics");

    let synced = block_on(fixture.handle.lyrics(the_song(&fixture, &ids[0])));
    assert_eq!(
        synced,
        LyricsView::Found {
            synced: true,
            lines: vec![
                LyricLineView {
                    start_ms: 1000,
                    text: "First line".to_owned(),
                    words: Vec::new(),
                },
                LyricLineView {
                    start_ms: 4000,
                    text: "Second line".to_owned(),
                    words: Vec::new(),
                },
            ],
        }
    );
    let plain = block_on(fixture.handle.lyrics(the_song(&fixture, &ids[1])));
    assert!(matches!(plain, LyricsView::Found { synced: false, ref lines } if lines.len() == 2));
    assert_eq!(
        block_on(fixture.handle.lyrics(the_song(&fixture, &ids[2]))),
        LyricsView::NotFound
    );
}

#[test]
fn a_lookup_that_fails_is_not_kept() {
    let fixture = Fixture::start(FakeServerOptions::default());
    let album = fixture.albums(1).remove(0);
    let ids = fixture.song_ids(&album.id);
    fixture
        .runtime
        .block_on(fixture.server.set_lyrics(&lyrics_of(&ids[0], true)))
        .expect("lyrics");
    let song = the_song(&fixture, &ids[0]);
    // A manual offline mode stops the requests to the server. The answer is "failed", not "not found".
    fixture.handle.set_offline_mode(true);
    until_plain("the offline mode", || async {
        fixture
            .collector
            .last_offline()
            .is_some_and(|state| state.kind == crate::offline::OfflineKindView::Manual)
    });
    assert_eq!(
        block_on(fixture.handle.lyrics(song.clone())),
        LyricsView::Failed
    );
    fixture.handle.set_offline_mode(false);
    until_plain("the online mode", || async {
        fixture
            .collector
            .last_offline()
            .is_some_and(|state| state.kind == crate::offline::OfflineKindView::Online)
    });
    assert!(matches!(
        block_on(fixture.handle.lyrics(song)),
        LyricsView::Found { .. }
    ));
}

#[test]
fn the_lyrics_of_a_pinned_song_come_from_the_device() {
    let fixture = Fixture::start(FakeServerOptions {
        stream_seconds: 2,
        ..FakeServerOptions::default()
    });
    let album = fixture.albums(1).remove(0);
    let ids = fixture.song_ids(&album.id);
    fixture
        .runtime
        .block_on(fixture.server.set_lyrics(&lyrics_of(&ids[0], true)))
        .expect("lyrics");
    let song = the_song(&fixture, &ids[0]);
    fixture
        .handle
        .pin(crate::offline::PinKindView::Album, album.id.clone());
    fixture.wait_for_album(&album.id, ids.len());
    // The server forgets the lyrics, and the app goes offline: only the copy on the device is left.
    fixture
        .runtime
        .block_on(fixture.server.clear_lyrics(None))
        .expect("clear");
    // The core kept the lyrics in memory when the download asked for them. A change of the lrclib setting empties that memory.
    fixture.handle.set_lookup_on_lrclib(true);
    fixture.handle.set_lookup_on_lrclib(false);
    fixture.handle.set_offline_mode(true);
    until_plain("the offline mode", || async {
        fixture
            .collector
            .last_offline()
            .is_some_and(|state| state.kind == crate::offline::OfflineKindView::Manual)
    });
    assert!(matches!(
        block_on(fixture.handle.lyrics(song)),
        LyricsView::Found { synced: true, ref lines } if lines.len() == 2
    ));
}

/// The first song of the album that has ReplayGain values, and one that has none.
fn songs_with_and_without_values(ids: &[String]) -> (String, String) {
    let with = ids
        .iter()
        .find(|id| album_and_song(id).1 % 4 != 3)
        .expect("a song with values");
    let without = ids
        .iter()
        .find(|id| album_and_song(id).1 % 4 == 3)
        .expect("a song without values");
    (with.clone(), without.clone())
}

/// Play the song and return the gain of its load. The queue and the player do not change between the calls.
fn gain_of_the_load(fixture: &Fixture, song_id: &str) -> Option<f64> {
    let before = fixture.player.loads().len();
    fixture.handle.play_songs(vec![song_id.to_owned()], 0);
    wait_for("the load of the song", || {
        fixture.player.loads().len() > before
    });
    fixture.player.loads()[before].replaygain_db
}

#[test]
fn the_core_gives_the_player_the_gain_of_the_mode() {
    let fixture = Fixture::start(FakeServerOptions::default());
    let album = fixture.albums(1).remove(0);
    let ids = fixture.song_ids(&album.id);
    let (with, without) = songs_with_and_without_values(&ids);
    let close = |value: Option<f64>, expected: f64| {
        let value = value.expect("a gain");
        assert!((value - expected).abs() < 1e-6, "{value} is not {expected}");
    };

    fixture
        .handle
        .set_replay_gain(ReplayGainModeView::Off, 0.0, 0.0, true);
    close(gain_of_the_load(&fixture, &with), 0.0);

    fixture
        .handle
        .set_replay_gain(ReplayGainModeView::Track, 0.0, 0.0, true);
    close(
        gain_of_the_load(&fixture, &with),
        expected_gain(&with, false, 0.0, 0.0, true),
    );

    fixture
        .handle
        .set_replay_gain(ReplayGainModeView::Album, 0.0, 0.0, true);
    close(
        gain_of_the_load(&fixture, &with),
        expected_gain(&with, true, 0.0, 0.0, true),
    );

    // The preamp raises the gain, and the peak stops it when the clipping rule is on.
    fixture
        .handle
        .set_replay_gain(ReplayGainModeView::Track, 10.0, 0.0, true);
    let limited = gain_of_the_load(&fixture, &with);
    close(limited, expected_gain(&with, false, 10.0, 0.0, true));
    assert!(limited.expect("a gain") < 10.0 - 4.5);
    fixture
        .handle
        .set_replay_gain(ReplayGainModeView::Track, 10.0, 0.0, false);
    close(
        gain_of_the_load(&fixture, &with),
        expected_gain(&with, false, 10.0, 0.0, false),
    );

    // A song without values gets the fallback gain, also with a preamp (the preamp is for songs with values).
    fixture
        .handle
        .set_replay_gain(ReplayGainModeView::Track, 3.0, -2.5, true);
    close(gain_of_the_load(&fixture, &without), -2.5);
}

#[test]
fn a_change_of_the_options_reaches_the_song_that_plays() {
    let fixture = Fixture::start(FakeServerOptions::default());
    let album = fixture.albums(1).remove(0);
    let ids = fixture.song_ids(&album.id);
    let (with, _) = songs_with_and_without_values(&ids);
    fixture
        .handle
        .set_replay_gain(ReplayGainModeView::Off, 0.0, 0.0, true);
    gain_of_the_load(&fixture, &with);
    fixture
        .handle
        .set_replay_gain(ReplayGainModeView::Track, 0.0, 0.0, true);
    let expected = expected_gain(&with, false, 0.0, 0.0, true);
    wait_for("the new gain", || {
        fixture
            .player
            .gains()
            .iter()
            .any(|gain| (gain - expected).abs() < 1e-6)
    });
}
