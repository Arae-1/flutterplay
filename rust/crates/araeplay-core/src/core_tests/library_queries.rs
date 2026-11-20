// SPDX-License-Identifier: GPL-3.0-or-later
//! The pull queries that the UI objects of the library use: the lists of the Home page, the artist information, the statistics, the
//! details of songs, and the search.

use std::sync::Arc;

use araeplay_offline::{FinishedFile, OfflineStore, PinKind, ServerFileInfo};
use araeplay_store::{HomeListStore, LibraryStore, StoreResult};
use araeplay_types::{Album, Artist, Song};

use super::{Harness, block_on, group_song};
use crate::testing::RecordingTransport;
use crate::{Command, OfflineKind};

/// Run a job on the library cache of the core and wait for it.
fn seed(
    harness: &Harness,
    job: impl FnOnce(&mut LibraryStore) -> StoreResult<()> + Send + 'static,
) {
    let server = harness.core.current_server().expect("a set-up server");
    server.library.run_now(job).expect("the job works");
}

fn album(id: &str) -> Album {
    Album {
        id: id.to_owned(),
        name: format!("Album {id}"),
        artist_id: "ar1".to_owned(),
        artist_name: "Artist".to_owned(),
        ..Album::default()
    }
}

#[allow(dead_code)]
fn artist(id: &str) -> Artist {
    Artist {
        id: id.to_owned(),
        name: format!("Artist {id}"),
        ..Artist::default()
    }
}

fn song_of(id: &str, album_id: &str) -> Song {
    Song {
        album_id: album_id.to_owned(),
        ..group_song(id)
    }
}

/// Make a song ready offline, as a finished download does: the pin has the song and the file has a path.
fn make_ready(store: &LibraryStore, song_id: &str) -> StoreResult<()> {
    let offline = OfflineStore::new(store);
    offline.pin(PinKind::Song, song_id, "Song", "", &[song_id.to_owned()])?;
    offline
        .record_finished(&FinishedFile {
            song_id: song_id.to_owned(),
            path: format!("{song_id}.mp3"),
            size: 10,
            suffix: "mp3".to_owned(),
            content_type: "audio/mpeg".to_owned(),
            quality: "original".to_owned(),
            server: ServerFileInfo::default(),
        })
        .map(|_| ())
}

fn go_offline(harness: &mut Harness) {
    harness.core.send(Command::SetOfflineMode(true));
    harness.until("the manual state", |h| {
        h.offline.kind == OfflineKind::Manual
    });
}

// The lists of the Home page.

const ALBUM_LIST_ANSWER: &str = r#"{"subsonic-response":{"status":"ok","version":"1.16.1","albumList2":{"album":[{"id":"n1","name":"New One","artist":"Artist","artistId":"ar1","songCount":2,"duration":300},{"id":"n2","name":"New Two"}]}}}"#;

fn list_transport() -> Arc<RecordingTransport> {
    let transport = RecordingTransport::ok();
    transport.route("getAlbumList2", ALBUM_LIST_ANSWER);
    transport
}

#[test]
fn the_home_list_comes_from_the_cache_and_offline_it_has_only_the_ready_albums() {
    let mut harness = Harness::connected(RecordingTransport::ok());
    seed(&harness, |store| {
        store.upsert_albums(&[album("al1"), album("al2")], 1)?;
        store.upsert_songs(&[song_of("s1", "al1"), song_of("s2", "al2")], 1)?;
        HomeListStore::new(store).save("recent", &[album("al1"), album("al2")], 5_000)?;
        make_ready(store, "s1")
    });
    let list = block_on(harness.core.home_albums("recent".to_owned())).expect("the list");
    assert_eq!(list.fetched_at_ms, 5_000);
    let ids: Vec<&str> = list.albums.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, ["al1", "al2"]);

    go_offline(&mut harness);
    let list = block_on(harness.core.home_albums("recent".to_owned())).expect("the list");
    let ids: Vec<&str> = list.albums.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, ["al1"]);
    assert_eq!(list.fetched_at_ms, 5_000);

    // A kind that the cache does not hold, and an empty kind, give an empty list.
    let none = block_on(harness.core.home_albums("random".to_owned())).expect("the list");
    assert!(none.albums.is_empty() && none.fetched_at_ms == 0);
    let none = block_on(harness.core.home_albums(String::new())).expect("the list");
    assert!(none.albums.is_empty());
}

