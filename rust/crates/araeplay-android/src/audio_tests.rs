// SPDX-License-Identifier: GPL-3.0-or-later
//! The tests of the lyrics of the handle, with the fake server.

use araeplay_testserver::{FakeServerOptions, LyricsInput, LyricsLineInput};

use crate::library::SongRow;
use crate::lyrics::{LyricLineView, LyricsView};
use crate::test_support::{Fixture, block_on, until_plain};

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
                    text: "First line".to_owned()
                },
                LyricLineView {
                    start_ms: 4000,
                    text: "Second line".to_owned()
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
