//! The pull queries that the UI objects of the library use. They are the lists of the Home page, the artist information,
//! the statistics, the details of songs, and the search.

use std::sync::Arc;

use flutterplay_offline::{FinishedFile, OfflineStore, PinKind, ServerFileInfo};
use flutterplay_store::{HomeListStore, LibraryStore, StoreResult};
use flutterplay_types::{Album, Artist, Song};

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

    // A kind that the cache does not hold gives an empty list. An empty kind gives an empty list too.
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

    // The core reads a list again when the list is older than its lifetime. The lifetime depends on the kind.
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

#[test]
fn home_albums_page_forwards_offset_and_clamps_bounds_without_touching_cache() {
    let transport = list_transport();
    let mut harness = Harness::connected(Arc::clone(&transport));

    let page = block_on(harness.core.home_albums_page("newest".to_owned(), 25, 20))
        .expect("page call");
    assert_eq!(page.albums.len(), 2);
    assert!(page.fetched_at_ms > 0);

    // Bounds are clamped: limit to [1, 500], offset to >= 0.
    block_on(harness.core.home_albums_page("recent".to_owned(), 999, -5))
        .expect("clamped page call");

    let queries = transport.queries_of("getAlbumList2");
    assert_eq!(queries.len(), 2);
    assert!(
        queries[0].contains("type=newest")
            && queries[0].contains("size=25")
            && queries[0].contains("offset=20"),
        "{}",
        queries[0]
    );
    assert!(
        queries[1].contains("type=recent")
            && queries[1].contains("size=500")
            && queries[1].contains("offset=0"),
        "{}",
        queries[1]
    );

    // Paged calls must not overwrite the home cache.
    let cached = block_on(harness.core.home_albums("newest".to_owned())).expect("cached");
    assert!(cached.albums.is_empty() && cached.fetched_at_ms == 0);

    // Empty kind or offline mode returns an empty list without calling the server.
    let empty_kind = block_on(harness.core.home_albums_page(String::new(), 20, 20))
        .expect("empty kind");
    assert!(empty_kind.albums.is_empty() && empty_kind.fetched_at_ms == 0);
    go_offline(&mut harness);
    let offline_page = block_on(harness.core.home_albums_page("newest".to_owned(), 20, 20))
        .expect("offline page");
    assert!(offline_page.albums.is_empty() && offline_page.fetched_at_ms == 0);
    assert_eq!(transport.queries_of("getAlbumList2").len(), 2);
}

// The statistics.

