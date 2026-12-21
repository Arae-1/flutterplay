// SPDX-License-Identifier: GPL-3.0-or-later

use std::collections::{BTreeSet, HashMap};

use flutterplay_store::{
    LIBRARY_MIGRATIONS, LibraryEntity, LibraryItem, LibraryQuery, LibraryStore, PlayQueueCopy,
    PlayQueueCopyStore, apply_migrations, section_of, sort_key,
};
use flutterplay_types::{Album, Artist, Genre, ItemKind, Playlist, Song, StarredItems};
use rusqlite::Connection;
use tempfile::TempDir;

fn make_artist(id: &str, name: &str) -> Artist {
    Artist {
        id: id.to_owned(),
        name: name.to_owned(),
        ..Artist::default()
    }
}

fn make_album(id: &str, name: &str, artist_id: &str, year: i32) -> Album {
    Album {
        id: id.to_owned(),
        name: name.to_owned(),
        artist_id: artist_id.to_owned(),
        artist_name: artist_id.to_uppercase(),
        year,
        ..Album::default()
    }
}

fn make_song(id: &str, title: &str, album_id: &str, disc: i32, track: i32) -> Song {
    Song {
        id: id.to_owned(),
        title: title.to_owned(),
        album_id: album_id.to_owned(),
        album_name: format!("album {album_id}"),
        disc_number: disc,
        track_number: track,
        ..Song::default()
    }
}

fn ids(rows: Vec<LibraryItem>) -> Vec<String> {
    rows.into_iter()
        .map(|item| match item {
            LibraryItem::Album(a) => a.id,
            LibraryItem::Artist(a) => a.id,
            LibraryItem::Song(s) => s.id,
            LibraryItem::Genre(g) => g.name,
            LibraryItem::Playlist(p) => p.id,
        })
        .collect()
}

fn query(entity: LibraryEntity) -> LibraryQuery {
    LibraryQuery::for_entity(entity)
}

#[test]
fn opens_in_memory_and_starts_empty() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    for entity in [
        LibraryEntity::Album,
        LibraryEntity::Artist,
        LibraryEntity::Song,
        LibraryEntity::Genre,
        LibraryEntity::Playlist,
    ] {
        assert_eq!(store.count(&query(entity)).expect("count"), 0);
        assert!(
            store
                .fetch(&query(entity), 0, 10)
                .expect("fetch")
                .is_empty()
        );
    }
}

#[test]
fn file_survives_reopen() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("library.sqlite");
    {
        let mut store = LibraryStore::new();
        store.open(&path).expect("open");
        store
            .upsert_albums(&[make_album("a1", "One", "", 2000)], 1)
            .expect("upsert");
        store.set_sync_state("last_scan", "T").expect("sync state");
    }
    let mut store = LibraryStore::new();
    store.open(&path).expect("reopen");
    assert_eq!(store.count(&query(LibraryEntity::Album)).expect("count"), 1);
    assert_eq!(store.sync_state("last_scan").expect("sync state"), "T");
    assert_eq!(store.sync_state("missing").expect("missing"), "");
}

#[test]
fn database_of_a_newer_version_is_refused() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("library.sqlite");
    {
        let mut store = LibraryStore::new();
        store.open(&path).expect("open");
    }
    {
        let conn = Connection::open(&path).expect("open raw");
        conn.pragma_update(None, "user_version", 99)
            .expect("set version");
    }
    let mut store = LibraryStore::new();
    assert!(store.open(&path).is_err());
    assert!(!store.last_error().is_empty());
}

#[test]
fn generations_count_up() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    assert_eq!(store.next_generation().expect("gen 1"), 1);
    assert_eq!(store.next_generation().expect("gen 2"), 2);
}

#[test]
fn upsert_updates_existing_rows() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    store
        .upsert_albums(&[make_album("a1", "Old", "", 2000)], 1)
        .expect("upsert old");
    store
        .upsert_albums(&[make_album("a1", "New", "", 2000)], 2)
        .expect("upsert new");
    let rows = store
        .fetch_albums(&query(LibraryEntity::Album), 0, 10)
        .expect("fetch");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "New");
}

#[test]
fn update_time_of_a_song_is_stored_and_an_answer_without_it_keeps_the_value() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    let mut song = make_song("s1", "One", "", 1, 1);
    song.updated_at = "2026-01-02T03:04:05Z".to_owned();
    store.upsert_songs(&[song.clone()], 1).expect("upsert");
    assert_eq!(
        store.songs_by_ids(&["s1".to_owned()]).expect("by ids")[0].updated_at,
        "2026-01-02T03:04:05Z"
    );

    song.updated_at.clear();
    song.title = "Two".to_owned();
    store
        .upsert_songs(&[song.clone()], 2)
        .expect("upsert empty updated_at");
    let kept = &store.songs_by_ids(&["s1".to_owned()]).expect("by ids")[0];
    assert_eq!(kept.title, "Two");
    assert_eq!(kept.updated_at, "2026-01-02T03:04:05Z");

    song.updated_at = "2026-06-06T00:00:00Z".to_owned();
    store
        .upsert_songs(&[song], 3)
        .expect("upsert new updated_at");
    assert_eq!(
        store.songs_by_ids(&["s1".to_owned()]).expect("by ids")[0].updated_at,
        "2026-06-06T00:00:00Z"
    );
}

