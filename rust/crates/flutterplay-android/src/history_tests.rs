// SPDX-License-Identifier: GPL-3.0-or-later
//! Integration tests for play history and listening statistics in `CoreHandle`.

use std::path::PathBuf;

use flutterplay_store::{LibraryStore, PlayHistoryStore};
use flutterplay_testserver::FakeServerOptions;
use flutterplay_types::Song;

use crate::library::{SortOrder, SortScope, default_sort_order, effective_sort, sort_choices};
use crate::test_support::{Fixture, block_on, wait_for};

fn find_library_db(dir: &std::path::Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_library_db(&path) {
                return Some(found);
            }
        } else if path.file_name().and_then(|n| n.to_str()) == Some("library.sqlite") {
            return Some(path);
        }
    }
    None
}

#[test]
fn history_sort_scope_and_effective_sort_work() {
    let choices = sort_choices(SortScope::History);
    assert_eq!(choices[0], "time");
    assert!(choices.contains(&"title".to_owned()));
    assert_eq!(
        default_sort_order(SortScope::History),
        SortOrder {
            field: "time".to_owned(),
            descending: true,
        }
    );
    assert_eq!(
        effective_sort(
            SortScope::History,
            SortOrder {
                field: "invalid".to_owned(),
                descending: false,
            }
        ),
        default_sort_order(SortScope::History)
    );
    let custom = SortOrder {
        field: "title".to_owned(),
        descending: false,
    };
    assert_eq!(effective_sort(SortScope::History, custom.clone()), custom);
}

#[test]
fn play_history_listening_stats_and_clear_plays_work_end_to_end() {
    let fixture = Fixture::start(FakeServerOptions::default());
    let albums = fixture.albums(1);
    let song_ids = fixture.song_ids(&albums[0].id);
    assert!(song_ids.len() >= 2);
    let first_id = song_ids[0].clone();
    let second_id = song_ids[1].clone();

    let initial_history = block_on(
        fixture
            .handle
            .play_history(default_sort_order(SortScope::History)),
    )
    .expect("initial history");
    assert!(initial_history.is_empty());

    let initial_stats =
        block_on(fixture.handle.listening_stats(0, 0, 10)).expect("initial listening stats");
    assert_eq!(initial_stats.summary.total_plays, 0);
    assert!(initial_stats.top_songs.is_empty());

    // Seed two plays into the SQLite library store.
    let db_path = find_library_db(fixture.directory.path()).expect("library.sqlite");
    let mut store = LibraryStore::new();
    store.open(&db_path).expect("open library.sqlite");
    let first_song = Song {
        id: first_id.clone(),
        title: "Alpha".to_owned(),
        album_id: albums[0].id.clone(),
        album_name: albums[0].name.clone(),
        artist_id: albums[0].artist_id.clone(),
        artist_name: albums[0].artist_name.clone(),
        duration_ms: 120_000,
        ..Song::default()
    };
    let second_song = Song {
        id: second_id.clone(),
        title: "Beta".to_owned(),
        album_id: albums[0].id.clone(),
        album_name: albums[0].name.clone(),
        artist_id: albums[0].artist_id.clone(),
        artist_name: albums[0].artist_name.clone(),
        duration_ms: 180_000,
        ..Song::default()
    };
    let plays = PlayHistoryStore::new(&store);
    plays.add(&first_song, 1_000).expect("add first play");
    plays.add(&second_song, 2_000).expect("add second play");
    drop(store);

    let history = block_on(
        fixture
            .handle
            .play_history(default_sort_order(SortScope::History)),
    )
    .expect("play history");
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].song.id, second_id);
    assert_eq!(history[0].played_at_ms, 2_000);
    assert_eq!(history[1].song.id, first_id);
    assert_eq!(history[1].played_at_ms, 1_000);

    let by_title = block_on(fixture.handle.play_history(SortOrder {
        field: "title".to_owned(),
        descending: false,
    }))
    .expect("history sorted by title");
    assert_eq!(by_title.len(), 2);

    let stats = block_on(fixture.handle.listening_stats(0, 0, 10)).expect("listening stats");
    assert_eq!(stats.summary.total_plays, 2);
    assert_eq!(stats.summary.unique_songs, 2);
    assert!(!stats.top_songs.is_empty());
    assert!(!stats.top_albums.is_empty());
    assert!(!stats.top_artists.is_empty());
    assert!(!stats.daily_plays.is_empty());

    let bounded_stats =
        block_on(fixture.handle.listening_stats(1_500, 2_500, 10)).expect("bounded stats");
    assert_eq!(bounded_stats.summary.total_plays, 1);

    // Clear history and verify both history and stats are empty.
    fixture.handle.clear_plays();
    wait_for("history cleared", || {
        block_on(
            fixture
                .handle
                .play_history(default_sort_order(SortScope::History)),
        )
        .map(|items| items.is_empty())
        .unwrap_or(false)
    });

    let cleared_stats =
        block_on(fixture.handle.listening_stats(0, 0, 10)).expect("cleared listening stats");
    assert_eq!(cleared_stats.summary.total_plays, 0);
}
