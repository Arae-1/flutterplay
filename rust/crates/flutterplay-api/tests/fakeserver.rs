// SPDX-License-Identifier: GPL-3.0-or-later
//! Integration tests that run `SubsonicClient` and `NativeClient` against `flutterplay-fakeserver`.

use std::sync::Arc;
use std::time::Duration;

use flutterplay_api::{
    ApiTransport, NativeClient, NativeListRequest, ReqwestTransport, SubsonicClient,
};
use flutterplay_testserver::{
    FakeServer, FakeServerOptions, LyricsCueInput, LyricsCueLineInput, LyricsInput,
    LyricsLineInput, PlaylistInput, StateUpdate,
};
use flutterplay_types::{ErrorKind, ItemKind, ServerProfile, network_code};
use tokio::runtime::Handle;

fn transport() -> Arc<ApiTransport> {
    let http = ReqwestTransport::new(Handle::current()).expect("reqwest transport starts");
    ApiTransport::new(Arc::new(http))
}

fn subsonic_client(server: &FakeServer) -> SubsonicClient {
    SubsonicClient::new(
        ServerProfile::new(server.base_url(), server.user()),
        server.password(),
        transport(),
    )
}

fn native_client(server: &FakeServer) -> NativeClient {
    NativeClient::new(
        ServerProfile::new(server.base_url(), server.user()),
        server.password(),
        transport(),
    )
}