#[test]
fn migration_to_version_four_makes_the_next_sync_read_all_songs() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("library.sqlite");
    {
        let mut store = LibraryStore::new();
        store.open(&path).expect("open");
        store
            .upsert_songs(&[make_song("s1", "One", "", 1, 1)], 1)
            .expect("upsert");
        store.set_sync_state("last_scan", "T").expect("set");
        store.set_sync_state("content_complete", "1").expect("set");
        let conn = store.connection().expect("conn");
        for sql in [
            "ALTER TABLE song DROP COLUMN updated_at",
            "ALTER TABLE offline_file DROP COLUMN part_validator",
            "ALTER TABLE song DROP COLUMN artist_key",
            "ALTER TABLE song DROP COLUMN album_key",
            "ALTER TABLE album DROP COLUMN artist_key",
            "DROP TABLE write_queue",
            "DROP TABLE play_queue_copy",
            "DROP TABLE home_list",
            "DROP TABLE home_list_state",
            "DROP TABLE artist_info",
            "DROP TABLE play_history",
            "ALTER TABLE playlist DROP COLUMN is_smart",
            "ALTER TABLE playlist DROP COLUMN comment",
            "ALTER TABLE playlist DROP COLUMN rules_json",
            "PRAGMA user_version = 3",
        ] {
            conn.execute(sql, []).expect("downgrade");
        }
    }

    let mut store = LibraryStore::new();
    store.open(&path).expect("reopen upgraded");
    assert_eq!(store.sync_state("last_scan").expect("last_scan"), "");
    let songs = store.songs_by_ids(&["s1".to_owned()]).expect("by ids");
    assert_eq!(songs.len(), 1);
    assert!(songs[0].updated_at.is_empty());

    let copy_store = PlayQueueCopyStore::new(&store);
    copy_store
        .save(&PlayQueueCopy {
            song_ids: vec!["s1".to_owned()],
            current_index: 0,
            position_ms: 5,
            saved_at_ms: 1,
        })
        .expect("save copy");
    assert_eq!(copy_store.load().expect("load copy").song_ids, vec!["s1"]);

    store.set_sync_state("last_scan", "U").expect("set scan");
    store.close();
    let mut again = LibraryStore::new();
    again.open(&path).expect("reopen");
    assert_eq!(again.sync_state("last_scan").expect("last_scan"), "U");
}

#[test]
fn missing_artists_are_added_and_known_artists_stay_as_they_are() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    assert_eq!(store.current_generation().expect("gen"), 0);
    assert_eq!(store.next_generation().expect("next gen"), 1);
    assert_eq!(store.current_generation().expect("gen"), 1);

    let mut known = make_artist("a1", "Real name");
    known.album_count = 7;
    store.upsert_artists(&[known], 1).expect("upsert");
    store
        .insert_missing_artists(&[make_artist("a1", "Stub"), make_artist("a2", "New")], 1)
        .expect("insert missing");

    let rows = store
        .fetch_artists(&query(LibraryEntity::Artist), 0, 10)
        .expect("fetch");
    assert_eq!(rows.len(), 2);
    for artist in rows {
        if artist.id == "a1" {
            assert_eq!(artist.name, "Real name");
            assert_eq!(artist.album_count, 7);
        } else {
            assert_eq!(artist.name, "New");
        }
    }
}

#[test]
fn songs_by_ids_gives_the_known_songs() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    let songs: Vec<Song> = (0..1200)
        .map(|i| make_song(&format!("s{i}"), &format!("T{i}"), "", 1, 1))
        .collect();
    store.upsert_songs(&songs, 1).expect("upsert");

    let lookup = vec![
        "s0".to_owned(),
        "nope".to_owned(),
        "s1199".to_owned(),
        "s600".to_owned(),
        "s600".to_owned(),
    ];
    let found = store.songs_by_ids(&lookup).expect("by ids");
    let found_ids: BTreeSet<String> = found.into_iter().map(|s| s.id).collect();
    let expected: BTreeSet<String> = ["s0", "s600", "s1199"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    assert_eq!(found_ids, expected);
    assert!(store.songs_by_ids(&[]).expect("empty").is_empty());

    let many: Vec<String> = (0..1200).map(|i| format!("s{i}")).collect();
    assert_eq!(store.songs_by_ids(&many).expect("many").len(), 1200);
    assert!(
        store
            .songs_by_ids(&["x') OR ('1'='1".to_owned()])
            .expect("sql injection")
            .is_empty()
    );
}

#[test]
fn album_sort_orders() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    let mut b = make_album("b", "beta", "z", 2010);
    b.created_at = "2026-01-01".to_owned();
    let mut a = make_album("a", "Alpha", "y", 1990);
    a.created_at = "2026-03-01".to_owned();
    let mut c = make_album("c", "Gamma", "x", 2020);
    c.created_at = "2026-02-01".to_owned();
    c.sort_name = "aaa gamma".to_owned();
    store.upsert_albums(&[b, a, c], 1).expect("upsert");

    assert_eq!(
        ids(store
            .fetch(&query(LibraryEntity::Album), 0, 10)
            .expect("fetch")),
        vec!["c", "a", "b"]
    );
    assert_eq!(
        ids(store
            .fetch(
                &LibraryQuery::sorted(LibraryEntity::Album, "year", true),
                0,
                10
            )
            .expect("fetch")),
        vec!["c", "b", "a"]
    );
    assert_eq!(
        ids(store
            .fetch(
                &LibraryQuery::sorted(LibraryEntity::Album, "added", true),
                0,
                10
            )
            .expect("fetch")),
        vec!["a", "c", "b"]
    );
    assert_eq!(
        ids(store
            .fetch(
                &LibraryQuery::sorted(LibraryEntity::Album, "artist", false),
                0,
                10
            )
            .expect("fetch")),
        vec!["c", "a", "b"]
    );
    assert_eq!(
        ids(store
            .fetch(
                &LibraryQuery::sorted(LibraryEntity::Album, "unknown", false),
                0,
                10
            )
            .expect("fetch")),
        vec!["c", "a", "b"]
    );
}

#[test]
fn album_filters() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    let mut a = make_album("a", "A", "ar1", 2000);
    a.genre = "Pop".to_owned();
    a.starred_at = "T".to_owned();
    let mut b = make_album("b", "B", "ar2", 2000);
    b.genre = "Rock".to_owned();
    store.upsert_albums(&[a, b], 1).expect("upsert");

    let mut q = query(LibraryEntity::Album);
    q.artist_id = "ar2".to_owned();
    assert_eq!(ids(store.fetch(&q, 0, 10).expect("fetch")), vec!["b"]);

    let mut q = query(LibraryEntity::Album);
    q.genre = "Pop".to_owned();
    assert_eq!(ids(store.fetch(&q, 0, 10).expect("fetch")), vec!["a"]);

    let mut q = query(LibraryEntity::Album);
    q.starred_only = true;
    assert_eq!(ids(store.fetch(&q, 0, 10).expect("fetch")), vec!["a"]);
    assert_eq!(store.count(&q).expect("count"), 1);
}

