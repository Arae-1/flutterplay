// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::Path;

use flutterplay_store::{
    LIBRARY_MIGRATIONS, LibraryStore, PlayHistoryEntry, PlayHistoryStore, SortContext, SortSpec,
    apply_migrations, default_sort, same_plays, sort_field,
};
use flutterplay_types::Song;
use rusqlite::Connection;
use tempfile::TempDir;

fn make_song(
    id: &str,
    title: &str,
    artist: &str,
    album: &str,
    year: i32,
    duration_ms: i64,
) -> Song {
    Song {
        id: id.to_owned(),
        title: title.to_owned(),
        artist_id: format!("ar-{artist}"),
        artist_name: artist.to_owned(),
        album_id: format!("al-{album}"),
        album_name: album.to_owned(),
        year,
        duration_ms,
        cover_art_id: format!("cover-{id}"),
        ..Song::default()
    }
}

fn make_simple_song(id: &str, title: &str) -> Song {
    make_song(id, title, "Artist", "Album", 2000, 200_000)
}

fn ids_of(entries: Vec<PlayHistoryEntry>) -> Vec<String> {
    entries.into_iter().map(|e| e.song.id).collect()
}

fn make_database_of_version(path: &Path, version: usize) {
    let mut conn = Connection::open(path).expect("open db");
    apply_migrations(&mut conn, &LIBRARY_MIGRATIONS[..version]).expect("migrate");
}

#[test]
fn nothing_is_stored_at_first() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let store = PlayHistoryStore::new(&library);
    assert_eq!(store.count().expect("count"), 0);
    assert!(
        store
            .entries(&SortSpec::default())
            .expect("entries")
            .is_empty()
    );
}

#[test]
fn a_play_keeps_the_fields_that_the_list_shows() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let store = PlayHistoryStore::new(&library);
    store
        .add(
            &make_song("s1", "Title", "An Artist", "An Album", 1999, 123_000),
            1_700_000_000_123,
        )
        .expect("add");
    let entries = store.entries(&SortSpec::default()).expect("entries");
    assert_eq!(entries.len(), 1);
    let entry = &entries[0];
    assert_eq!(entry.played_at_ms, 1_700_000_000_123);
    assert!(entry.id > 0);
    assert_eq!(entry.song.id, "s1");
    assert_eq!(entry.song.title, "Title");
    assert_eq!(entry.song.artist_id, "ar-An Artist");
    assert_eq!(entry.song.artist_name, "An Artist");
    assert_eq!(entry.song.album_id, "al-An Album");
    assert_eq!(entry.song.album_name, "An Album");
    assert_eq!(entry.song.year, 1999);
    assert_eq!(entry.song.duration_ms, 123_000);
    assert_eq!(entry.song.cover_art_id, "cover-s1");
}

#[test]
fn a_song_with_no_names_is_stored_too() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let store = PlayHistoryStore::new(&library);
    let song = Song {
        id: "s1".to_owned(),
        ..Song::default()
    };
    store.add(&song, 5).expect("add");
    assert_eq!(
        store.entries(&SortSpec::default()).expect("entries")[0]
            .song
            .title,
        ""
    );
}

#[test]
fn the_same_song_twice_is_two_plays() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let store = PlayHistoryStore::new(&library);
    store.add(&make_simple_song("s1", "One"), 100).expect("add");
    store.add(&make_simple_song("s1", "One"), 200).expect("add");
    assert_eq!(store.count().expect("count"), 2);
    assert_eq!(
        ids_of(store.entries(&SortSpec::default()).expect("entries")),
        vec!["s1", "s1"]
    );
}

#[test]
fn the_default_order_is_the_newest_play_first() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let store = PlayHistoryStore::new(&library);
    store.add(&make_simple_song("a", "A"), 100).expect("add");
    store.add(&make_simple_song("b", "B"), 300).expect("add");
    store.add(&make_simple_song("c", "C"), 200).expect("add");

    assert_eq!(
        ids_of(
            store
                .entries(&SortSpec::new(sort_field::TIME, true))
                .expect("entries")
        ),
        vec!["b", "c", "a"]
    );
    assert_eq!(
        ids_of(
            store
                .entries(&SortSpec::new(sort_field::TIME, false))
                .expect("entries")
        ),
        vec!["a", "c", "b"]
    );
    assert_eq!(
        ids_of(
            store
                .entries(&SortSpec::new("nothing", true))
                .expect("entries")
        ),
        vec!["b", "c", "a"]
    );
}