fn small_options() -> FakeServerOptions {
    FakeServerOptions {
        artists: 2,
        albums: 2,
        songs: 4,
        ..FakeServerOptions::default()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn subsonic_browsing_and_capabilities_against_fakeserver() {
    let server = FakeServer::start(small_options())
        .await
        .expect("fakeserver starts");
    let client = subsonic_client(&server);

    let info = client.ping(None).await.expect("ping succeeds");
    assert_eq!(info.server_type, "navidrome");
    assert!(info.open_subsonic);

    let scan = client
        .get_scan_status()
        .await
        .expect("scan status succeeds");
    assert!(!scan.scanning);
    assert_eq!(scan.count, 16);
    assert_eq!(scan.last_scan, "2026-11-01T10:20:30.123456789Z");

    client.detect_capabilities().await;
    assert!(client.capabilities_detected());
    let caps = client.capabilities();
    assert!(caps.form_post);
    assert!(caps.song_lyrics);
    assert!(caps.transcode_offset);
    assert!(caps.index_based_queue);

    let artists = client.get_artists().await.expect("getArtists succeeds");
    assert_eq!(artists.len(), 2);

    let albums = client
        .get_album_list("alphabeticalByName", 10, 0)
        .await
        .expect("getAlbumList2 succeeds");
    assert_eq!(albums.len(), 4);

    let album_detail = client.get_album("al0-0").await.expect("getAlbum succeeds");
    assert_eq!(album_detail.songs.len(), 4);
    assert!(album_detail.songs[0].replay_gain_track_gain.is_finite());
    assert!(album_detail.songs[3].replay_gain_track_gain.is_nan());

    let genres = client.get_genres().await.expect("getGenres succeeds");
    assert_eq!(genres.len(), 2);

    let search = client
        .search("Song 0001", 10)
        .await
        .expect("search3 succeeds");
    assert_eq!(search.songs.len(), 8);

    let song = client.get_song("s1-1-2").await.expect("getSong succeeds");
    assert_eq!(song.id, "s1-1-2");

    let random = client
        .get_random_songs(5)
        .await
        .expect("getRandomSongs succeeds");
    assert_eq!(random.len(), 5);
}

#[tokio::test(flavor = "multi_thread")]
async fn control_offline_failing_endpoint_and_latency() {
    let server = FakeServer::start(FakeServerOptions {
        artists: 1,
        albums: 1,
        songs: 2,
        ..FakeServerOptions::default()
    })
    .await
    .expect("fakeserver starts");
    let client = subsonic_client(&server);

    let state = server
        .set_state(&StateUpdate {
            offline: Some(true),
            ..StateUpdate::default()
        })
        .await
        .expect("set offline");
    assert!(state.offline);

    let error = client.ping(None).await.expect_err("offline returns 503");
    assert_eq!(error.kind, ErrorKind::Http);
    assert_eq!(error.code, 503);

    server
        .set_state(&StateUpdate {
            offline: Some(false),
            failing_endpoint: Some("getAlbum".to_owned()),
            ..StateUpdate::default()
        })
        .await
        .expect("set failingEndpoint");

    client.ping(None).await.expect("ping recovers");
    let album_error = client.get_album("al0-0").await.expect_err("getAlbum fails");
    assert_eq!(album_error.kind, ErrorKind::Server);

    server
        .set_state(&StateUpdate {
            failing_endpoint: Some(String::new()),
            latency_ms: Some(150),
            ..StateUpdate::default()
        })
        .await
        .expect("set latencyMs");

    let timeout_error = client
        .ping(Some(Duration::from_millis(25)))
        .await
        .expect_err("short timeout expires");
    assert_eq!(timeout_error.kind, ErrorKind::Network);
    assert_eq!(timeout_error.code, network_code::TIMEOUT);

    server
        .set_state(&StateUpdate {
            latency_ms: Some(0),
            ..StateUpdate::default()
        })
        .await
        .expect("clear latencyMs");
    client
        .ping(None)
        .await
        .expect("ping succeeds without delay");
}

#[tokio::test(flavor = "multi_thread")]
async fn control_native_enabled_and_hits() {
    let server = FakeServer::start(FakeServerOptions {
        artists: 2,
        albums: 2,
        songs: 3,
        ..FakeServerOptions::default()
    })
    .await
    .expect("fakeserver starts");
    let native = native_client(&server);

    let page1 = native
        .list(&NativeListRequest {
            resource: "song".to_owned(),
            start: 0,
            end: 5,
            sort: "id".to_owned(),
            descending: false,
            filters: Vec::new(),
        })
        .await
        .expect("first native page succeeds");
    assert_eq!(page1.total_count, 12);
    assert_eq!(page1.items.len(), 5);
    assert!(native.is_logged_in());

    let page2 = native
        .list(&NativeListRequest {
            resource: "song".to_owned(),
            start: 5,
            end: 12,
            sort: "id".to_owned(),
            descending: false,
            filters: Vec::new(),
        })
        .await
        .expect("second native page succeeds");
    assert_eq!(page2.items.len(), 7);

    let state = server.state().await.expect("read state");
    assert_eq!(state.hits.get("/auth/login").copied(), Some(1));
    assert_eq!(state.hits.get("/api/song").copied(), Some(2));

    server.clear_hits().await.expect("clear hits");
    let cleared = server.state().await.expect("read cleared state");
    assert!(cleared.hits.is_empty());

    server
        .set_state(&StateUpdate {
            native_enabled: Some(false),
            ..StateUpdate::default()
        })
        .await
        .expect("disable native API");

    let disabled_client = native_client(&server);
    let login_error = disabled_client
        .login()
        .await
        .expect_err("disabled native API returns 404");
    assert_eq!(login_error.kind, ErrorKind::Http);
    assert_eq!(login_error.code, 404);

    server
        .set_state(&StateUpdate {
            native_enabled: Some(true),
            ..StateUpdate::default()
        })
        .await
        .expect("enable native API");
    disabled_client
        .login()
        .await
        .expect("native login succeeds again");
}

#[tokio::test(flavor = "multi_thread")]
async fn control_starred_rating_scrobble_and_play_queue() {
    let server = FakeServer::start(small_options())
        .await
        .expect("fakeserver starts");
    let client = subsonic_client(&server);
    client.detect_capabilities().await;

    let initial_starred = client.get_starred().await.expect("initial starred");
    assert_eq!(initial_starred.songs.len(), 1);
    assert_eq!(initial_starred.albums.len(), 1);

    client
        .set_starred(ItemKind::Song, "s0-0-1", true)
        .await
        .expect("star song");
    client
        .set_starred(ItemKind::Song, "s0-0-0", false)
        .await
        .expect("unstar song");
    client.set_rating("s0-0-1", 4).await.expect("rate song");
    client
        .scrobble("s0-0-1", 1_700_000_000_000, false)
        .await
        .expect("now playing scrobble");
    client
        .scrobble("s0-0-1", 1_700_000_010_000, true)
        .await
        .expect("submission scrobble");
    client
        .save_play_queue(&["s0-0-0", "s0-0-1"], 1, 12345)
        .await
        .expect("save play queue");

    let state = server.state().await.expect("read state");
    assert_eq!(state.starred_ids, vec!["al0-0", "s0-0-1"]);
    assert_eq!(state.ratings.get("s0-0-1").copied(), Some(4));
    assert_eq!(state.play_counts.get("s0-0-1").copied(), Some(1));
    assert_eq!(state.scrobbles.len(), 2);
    assert!(!state.scrobbles[0].submission);
    assert!(state.scrobbles[1].submission);
    assert_eq!(state.scrobbles[1].played_at_ms, 1_700_000_010_000);
    assert_eq!(
        state.annotation_calls,
        vec!["star s0-0-1", "unstar s0-0-0", "setRating s0-0-1 4"]
    );
    assert_eq!(state.play_queue.ids, vec!["s0-0-0", "s0-0-1"]);
    assert_eq!(state.play_queue.current, 1);
    assert_eq!(state.play_queue.position, 12345);
    assert_eq!(state.play_queue_saves, 1);

    let queue = client.get_play_queue().await.expect("read play queue");
    assert_eq!(queue.songs.len(), 2);
    assert_eq!(queue.current_index, 1);
    assert_eq!(queue.position_ms, 12345);

    server
        .set_state(&StateUpdate {
            empty_starred: Some(true),
            ..StateUpdate::default()
        })
        .await
        .expect("set emptyStarred");
    let empty = client.get_starred().await.expect("empty starred");
    assert!(empty.songs.is_empty());
    assert!(empty.albums.is_empty());
    assert!(empty.artists.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn control_playlists_album_song_count_and_removed_songs() {
    let server = FakeServer::start(FakeServerOptions {
        artists: 1,
        albums: 1,
        songs: 4,
        ..FakeServerOptions::default()
    })
    .await
    .expect("fakeserver starts");
    let client = subsonic_client(&server);

    server
        .set_playlist(&PlaylistInput {
            id: "shared-1".to_owned(),
            name: "Friend Mix".to_owned(),
            owner: Some("bob".to_owned()),
            is_public: true,
            song_ids: vec!["s0-0-2".to_owned()],
        })
        .await
        .expect("add playlist");

    let shared = client
        .get_playlist("shared-1")
        .await
        .expect("read shared playlist");
    assert_eq!(shared.playlist.owner, "bob");
    assert!(shared.playlist.is_public);
    assert_eq!(shared.songs.len(), 1);

    let created = client
        .create_playlist("Road Trip", &["s0-0-0", "s0-0-1"])
        .await
        .expect("create playlist");
    assert_eq!(created.songs.len(), 2);
    client
        .update_playlist(
            &created.playlist.id,
            Some("Road Trip 2"),
            Some(true),
            &["s0-0-2"],
            &[0],
        )
        .await
        .expect("update playlist");
    let updated = client
        .get_playlist(&created.playlist.id)
        .await
        .expect("read updated playlist");
    assert_eq!(updated.playlist.name, "Road Trip 2");
    assert_eq!(updated.songs.len(), 2);

    client
        .delete_playlist(&created.playlist.id)
        .await
        .expect("delete playlist");
    server
        .remove_playlist("shared-1")
        .await
        .expect("remove playlist through control");
    let missing_playlist = client
        .get_playlist("shared-1")
        .await
        .expect_err("removed playlist returns 70");
    assert_eq!(missing_playlist.kind, ErrorKind::Server);
    assert_eq!(missing_playlist.code, 70);

    server
        .set_album_song_count(0, 0, 2)
        .await
        .expect("shrink album");
    let shrunk = client.get_album("al0-0").await.expect("get shrunk album");
    assert_eq!(shrunk.songs.len(), 2);

    server
        .set_state(&StateUpdate {
            removed_songs: Some(vec!["s0-0-0".to_owned()]),
            last_scan: Some("2026-11-20T00:00:00Z".to_owned()),
            ..StateUpdate::default()
        })
        .await
        .expect("remove song and update lastScan");

    let missing_song = client
        .get_song("s0-0-0")
        .await
        .expect_err("removed song returns 70");
    assert_eq!(missing_song.code, 70);

    let remaining = client.get_album("al0-0").await.expect("get remaining song");
    assert_eq!(remaining.songs.len(), 1);
    assert_eq!(remaining.songs[0].id, "s0-0-1");
    assert_eq!(
        client
            .get_scan_status()
            .await
            .expect("scan status")
            .last_scan,
        "2026-11-20T00:00:00Z"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn control_lists_artist_info_and_lyrics() {
    let server = FakeServer::start(FakeServerOptions {
        artists: 3,
        albums: 1,
        songs: 2,
        ..FakeServerOptions::default()
    })
    .await
    .expect("fakeserver starts");
    let client = subsonic_client(&server);

    assert!(
        client
            .get_album_list("recent", 10, 0)
            .await
            .expect("empty recent")
            .is_empty()
    );
    assert!(
        client
            .get_similar_songs("s0-0-0", 5)
            .await
            .expect("empty similar")
            .is_empty()
    );

    server
        .set_state(&StateUpdate {
            recent_album_ids: Some(vec!["al1-0".to_owned()]),
            frequent_album_ids: Some(vec!["al2-0".to_owned()]),
            similar_songs_available: Some(true),
            artist_info_available: Some(false),
            ..StateUpdate::default()
        })
        .await
        .expect("configure discovery lists");

    let recent = client
        .get_album_list("recent", 10, 0)
        .await
        .expect("recent albums");
    assert_eq!(recent.len(), 1);
    assert_eq!(recent[0].id, "al1-0");

    let frequent = client
        .get_album_list("frequent", 10, 0)
        .await
        .expect("frequent albums");
    assert_eq!(frequent.len(), 1);
    assert_eq!(frequent[0].id, "al2-0");

    let similar = client
        .get_similar_songs("s0-0-0", 3)
        .await
        .expect("similar songs");
    assert_eq!(similar.len(), 3);

    let no_info = client
        .get_artist_info("ar0", 2)
        .await
        .expect("empty artist info");
    assert!(no_info.biography.is_empty());

    server
        .set_state(&StateUpdate {
            artist_info_available: Some(true),
            ..StateUpdate::default()
        })
        .await
        .expect("enable artist info");
    let info = client
        .get_artist_info("ar0", 2)
        .await
        .expect("artist info available");
    assert!(!info.biography.is_empty());
    assert_eq!(info.similar_artists.len(), 2);

    server
        .set_lyrics(&LyricsInput {
            song_id: "s0-0-0".to_owned(),
            synced: true,
            offset_ms: 150,
            kind: "main".to_owned(),
            lines: vec![LyricsLineInput {
                start_ms: 1000,
                text: "Hello world".to_owned(),
            }],
            cue_lines: vec![LyricsCueLineInput {
                start_ms: 1000,
                end_ms: 2000,
                cues: vec![
                    LyricsCueInput {
                        start_ms: 1000,
                        end_ms: 1500,
                        text: "Hello".to_owned(),
                    },
                    LyricsCueInput {
                        start_ms: 1500,
                        end_ms: 2000,
                        text: " world".to_owned(),
                    },
                ],
            }],
            extra: false,
        })
        .await
        .expect("set lyrics");

    let lyrics = client
        .get_lyrics_by_song_id("s0-0-0")
        .await
        .expect("getLyricsBySongId");
    assert_eq!(lyrics.len(), 1);
    assert!(lyrics[0].synced);
    assert_eq!(lyrics[0].offset_ms, 150);
    assert_eq!(lyrics[0].lines[0].text, "Hello world");
    assert_eq!(lyrics[0].lines[0].cues.len(), 2);

    let plain = client
        .get_lyrics("Artist 0000", "Song 0000-0-00")
        .await
        .expect("getLyrics");
    assert_eq!(plain, "Hello world");

    server
        .set_state(&StateUpdate {
            song_lyrics_extension: Some(false),
            ..StateUpdate::default()
        })
        .await
        .expect("disable songLyrics extension");

    let lyrics_error = client
        .get_lyrics_by_song_id("s0-0-0")
        .await
        .expect_err("disabled songLyrics returns 70");
    assert_eq!(lyrics_error.code, 70);
    client.detect_capabilities().await;
    assert!(!client.capabilities().song_lyrics);
}

#[tokio::test(flavor = "multi_thread")]
async fn drop_stops_the_fakeserver_process() {
    let server = FakeServer::start(FakeServerOptions {
        artists: 1,
        albums: 1,
        songs: 1,
        ..FakeServerOptions::default()
    })
    .await
    .expect("fakeserver starts");
    let client = subsonic_client(&server);
    client
        .ping(None)
        .await
        .expect("ping succeeds while running");

    drop(server);

    let mut refused = false;
    for _ in 0..20 {
        match client.ping(None).await {
            Err(error) if error.kind == ErrorKind::Network => {
                refused = true;
                break;
            }
            _ => tokio::time::sleep(Duration::from_millis(25)).await,
        }
    }
    assert!(refused, "server port closes after FakeServer drop");
}