#[test]
fn genre_filter_ignores_case() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    let mut a = make_album("a", "A", "", 2000);
    a.genre = "electronic".to_owned();
    let mut b = make_album("b", "B", "", 2000);
    b.genre = "Electronic".to_owned();
    let none = make_album("n", "N", "", 2000);
    store
        .upsert_albums(&[a, b, none], 1)
        .expect("upsert albums");

    let mut s = make_song("s1", "S1", "a", 1, 1);
    s.genre = "IDM".to_owned();
    let mut t = make_song("s2", "S2", "a", 1, 1);
    t.genre = "Idm".to_owned();
    let empty = make_song("s3", "S3", "a", 1, 1);
    store.upsert_songs(&[s, t, empty], 1).expect("upsert songs");

    let mut q = query(LibraryEntity::Album);
    q.genre = "Electronic".to_owned();
    assert_eq!(ids(store.fetch(&q, 0, 10).expect("fetch")), vec!["a", "b"]);
    assert_eq!(store.count(&q).expect("count"), 2);

    let mut q = query(LibraryEntity::Song);
    q.genre = "Idm".to_owned();
    assert_eq!(
        ids(store.fetch(&q, 0, 10).expect("fetch")),
        vec!["s1", "s2"]
    );
    assert_eq!(store.count(&q).expect("count"), 2);
}

#[test]
fn filter_values_are_not_interpreted_as_sql() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    let mut a = make_album("a", "A", "", 2000);
    a.genre = "Rock' OR '1'='1".to_owned();
    store
        .upsert_albums(&[a.clone(), make_album("b", "B", "", 2000)], 1)
        .expect("upsert");

    let mut q = query(LibraryEntity::Album);
    q.genre = "x' OR '1'='1".to_owned();
    assert!(store.fetch(&q, 0, 10).expect("fetch").is_empty());
    q.genre = a.genre;
    assert_eq!(store.count(&q).expect("count"), 1);
}

#[test]
fn song_order_in_album() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    store
        .upsert_songs(
            &[
                make_song("s3", "A", "al", 2, 1),
                make_song("s2", "B", "al", 1, 2),
                make_song("s1", "C", "al", 1, 1),
                make_song("x", "D", "other", 1, 1),
            ],
            1,
        )
        .expect("upsert");

    let mut q = query(LibraryEntity::Song);
    q.album_id = "al".to_owned();
    assert_eq!(
        ids(store.fetch(&q, 0, 10).expect("fetch")),
        vec!["s1", "s2", "s3"]
    );
    assert_eq!(store.count(&q).expect("count"), 3);

    q = LibraryQuery::sorted(LibraryEntity::Song, "title", false);
    q.album_id = "al".to_owned();
    assert_eq!(
        ids(store.fetch(&q, 0, 10).expect("fetch")),
        vec!["s3", "s2", "s1"]
    );
}

#[test]
fn song_random_order_holds_every_song_once() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    let mut songs = Vec::new();
    let mut expected = Vec::new();
    for i in 0..30 {
        let id = format!("s{i:02}");
        songs.push(make_song(&id, &id, "al", 1, 1));
        expected.push(id);
    }
    store.upsert_songs(&songs, 1).expect("upsert");

    let q = LibraryQuery::sorted(LibraryEntity::Song, "random", false);
    let mut first = ids(store.fetch(&q, 0, 100).expect("fetch 1"));
    assert_eq!(first.len(), 30);
    let second = ids(store.fetch(&q, 0, 100).expect("fetch 2"));
    assert!(first != expected || second != expected);
    first.sort();
    assert_eq!(first, expected);
    assert_eq!(store.fetch(&q, 0, 5).expect("fetch 5").len(), 5);
}

#[test]
fn song_fields_round_trip() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    let mut song = make_song("s1", "Title", "al", 2, 5);
    song.artist_id = "ar".to_owned();
    song.artist_name = "Artist".to_owned();
    song.duration_ms = 185_000;
    song.year = 1999;
    song.genre = "Pop".to_owned();
    song.suffix = "flac".to_owned();
    song.bit_rate = 900;
    song.size = 5_000_000_000;
    song.path = "a/b.flac".to_owned();
    song.cover_art_id = "mf-s1".to_owned();
    song.starred_at = "T".to_owned();
    song.rating = 4;
    song.play_count = 9;
    song.replay_gain_track_gain = -6.5;
    store.upsert_songs(&[song.clone()], 1).expect("upsert");

    let loaded = store
        .fetch_songs(&query(LibraryEntity::Song), 0, 1)
        .expect("fetch")
        .remove(0);
    assert_eq!(loaded.title, song.title);
    assert_eq!(loaded.artist_name, song.artist_name);
    assert_eq!(loaded.disc_number, 2);
    assert_eq!(loaded.track_number, 5);
    assert_eq!(loaded.duration_ms, song.duration_ms);
    assert_eq!(loaded.size, song.size);
    assert_eq!(loaded.cover_art_id, song.cover_art_id);
    assert!(loaded.is_starred());
    assert_eq!(loaded.rating, 4);
    assert_eq!(loaded.play_count, 9);
    assert_eq!(loaded.replay_gain_track_gain, -6.5);
    assert!(loaded.replay_gain_album_gain.is_nan());
}

