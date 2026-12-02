// SPDX-License-Identifier: GPL-3.0-or-later

use std::fs;
use std::path::{Path, PathBuf};

use flutterplay_store::{
    ArtistInfoStore, HomeListStore, LIBRARY_MIGRATIONS, LibraryEntity, LibraryQuery, LibraryStore,
    ListeningStatsStore, PROFILE_MIGRATIONS, PlayHistoryStore, PlayQueueCopyStore, ProfileStore,
    ScrobbleStore, SortSpec,
};
use rusqlite::Connection;
use tempfile::TempDir;

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..")
        .join("testdata")
        .join("db")
}

fn copy_fixture(file_name: &str) -> (TempDir, PathBuf) {
    let dir = TempDir::new().expect("create temp dir");
    let source = fixtures_dir().join(file_name);
    assert!(source.is_file(), "missing fixture: {}", source.display());
    let dest = dir.path().join(file_name);
    fs::copy(&source, &dest).expect("copy fixture");
    (dir, dest)
}

fn user_version(path: &Path) -> i64 {
    let conn = Connection::open(path).expect("open sqlite");
    conn.pragma_query_value(None, "user_version", |row| row.get(0))
        .expect("query user_version")
}

#[test]
fn library_v1_migrates_and_keeps_rows() {
    let (_dir, path) = copy_fixture("library_v1.sqlite");
    assert_eq!(user_version(&path), 1);

    let mut store = LibraryStore::new();
    store.open(&path).expect("migrate library v1");

    {
        let conn = store.connection().expect("connection");
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .expect("user_version");
        assert_eq!(version, LIBRARY_MIGRATIONS.len() as i64);
        let journal_mode: String = conn
            .pragma_query_value(None, "journal_mode", |row| row.get(0))
            .expect("journal_mode");
        assert_eq!(journal_mode.to_ascii_lowercase(), "wal");
    }

    assert_eq!(store.sync_state("last_scan").expect("last_scan"), "");
    assert_eq!(store.sync_state("generation").expect("generation"), "1");
    assert_eq!(
        store
            .sync_state("sort_key_version")
            .expect("sort_key_version"),
        "2"
    );

    let artists = store
        .fetch_artists(&LibraryQuery::for_entity(LibraryEntity::Artist), 0, 10)
        .expect("fetch artists");
    assert_eq!(artists.len(), 2);
    assert_eq!(artists[0].id, "ar-2");
    assert_eq!(artists[0].sort_name, "Band, Alpha");
    assert_eq!(artists[1].id, "ar-1");
    assert_eq!(artists[1].name, "ÉArtist");

    let albums = store
        .fetch_albums(&LibraryQuery::for_entity(LibraryEntity::Album), 0, 10)
        .expect("fetch albums");
    assert_eq!(albums.len(), 2);
    assert_eq!(albums[0].id, "al-2");
    assert_eq!(albums[1].id, "al-1");
    assert_eq!(albums[1].name, "ÉAlbum");

    let mut rock_query = LibraryQuery::for_entity(LibraryEntity::Album);
    rock_query.genre = "ROCK".to_owned();
    assert_eq!(store.count(&rock_query).expect("genre count"), 2);

    let songs = store
        .songs_by_ids(&["s-1".to_owned(), "s-2".to_owned(), "s-3".to_owned()])
        .expect("songs_by_ids");
    assert_eq!(songs.len(), 3);
    assert_eq!(songs[0].title, "ÉTitle");
    assert_eq!(songs[0].updated_at, "");
    assert_eq!(songs[0].replay_gain_track_gain, -4.25);
    assert_eq!(songs[0].replay_gain_album_gain, -5.1);
    assert_eq!(songs[0].replay_gain_track_peak, 0.98);
    assert_eq!(songs[0].replay_gain_album_peak, 0.99);
    assert!(songs[1].replay_gain_track_gain.is_nan());

    let mut pl_query = LibraryQuery::for_entity(LibraryEntity::Song);
    pl_query.playlist_id = "pl-1".to_owned();
    let pl_songs = store.fetch_songs(&pl_query, 0, 10).expect("playlist songs");
    assert_eq!(pl_songs.len(), 2);
    assert_eq!(pl_songs[0].id, "s-1");
    assert_eq!(pl_songs[1].id, "s-3");

    assert_eq!(
        PlayHistoryStore::new(&store)
            .count()
            .expect("history count"),
        0
    );
    assert!(
        PlayQueueCopyStore::new(&store)
            .load()
            .expect("queue copy")
            .is_empty()
    );
    assert!(
        !HomeListStore::new(&store)
            .load("recent")
            .expect("home list")
            .is_stored()
    );
    assert!(
        !ArtistInfoStore::new(&store)
            .load("ar-1")
            .expect("artist info")
            .is_stored()
    );

    store.close();
    assert_eq!(user_version(&path), LIBRARY_MIGRATIONS.len() as i64);
}

