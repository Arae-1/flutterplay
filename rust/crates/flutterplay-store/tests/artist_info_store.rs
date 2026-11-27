// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::Path;

use flutterplay_store::{ArtistInfoStore, LIBRARY_MIGRATIONS, LibraryStore, apply_migrations};
use flutterplay_types::{Artist, ArtistInfo};
use rusqlite::Connection;
use tempfile::TempDir;

fn info_with(biography: &str, similar_ids: &[&str]) -> ArtistInfo {
    ArtistInfo {
        biography: biography.to_owned(),
        last_fm_url: "https://www.last.fm/music/Someone".to_owned(),
        musicbrainz_id: "00000000-0000-4000-8000-000000000001".to_owned(),
        similar_artists: similar_ids
            .iter()
            .map(|id| Artist {
                id: (*id).to_owned(),
                ..Artist::default()
            })
            .collect(),
    }
}

fn make_database_of_version(path: &Path, version: usize) {
    let mut conn = Connection::open(path).expect("open db");
    apply_migrations(&mut conn, &LIBRARY_MIGRATIONS[..version]).expect("migrate");
}

#[test]
fn nothing_is_stored_at_first() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let stored = ArtistInfoStore::new(&library).load("ar1").expect("load");
    assert!(!stored.is_stored());
    assert!(stored.is_empty());
}

#[test]
fn a_saved_answer_comes_back_and_each_artist_has_its_own() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let store = ArtistInfoStore::new(&library);
    store
        .save("ar1", &info_with("Bio one", &["ar7", "ar3"]), 100)
        .expect("save");
    store
        .save("ar2", &info_with("Bio two", &[]), 200)
        .expect("save");

    let one = store.load("ar1").expect("load");
    assert!(one.is_stored());
    assert!(!one.is_empty());
    assert_eq!(one.biography, "Bio one");
    assert_eq!(one.last_fm_url, "https://www.last.fm/music/Someone");
    assert_eq!(one.musicbrainz_id, "00000000-0000-4000-8000-000000000001");
    assert_eq!(one.similar_ids, vec!["ar7", "ar3"]);
    assert_eq!(one.fetched_at_ms, 100);

    let two = store.load("ar2").expect("load");
    assert_eq!(two.biography, "Bio two");
    assert!(two.similar_ids.is_empty());
}

#[test]
fn a_new_answer_replaces_the_old_one() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let store = ArtistInfoStore::new(&library);
    store
        .save("ar1", &info_with("Old", &["ar7"]), 1)
        .expect("save");
    store
        .save("ar1", &info_with("New", &["ar8"]), 2)
        .expect("save");
    let stored = store.load("ar1").expect("load");
    assert_eq!(stored.biography, "New");
    assert_eq!(stored.similar_ids, vec!["ar8"]);
    assert_eq!(stored.fetched_at_ms, 2);
}

#[test]
fn an_answer_with_no_content_is_a_stored_answer() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let store = ArtistInfoStore::new(&library);
    store.save("ar1", &ArtistInfo::default(), 55).expect("save");
    let stored = store.load("ar1").expect("load");
    assert!(stored.is_stored());
    assert!(stored.is_empty());
    assert_eq!(stored.fetched_at_ms, 55);
}

#[test]
fn the_answer_stays_after_a_new_start() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("library.sqlite");
    {
        let mut library = LibraryStore::new();
        library.open(&path).expect("open");
        ArtistInfoStore::new(&library)
            .save("ar1", &info_with("Bio", &["ar2"]), 9)
            .expect("save");
    }
    let mut library = LibraryStore::new();
    library.open(&path).expect("reopen");
    assert_eq!(
        ArtistInfoStore::new(&library)
            .load("ar1")
            .expect("load")
            .biography,
        "Bio"
    );
}

#[test]
fn a_database_of_the_old_version_gets_the_table() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("library.sqlite");
    make_database_of_version(&path, 10);
    let mut library = LibraryStore::new();
    library.open(&path).expect("open upgraded");
    let store = ArtistInfoStore::new(&library);
    store
        .save("ar1", &info_with("Again", &[]), 10)
        .expect("save");
    assert_eq!(store.load("ar1").expect("load").biography, "Again");
}

#[test]
fn a_row_with_broken_similar_ids_gives_nothing() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let conn = library.connection().expect("conn");
    conn.execute(
        "INSERT INTO artist_info VALUES('ar1', 'Bio', '', '', 'not json', 5)",
        [],
    )
    .expect("insert");
    assert!(
        !ArtistInfoStore::new(&library)
            .load("ar1")
            .expect("load")
            .is_stored()
    );
    conn.execute("DELETE FROM artist_info", []).expect("delete");
    conn.execute(
        "INSERT INTO artist_info VALUES('ar1', 'Bio', '', '', '[\"ar2\", 3]', 5)",
        [],
    )
    .expect("insert");
    assert!(
        !ArtistInfoStore::new(&library)
            .load("ar1")
            .expect("load")
            .is_stored()
    );
}