#[test]
fn paging_of_ten_thousand_songs() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    const TOTAL: i32 = 10_000;
    const BATCH: i32 = 500;
    for start in (0..TOTAL).step_by(BATCH as usize) {
        let batch: Vec<Song> = (start..start + BATCH)
            .map(|i| {
                make_song(
                    &format!("id{i:05}"),
                    &format!("Title {}", i / 10),
                    &format!("al{}", i / 12),
                    1,
                    1,
                )
            })
            .collect();
        store.upsert_songs(&batch, 1).expect("upsert batch");
    }

    let q = query(LibraryEntity::Song);
    assert_eq!(store.count(&q).expect("count"), TOTAL);

    let mut seen = BTreeSet::new();
    const PAGE: i32 = 100;
    for offset in (0..TOTAL).step_by(PAGE as usize) {
        let page = store.fetch(&q, offset, PAGE).expect("page");
        assert_eq!(page.len(), PAGE as usize);
        for id in ids(page) {
            assert!(seen.insert(id.clone()), "duplicate id {id}");
        }
    }
    assert_eq!(seen.len(), TOTAL as usize);
    assert!(store.fetch(&q, TOTAL, PAGE).expect("past end").is_empty());
    assert_eq!(store.fetch(&q, TOTAL - 30, PAGE).expect("tail").len(), 30);
}

#[test]
fn prune_removes_rows_of_older_syncs() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    store
        .upsert_artists(&[make_artist("ar1", "One"), make_artist("ar2", "Two")], 1)
        .expect("upsert artists");
    store
        .upsert_albums(
            &[
                make_album("a1", "One", "", 2000),
                make_album("a2", "Two", "", 2000),
            ],
            1,
        )
        .expect("upsert albums");
    store
        .upsert_songs(
            &[
                make_song("s1", "One", "", 1, 1),
                make_song("s2", "Two", "", 1, 1),
            ],
            1,
        )
        .expect("upsert songs");

    store
        .upsert_artists(&[make_artist("ar1", "One")], 2)
        .expect("upsert");
    store
        .upsert_albums(&[make_album("a2", "Two", "", 2000)], 2)
        .expect("upsert");
    store
        .upsert_songs(&[make_song("s1", "One", "", 1, 1)], 2)
        .expect("upsert");
    store.prune(2).expect("prune");

    assert_eq!(
        ids(store
            .fetch(&query(LibraryEntity::Artist), 0, 10)
            .expect("fetch")),
        vec!["ar1"]
    );
    assert_eq!(
        ids(store
            .fetch(&query(LibraryEntity::Album), 0, 10)
            .expect("fetch")),
        vec!["a2"]
    );
    assert_eq!(
        ids(store
            .fetch(&query(LibraryEntity::Song), 0, 10)
            .expect("fetch")),
        vec!["s1"]
    );
}

#[test]
fn artist_query_with_an_id_gives_only_that_artist() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    store
        .upsert_artists(&[make_artist("ar1", "One"), make_artist("ar2", "Two")], 1)
        .expect("upsert");

    let mut q = query(LibraryEntity::Artist);
    q.artist_id = "ar2".to_owned();
    assert_eq!(ids(store.fetch(&q, 0, 10).expect("fetch")), vec!["ar2"]);
    assert_eq!(store.count(&q).expect("count"), 1);

    q.artist_id = "unknown".to_owned();
    assert!(store.fetch(&q, 0, 10).expect("fetch").is_empty());
}

#[test]
fn replace_starred_sets_and_clears() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    let mut a1 = make_album("a1", "One", "", 2000);
    a1.starred_at = "old".to_owned();
    store
        .upsert_albums(&[a1, make_album("a2", "Two", "", 2000)], 1)
        .expect("upsert albums");
    store
        .upsert_songs(&[make_song("s1", "One", "", 1, 1)], 1)
        .expect("upsert songs");
    store
        .upsert_artists(&[make_artist("ar1", "One")], 1)
        .expect("upsert artists");

    let starred = StarredItems {
        albums: vec![make_album("a2", "Two", "", 2000)],
        songs: vec![make_song("s1", "One", "", 1, 1)],
        ..StarredItems::default()
    };
    store.replace_starred(&starred).expect("replace starred");

    let mut q = query(LibraryEntity::Album);
    q.starred_only = true;
    assert_eq!(ids(store.fetch(&q, 0, 10).expect("fetch")), vec!["a2"]);

    let mut q = query(LibraryEntity::Song);
    q.starred_only = true;
    assert_eq!(store.count(&q).expect("count"), 1);

    let mut q = query(LibraryEntity::Artist);
    q.starred_only = true;
    assert_eq!(store.count(&q).expect("count"), 0);
}

#[test]
fn genres_are_replaced() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    let pop = Genre {
        name: "Pop".to_owned(),
        song_count: 5,
        album_count: 0,
    };
    let ambient = Genre {
        name: "ambient".to_owned(),
        song_count: 0,
        album_count: 0,
    };
    store
        .replace_genres(&[pop.clone(), ambient])
        .expect("replace");
    store.replace_genres(&[pop]).expect("replace again");
    let rows = store
        .fetch_genres(&query(LibraryEntity::Genre), 0, 10)
        .expect("fetch");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].song_count, 5);
}

#[test]
fn playlist_keeps_order_and_duplicates() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    store
        .upsert_songs(
            &[
                make_song("s1", "A", "", 1, 1),
                make_song("s2", "B", "", 1, 1),
            ],
            1,
        )
        .expect("upsert");
    let playlist = Playlist {
        id: "p1".to_owned(),
        name: "Mix".to_owned(),
        ..Playlist::default()
    };
    store.replace_playlists(&[playlist]).expect("replace");
    store
        .set_playlist_songs("p1", &["s2".to_owned(), "s1".to_owned(), "s2".to_owned()])
        .expect("set songs");

    let mut q = query(LibraryEntity::Song);
    q.playlist_id = "p1".to_owned();
    assert_eq!(
        ids(store.fetch(&q, 0, 10).expect("fetch")),
        vec!["s2", "s1", "s2"]
    );
    assert_eq!(store.count(&q).expect("count"), 3);

    store
        .set_playlist_songs("p1", &["s1".to_owned()])
        .expect("set songs");
    assert_eq!(ids(store.fetch(&q, 0, 10).expect("fetch")), vec!["s1"]);
}