#[test]
fn the_home_list_asks_the_server_when_it_is_old_and_keeps_the_answer() {
    let transport = list_transport();
    let harness = Harness::connected(Arc::clone(&transport));
    // The cache holds no list: the call asks the server for 20 albums of the kind.
    let answer = block_on(harness.core.refresh_home_albums("newest".to_owned(), false))
        .expect("the call")
        .expect("an answer");
    let ids: Vec<&str> = answer.albums.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, ["n1", "n2"]);
    assert!(answer.fetched_at_ms > 0);
    let queries = transport.queries_of("getAlbumList2");
    assert_eq!(queries.len(), 1);
    assert!(
        queries[0].contains("type=newest")
            && queries[0].contains("size=20")
            && queries[0].contains("offset=0"),
        "{}",
        queries[0]
    );
    let cached = block_on(harness.core.home_albums("newest".to_owned())).expect("the list");
    assert_eq!(cached.albums, answer.albums);
    assert_eq!(cached.fetched_at_ms, answer.fetched_at_ms);

    // The list is young: no request. With `force` there is one.
    assert_eq!(
        block_on(harness.core.refresh_home_albums("newest".to_owned(), false)).expect("the call"),
        None
    );
    assert_eq!(transport.queries_of("getAlbumList2").len(), 1);
    block_on(harness.core.refresh_home_albums("newest".to_owned(), true))
        .expect("the call")
        .expect("an answer");
    assert_eq!(transport.queries_of("getAlbumList2").len(), 2);

    // A list that is older than its lifetime is read again. The lifetime depends on the kind.
    seed(&harness, |store| {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("a time")
            .as_millis() as i64;
        HomeListStore::new(store).save("recent", &[], now - 90_000)?;
        HomeListStore::new(store).save("random", &[], now - 90_000)
    });
    assert!(
        block_on(harness.core.refresh_home_albums("recent".to_owned(), false))
            .expect("the call")
            .is_some()
    );
    assert_eq!(
        block_on(harness.core.refresh_home_albums("random".to_owned(), false)).expect("the call"),
        None
    );
    assert_eq!(transport.queries_of("getAlbumList2").len(), 3);
}

#[test]
fn the_home_list_sends_no_request_in_offline_mode_and_a_failure_changes_nothing() {
    let transport = list_transport();
    let mut harness = Harness::connected(Arc::clone(&transport));
    transport.fail_endpoint("getAlbumList2", true);
    assert!(
        block_on(harness.core.refresh_home_albums("recent".to_owned(), true)).is_err(),
        "the failure goes to the caller"
    );
    let cached = block_on(harness.core.home_albums("recent".to_owned())).expect("the list");
    assert!(cached.albums.is_empty() && cached.fetched_at_ms == 0);
    let count = transport.queries_of("getAlbumList2").len();
    go_offline(&mut harness);
    assert_eq!(
        block_on(harness.core.refresh_home_albums("recent".to_owned(), true)).expect("the call"),
        None
    );
    assert_eq!(transport.queries_of("getAlbumList2").len(), count);
}

// The statistics.

#[test]
fn the_statistics_follow_the_bounds_and_the_limit_of_the_caller() {
    let harness = Harness::connected(RecordingTransport::ok());
    seed(&harness, |store| {
        let plays = araeplay_store::PlayHistoryStore::new(store);
        plays.add(&group_song("a"), 1_000)?;
        plays.add(&group_song("a"), 2_000)?;
        plays.add(&group_song("b"), 3_000)
    });
    let all = block_on(harness.core.listening_stats(0, 0, 10)).expect("the report");
    assert_eq!(all.summary.total_plays, 3);
    assert_eq!(all.summary.unique_songs, 2);
    assert_eq!(all.summary.total_duration_ms, 600_000);
    assert_eq!(all.top_songs.len(), 2);
    assert_eq!(all.top_songs[0].song_id, "a");
    assert_eq!(all.top_songs[0].play_count, 2);

    let later = block_on(harness.core.listening_stats(2_000, 0, 1)).expect("the report");
    assert_eq!(later.summary.total_plays, 2);
    assert_eq!(later.top_songs.len(), 1);
    let between = block_on(harness.core.listening_stats(1_500, 2_500, 10)).expect("the report");
    assert_eq!(between.summary.total_plays, 1);
}