#[test]
fn plays_with_the_same_time_come_in_the_order_of_the_number() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let store = PlayHistoryStore::new(&library);
    store.add(&make_simple_song("a", "A"), 100).expect("add");
    store.add(&make_simple_song("b", "B"), 100).expect("add");
    assert_eq!(
        ids_of(
            store
                .entries(&SortSpec::new(sort_field::TIME, true))
                .expect("entries")
        ),
        vec!["b", "a"]
    );
    assert_eq!(
        ids_of(
            store
                .entries(&SortSpec::new(sort_field::TIME, false))
                .expect("entries")
        ),
        vec!["a", "b"]
    );
}

#[test]
fn every_field_sorts_with_the_sort_keys_and_the_newest_play_first_on_a_tie() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let store = PlayHistoryStore::new(&library);
    store
        .add(&make_song("s1", "Émile", "Zed", "Beta", 2001, 300_000), 10)
        .expect("add");
    store
        .add(&make_song("s2", "alpha", "abe", "Gamma", 0, 100_000), 20)
        .expect("add");
    store
        .add(&make_song("s3", "Zulu", "Abe", "alpha", 1990, 200_000), 30)
        .expect("add");
    store
        .add(&make_song("s4", "alpha", "Zed", "Beta", 2001, 100_000), 40)
        .expect("add");

    assert_eq!(
        ids_of(
            store
                .entries(&SortSpec::new(sort_field::TITLE, false))
                .expect("entries")
        ),
        vec!["s4", "s2", "s1", "s3"]
    );
    assert_eq!(
        ids_of(
            store
                .entries(&SortSpec::new(sort_field::TITLE, true))
                .expect("entries")
        ),
        vec!["s3", "s1", "s4", "s2"]
    );
    assert_eq!(
        ids_of(
            store
                .entries(&SortSpec::new(sort_field::ARTIST, false))
                .expect("entries")
        ),
        vec!["s3", "s2", "s4", "s1"]
    );
    assert_eq!(
        ids_of(
            store
                .entries(&SortSpec::new(sort_field::ALBUM, false))
                .expect("entries")
        ),
        vec!["s3", "s4", "s1", "s2"]
    );
    assert_eq!(
        ids_of(
            store
                .entries(&SortSpec::new(sort_field::YEAR, false))
                .expect("entries")
        ),
        vec!["s3", "s4", "s1", "s2"]
    );
    assert_eq!(
        ids_of(
            store
                .entries(&SortSpec::new(sort_field::YEAR, true))
                .expect("entries")
        ),
        vec!["s4", "s1", "s3", "s2"]
    );
    assert_eq!(
        ids_of(
            store
                .entries(&SortSpec::new(sort_field::DURATION, false))
                .expect("entries")
        ),
        vec!["s4", "s2", "s3", "s1"]
    );
    assert_eq!(
        ids_of(
            store
                .entries(&SortSpec::new(sort_field::DURATION, true))
                .expect("entries")
        ),
        vec!["s1", "s3", "s4", "s2"]
    );
}

#[test]
fn add_retains_entries_beyond_max_entries_and_trim_to_caps() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let store = PlayHistoryStore::new(&library);
    for i in 0..PlayHistoryStore::MAX_ENTRIES {
        store
            .add(&make_simple_song(&format!("s{i}"), "T"), i64::from(i))
            .expect("add");
    }
    assert_eq!(store.count().expect("count"), PlayHistoryStore::MAX_ENTRIES);

    store
        .add(&make_simple_song("new1", "T"), 100_000)
        .expect("add");
    store
        .add(&make_simple_song("new2", "T"), 100_001)
        .expect("add");
    assert_eq!(
        store.count().expect("count"),
        PlayHistoryStore::MAX_ENTRIES + 2
    );

    store.trim_to(PlayHistoryStore::MAX_ENTRIES).expect("trim");
    assert_eq!(store.count().expect("count"), PlayHistoryStore::MAX_ENTRIES);

    let entries = store
        .entries(&SortSpec::new(sort_field::TIME, true))
        .expect("entries");
    assert_eq!(entries.first().expect("first").song.id, "new2");
    assert_eq!(entries[1].song.id, "new1");
    assert_eq!(entries.last().expect("last").song.id, "s2");
}