#[test]
fn playlist_crud_and_owner_filters() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    let mut s1 = make_song("s1", "A", "", 1, 1);
    s1.duration_ms = 120_000;
    let mut s2 = make_song("s2", "B", "", 1, 1);
    s2.duration_ms = 180_000;
    store.upsert_songs(&[s1, s2], 1).expect("upsert songs");

    let own = Playlist {
        id: "p1".to_owned(),
        name: "Mine".to_owned(),
        owner: "ann".to_owned(),
        ..Playlist::default()
    };
    let no_owner = Playlist {
        id: "p2".to_owned(),
        name: "Local".to_owned(),
        ..Playlist::default()
    };
    let shared = Playlist {
        id: "p3".to_owned(),
        name: "Shared".to_owned(),
        owner: "bob".to_owned(),
        is_public: true,
        ..Playlist::default()
    };

    store.upsert_playlist(&own).expect("upsert");
    store.upsert_playlist(&no_owner).expect("upsert");
    store.upsert_playlist(&shared).expect("upsert");
    store
        .set_playlist_songs("p1", &["s1".to_owned(), "s2".to_owned(), "s1".to_owned()])
        .expect("set songs");
    assert_eq!(
        store.playlist_song_ids("p1").expect("song ids"),
        vec!["s1", "s2", "s1"]
    );

    let loaded = store.playlist_by_id("p1").expect("by id").expect("present");
    assert_eq!(loaded.name, "Mine");
    assert_eq!(loaded.song_count, 3);
    assert_eq!(loaded.duration_ms, 420_000);
    assert!(store.playlist_by_id("missing").expect("missing").is_none());

    let mut own_query = query(LibraryEntity::Playlist);
    own_query.playlist_owner = "ann".to_owned();
    own_query.shared_playlists_only = false;
    assert_eq!(
        ids(store.fetch(&own_query, 0, 10).expect("fetch")),
        vec!["p2", "p1"]
    );
    assert_eq!(store.count(&own_query).expect("count"), 2);

    let mut shared_query = query(LibraryEntity::Playlist);
    shared_query.playlist_owner = "ann".to_owned();
    shared_query.shared_playlists_only = true;
    assert_eq!(
        ids(store.fetch(&shared_query, 0, 10).expect("fetch")),
        vec!["p3"]
    );
    assert_eq!(store.count(&shared_query).expect("count"), 1);

    store.delete_playlist("p1").expect("delete");
    assert!(store.playlist_by_id("p1").expect("by id").is_none());
    assert!(store.playlist_song_ids("p1").expect("song ids").is_empty());
}

#[test]
fn replace_playlists_removes_missing_playlists_and_their_songs() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    let one = Playlist {
        id: "p1".to_owned(),
        name: "One".to_owned(),
        ..Playlist::default()
    };
    let mut two = Playlist {
        id: "p2".to_owned(),
        name: "Two".to_owned(),
        ..Playlist::default()
    };
    store
        .replace_playlists(&[one, two.clone()])
        .expect("replace");
    store
        .set_playlist_songs("p1", &["s1".to_owned()])
        .expect("set");
    store
        .set_playlist_songs("p2", &["s1".to_owned()])
        .expect("set");

    two.name = "Renamed".to_owned();
    store.replace_playlists(&[two]).expect("replace");
    assert_eq!(store.playlist_ids().expect("ids"), vec!["p2"]);
    assert_eq!(
        store
            .fetch_playlists(&query(LibraryEntity::Playlist), 0, 10)
            .expect("fetch")[0]
            .name,
        "Renamed"
    );

    store
        .upsert_songs(&[make_song("s1", "A", "", 1, 1)], 1)
        .expect("upsert");
    let mut q = query(LibraryEntity::Song);
    q.playlist_id = "p2".to_owned();
    assert_eq!(store.count(&q).expect("count"), 1);
    q.playlist_id = "p1".to_owned();
    assert_eq!(store.count(&q).expect("count"), 0);
}

#[test]
fn stars_and_ratings_are_set_and_read() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    store
        .upsert_artists(&[make_artist("ar", "Artist")], 1)
        .expect("upsert");
    store
        .upsert_albums(&[make_album("al", "Album", "ar", 2000)], 1)
        .expect("upsert");
    store
        .upsert_songs(&[make_song("s1", "One", "al", 1, 1)], 1)
        .expect("upsert");

    assert_eq!(store.starred_at(ItemKind::Song, "s1").expect("starred"), "");
    store
        .set_starred_at(ItemKind::Song, "s1", "2026-11-05T10:00:00Z")
        .expect("set");
    store
        .set_starred_at(ItemKind::Album, "al", "2026-11-05T10:00:01Z")
        .expect("set");
    store
        .set_starred_at(ItemKind::Artist, "ar", "2026-11-05T10:00:02Z")
        .expect("set");
    assert_eq!(
        store.starred_at(ItemKind::Song, "s1").expect("starred"),
        "2026-11-05T10:00:00Z"
    );
    assert_eq!(
        store.starred_at(ItemKind::Album, "al").expect("starred"),
        "2026-11-05T10:00:01Z"
    );
    assert_eq!(
        store.starred_at(ItemKind::Artist, "ar").expect("starred"),
        "2026-11-05T10:00:02Z"
    );

    let mut starred = query(LibraryEntity::Song);
    starred.starred_only = true;
    assert_eq!(
        ids(store.fetch(&starred, 0, 10).expect("fetch")),
        vec!["s1"]
    );
    store
        .set_starred_at(ItemKind::Song, "s1", "")
        .expect("unstar");
    assert!(store.fetch(&starred, 0, 10).expect("fetch").is_empty());

    assert_eq!(store.song_rating("s1").expect("rating"), 0);
    store.set_song_rating("s1", 4).expect("set rating");
    assert_eq!(store.song_rating("s1").expect("rating"), 4);
    assert_eq!(
        store
            .fetch_songs(&query(LibraryEntity::Song), 0, 10)
            .expect("fetch")[0]
            .rating,
        4
    );
    store.set_song_rating("s1", 9).expect("clamp rating");
    assert_eq!(store.song_rating("s1").expect("rating"), 5);
}

#[test]
fn a_song_that_the_cache_does_not_hold_is_left_alone() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    store
        .set_starred_at(ItemKind::Song, "none", "x")
        .expect("set starred");
    store.set_song_rating("none", 3).expect("set rating");
    store.add_song_play("none").expect("add play");
    assert_eq!(
        store.starred_at(ItemKind::Song, "none").expect("starred"),
        ""
    );
    assert_eq!(store.song_rating("none").expect("rating"), 0);
    assert_eq!(store.count(&query(LibraryEntity::Song)).expect("count"), 0);
}

