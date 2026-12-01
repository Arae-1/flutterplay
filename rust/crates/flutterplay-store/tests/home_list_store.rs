// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::Path;

use flutterplay_store::{HomeListStore, LIBRARY_MIGRATIONS, LibraryStore, apply_migrations};
use flutterplay_types::Album;
use rusqlite::Connection;
use tempfile::TempDir;

fn album_with_id(id: &str) -> Album {
    Album {
        id: id.to_owned(),
        name: format!("Name {id}"),
        artist_id: format!("ar-{id}"),
        artist_name: format!("Artist {id}"),
        year: 1999,
        genre: "Rock".to_owned(),
        song_count: 11,
        duration_ms: 2_400_000,
        cover_art_id: format!("al-{id}"),
        ..Album::default()
    }
}

fn ids_of(albums: &[Album]) -> Vec<String> {
    albums.iter().map(|a| a.id.clone()).collect()
}

fn make_database_of_version(path: &Path, version: usize) {
    let mut conn = Connection::open(path).expect("open db");
    apply_migrations(&mut conn, &LIBRARY_MIGRATIONS[..version]).expect("migrate");
}

#[test]
fn nothing_is_stored_at_first() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let list = HomeListStore::new(&library).load("recent").expect("load");
    assert!(!list.is_stored());
    assert!(list.albums.is_empty());
}

#[test]
fn a_saved_list_comes_back_in_order_with_its_fields() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let store = HomeListStore::new(&library);
    let mut first = album_with_id("b");
    first.starred_at = "2026-11-01T00:00:00Z".to_owned();
    first.rating = 4;
    store
        .save(
            "recent",
            &[first, album_with_id("a"), album_with_id("c")],
            1000,
        )
        .expect("save");

    let list = store.load("recent").expect("load");
    assert!(list.is_stored());
    assert_eq!(list.fetched_at_ms, 1000);
    assert_eq!(ids_of(&list.albums), vec!["b", "a", "c"]);
    let loaded = &list.albums[0];
    assert_eq!(loaded.name, "Name b");
    assert_eq!(loaded.artist_id, "ar-b");
    assert_eq!(loaded.artist_name, "Artist b");
    assert_eq!(loaded.year, 1999);
    assert_eq!(loaded.genre, "Rock");
    assert_eq!(loaded.song_count, 11);
    assert_eq!(loaded.duration_ms, 2_400_000);
    assert_eq!(loaded.cover_art_id, "al-b");
    assert!(loaded.is_starred());
    assert_eq!(loaded.rating, 4);
}

#[test]
fn a_new_save_replaces_the_list_of_the_same_type_only() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let store = HomeListStore::new(&library);
    store
        .save("recent", &[album_with_id("a"), album_with_id("b")], 1)
        .expect("save");
    store
        .save("newest", &[album_with_id("x")], 2)
        .expect("save");
    store
        .save("recent", &[album_with_id("c")], 3)
        .expect("save");

    let recent = store.load("recent").expect("load");
    assert_eq!(ids_of(&recent.albums), vec!["c"]);
    assert_eq!(recent.fetched_at_ms, 3);
    assert_eq!(
        ids_of(&store.load("newest").expect("load").albums),
        vec!["x"]
    );
}

#[test]
fn an_empty_list_is_a_stored_list() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let store = HomeListStore::new(&library);
    store
        .save("frequent", &[album_with_id("a")], 5)
        .expect("save");
    store.save("frequent", &[], 6).expect("save empty");
    let list = store.load("frequent").expect("load");
    assert!(list.is_stored());
    assert_eq!(list.fetched_at_ms, 6);
    assert!(list.albums.is_empty());
}

#[test]
fn the_lists_stay_after_a_new_start() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("library.sqlite");
    {
        let mut library = LibraryStore::new();
        library.open(&path).expect("open");
        HomeListStore::new(&library)
            .save("random", &[album_with_id("a"), album_with_id("b")], 77)
            .expect("save");
    }
    let mut library = LibraryStore::new();
    library.open(&path).expect("reopen");
    let list = HomeListStore::new(&library).load("random").expect("load");
    assert_eq!(ids_of(&list.albums), vec!["a", "b"]);
    assert_eq!(list.fetched_at_ms, 77);
}

#[test]
fn a_database_of_the_old_version_gets_the_tables() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("library.sqlite");
    make_database_of_version(&path, 9);
    let mut library = LibraryStore::new();
    library.open(&path).expect("open upgraded");
    let store = HomeListStore::new(&library);
    store
        .save("recent", &[album_with_id("a")], 1)
        .expect("save");
    assert_eq!(store.load("recent").expect("load").albums.len(), 1);
}

#[test]
fn expire_marks_lists_stale_while_keeping_cached_albums() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let store = HomeListStore::new(&library);
    store
        .save("newest", &[album_with_id("a"), album_with_id("b")], 5000)
        .expect("save newest");
    store
        .save("recent", &[album_with_id("c")], 6000)
        .expect("save recent");

    store.expire().expect("expire");

    let newest = store.load("newest").expect("load newest");
    assert!(!newest.is_stored());
    assert_eq!(newest.fetched_at_ms, 0);
    assert_eq!(ids_of(&newest.albums), vec!["a", "b"]);

    let recent = store.load("recent").expect("load recent");
    assert!(!recent.is_stored());
    assert_eq!(recent.fetched_at_ms, 0);
    assert_eq!(ids_of(&recent.albums), vec!["c"]);
}