#[test]
fn clear_removes_all_plays_and_the_next_play_is_new() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let store = PlayHistoryStore::new(&library);
    store.add(&make_simple_song("a", "A"), 1).expect("add");
    store.add(&make_simple_song("b", "B"), 2).expect("add");
    store.clear().expect("clear");
    assert_eq!(store.count().expect("count"), 0);
    assert!(
        store
            .entries(&SortSpec::default())
            .expect("entries")
            .is_empty()
    );
    store.add(&make_simple_song("c", "C"), 3).expect("add");
    assert_eq!(
        ids_of(store.entries(&SortSpec::default()).expect("entries")),
        vec!["c"]
    );
}

#[test]
fn the_history_stays_after_a_new_start() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("library.sqlite");
    {
        let mut library = LibraryStore::new();
        library.open(&path).expect("open");
        PlayHistoryStore::new(&library)
            .add(&make_simple_song("a", "A"), 7)
            .expect("add");
    }
    let mut library = LibraryStore::new();
    library.open(&path).expect("reopen");
    let entries = PlayHistoryStore::new(&library)
        .entries(&SortSpec::default())
        .expect("entries");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].song.id, "a");
    assert_eq!(entries[0].played_at_ms, 7);
}

#[test]
fn a_database_of_the_old_version_gets_the_table() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("library.sqlite");
    make_database_of_version(&path, 11);
    let mut library = LibraryStore::new();
    library.open(&path).expect("open upgraded");
    let store = PlayHistoryStore::new(&library);
    store.add(&make_simple_song("a", "A"), 1).expect("add");
    assert_eq!(store.count().expect("count"), 1);
}

#[test]
fn a_read_only_connection_reads_what_the_writer_wrote() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("library.sqlite");
    let mut writer = LibraryStore::new();
    writer.open(&path).expect("open");
    PlayHistoryStore::new(&writer)
        .add(&make_simple_song("a", "A"), 7)
        .expect("add");

    let mut reader = LibraryStore::new();
    reader.open_read_only(&path).expect("open read only");
    let history = PlayHistoryStore::new(&reader);
    assert_eq!(history.count().expect("count"), 1);
    // The reader does not see a play before the writer commits it. The reader sees it after the commit.
    PlayHistoryStore::new(&writer)
        .add(&make_simple_song("b", "B"), 8)
        .expect("add");
    assert_eq!(history.count().expect("count"), 2);
    // The reader cannot write.
    assert!(history.clear().is_err());
    assert_eq!(history.count().expect("count"), 2);
}

#[test]
fn a_read_only_connection_does_not_create_or_migrate_a_file() {
    let dir = TempDir::new().expect("tempdir");
    let missing = dir.path().join("none.sqlite");
    let mut reader = LibraryStore::new();
    assert!(reader.open_read_only(&missing).is_err());
    assert!(!missing.exists());
    assert!(!reader.last_error().is_empty());

    let old = dir.path().join("old.sqlite");
    make_database_of_version(&old, 1);
    reader.open_read_only(&old).expect("open read only");
    // The schema stays as it is. The table of the history does not exist yet.
    assert!(PlayHistoryStore::new(&reader).count().is_err());
}

#[test]
fn the_entries_show_the_song_of_the_library_when_it_has_one() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let known = Song {
        title: "New name".to_owned(),
        starred_at: "2026-11-01T00:00:00Z".to_owned(),
        ..make_simple_song("known", "Old name")
    };
    library.upsert_songs(&[known], 1).expect("upsert");
    let store = PlayHistoryStore::new(&library);
    store
        .add(&make_simple_song("known", "Old name"), 100)
        .expect("add");
    store
        .add(&make_simple_song("gone", "Removed song"), 200)
        .expect("add");
    let entries = store
        .entries_with_library_songs(&default_sort(SortContext::History))
        .expect("entries");
    assert_eq!(entries[0].song.title, "Removed song");
    assert!(!entries[0].song.is_starred());
    assert_eq!(entries[1].song.title, "New name");
    assert!(entries[1].song.is_starred());
}

#[test]
fn the_same_plays_ignore_the_data_of_the_songs() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let store = PlayHistoryStore::new(&library);
    store.add(&make_simple_song("a", "A"), 1).expect("add");
    let before = store.entries(&SortSpec::default()).expect("entries");
    let mut changed = before.clone();
    changed[0].song.starred_at = "2026-11-01T00:00:00Z".to_owned();
    assert!(same_plays(&before, &changed));
    store.add(&make_simple_song("b", "B"), 2).expect("add");
    let after = store.entries(&SortSpec::default()).expect("entries");
    assert!(!same_plays(&before, &after));
    assert!(same_plays(&[], &[]));
}