#[test]
fn a_play_raises_the_play_count() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    let mut song = make_song("s1", "One", "", 1, 1);
    song.play_count = 5;
    store
        .upsert_songs(&[song, make_song("s2", "Two", "", 1, 1)], 1)
        .expect("upsert");
    store.add_song_play("s1").expect("play");
    store.add_song_play("s1").expect("play");
    store.add_song_play("s2").expect("play");

    let counts: HashMap<String, i64> = store
        .fetch_songs(&query(LibraryEntity::Song), 0, 10)
        .expect("fetch")
        .into_iter()
        .map(|s| (s.id, s.play_count))
        .collect();
    assert_eq!(counts.get("s1").copied(), Some(7));
    assert_eq!(counts.get("s2").copied(), Some(1));
}

#[test]
fn song_cover_art_comes_from_the_album() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    let mut album = make_album("al", "Album", "", 2000);
    album.cover_art_id = "al-al".to_owned();
    store.upsert_albums(&[album], 1).expect("upsert album");

    let mut own = make_song("s1", "A", "al", 1, 1);
    own.cover_art_id = "mf-s1".to_owned();
    store
        .upsert_songs(
            &[
                own,
                make_song("s2", "B", "al", 1, 1),
                make_song("s3", "C", "", 1, 1),
            ],
            1,
        )
        .expect("upsert songs");
    store.fill_song_cover_art_from_albums().expect("fill cover");

    let cover: HashMap<String, String> = store
        .fetch_songs(&query(LibraryEntity::Song), 0, 10)
        .expect("fetch")
        .into_iter()
        .map(|s| (s.id, s.cover_art_id))
        .collect();
    assert_eq!(cover.get("s1").map(String::as_str), Some("mf-s1"));
    assert_eq!(cover.get("s2").map(String::as_str), Some("al-al"));
    assert_eq!(cover.get("s3").map(String::as_str), Some(""));
}

#[test]
fn album_ids_and_missing_album_ids() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    store
        .upsert_albums(
            &[
                make_album("b", "B", "", 2000),
                make_album("a", "A", "", 2000),
            ],
            1,
        )
        .expect("upsert");

    assert_eq!(store.album_ids().expect("album ids"), vec!["a", "b"]);
    assert_eq!(
        store
            .missing_album_ids(&[
                "a".to_owned(),
                "x".to_owned(),
                "y".to_owned(),
                "b".to_owned(),
                "x".to_owned(),
            ])
            .expect("missing"),
        vec!["x", "y"]
    );
}

#[test]
fn text_filter_escapes_like_wildcards() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    store
        .upsert_songs(
            &[
                make_song("s1", "100% Pure", "", 1, 1),
                make_song("s2", "1000 Pure", "", 1, 1),
                make_song("s3", "a_b\\c", "", 1, 1),
                make_song("s4", "axbyc", "", 1, 1),
            ],
            1,
        )
        .expect("upsert");

    let mut q = query(LibraryEntity::Song);
    q.text = "100%".to_owned();
    assert_eq!(ids(store.fetch(&q, 0, 10).expect("fetch")), vec!["s1"]);

    q.text = "a_b\\c".to_owned();
    assert_eq!(ids(store.fetch(&q, 0, 10).expect("fetch")), vec!["s3"]);
}

#[test]
fn playable_only_filters_all_entities_and_prune_keeps_pinned_items() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");

    store
        .upsert_artists(
            &[
                make_artist("ar1", "Ready Artist"),
                make_artist("ar2", "Online Artist"),
            ],
            1,
        )
        .expect("artists");
    let mut al1 = make_album("al1", "Ready Album", "ar1", 2000);
    al1.song_count = 2;
    al1.duration_ms = 500;
    let al2 = make_album("al2", "Online Album", "ar2", 2000);
    store.upsert_albums(&[al1, al2], 1).expect("albums");

    let mut s1 = make_song("s1", "Ready Song", "al1", 1, 1);
    s1.artist_id = "ar1".to_owned();
    s1.genre = "Rock".to_owned();
    s1.duration_ms = 123;
    let mut s2 = make_song("s2", "Unready Song", "al1", 1, 2);
    s2.artist_id = "ar1".to_owned();
    s2.genre = "Rock".to_owned();
    s2.duration_ms = 377;
    let mut s3 = make_song("s3", "Other Song", "al2", 1, 1);
    s3.artist_id = "ar2".to_owned();
    s3.genre = "Jazz".to_owned();
    store.upsert_songs(&[s1, s2, s3], 1).expect("songs");

    store
        .replace_genres(&[
            Genre {
                name: "Rock".to_owned(),
                song_count: 2,
                album_count: 1,
            },
            Genre {
                name: "Jazz".to_owned(),
                song_count: 1,
                album_count: 1,
            },
        ])
        .expect("genres");

    let pl1 = Playlist {
        id: "pl1".to_owned(),
        name: "Mix".to_owned(),
        ..Playlist::default()
    };
    let pl2 = Playlist {
        id: "pl2".to_owned(),
        name: "Empty".to_owned(),
        ..Playlist::default()
    };
    store.replace_playlists(&[pl1, pl2]).expect("playlists");
    store
        .set_playlist_songs("pl1", &["s1".to_owned(), "s2".to_owned()])
        .expect("pl1 songs");
    store
        .set_playlist_songs("pl2", &["s3".to_owned()])
        .expect("pl2 songs");

    let conn = store.connection().expect("conn");
    conn.execute(
        "INSERT INTO offline_pin(kind, item_id, name, cover_art_id, pinned_at) VALUES(1, 'al1', 'Ready Album', '', 1)",
        [],
    )
    .expect("pin");
    conn.execute(
        "INSERT INTO offline_pin_member(kind, item_id, song_id, position) VALUES(1, 'al1', 's1', 0)",
        [],
    )
    .expect("pin member");
    conn.execute(
        "INSERT INTO offline_file(song_id, state, remote, path, size, suffix, content_type, quality, server_size, server_suffix, server_marker, bytes_done, requested_at, finished_at, error) \
         VALUES('s1', 2, 0, 'files/s1.flac', 100, 'flac', 'audio/flac', 'lossless', 100, 'flac', '', 100, 1, 2, '')",
        [],
    )
    .expect("offline file");

    let mut q = query(LibraryEntity::Album);
    q.playable_only = true;
    let albums = store.fetch_albums(&q, 0, 10).expect("albums");
    assert_eq!(albums.len(), 1);
    assert_eq!(albums[0].id, "al1");
    assert_eq!(albums[0].song_count, 1);
    assert_eq!(albums[0].duration_ms, 123);

    let mut q = query(LibraryEntity::Artist);
    q.playable_only = true;
    let artists = store.fetch_artists(&q, 0, 10).expect("artists");
    assert_eq!(artists.len(), 1);
    assert_eq!(artists[0].id, "ar1");
    assert_eq!(artists[0].album_count, 1);

    let mut q = query(LibraryEntity::Song);
    q.playable_only = true;
    assert_eq!(ids(store.fetch(&q, 0, 10).expect("songs")), vec!["s1"]);

    let mut q = query(LibraryEntity::Genre);
    q.playable_only = true;
    let genres = store.fetch_genres(&q, 0, 10).expect("genres");
    assert_eq!(genres.len(), 1);
    assert_eq!(genres[0].name, "Rock");
    assert_eq!(genres[0].song_count, 1);
    assert_eq!(genres[0].album_count, 1);

    let mut q = query(LibraryEntity::Playlist);
    q.playable_only = true;
    let playlists = store.fetch_playlists(&q, 0, 10).expect("playlists");
    assert_eq!(playlists.len(), 1);
    assert_eq!(playlists[0].id, "pl1");
    assert_eq!(playlists[0].song_count, 1);
    assert_eq!(playlists[0].duration_ms, 123);

    store.prune(2).expect("prune");
    assert_eq!(
        ids(store
            .fetch(&query(LibraryEntity::Song), 0, 10)
            .expect("songs")),
        vec!["s1"]
    );
    assert_eq!(
        ids(store
            .fetch(&query(LibraryEntity::Album), 0, 10)
            .expect("albums")),
        vec!["al1"]
    );
    assert_eq!(
        ids(store
            .fetch(&query(LibraryEntity::Artist), 0, 10)
            .expect("artists")),
        vec!["ar1"]
    );
}