#[test]
fn the_statistics_follow_the_bounds_and_the_limit_of_the_caller() {
    let harness = Harness::connected(RecordingTransport::ok());
    seed(&harness, |store| {
        let plays = flutterplay_store::PlayHistoryStore::new(store);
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

// The information about an artist.

const ARTIST_INFO_ANSWER: &str = r#"{"subsonic-response":{"status":"ok","version":"1.16.1","artistInfo2":{"biography":"A short life.","lastFmUrl":"https://www.last.fm/music/Artist","musicBrainzId":"5b11f4ce-a62d-471e-81fc-a69a8278c7da","similarArtist":[{"id":"ar2","name":"Two"},{"id":"ar1","name":"Self"},{"id":"ar9","name":"Not in the library"}]}}}"#;

fn info_transport() -> Arc<RecordingTransport> {
    let transport = RecordingTransport::ok();
    transport.route("getArtistInfo2", ARTIST_INFO_ANSWER);
    transport
}

#[test]
fn the_artist_information_is_asked_once_and_the_view_comes_from_the_cache() {
    let transport = info_transport();
    let harness = Harness::connected(Arc::clone(&transport));
    seed(&harness, |store| {
        store.upsert_artists(&[artist("ar1"), artist("ar2")], 1)
    });
    // The cache holds nothing yet.
    let empty = block_on(harness.core.artist_info("ar1".to_owned())).expect("the view");
    assert!(!empty.stored.is_stored() && empty.similar_artists.is_empty());

    let view = block_on(harness.core.refresh_artist_info("ar1".to_owned()))
        .expect("the call")
        .expect("an answer");
    assert_eq!(view.stored.biography, "A short life.");
    assert_eq!(
        view.stored.musicbrainz_url(),
        "https://musicbrainz.org/artist/5b11f4ce-a62d-471e-81fc-a69a8278c7da"
    );
    // The artist itself and the artist that the library does not have are left out.
    let ids: Vec<&str> = view.similar_artists.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, ["ar2"]);
    let queries = transport.queries_of("getArtistInfo2");
    assert_eq!(queries.len(), 1);
    assert!(
        queries[0].contains("id=ar1") && queries[0].contains("count=20"),
        "{}",
        queries[0]
    );

    let cached = block_on(harness.core.artist_info("ar1".to_owned())).expect("the view");
    assert_eq!(cached, view);
    // The answer is young: no second request.
    assert_eq!(
        block_on(harness.core.refresh_artist_info("ar1".to_owned())).expect("the call"),
        None
    );
    assert_eq!(transport.queries_of("getArtistInfo2").len(), 1);
}

#[test]
fn an_old_artist_answer_is_asked_again_and_offline_mode_asks_nothing() {
    let transport = info_transport();
    let mut harness = Harness::connected(Arc::clone(&transport));
    seed(&harness, |store| {
        store.upsert_artists(&[artist("ar1"), artist("ar2")], 1)?;
        store.upsert_songs(
            &[Song {
                artist_id: "ar2".to_owned(),
                ..group_song("s2")
            }],
            1,
        )?;
        let info = flutterplay_types::ArtistInfo {
            biography: "Old.".to_owned(),
            similar_artists: vec![artist("ar2")],
            ..flutterplay_types::ArtistInfo::default()
        };
        // Eight days ago.
        let old = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("a time")
            .as_millis() as i64
            - 8 * 24 * 60 * 60 * 1000;
        flutterplay_store::ArtistInfoStore::new(store).save("ar1", &info, old)
    });
    let view = block_on(harness.core.refresh_artist_info("ar1".to_owned()))
        .expect("the call")
        .expect("an answer");
    assert_eq!(view.stored.biography, "A short life.");
    assert_eq!(transport.queries_of("getArtistInfo2").len(), 1);

    // Offline: no request, and only a similar artist with a ready song is in the view.
    go_offline(&mut harness);
    assert_eq!(
        block_on(harness.core.refresh_artist_info("ar1".to_owned())).expect("the call"),
        None
    );
    let offline = block_on(harness.core.artist_info("ar1".to_owned())).expect("the view");
    assert!(offline.similar_artists.is_empty());
    assert_eq!(offline.stored.biography, "A short life.");
    seed(&harness, |store| make_ready(store, "s2"));
    let offline = block_on(harness.core.artist_info("ar1".to_owned())).expect("the view");
    assert_eq!(offline.similar_artists.len(), 1);
    assert_eq!(transport.queries_of("getArtistInfo2").len(), 1);
}

// The details of songs.

#[test]
fn song_details_use_the_cache_first_and_ask_the_server_for_the_rest() {
    let transport = RecordingTransport::ok();
    transport.route(
        "getSong",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","song":{"id":"far","title":"From the server"}}}"#,
    );
    let harness = Harness::connected(Arc::clone(&transport));
    seed(&harness, |store| {
        store.upsert_songs(&[group_song("near")], 1)
    });
    let ids = ["near", "far", "near", "", "far"]
        .map(str::to_owned)
        .to_vec();
    let details = block_on(harness.core.song_details(ids)).expect("the details");
    let found: Vec<&str> = details.found.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(found, ["near", "far"]);
    assert!(details.missing.is_empty());
    // One call, for the id that the cache lacks.
    assert_eq!(transport.queries_of("getSong").len(), 1);
}

#[test]
fn song_details_name_the_ids_that_nobody_has() {
    let transport = RecordingTransport::ok();
    transport.route(
        "getSong",
        r#"{"subsonic-response":{"status":"failed","version":"1.16.1","error":{"code":70,"message":"Data not found"}}}"#,
    );
    let harness = Harness::connected(transport);
    let details = block_on(
        harness
            .core
            .song_details(vec!["x".to_owned(), "y".to_owned()]),
    )
    .expect("the details");
    assert!(details.found.is_empty());
    assert_eq!(details.missing, ["x", "y"]);
}

// The share lookup of a queue code (`Core::share_lookup`).

#[test]
fn share_lookup_uses_the_cache_first_and_counts_the_answers() {
    let transport = RecordingTransport::ok();
    transport.route(
        "getSong",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","song":{"id":"far","title":"From the server"}}}"#,
    );
    let harness = Harness::connected(Arc::clone(&transport));
    seed(&harness, |store| {
        store.upsert_songs(&[group_song("near")], 1)
    });
    let ids = ["near", "far"].map(str::to_owned).to_vec();
    let lookup = block_on(harness.core.share_lookup(ids)).expect("the lookup");
    let mut found: Vec<&str> = lookup.found.iter().map(|s| s.id.as_str()).collect();
    found.sort_unstable();
    assert_eq!(found, ["far", "near"]);
    // The cache held one id and the server answered one request.
    assert_eq!(lookup.resolved, 2);
    assert_eq!(transport.queries_of("getSong").len(), 1);
}

#[test]
fn share_lookup_stops_after_a_few_answers_that_say_not_found() {
    let transport = RecordingTransport::ok();
    transport.route(
        "getSong",
        r#"{"subsonic-response":{"status":"failed","version":"1.16.1","error":{"code":70,"message":"Data not found"}}}"#,
    );
    let harness = Harness::connected(Arc::clone(&transport));
    let ids: Vec<String> = (0..40).map(|i| format!("x{i}")).collect();
    let lookup = block_on(harness.core.share_lookup(ids)).expect("the lookup");
    assert!(lookup.found.is_empty());
    // Twenty answers in a row say not found. At most five requests were already on the way.
    let requests = transport.queries_of("getSong").len();
    assert!((20..26).contains(&requests), "requests: {requests}");
    assert_eq!(lookup.resolved, requests);
}

// The search.

const SEARCH_ANSWER: &str = r#"{"subsonic-response":{"status":"ok","version":"1.16.1","searchResult3":{"artist":[{"id":"ar1","name":"Hit Artist"}],"album":[{"id":"al1","name":"Hit Album"}],"song":[{"id":"s1","title":"Hit One"}]}}}"#;

#[test]
fn an_online_search_asks_the_server_and_an_empty_text_asks_nothing() {
    let transport = RecordingTransport::ok();
    transport.route("search3", SEARCH_ANSWER);
    let harness = Harness::connected(Arc::clone(&transport));
    let found = block_on(harness.core.search("  hit ".to_owned(), Default::default()))
        .expect("the results");
    assert_eq!(
        found.artists.len() + found.albums.len() + found.songs.len(),
        3
    );
    let queries = transport.queries_of("search3");
    assert_eq!(queries.len(), 1);
    assert!(queries[0].contains("query=hit") && queries[0].contains("songCount=30"));
    let none =
        block_on(harness.core.search("   ".to_owned(), Default::default())).expect("the results");
    assert!(none.songs.is_empty());
    assert_eq!(transport.queries_of("search3").len(), 1);
}

#[test]
fn an_offline_search_reads_the_cache_with_the_ready_items_and_the_song_sort() {
    let mut harness = Harness::connected(RecordingTransport::ok());
    seed(&harness, |store| {
        store.upsert_artists(&[artist("ar1")], 1)?;
        store.upsert_albums(&[album("al1"), album("al2")], 1)?;
        let song = |id: &str, title: &str, album_id: &str| Song {
            title: title.to_owned(),
            ..song_of(id, album_id)
        };
        store.upsert_songs(
            &[
                song("s1", "Hit B", "al1"),
                song("s2", "Hit A", "al1"),
                song("s3", "Hit C", "al2"),
                song("s4", "Other", "al1"),
            ],
            1,
        )?;
        make_ready(store, "s1")?;
        make_ready(store, "s2")?;
        make_ready(store, "s4")
    });
    go_offline(&mut harness);
    let sort = flutterplay_store::SortSpec::new(flutterplay_store::sort_field::TITLE, false);
    let found = block_on(harness.core.search("hit".to_owned(), sort)).expect("the results");
    let titles: Vec<&str> = found.songs.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(titles, ["Hit A", "Hit B"]);
    // The album name has "Album" in it, not "hit": no album matches. The text filter works on names.
    assert!(found.albums.is_empty());
    let albums =
        block_on(harness.core.search("album".to_owned(), Default::default())).expect("the results");
    let ids: Vec<&str> = albums.albums.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, ["al1"]);
    assert_eq!(harness.transport.queries_of("search3").len(), 0);
}

// The pages with the filters and the sort of `LibraryQuery`.

#[test]
fn the_pages_pass_the_sort_and_the_filters_of_the_query_to_the_store() {
    let harness = Harness::connected(RecordingTransport::ok());
    seed(&harness, |store| {
        let starred = Album {
            starred_at: "2026-01-01T00:00:00Z".to_owned(),
            ..album("al2")
        };
        store.upsert_albums(&[album("al1"), starred, album("al3")], 1)?;
        store.upsert_songs(&[song_of("s1", "al3")], 1)?;
        make_ready(store, "s1")
    });
    let page = crate::PageRequest {
        offset: 0,
        limit: 2,
    };
    let query = |starred_only, playable_only, descending| flutterplay_store::LibraryQuery {
        sort: flutterplay_store::SortSpec::new(flutterplay_store::sort_field::NAME, descending),
        starred_only,
        playable_only,
        ..Default::default()
    };
    let ids = |page: flutterplay_types::Page<Album>| -> Vec<String> {
        page.items.into_iter().map(|a| a.id).collect()
    };
    let all = block_on(harness.core.albums(query(false, false, true), page)).expect("page");
    assert_eq!(
        (all.total_count, ids(all)),
        (3, vec!["al3".to_owned(), "al2".to_owned()])
    );
    let starred = block_on(harness.core.albums(query(true, false, false), page)).expect("page");
    assert_eq!(
        (starred.total_count, ids(starred)),
        (1, vec!["al2".to_owned()])
    );
    let ready = block_on(harness.core.albums(query(false, true, false), page)).expect("page");
    assert_eq!((ready.total_count, ids(ready)), (1, vec!["al3".to_owned()]));
    let songs = flutterplay_store::LibraryQuery {
        album_id: "al3".to_owned(),
        playable_only: true,
        ..Default::default()
    };
    let songs = block_on(harness.core.songs(songs, page)).expect("page");
    assert_eq!(songs.total_count, 1);
}

#[test]
fn one_album_and_one_playlist_come_from_the_cache() {
    let harness = Harness::connected(RecordingTransport::ok());
    seed(&harness, |store| {
        store.upsert_albums(&[album("al1")], 1)?;
        store.upsert_playlist(&flutterplay_types::Playlist {
            id: "pl1".to_owned(),
            name: "Mix".to_owned(),
            ..Default::default()
        })
    });
    let found = block_on(harness.core.album("al1".to_owned())).expect("the call");
    assert_eq!(found.map(|a| a.name), Some("Album al1".to_owned()));
    assert_eq!(
        block_on(harness.core.album("none".to_owned())).expect("the call"),
        None
    );
    let found = block_on(harness.core.playlist("pl1".to_owned())).expect("the call");
    assert_eq!(found.map(|p| p.name), Some("Mix".to_owned()));
    assert_eq!(
        block_on(harness.core.playlist("none".to_owned())).expect("the call"),
        None
    );
}

#[test]
fn the_cover_address_holds_the_id_and_the_size_and_a_new_salt_each_time() {
    let harness = Harness::connected(RecordingTransport::ok());
    let first = harness.core.cover_url("al1", 128).expect("an address");
    let second = harness.core.cover_url("al1", 128).expect("an address");
    assert!(first.contains("getCoverArt"), "{first}");
    assert!(
        first.contains("id=al1") && first.contains("size=128"),
        "{first}"
    );
    assert_ne!(first, second);
    let original = harness.core.cover_url("al1", 0).expect("an address");
    assert!(!original.contains("size="), "{original}");
}

/// Run a future on a thread that has no tokio runtime. Kotlin polls the futures of the UniFFI crate in the same way.
fn block_on_plain<T>(future: impl std::future::Future<Output = T>) -> T {
    use std::task::{Context, Poll, Wake, Waker};

    struct Unpark(std::thread::Thread);
    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
    let mut context = Context::from_waker(&waker);
    let mut future = std::pin::pin!(future);
    loop {
        match future.as_mut().poll(&mut context) {
            Poll::Ready(value) => return value,
            Poll::Pending => std::thread::park(),
        }
    }
}

#[test]
fn the_library_queries_run_on_an_executor_that_is_not_tokio() {
    let transport = list_transport();
    transport.route(
        "search3",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","searchResult3":{"album":[{"id":"n1","name":"New One"}]}}}"#,
    );
    let harness = Harness::connected(transport);
    seed(&harness, |store| {
        store.upsert_artists(&[artist("ar1")], 1)?;
        store.upsert_albums(&[album("al1")], 1)?;
        store.upsert_songs(&[song_of("s1", "al1")], 1)
    });
    let page = crate::PageRequest {
        offset: 0,
        limit: 10,
    };
    let query = flutterplay_store::LibraryQuery::default();
    assert_eq!(
        block_on_plain(harness.core.albums(query.clone(), page))
            .expect("albums")
            .total_count,
        1
    );
    assert_eq!(
        block_on_plain(harness.core.artists(query.clone(), page))
            .expect("artists")
            .total_count,
        1
    );
    assert_eq!(
        block_on_plain(harness.core.songs(query.clone(), page))
            .expect("songs")
            .total_count,
        1
    );
    block_on_plain(harness.core.genres(query.clone(), page)).expect("genres");
    block_on_plain(harness.core.playlists(query, page)).expect("playlists");
    assert!(
        block_on_plain(harness.core.album("al1".to_owned()))
            .expect("album")
            .is_some()
    );
    block_on_plain(harness.core.playlist("none".to_owned())).expect("playlist");
    block_on_plain(harness.core.home_albums("recent".to_owned())).expect("home list");
    let refreshed = block_on_plain(harness.core.refresh_home_albums("newest".to_owned(), true))
        .expect("refresh")
        .expect("an answer");
    assert_eq!(refreshed.albums.len(), 2);
    let found = block_on_plain(
        harness
            .core
            .search("new".to_owned(), flutterplay_store::SortSpec::default()),
    )
    .expect("search");
    assert_eq!(found.albums.len(), 1);
}

#[test]
fn core_multi_provider_artist_info_respects_config_and_clear_cache() {
    let transport = RecordingTransport::ok();
    transport.route(
        "getArtistInfo2",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","artistInfo2":{"biography":"Subsonic bio."}}}"#,
    );
    transport.route(
        "",
        r#"{"artists":[{"id":"a74b1b7f-71a5-4011-9441-d0b5e4122711","name":"Radiohead","score":100}]}"#,
    );
    transport.route(
        "a74b1b7f-71a5-4011-9441-d0b5e4122711",
        r#"{
            "id": "a74b1b7f-71a5-4011-9441-d0b5e4122711",
            "relations": [
                {"type": "wikidata", "url": {"resource": "https://www.wikidata.org/wiki/Q44190"}}
            ]
        }"#,
    );
    transport.route(
        "api.php",
        r#"{"entities":{"Q44190":{"sitelinks":{"enwiki":{"title":"Radiohead"}}}}}"#,
    );
    transport.route(
        "Radiohead",
        r#"{
            "extract": "Wikipedia bio.",
            "thumbnail": {"source": "https://upload.wikimedia.org/wikipedia/commons/rh.jpg"},
            "content_urls": {"desktop": {"page": "https://en.wikipedia.org/wiki/Radiohead"}}
        }"#,
    );
    transport.route(
        "json",
        r#"[{"name": "Thom Yorke", "artist_mbid": "8ed2e0b3-aa4c-4e13-bec3-dc7393ed4d6b", "score": 1200}]"#,
    );
    transport.route_typed("rh.jpg", "GIF89a-portrait", "image/gif");

    let mut harness = Harness::connected(Arc::clone(&transport));
    seed(&harness, |store| {
        store.upsert_artists(
            &[
                Artist {
                    id: "ar1".to_owned(),
                    name: "Radiohead".to_owned(),
                    ..Artist::default()
                },
                Artist {
                    id: "ar2".to_owned(),
                    name: "Thom Yorke".to_owned(),
                    ..Artist::default()
                },
            ],
            1,
        )
    });

    // Default order (Subsonic first): keeps Subsonic bio and fills gaps from MB/Wiki/LB.
    let first = block_on(harness.core.refresh_artist_info("ar1".to_owned()))
        .expect("refresh")
        .expect("view");
    assert_eq!(first.stored.biography, "Subsonic bio.");
    assert_eq!(
        first.stored.wikipedia_url,
        "https://en.wikipedia.org/wiki/Radiohead"
    );
    assert_eq!(
        first.stored.image_url,
        "https://upload.wikimedia.org/wikipedia/commons/rh.jpg"
    );
    assert_eq!(
        first.stored.source,
        "subsonic,musicbrainz,wikipedia,listenbrainz"
    );
    assert_eq!(first.similar_artists.len(), 1);
    assert_eq!(first.similar_artists[0].id, "ar2");

    // External portrait loads via Core::artist_portrait and caches on disk for offline access.
    let portrait = block_on(harness.core.artist_portrait("ar1".to_owned(), 256)).expect("portrait");
    assert_eq!(portrait, b"GIF89a-portrait");
    assert_eq!(transport.requests_of("rh.jpg").len(), 1);
    go_offline(&mut harness);
    let cached_portrait = block_on(harness.core.cover_art(
        crate::external_artist_cover_id("ar1"),
        256,
        false,
    ))
    .expect("offline cached portrait");
    assert_eq!(cached_portrait, b"GIF89a-portrait");
    assert_eq!(transport.requests_of("rh.jpg").len(), 1);

    // Go back online, prioritize Wikipedia ahead of Subsonic, clear cache, and refresh.
    harness.core.send(Command::SetOfflineMode(false));
    harness.until("online again", |h| h.offline.kind == OfflineKind::Online);
    let mut cfg = harness.core.metadata_config();
    cfg.provider_order = vec![
        crate::MetadataProvider::MusicBrainz,
        crate::MetadataProvider::Wikipedia,
        crate::MetadataProvider::ListenBrainz,
        crate::MetadataProvider::Subsonic,
    ];
    harness.core.set_metadata_config(cfg.clone());
    assert_eq!(harness.core.metadata_config(), cfg);
    block_on(harness.core.clear_artist_info_cache()).expect("clear cache");

    let second = block_on(harness.core.refresh_artist_info("ar1".to_owned()))
        .expect("refresh 2")
        .expect("view 2");
    assert_eq!(second.stored.biography, "Wikipedia bio.");
    assert_eq!(second.stored.source, "musicbrainz,wikipedia,listenbrainz");
}

