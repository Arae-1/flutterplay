// SPDX-License-Identifier: GPL-3.0-or-later

use flutterplay_store::{ProfileStore, ScrobbleStore};
use flutterplay_types::ServerProfile;
use rusqlite::Connection;
use tempfile::TempDir;

#[test]
fn starts_empty() {
    let mut store = ScrobbleStore::new();
    store.open_in_memory().expect("open");
    assert!(store.pending("p", 10).expect("pending").is_empty());
    assert_eq!(store.count("p").expect("count"), 0);
}

#[test]
fn plays_keep_their_order_and_are_separated_by_profile() {
    let mut store = ScrobbleStore::new();
    store.open_in_memory().expect("open");
    assert!(store.add("p1", "s-b", 2000).expect("add") > 0);
    assert!(store.add("p2", "s-x", 2500).expect("add") > 0);
    // An older play that was stored later.
    assert!(store.add("p1", "s-a", 1000).expect("add") > 0);
    assert!(store.add("p1", "s-b", 3000).expect("add") > 0);

    let plays = store.pending("p1", 10).expect("pending");
    assert_eq!(plays.len(), 3);
    assert_eq!(plays[0].song_id, "s-b");
    assert_eq!(plays[0].played_at_ms, 2000);
    assert_eq!(plays[1].song_id, "s-a");
    assert_eq!(plays[2].played_at_ms, 3000);
    assert_eq!(store.pending("p1", 2).expect("limited").len(), 2);
    assert_eq!(store.count("p2").expect("count"), 1);
}

#[test]
fn remove_takes_one_play() {
    let mut store = ScrobbleStore::new();
    store.open_in_memory().expect("open");
    let first = store.add("p", "a", 1).expect("add");
    store.add("p", "b", 2).expect("add");
    store.remove(first).expect("remove");
    let plays = store.pending("p", 10).expect("pending");
    assert_eq!(plays.len(), 1);
    assert_eq!(plays[0].song_id, "b");
}

#[test]
fn a_row_number_is_never_used_again() {
    let mut store = ScrobbleStore::new();
    store.open_in_memory().expect("open");
    let first = store.add("p", "a", 1).expect("add");
    store.remove(first).expect("remove");
    assert!(store.add("p", "b", 2).expect("add") > first);
}

#[test]
fn plays_survive_a_reopen_of_the_file() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("app.sqlite");
    {
        let mut store = ScrobbleStore::new();
        store.open(&path).expect("open");
        assert!(store.add("p", "a", 1000).expect("add") > 0);
        assert!(store.add("p", "b", 2000).expect("add") > 0);

        let mut other = ScrobbleStore::new();
        other.open(&path).expect("open second connection");
        assert_eq!(other.count("p").expect("count"), 2);
    }
    let mut store = ScrobbleStore::new();
    store.open(&path).expect("reopen");
    let plays = store.pending("p", 10).expect("pending");
    assert_eq!(plays.len(), 2);
    assert_eq!(plays[0].song_id, "a");
    assert_eq!(plays[1].played_at_ms, 2000);
}

#[test]
fn the_store_and_the_profile_store_share_one_file() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("app.sqlite");
    let mut profiles = ProfileStore::new();
    profiles.open(&path).expect("open profiles");
    let mut profile = ServerProfile::new("https://a.example.org", "ann");
    profiles.save(&mut profile).expect("save profile");

    let mut store = ScrobbleStore::new();
    store.open(&path).expect("open scrobble store");
    assert!(store.add(&profile.id, "a", 1).expect("add") > 0);

    let mut second = ServerProfile::new("https://b.example.org", "bob");
    profiles.save(&mut second).expect("save second");
    assert!(store.add(&second.id, "b", 2).expect("add") > 0);

    profiles.remove(&profile.id).expect("remove profile");
    assert_eq!(store.count(&profile.id).expect("count"), 0);
    assert_eq!(store.count(&second.id).expect("count"), 1);
}

#[test]
fn a_database_of_schema_three_gets_the_table_and_keeps_its_profile() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("app.sqlite");
    {
        let conn = Connection::open(&path).expect("open old db");
        conn.execute(
            "CREATE TABLE profile (id TEXT PRIMARY KEY, base_url TEXT NOT NULL, user_name TEXT NOT NULL, plain_http_confirmed_url TEXT, name TEXT)",
            [],
        )
        .expect("create table");
        conn.execute(
            "INSERT INTO profile VALUES('id-1', 'https://a.example.org', 'ann', NULL, 'Home')",
            [],
        )
        .expect("insert");
        conn.pragma_update(None, "user_version", 3)
            .expect("set version");
    }

    {
        let mut store = ScrobbleStore::new();
        store.open(&path).expect("open scrobble");
        assert!(store.add("id-1", "a", 1).expect("add") > 0);
    }
    let mut profiles = ProfileStore::new();
    profiles.open(&path).expect("open profiles");
    let list = profiles.profiles().expect("profiles");
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, "Home");

    let mut store = ScrobbleStore::new();
    store.open(&path).expect("reopen scrobble");
    assert_eq!(store.count("id-1").expect("count"), 1);
}