#[test]
fn migrates_from_every_prior_version_0_to_14_to_newest() {
    let newest = LIBRARY_MIGRATIONS.len();
    assert_eq!(newest, 14);

    for version in 0..=newest {
        let dir = TempDir::new().expect("tempdir");
        let path = dir.path().join(format!("library-v{version}.sqlite"));
        {
            let mut conn = Connection::open(&path).expect("create old db");
            apply_migrations(&mut conn, &LIBRARY_MIGRATIONS[..version])
                .expect("apply partial migrations");
            if version >= 1 {
                conn.execute(
                    "INSERT INTO album(id, name, sort_name, sort_key, artist_id, artist_name, year, genre, song_count, duration_ms, cover_art_id, created_at, starred_at, rating, seen) \
                     VALUES('al1', 'ÉAlbum', '', 'éalbum', 'ar1', 'ÉArtist', 2000, 'Rock', 1, 120000, 'cov', '2026-01-01', '', 0, 1)",
                    [],
                )
                .expect("insert v1 album");
                conn.execute(
                    "INSERT INTO song(id, album_id, album_name, artist_id, artist_name, title, sort_key, track_no, disc_no, duration_ms, year, genre, suffix, bitrate, size, path, cover_art_id, starred_at, rating, play_count, rg_track_gain, rg_album_gain, rg_track_peak, rg_album_peak, seen) \
                     VALUES('s1', 'al1', 'ÉAlbum', 'ar1', 'ÉArtist', 'ÉTitle', 'étitle', 1, 1, 120000, 2000, 'Rock', 'flac', 900, 1000, 'a.flac', 'cov', '', 0, 0, NULL, NULL, NULL, NULL, 1)",
                    [],
                )
                .expect("insert v1 song");
            }
        }

        let mut store = LibraryStore::new();
        store.open(&path).expect("migrate to newest");
        let conn = store.connection().expect("conn");
        let user_version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .expect("user_version");
        assert_eq!(user_version, newest as i64);

        let journal_mode: String = conn
            .pragma_query_value(None, "journal_mode", |row| row.get(0))
            .expect("journal_mode");
        assert_eq!(journal_mode.to_ascii_lowercase(), "wal");

        let synchronous: i64 = conn
            .pragma_query_value(None, "synchronous", |row| row.get(0))
            .expect("synchronous");
        assert_eq!(synchronous, 1);

        if version >= 1 {
            let songs = store.songs_by_ids(&["s1".to_owned()]).expect("songs");
            assert_eq!(songs.len(), 1);
            assert_eq!(songs[0].title, "ÉTitle");
            assert_eq!(
                store
                    .fetch_albums(&query(LibraryEntity::Album), 0, 10)
                    .expect("albums")
                    .len(),
                1
            );
        }
    }
}

fn section_pairs(store: &LibraryStore, query: &LibraryQuery) -> Vec<(String, i32)> {
    store
        .sections(query)
        .expect("sections")
        .into_iter()
        .map(|section| (section.letter, section.offset))
        .collect()
}

fn pair(letter: &str, offset: i32) -> (String, i32) {
    (letter.to_owned(), offset)
}