#[test]
fn cover_art_archive_fallback_works_for_missing_and_failed_subsonic_covers() {
    let transport = RecordingTransport::ok();
    transport.route_status("getCoverArt", "Not Found", 404);
    transport.route(
        "",
        r#"{"release-groups":[{"id":"b1392450-e666-3926-a536-22c65f834433","title":"OK Computer","score":100}]}"#,
    );
    transport.route_typed("front-500", "GIF89a-caa-cover", "image/gif");

    let harness = Harness::connected(Arc::clone(&transport));
    seed(&harness, |store| {
        store.upsert_albums(
            &[
                Album {
                    id: "al-no-id".to_owned(),
                    name: "OK Computer".to_owned(),
                    artist_id: "ar1".to_owned(),
                    artist_name: "Radiohead".to_owned(),
                    cover_art_id: String::new(),
                    ..Album::default()
                },
                Album {
                    id: "al-404".to_owned(),
                    name: "OK Computer".to_owned(),
                    artist_id: "ar1".to_owned(),
                    artist_name: "Radiohead".to_owned(),
                    cover_art_id: "cov-404".to_owned(),
                    ..Album::default()
                },
            ],
            1,
        )
    });

    // Album with empty cover_art_id resolves via Cover Art Archive and caches on disk.
    let bytes = block_on(
        harness
            .core
            .album_cover_art("al-no-id".to_owned(), 500, true),
    )
    .expect("caa cover");
    assert_eq!(bytes, b"GIF89a-caa-cover");
    assert_eq!(transport.requests_of("front-500").len(), 1);
    let cached = block_on(
        harness
            .core
            .album_cover_art("al-no-id".to_owned(), 500, true),
    )
    .expect("cached caa cover");
    assert_eq!(cached, b"GIF89a-caa-cover");
    assert_eq!(transport.requests_of("front-500").len(), 1);

    // Album whose Subsonic cover_art_id returns 404 falls back to Cover Art Archive via cover_art().
    let fallback =
        block_on(harness.core.cover_art("cov-404".to_owned(), 500, true)).expect("fallback cover");
    assert_eq!(fallback, b"GIF89a-caa-cover");
    assert_eq!(transport.requests_of("front-500").len(), 2);
}