#[test]
fn library_v12_opens_and_keeps_all_tables() {
    let (_dir, path) = copy_fixture("library_v12.sqlite");
    assert_eq!(user_version(&path), 12);

    let mut store = LibraryStore::new();
    store.open(&path).expect("open library v12");

    assert_eq!(
        store.sync_state("last_scan").expect("last_scan"),
        "2026-01-15T12:00:00Z"
    );
    assert_eq!(store.sync_state("generation").expect("generation"), "4");

    let songs = store.songs_by_ids(&["s-1".to_owned()]).expect("s-1");
    assert_eq!(songs.len(), 1);
    assert_eq!(songs[0].updated_at, "2026-01-14T10:00:00Z");

    let mut playable_query = LibraryQuery::for_entity(LibraryEntity::Song);
    playable_query.playable_only = true;
    let playable_songs = store
        .fetch_songs(&playable_query, 0, 10)
        .expect("playable songs");
    assert_eq!(playable_songs.len(), 1);
    assert_eq!(playable_songs[0].id, "s-1");

    let queue_copy = PlayQueueCopyStore::new(&store).load().expect("queue copy");
    assert_eq!(queue_copy.song_ids, vec!["s-1", "s-2"]);
    assert_eq!(queue_copy.current_index, 1);
    assert_eq!(queue_copy.position_ms, 45000);
    assert_eq!(queue_copy.saved_at_ms, 1768120200000);

    let home_list = HomeListStore::new(&store)
        .load("recent")
        .expect("home list");
    assert!(home_list.is_stored());
    assert_eq!(home_list.fetched_at_ms, 1768120300000);
    assert_eq!(home_list.albums.len(), 1);
    assert_eq!(home_list.albums[0].id, "al-1");

    let artist_info = ArtistInfoStore::new(&store)
        .load("ar-1")
        .expect("artist info");
    assert!(artist_info.is_stored());
    assert_eq!(artist_info.biography, "Sample bio.");
    assert_eq!(artist_info.similar_ids, vec!["ar-2"]);

    let history = PlayHistoryStore::new(&store)
        .entries(&SortSpec {
            field: String::new(),
            descending: true,
        })
        .expect("history entries");
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].song.id, "s-2");
    assert_eq!(history[1].song.id, "s-1");

    let summary = ListeningStatsStore::new(&store)
        .summary(0, 0)
        .expect("stats summary");
    assert_eq!(summary.total_plays, 2);
    assert_eq!(summary.total_duration_ms, 390000);
    assert_eq!(summary.unique_songs, 2);
    assert_eq!(summary.unique_albums, 1);
    assert_eq!(summary.unique_artists, 1);

    let write_count: i64 = store
        .connection()
        .expect("conn")
        .query_row("SELECT COUNT(*) FROM write_queue", [], |row| row.get(0))
        .expect("write_queue count");
    assert_eq!(write_count, 1);

    store.close();
    assert_eq!(user_version(&path), LIBRARY_MIGRATIONS.len() as i64);
}

#[test]
fn profile_v1_migrates_and_keeps_profiles() {
    let (_dir, path) = copy_fixture("profile_v1.sqlite");
    assert_eq!(user_version(&path), 1);

    let mut store = ProfileStore::new();
    store.open(&path).expect("migrate profile v1");
    let profiles = store.profiles().expect("profiles");
    assert_eq!(profiles.len(), 2);

    assert_eq!(profiles[0].id, "prof-1");
    assert_eq!(profiles[0].base_url, "http://192.0.2.10:4533");
    assert_eq!(profiles[0].user_name, "alice");
    assert_eq!(profiles[0].plain_http_confirmed_url, "");
    assert_eq!(profiles[0].name, "");
    assert!(profiles[0].needs_plain_http_confirmation());

    assert_eq!(profiles[1].id, "prof-2");
    assert_eq!(profiles[1].base_url, "https://music.example.org");
    assert_eq!(profiles[1].user_name, "bob");
    assert!(!profiles[1].needs_plain_http_confirmation());
    store.close();

    assert_eq!(user_version(&path), PROFILE_MIGRATIONS.len() as i64);

    let mut scrobble_store = ScrobbleStore::new();
    scrobble_store.open(&path).expect("open scrobble store");
    assert_eq!(scrobble_store.count("prof-1").expect("scrobble count"), 0);
}

#[test]
fn profile_v4_opens_and_keeps_profiles_and_scrobbles() {
    let (_dir, path) = copy_fixture("profile_v4.sqlite");
    assert_eq!(user_version(&path), 4);

    let mut store = ProfileStore::new();
    store.open(&path).expect("open profile v4");
    let profiles = store.profiles().expect("profiles");
    assert_eq!(profiles.len(), 2);

    assert_eq!(profiles[0].id, "prof-1");
    assert_eq!(
        profiles[0].plain_http_confirmed_url,
        "http://192.0.2.10:4533"
    );
    assert_eq!(profiles[0].name, "Local Test");
    assert!(!profiles[0].needs_plain_http_confirmation());

    assert_eq!(profiles[1].id, "prof-2");
    assert_eq!(profiles[1].plain_http_confirmed_url, "");
    assert_eq!(profiles[1].name, "");
    store.close();

    let mut scrobble_store = ScrobbleStore::new();
    scrobble_store.open(&path).expect("open scrobble store");
    let pending = scrobble_store
        .pending("prof-1", 10)
        .expect("pending scrobbles");
    assert_eq!(pending.len(), 2);
    assert_eq!(pending[0].song_id, "s-1");
    assert_eq!(pending[0].played_at_ms, 1768120000000);
    assert_eq!(pending[1].song_id, "s-2");
    assert_eq!(pending[1].played_at_ms, 1768120500000);
    scrobble_store.close();

    assert_eq!(user_version(&path), PROFILE_MIGRATIONS.len() as i64);
}