#[test]
fn sections_of_names_that_skip_letters_start_at_the_first_row_of_each_letter() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    let artists = [
        ("1", "Adam"),
        ("2", "Ärger"),
        ("3", "Dren"),
        ("4", "Dust"),
        ("5", "Mira"),
        ("6", "Zed"),
    ]
    .map(|(id, name)| make_artist(id, name));
    store.upsert_artists(&artists, 1).expect("upsert");

    let ascending = query(LibraryEntity::Artist);
    assert_eq!(
        section_pairs(&store, &ascending),
        [pair("A", 0), pair("D", 2), pair("M", 4), pair("Z", 5)]
    );
    // The rows have the same letters as the index. Each section starts where the letter of the row changes.
    let rows = store.fetch_artists(&ascending, 0, 100).expect("rows");
    for section in section_pairs(&store, &ascending) {
        let row = &rows[section.1 as usize];
        assert_eq!(section_of(&sort_key(&row.sort_name, &row.name)), section.0);
    }

    let mut descending = LibraryQuery::sorted(LibraryEntity::Artist, "name", true);
    assert_eq!(
        section_pairs(&store, &descending),
        [pair("Z", 0), pair("M", 1), pair("D", 2), pair("A", 4)]
    );
    descending.text = "d".to_owned();
    assert_eq!(
        section_pairs(&store, &descending),
        [pair("Z", 0), pair("D", 1), pair("A", 3)]
    );
}

#[test]
fn symbols_and_digits_are_the_section_hash_and_a_symbol_after_z_makes_a_second_section() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    let playlists: Vec<Playlist> = ["(untitled)", "1999", "Alpha", "Zulu", "~tilde"]
        .iter()
        .enumerate()
        .map(|(index, name)| Playlist {
            id: format!("p{index}"),
            name: (*name).to_owned(),
            ..Playlist::default()
        })
        .collect();
    store.replace_playlists(&playlists).expect("playlists");

    assert_eq!(
        section_pairs(&store, &query(LibraryEntity::Playlist)),
        [pair("#", 0), pair("A", 2), pair("Z", 3), pair("#", 4)]
    );
}

#[test]
fn a_list_that_is_not_sorted_by_name_has_no_sections() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    store
        .upsert_albums(
            &[
                make_album("a1", "Alpha", "x", 2001),
                make_album("a2", "Beta", "x", 1999),
            ],
            1,
        )
        .expect("albums");

    assert_eq!(
        section_pairs(&store, &query(LibraryEntity::Album)),
        [pair("A", 0), pair("B", 1)]
    );
    for field in ["year", "artist", "added", "plays", "rating"] {
        let sorted = LibraryQuery::sorted(LibraryEntity::Album, field, false);
        assert!(section_pairs(&store, &sorted).is_empty(), "{field}");
    }
    store
        .upsert_songs(&[make_song("s1", "Title", "a1", 1, 1)], 1)
        .expect("songs");
    let in_album = LibraryQuery {
        album_id: "a1".to_owned(),
        ..query(LibraryEntity::Song)
    };
    assert!(section_pairs(&store, &in_album).is_empty());
}

#[test]
fn the_sections_of_an_empty_list_are_empty() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    for entity in [
        LibraryEntity::Album,
        LibraryEntity::Artist,
        LibraryEntity::Song,
        LibraryEntity::Genre,
        LibraryEntity::Playlist,
    ] {
        assert!(section_pairs(&store, &query(entity)).is_empty());
    }
}

#[test]
fn the_sections_of_three_thousand_songs_match_the_letters_of_the_rows() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");
    const TOTAL: i32 = 3000;
    let songs: Vec<Song> = (0..TOTAL)
        .map(|i| {
            let letter = char::from(b'a' + u8::try_from(i / 120).expect("small") % 26);
            make_song(
                &format!("id{i:04}"),
                &format!("{letter}{i:04}"),
                "al1",
                1,
                1,
            )
        })
        .collect();
    store.upsert_songs(&songs, 1).expect("upsert");

    let q = LibraryQuery::sorted(LibraryEntity::Song, "title", false);
    let sections = store.sections(&q).expect("sections");
    assert_eq!(sections.len(), 25);
    assert_eq!(sections[0].offset, 0);
    // The letter of each row, read through the pages, agrees with the section that holds its offset.
    let mut letter_at = Vec::new();
    for offset in (0..TOTAL).step_by(100) {
        for song in store.fetch_songs(&q, offset, 100).expect("page") {
            letter_at.push(section_of(&sort_key("", &song.title)));
        }
    }
    assert_eq!(letter_at.len(), TOTAL as usize);
    for (index, section) in sections.iter().enumerate() {
        let end = sections.get(index + 1).map_or(TOTAL, |next| next.offset);
        for offset in section.offset..end {
            assert_eq!(letter_at[offset as usize], section.letter);
        }
    }
    // A page at any offset works: the lists have random access.
    let late = store
        .fetch_songs(&q, 2400, 100)
        .expect("page at 80 percent");
    assert_eq!(late.len(), 100);
    assert_eq!(late[0].id, "id2400");
}

#[test]
fn smart_playlist_metadata_round_trips_through_migration_0014() {
    let mut store = LibraryStore::new();
    store.open_in_memory().expect("open");

    let rules = r#"{"all":[{"is":{"loved":true}}],"limit":50}"#;
    let smart = Playlist {
        id: "sp1".to_owned(),
        name: "Loved".to_owned(),
        owner: "ann".to_owned(),
        is_public: true,
        song_count: 10,
        duration_ms: 42_000,
        updated_at: "2026-12-21T10:00:00Z".to_owned(),
        cover_art_id: String::new(),
        is_smart: true,
        comment: "Auto loved".to_owned(),
        rules_json: rules.to_owned(),
    };

    store.replace_playlists(&[smart.clone()]).expect("replace");
    let loaded = store
        .playlist_by_id("sp1")
        .expect("query")
        .expect("playlist exists");
    assert_eq!(loaded, smart);
    assert!(!loaded.is_tracks_editable());

    let mut updated = loaded;
    updated.comment = "Updated comment".to_owned();
    updated.rules_json = r#"{"any":[{"gt":{"year":2020}}]}"#.to_owned();
    store.upsert_playlist(&updated).expect("upsert");

    let reloaded = store
        .playlist_by_id("sp1")
        .expect("query")
        .expect("playlist exists");
    assert_eq!(reloaded.comment, "Updated comment");
    assert_eq!(reloaded.rules_json, r#"{"any":[{"gt":{"year":2020}}]}"#);
    assert!(reloaded.is_smart);
}
