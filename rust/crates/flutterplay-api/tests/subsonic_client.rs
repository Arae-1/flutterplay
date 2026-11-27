// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of tst_subsonicclient.cpp. The mock server is the Rust port of the C++ mock server (tests/common).

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{MockRequest, MockResponse, MockServer, PASSWORD, USER, api_transport, profile_for};
use flutterplay_api::SubsonicClient;
use flutterplay_api::query::parse_query;
use flutterplay_api::subsonic_auth::make_token;
use flutterplay_types::{ApiError, ErrorKind, ItemKind, LyricCue, network_code};
use url::Url;

fn json(body: impl Into<Vec<u8>>) -> MockResponse {
    MockResponse::json(body)
}

/// The answer "ok" with the given content (or the content `"type":"mock"`).
fn ok_body(inner: &str) -> String {
    let inner = if inner.is_empty() {
        r#""type":"mock""#
    } else {
        inner
    };
    format!(r#"{{"subsonic-response":{{"status":"ok","version":"1.16.1",{inner}}}}}"#)
}

fn failed_body(code: i32, message: &str) -> String {
    format!(
        r#"{{"subsonic-response":{{"status":"failed","version":"1.16.1","error":{{"code":{code},"message":"{message}"}}}}}}"#
    )
}

/// Check the token authentication like a server does.
fn authenticated(request: &MockRequest) -> bool {
    let salt = request.query_value("s");
    request.query_value("u") == USER
        && !salt.is_empty()
        && request.query_value("t") == make_token(PASSWORD, &salt)
}

fn client_for(url: &str) -> SubsonicClient {
    SubsonicClient::new(profile_for(url), PASSWORD, api_transport())
}

fn query_of(url: &Url) -> Vec<(String, String)> {
    parse_query(url.query().unwrap_or_default())
}

fn value_of(query: &[(String, String)], key: &str) -> Option<String> {
    query.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
}

/// The endpoint of a request: the last part of the path.
fn endpoint(request: &MockRequest) -> &str {
    request.path.rsplit('/').next().unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread")]
async fn request_url_carries_token_authentication() {
    let client = client_for("http://host:4533");
    let url = client.request_url("ping", &Default::default()).unwrap();
    assert_eq!(url.path(), "/rest/ping");

    let query = query_of(&url);
    assert_eq!(value_of(&query, "u").as_deref(), Some(USER));
    assert_eq!(value_of(&query, "v").as_deref(), Some("1.16.1"));
    assert_eq!(value_of(&query, "c").as_deref(), Some("flutterplay"));
    assert_eq!(value_of(&query, "f").as_deref(), Some("json"));
    let salt = value_of(&query, "s").unwrap();
    assert_eq!(value_of(&query, "t").unwrap(), make_token(PASSWORD, &salt));
    assert!(!url.as_str().contains(PASSWORD));
    assert!(value_of(&query, "p").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn every_request_uses_a_new_salt() {
    let client = client_for("http://host");
    let salt = |client: &SubsonicClient| {
        value_of(
            &query_of(&client.request_url("ping", &Default::default()).unwrap()),
            "s",
        )
    };
    assert_ne!(salt(&client), salt(&client));
}

#[tokio::test(flavor = "multi_thread")]
async fn base_path_of_the_server_is_kept() {
    let client = client_for("https://host/navidrome/");
    assert_eq!(
        client
            .request_url("ping", &Default::default())
            .unwrap()
            .path(),
        "/navidrome/rest/ping"
    );
    assert_eq!(
        client.cover_art_url("al-1", 256).unwrap().path(),
        "/navidrome/rest/getCoverArt"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cover_art_url_has_id_and_size() {
    let client = client_for("http://host");
    let query = query_of(&client.cover_art_url("al-1", 256).unwrap());
    assert_eq!(value_of(&query, "id").as_deref(), Some("al-1"));
    assert_eq!(value_of(&query, "size").as_deref(), Some("256"));
    assert!(value_of(&query_of(&client.cover_art_url("al-1", 0).unwrap()), "size").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn ping_over_plain_http() {
    let server = MockServer::start().await;
    server.set_handler(|request| {
        if authenticated(request) {
            json(ok_body(
                r#""type":"navidrome","serverVersion":"0.64.2","openSubsonic":true"#,
            ))
        } else {
            json(failed_body(40, "Wrong"))
        }
    });

    let client = client_for(&server.url());
    let info = client.ping(None).await.unwrap();
    assert_eq!(info.server_type, "navidrome");
    assert!(info.open_subsonic);
    assert_eq!(server.requests().len(), 1);
    assert_eq!(server.requests()[0].path, "/rest/ping");
}

#[tokio::test(flavor = "multi_thread")]
async fn wrong_password_is_an_auth_error() {
    let server = MockServer::start().await;
    server.set_handler(|request| {
        if authenticated(request) {
            json(ok_body(""))
        } else {
            json(failed_body(40, "Wrong username or password"))
        }
    });

    let client = SubsonicClient::new(profile_for(&server.url()), "wrong", api_transport());
    let error = client.ping(None).await.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Auth);
    assert_eq!(error.code, 40);
    assert_eq!(error.detail, "Wrong username or password");
}

#[tokio::test(flavor = "multi_thread")]
async fn http_status_errors() {
    // The rows of httpStatusErrors_data(): name, status, kind.
    let rows = [
        ("unauthorized", 401, ErrorKind::Auth),
        ("forbidden", 403, ErrorKind::Auth),
        ("not found", 404, ErrorKind::Http),
        ("server error", 500, ErrorKind::Http),
    ];
    for (name, status, kind) in rows {
        let server = MockServer::start().await;
        server.set_handler(move |_| MockResponse::status(status));

        let client = client_for(&server.url());
        let error = client.ping(None).await.unwrap_err();
        assert_eq!(error.kind, kind, "{name}");
        assert_eq!(error.code, i32::from(status), "{name}");
    }
}

/// The text of an error in every form that a program writes: no secret is in it.
fn assert_no_secrets(error: &ApiError, secrets: &[String]) {
    assert!(!error.detail.is_empty());
    let texts = [
        error.detail.clone(),
        format!("{error}"),
        format!("{error:?}"),
    ];
    for text in &texts {
        for secret in secrets {
            assert!(!secret.is_empty());
            assert!(!text.contains(secret.as_str()), "{text}");
        }
        assert!(!text.contains(PASSWORD), "{text}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn errors_hold_no_secrets() {
    // The rows of errorsAndLogsHoldNoSecrets_data(): name, status (0 is a refused connection).
    // The C++ test also reads the Qt log. The Rust crate writes no log, so there is no log text to check.
    for (name, status) in [
        ("unauthorized", 401u16),
        ("not found", 404),
        ("server error", 500),
        ("refused connection", 0),
    ] {
        let server = MockServer::start().await;
        server.set_handler(move |_| MockResponse::status(if status == 0 { 200 } else { status }));
        let client = client_for(&server.url());
        if status == 0 {
            server.stop();
        }
        let error = client.ping(None).await.expect_err(name);
        let secrets = if status == 0 {
            let query = query_of(&client.request_url("ping", &Default::default()).unwrap());
            vec![
                value_of(&query, "t").unwrap(),
                value_of(&query, "s").unwrap(),
            ]
        } else {
            let request = server.requests().into_iter().next().unwrap();
            vec![request.query_value("t"), request.query_value("s")]
        };
        assert_no_secrets(&error, &secrets);
        let debug = format!("{client:?}");
        assert!(!debug.contains(PASSWORD), "{debug}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn answer_that_is_not_json_is_a_parse_error() {
    let server = MockServer::start().await;
    server.set_handler(|_| json("<html>login page</html>"));

    let error = client_for(&server.url()).ping(None).await.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Parse);
}

#[tokio::test(flavor = "multi_thread")]
async fn refused_connection_is_a_network_error() {
    let url = {
        let server = MockServer::start().await;
        server.url() // The server stops when it goes out of scope. The port is then closed.
    };
    // The task of the server needs a moment to end after the drop.
    tokio::time::sleep(Duration::from_millis(50)).await;
    let error = client_for(&url).ping(None).await.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Network);
}

#[tokio::test(flavor = "multi_thread")]
async fn untrusted_certificate_is_a_tls_error() {
    let server = MockServer::start_tls().await;
    server.set_handler(|_| json(ok_body("")));

    let client = client_for(&server.url());
    let error = tokio::time::timeout(Duration::from_secs(10), client.ping(None))
        .await
        .expect("the answer comes in time")
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Certificate, "{error}");
    // The detail is the reason of the first certificate error, not the text of the failed handshake.
    let detail = error.detail.to_lowercase();
    assert!(
        detail.contains("self-signed")
            || detail.contains("not trusted")
            || detail.contains("untrusted"),
        "{detail}"
    );
    assert!(
        server.requests().is_empty(),
        "No request may reach the server when the certificate is not trusted."
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn https_to_a_plain_server_is_not_tls() {
    let server = MockServer::start().await;
    let url = server.url().replacen("http://", "https://", 1);

    let client = client_for(&url);
    let error = tokio::time::timeout(Duration::from_secs(10), client.ping(None))
        .await
        .expect("the answer comes in time")
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::NotTls, "{error}");
    assert!(
        server.requests().is_empty(),
        "No request may reach the server without a handshake."
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plain_request_on_a_tls_port_is_detected() {
    let server = MockServer::start().await;
    server.set_handler(|_| MockResponse {
        status: 400,
        content_type: "text/plain".to_owned(),
        body: b"Client sent an HTTP request to an HTTPS server.\n".to_vec(),
        ..MockResponse::default()
    });

    let error = client_for(&server.url()).ping(None).await.unwrap_err();
    assert_eq!(error.kind, ErrorKind::NeedsTls);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_ordinary_bad_request_is_an_http_error() {
    let server = MockServer::start().await;
    server.set_handler(|_| MockResponse {
        status: 400,
        body: b"Missing parameter".to_vec(),
        ..MockResponse::default()
    });

    let error = client_for(&server.url()).ping(None).await.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Http);
}

#[tokio::test(flavor = "multi_thread")]
async fn album_list_sends_type_size_and_offset() {
    let server = MockServer::start().await;
    server.set_handler(|request| {
        let offset: i32 = request.query_value("offset").parse().unwrap_or(0);
        let albums = if offset == 0 {
            r#"{"id":"a1","name":"One"},{"id":"a2","name":"Two"}"#
        } else {
            r#"{"id":"a3","name":"Three"}"#
        };
        json(ok_body(&format!(r#""albumList2":{{"album":[{albums}]}}"#)))
    });

    let client = client_for(&server.url());
    let first = client
        .get_album_list("alphabeticalByName", 2, 0)
        .await
        .unwrap();
    assert_eq!(first.len(), 2);

    let second = client
        .get_album_list("alphabeticalByName", 2, 2)
        .await
        .unwrap();
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].id, "a3");

    let request = server.requests().last().cloned().unwrap();
    assert_eq!(request.path, "/rest/getAlbumList2");
    assert_eq!(request.query_value("type"), "alphabeticalByName");
    assert_eq!(request.query_value("size"), "2");
    assert_eq!(request.query_value("offset"), "2");
}

#[tokio::test(flavor = "multi_thread")]
async fn album_and_playlist_requests_carry_the_id() {
    let server = MockServer::start().await;
    server.set_handler(|request| {
        if request.path.ends_with("getAlbum") {
            return json(ok_body(
                r#""album":{"id":"a1","name":"One","song":[{"id":"s1"}]}"#,
            ));
        }
        json(ok_body(
            r#""playlist":{"id":"p1","name":"Mix","entry":[{"id":"s1"},{"id":"s2"}]}"#,
        ))
    });

    let client = client_for(&server.url());
    let (album, playlist) = tokio::join!(client.get_album("a1"), client.get_playlist("p1"));
    assert_eq!(album.unwrap().songs.len(), 1);
    assert_eq!(playlist.unwrap().songs.len(), 2);
    for request in server.requests() {
        assert!(request.has_query_item("id"));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn playlist_mutation_calls_send_their_arguments() {
    let server = MockServer::start().await;
    server.set_handler(|request| {
        if request.path.ends_with("createPlaylist") {
            return json(ok_body(
                r#""playlist":{"id":"p9","name":"Road","entry":[{"id":"s1"},{"id":"s2"}]}"#,
            ));
        }
        json(ok_body(""))
    });

    let client = client_for(&server.url());

    let created = client.create_playlist("Road", &["s1", "s2"]).await.unwrap();
    assert_eq!(created.playlist.id, "p9");
    assert_eq!(created.songs.len(), 2);
    let create_request = server.requests().last().cloned().unwrap();
    assert_eq!(create_request.path, "/rest/createPlaylist");
    assert_eq!(create_request.query_value("name"), "Road");
    assert_eq!(create_request.query_values("songId"), ["s1", "s2"]);

    client.replace_playlist_songs("p9", &["s2"]).await.unwrap();
    let replace_request = server.requests().last().cloned().unwrap();
    assert_eq!(replace_request.path, "/rest/createPlaylist");
    assert_eq!(replace_request.query_value("playlistId"), "p9");
    assert_eq!(replace_request.query_values("songId"), ["s2"]);

    client
        .update_playlist("p9", Some("Renamed"), Some(true), &["s3", "s4"], &[0, 2])
        .await
        .unwrap();
    let update_request = server.requests().last().cloned().unwrap();
    assert_eq!(update_request.path, "/rest/updatePlaylist");
    assert_eq!(update_request.query_value("playlistId"), "p9");
    assert_eq!(update_request.query_value("name"), "Renamed");
    assert_eq!(update_request.query_value("public"), "true");
    assert_eq!(update_request.query_values("songIdToAdd"), ["s3", "s4"]);
    assert_eq!(update_request.query_values("songIndexToRemove"), ["0", "2"]);

    client
        .update_playlist("p9", None, None, &[] as &[&str], &[])
        .await
        .unwrap();
    let partial_request = server.requests().last().cloned().unwrap();
    assert!(!partial_request.has_query_item("name"));
    assert!(!partial_request.has_query_item("public"));

    client.delete_playlist("p9").await.unwrap();
    let delete_request = server.requests().last().cloned().unwrap();
    assert_eq!(delete_request.path, "/rest/deletePlaylist");
    assert_eq!(delete_request.query_value("id"), "p9");
}

#[tokio::test(flavor = "multi_thread")]
async fn simple_lists_parse() {
    let server = MockServer::start().await;
    server.set_handler(|request| match endpoint(request) {
        "getArtists" => json(ok_body(
            r#""artists":{"index":[{"name":"A","artist":[{"id":"ar1","name":"Aha"}]}]}"#,
        )),
        "getGenres" => json(ok_body(
            r#""genres":{"genre":[{"value":"Pop","songCount":1,"albumCount":1}]}"#,
        )),
        "getPlaylists" => json(ok_body(
            r#""playlists":{"playlist":[{"id":"p1","name":"Mix"}]}"#,
        )),
        "getStarred2" => json(ok_body(r#""starred2":{"song":[{"id":"s1"}]}"#)),
        _ => json(ok_body(
            r#""scanStatus":{"scanning":false,"count":3,"lastScan":"2026-11-01T00:00:00Z"}"#,
        )),
    });

    let client = client_for(&server.url());
    let (artists, genres, playlists, starred, scan) = tokio::join!(
        client.get_artists(),
        client.get_genres(),
        client.get_playlists(),
        client.get_starred(),
        client.get_scan_status()
    );
    assert_eq!(artists.unwrap()[0].name, "Aha");
    assert_eq!(genres.unwrap()[0].name, "Pop");
    assert_eq!(playlists.unwrap()[0].id, "p1");
    assert_eq!(starred.unwrap().songs.len(), 1);
    assert_eq!(scan.unwrap().last_scan, "2026-11-01T00:00:00Z");
}

/// The requests of a server as "endpoint?query" texts, with the query decoded.
fn request_texts(server: &MockServer) -> Vec<String> {
    server
        .requests()
        .iter()
        .map(|request| {
            let pairs: Vec<String> = request
                .query
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect();
            format!("{}?{}", endpoint(request), pairs.join("&"))
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn similar_and_random_songs_send_their_arguments() {
    let server = MockServer::start().await;
    server.set_handler(|request| {
        if request.path.ends_with("getSimilarSongs2") {
            return json(ok_body(r#""similarSongs2":{}"#));
        }
        json(ok_body(
            r#""randomSongs":{"song":[{"id":"s1"},{"id":"s2"}]}"#,
        ))
    });
    let client = client_for(&server.url());
    // The calls go out in the order of the calls, one after the other.
    let similar = client.get_similar_songs("ar7", 30).await.unwrap();
    let random = client.get_random_songs(100_000).await.unwrap();
    assert!(similar.is_empty());
    assert_eq!(random.len(), 2);
    let requests = request_texts(&server);
    assert!(requests[0].starts_with("getSimilarSongs2?"));
    assert!(requests[0].contains("id=ar7"));
    assert!(requests[0].contains("count=30"));
    // The size is limited to the maximum of the API.
    assert!(requests[1].contains("size=500"));
}

#[tokio::test(flavor = "multi_thread")]
async fn get_artist_info_sends_the_id_and_the_count() {
    let server = MockServer::start().await;
    server.set_handler(|_| json(ok_body(r#""artistInfo2":{"biography":"Text <b>bold</b>","similarArtist":[{"id":"ar2","name":"Two"}]}"#)));
    let client = client_for(&server.url());
    let info = client.get_artist_info("ar7", 12).await.unwrap();
    assert_eq!(info.biography, "Text bold");
    assert_eq!(info.similar_artists.len(), 1);
    let requests = request_texts(&server);
    assert_eq!(requests.len(), 1);
    assert!(requests[0].starts_with("getArtistInfo2?"));
    assert!(requests[0].contains("id=ar7"));
    assert!(requests[0].contains("count=12"));
    // No parameter asks for artists that the library does not have.
    assert!(!requests[0].contains("includeNotPresent"));
}

#[tokio::test(flavor = "multi_thread")]
async fn get_song_sends_the_id() {
    let server = MockServer::start().await;
    server.set_handler(|_| json(ok_body(r#""song":{"id":"s9","title":"Title"}"#)));
    let client = client_for(&server.url());
    let song = client.get_song("s9").await.unwrap();
    assert_eq!(song.title, "Title");
    let requests = request_texts(&server);
    assert!(requests[0].starts_with("getSong?"));
    assert!(requests[0].contains("id=s9"));
}

#[tokio::test(flavor = "multi_thread")]
async fn search_sends_the_query_and_the_counts() {
    let server = MockServer::start().await;
    server.set_handler(|_| json(ok_body(r#""searchResult3":{"artist":[{"id":"ar1","name":"Aha"}],"song":[{"id":"s1"},{"id":"s2"}]}"#)));

    let client = client_for(&server.url());
    let found = client.search("a b&c", 7).await.unwrap();
    assert_eq!(found.artists.len(), 1);
    assert_eq!(found.albums.len(), 0);
    assert_eq!(found.songs.len(), 2);

    let request = server.requests().last().cloned().unwrap();
    assert_eq!(endpoint(&request), "search3");
    assert_eq!(request.query_value("query"), "a b&c");
    assert_eq!(request.query_value("artistCount"), "7");
    assert_eq!(request.query_value("albumCount"), "7");
    assert_eq!(request.query_value("songCount"), "7");
}

#[tokio::test(flavor = "multi_thread")]
async fn stream_url_asks_for_the_original_file() {
    let client = client_for("http://host/nd");
    let url = client.stream_url("s1", 0, 0, "").unwrap();
    assert_eq!(url.path(), "/nd/rest/stream");
    let query = query_of(&url);
    assert_eq!(value_of(&query, "id").as_deref(), Some("s1"));
    assert_eq!(value_of(&query, "format").as_deref(), Some("raw"));
    assert!(value_of(&query, "maxBitRate").is_none());
    let salt = value_of(&query, "s").unwrap();
    assert_eq!(value_of(&query, "t").unwrap(), make_token(PASSWORD, &salt));
    assert!(!url.as_str().contains(PASSWORD));
}

#[tokio::test(flavor = "multi_thread")]
async fn stream_url_with_a_limit_allows_transcoding() {
    let client = client_for("http://host");
    let query = query_of(&client.stream_url("s1", 192, 0, "").unwrap());
    assert_eq!(value_of(&query, "maxBitRate").as_deref(), Some("192"));
    assert!(value_of(&query, "format").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn stream_url_with_a_format_transcodes_to_that_format() {
    let client = client_for("http://host");
    let query = query_of(&client.stream_url("s1", 128, 0, "opus").unwrap());
    assert_eq!(value_of(&query, "maxBitRate").as_deref(), Some("128"));
    assert_eq!(value_of(&query, "format").as_deref(), Some("opus"));
    assert!(value_of(&query, "estimateContentLength").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn stream_url_with_an_offset_starts_later_in_the_song() {
    let client = client_for("http://host");
    let query = query_of(&client.stream_url("s1", 192, 75, "").unwrap());
    assert_eq!(value_of(&query, "maxBitRate").as_deref(), Some("192"));
    assert_eq!(value_of(&query, "timeOffset").as_deref(), Some("75"));
    assert!(
        value_of(
            &query_of(&client.stream_url("s1", 192, 0, "").unwrap()),
            "timeOffset"
        )
        .is_none()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn detects_capabilities() {
    let server = MockServer::start().await;
    server.set_handler(|_| {
        json(ok_body(
            r#""openSubsonicExtensions":[{"name":"indexBasedQueue","versions":[1]},{"name":"formPost","versions":[1]},{"name":"transcodeOffset","versions":[1]}]"#,
        ))
    });
    let client = client_for(&server.url());
    assert!(!client.capabilities().index_based_queue);
    assert!(!client.capabilities().transcode_offset);
    client.detect_capabilities().await;
    assert!(client.capabilities().index_based_queue);
    assert!(client.capabilities().form_post);
    assert!(client.capabilities().transcode_offset);
    assert!(client.capabilities_detected());
}

#[tokio::test(flavor = "multi_thread")]
async fn failed_capability_read_gives_plain_capabilities() {
    let server = MockServer::start().await;
    server.set_handler(|_| json(failed_body(70, "The endpoint is not known")));
    let client = client_for(&server.url());
    client.detect_capabilities().await;
    assert!(!client.capabilities().index_based_queue);
    assert!(!client.capabilities().form_post);
    assert!(client.capabilities_detected());
}

#[tokio::test(flavor = "multi_thread")]
async fn save_play_queue_with_song_ids() {
    let server = MockServer::start().await;
    server.set_handler(|_| json(ok_body("")));
    let client = client_for(&server.url());
    client
        .save_play_queue(&["a", "b", "a"], 2, 4500)
        .await
        .unwrap();

    let request = server.requests().into_iter().next().unwrap();
    assert_eq!(request.method, "GET");
    assert_eq!(request.path, "/rest/savePlayQueue");
    assert_eq!(request.query_values("id"), ["a", "b", "a"]);
    // The older call knows the current song only by its id.
    assert_eq!(request.query_value("current"), "a");
    assert_eq!(request.query_value("position"), "4500");
    assert!(!request.has_query_item("currentIndex"));
}

#[tokio::test(flavor = "multi_thread")]
async fn save_play_queue_by_index_with_form_body() {
    let server = MockServer::start().await;
    server.set_handler(|request| {
        json(if request.path == "/rest/getOpenSubsonicExtensions" {
            ok_body(r#""openSubsonicExtensions":[{"name":"indexBasedQueue","versions":[1]},{"name":"formPost","versions":[1]}]"#)
        } else {
            ok_body("")
        })
    });
    let client = client_for(&server.url());
    client.detect_capabilities().await;

    client
        .save_play_queue(&["a", "b", "a"], 2, 4500)
        .await
        .unwrap();

    let request = server.requests().last().cloned().unwrap();
    assert_eq!(request.method, "POST");
    assert_eq!(request.path, "/rest/savePlayQueueByIndex");
    assert_eq!(
        request.header("content-type"),
        "application/x-www-form-urlencoded"
    );
    // The login token is in the body and not in the address.
    assert!(request.query.is_empty());
    assert_eq!(request.body_values("id").len(), 3);
    assert_eq!(request.body_value("currentIndex"), "2");
    assert!(!request.has_body_item("current"));
    assert_eq!(request.body_value("u"), USER);
    assert!(!request.body_value("t").is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn saving_an_empty_queue_sends_no_current_song() {
    let server = MockServer::start().await;
    server.set_handler(|_| json(ok_body("")));
    let client = client_for(&server.url());
    client.save_play_queue(&[] as &[&str], -1, 0).await.unwrap();
    let request = server.requests().into_iter().next().unwrap();
    assert!(!request.has_query_item("id"));
    assert!(!request.has_query_item("current"));
    assert!(!request.has_query_item("position"));
}

#[tokio::test(flavor = "multi_thread")]
async fn save_play_queue_reports_an_error() {
    let server = MockServer::start().await;
    server.set_handler(|_| json(failed_body(0, "A generic error")));
    let client = client_for(&server.url());
    let error = client.save_play_queue(&["a"], 0, 0).await.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Server);
}

#[tokio::test(flavor = "multi_thread")]
async fn scrobble_sends_the_song_the_time_and_the_kind() {
    let server = MockServer::start().await;
    server.set_handler(|_| json(ok_body("")));
    let client = client_for(&server.url());
    client
        .scrobble("s1", 1_700_000_000_123, false)
        .await
        .unwrap();
    client
        .scrobble("s1", 1_700_000_000_123, true)
        .await
        .unwrap();

    let requests = server.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].path, "/rest/scrobble");
    assert_eq!(requests[0].query_value("id"), "s1");
    assert_eq!(requests[0].query_value("time"), "1700000000123");
    assert_eq!(requests[0].query_value("submission"), "false");
    assert_eq!(requests[1].query_value("submission"), "true");
}

#[tokio::test(flavor = "multi_thread")]
async fn scrobble_reports_an_error() {
    let server = MockServer::start().await;
    server.set_handler(|_| json(failed_body(70, "Data not found")));
    let client = client_for(&server.url());
    let error = client.scrobble("gone", 1, true).await.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Server);
    assert_eq!(error.code, 70);
}

#[tokio::test(flavor = "multi_thread")]
async fn star_uses_the_argument_of_the_kind() {
    // The rows of starUsesTheArgumentOfTheKind_data(): name, kind, starred, endpoint, argument.
    let rows = [
        ("star song", ItemKind::Song, true, "/rest/star", "id"),
        ("unstar song", ItemKind::Song, false, "/rest/unstar", "id"),
        ("star album", ItemKind::Album, true, "/rest/star", "albumId"),
        (
            "unstar album",
            ItemKind::Album,
            false,
            "/rest/unstar",
            "albumId",
        ),
        (
            "star artist",
            ItemKind::Artist,
            true,
            "/rest/star",
            "artistId",
        ),
        (
            "unstar artist",
            ItemKind::Artist,
            false,
            "/rest/unstar",
            "artistId",
        ),
    ];
    for (name, kind, starred, endpoint, argument) in rows {
        let server = MockServer::start().await;
        server.set_handler(|_| json(ok_body("")));
        let client = client_for(&server.url());
        client.set_starred(kind, "x1", starred).await.expect(name);
        let request = server.requests().into_iter().next().unwrap();
        assert_eq!(request.path, endpoint, "{name}");
        assert_eq!(request.query_value(argument), "x1", "{name}");
        // Only the argument of the kind is there.
        for other in ["id", "albumId", "artistId"] {
            assert_eq!(
                request.has_query_item(other),
                other == argument,
                "{name}: {other}"
            );
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn set_rating_sends_the_rating_and_limits_it() {
    let server = MockServer::start().await;
    server.set_handler(|_| json(ok_body("")));
    let client = client_for(&server.url());
    for rating in [4, 0, 9] {
        client.set_rating("s7", rating).await.unwrap();
    }
    let requests = server.requests();
    assert_eq!(requests.len(), 3);
    assert_eq!(requests[0].path, "/rest/setRating");
    assert_eq!(requests[0].query_value("id"), "s7");
    assert_eq!(requests[0].query_value("rating"), "4");
    assert_eq!(requests[1].query_value("rating"), "0");
    assert_eq!(requests[2].query_value("rating"), "5");
}

#[tokio::test(flavor = "multi_thread")]
async fn annotation_calls_use_a_post_body_when_the_server_has_form_post() {
    let server = MockServer::start().await;
    server.set_handler(|request| {
        json(if request.path == "/rest/getOpenSubsonicExtensions" {
            ok_body(r#""openSubsonicExtensions":[{"name":"formPost","versions":[1]}]"#)
        } else {
            ok_body("")
        })
    });
    let client = client_for(&server.url());
    client.detect_capabilities().await;

    client.scrobble("s1", 5, true).await.unwrap();
    let request = server.requests().last().cloned().unwrap();
    assert_eq!(request.method, "POST");
    assert!(request.query.is_empty());
    assert_eq!(request.body_value("id"), "s1");
    assert_eq!(request.body_value("time"), "5");
}

#[tokio::test(flavor = "multi_thread")]
async fn get_play_queue_uses_the_endpoint_of_the_server() {
    let server = MockServer::start().await;
    server.set_handler(|request| {
        if request.path == "/rest/getOpenSubsonicExtensions" {
            return json(ok_body(r#""openSubsonicExtensions":[{"name":"indexBasedQueue","versions":[1]}]"#));
        }
        if request.path == "/rest/getPlayQueueByIndex" {
            return json(ok_body(r#""playQueueByIndex":{"currentIndex":1,"position":7,"entry":[{"id":"a"},{"id":"b"}]}"#));
        }
        json(ok_body(r#""playQueue":{"current":"a","position":9,"entry":[{"id":"a"}]}"#))
    });
    let client = client_for(&server.url());

    let classic = client.get_play_queue().await.unwrap();
    assert_eq!(server.requests().last().unwrap().path, "/rest/getPlayQueue");
    assert_eq!(classic.position_ms, 9);

    client.detect_capabilities().await;
    let by_index = client.get_play_queue().await.unwrap();
    assert_eq!(
        server.requests().last().unwrap().path,
        "/rest/getPlayQueueByIndex"
    );
    assert_eq!(by_index.current_index, 1);
    assert_eq!(by_index.songs.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn bookmarks_endpoints_send_arguments_and_parse_reply() {
    let server = MockServer::start().await;
    server.set_handler(|request| {
        if request.path == "/rest/getOpenSubsonicExtensions" {
            return json(ok_body(r#""openSubsonicExtensions":[{"name":"formPost","versions":[1]}]"#));
        }
        if request.path == "/rest/getBookmarks" {
            return json(ok_body(r#""bookmarks":{"bookmark":[{"position":15000,"username":"ann","comment":"Solo","entry":{"id":"s1","title":"One"}}]}"#));
        }
        json(ok_body(""))
    });

    let client = client_for(&server.url());

    let list = client.get_bookmarks().await.unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].entry.id, "s1");
    assert_eq!(list[0].position_ms, 15_000);
    assert_eq!(list[0].comment, "Solo");

    client
        .create_bookmark("s1", 15_000, "My note")
        .await
        .unwrap();
    let create_request = server.requests().last().cloned().unwrap();
    assert_eq!(create_request.method, "GET");
    assert_eq!(create_request.path, "/rest/createBookmark");
    assert_eq!(create_request.query_value("id"), "s1");
    assert_eq!(create_request.query_value("position"), "15000");
    assert_eq!(create_request.query_value("comment"), "My note");

    client.delete_bookmark("s1").await.unwrap();
    let delete_request = server.requests().last().cloned().unwrap();
    assert_eq!(delete_request.path, "/rest/deleteBookmark");
    assert_eq!(delete_request.query_value("id"), "s1");

    client.detect_capabilities().await;

    client.create_bookmark("s2", 30_000, "").await.unwrap();
    let post_request = server.requests().last().cloned().unwrap();
    assert_eq!(post_request.method, "POST");
    assert_eq!(post_request.path, "/rest/createBookmark");
    assert!(post_request.query.is_empty());
    assert_eq!(post_request.body_value("id"), "s2");
    assert_eq!(post_request.body_value("position"), "30000");
    assert!(!post_request.has_body_item("comment"));
}

#[tokio::test(flavor = "multi_thread")]
async fn internet_radio_endpoints_send_arguments_and_parse_reply() {
    let server = MockServer::start().await;
    server.set_handler(|request| {
        if request.path == "/rest/getOpenSubsonicExtensions" {
            return json(ok_body(r#""openSubsonicExtensions":[{"name":"formPost","versions":[1]}]"#));
        }
        if request.path == "/rest/getInternetRadioStations" {
            return json(ok_body(
                "\"internetRadioStations\":{\"internetRadioStation\":[{\"id\":\"r1\",\"name\":\"Jazz FM\",\"streamUrl\":\"https://jazz.example/live\",\"homepageUrl\":\"https://jazz.example\",\"coverArt\":\"rc1\"}]}",
            ));
        }
        json(ok_body(""))
    });

    let client = client_for(&server.url());

    let list = client.get_internet_radio_stations().await.unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, "r1");
    assert_eq!(list[0].name, "Jazz FM");
    assert_eq!(list[0].stream_url, "https://jazz.example/live");
    assert_eq!(list[0].home_page_url, "https://jazz.example");
    assert_eq!(list[0].cover_art_id, "rc1");

    client
        .create_internet_radio_station(
            "Indie Radio",
            "https://indie.example/stream",
            "https://indie.example",
        )
        .await
        .unwrap();
    let create_request = server.requests().last().cloned().unwrap();
    assert_eq!(create_request.method, "GET");
    assert_eq!(create_request.path, "/rest/createInternetRadioStation");
    assert_eq!(create_request.query_value("name"), "Indie Radio");
    assert_eq!(
        create_request.query_value("streamUrl"),
        "https://indie.example/stream"
    );
    assert_eq!(
        create_request.query_value("homepageUrl"),
        "https://indie.example"
    );

    client
        .update_internet_radio_station("r1", "Jazz FM 2", "http://jazz.example/stream2", "")
        .await
        .unwrap();
    let update_request = server.requests().last().cloned().unwrap();
    assert_eq!(update_request.path, "/rest/updateInternetRadioStation");
    assert_eq!(update_request.query_value("id"), "r1");
    assert_eq!(update_request.query_value("name"), "Jazz FM 2");
    assert_eq!(
        update_request.query_value("streamUrl"),
        "http://jazz.example/stream2"
    );
    assert!(!update_request.has_query_item("homepageUrl"));

    client.delete_internet_radio_station("r1").await.unwrap();
    let delete_request = server.requests().last().cloned().unwrap();
    assert_eq!(delete_request.path, "/rest/deleteInternetRadioStation");
    assert_eq!(delete_request.query_value("id"), "r1");

    client.detect_capabilities().await;

    client
        .create_internet_radio_station("Rock FM", "https://rock.example/live", "")
        .await
        .unwrap();
    let post_request = server.requests().last().cloned().unwrap();
    assert_eq!(post_request.method, "POST");
    assert_eq!(post_request.path, "/rest/createInternetRadioStation");
    assert!(post_request.query.is_empty());
    assert_eq!(post_request.body_value("name"), "Rock FM");
    assert_eq!(
        post_request.body_value("streamUrl"),
        "https://rock.example/live"
    );
    assert!(!post_request.has_body_item("homepageUrl"));
}

#[tokio::test(flavor = "multi_thread")]
async fn get_lyrics_by_song_id_sends_enhanced_and_parses_cue_lines() {
    let server = MockServer::start().await;
    server.set_handler(|_| {
        json(ok_body(
            r#""lyricsList":{"structuredLyrics":[{"kind":"main","synced":true,"line":[{"start":1000,"value":"Hi there"}],"cueLine":[{"start":1000,"end":2200,"cue":[{"start":1000,"end":1500,"value":"Hi "},{"start":1500,"value":"there"}]}]}]}"#,
        ))
    });

    let client = client_for(&server.url());
    let lyrics = client.get_lyrics_by_song_id("s1").await.unwrap();
    assert_eq!(lyrics.len(), 1);
    assert_eq!(lyrics[0].kind, "main");
    assert!(lyrics[0].synced);
    assert_eq!(lyrics[0].lines.len(), 1);
    assert_eq!(lyrics[0].lines[0].text, "Hi there");
    let cue = |start_ms, end_ms, text: &str| LyricCue {
        start_ms,
        end_ms,
        text: text.to_owned(),
    };
    assert_eq!(
        lyrics[0].lines[0].cues,
        vec![cue(1000, 1500, "Hi "), cue(1500, 2200, "there")]
    );

    let request = server.requests().last().cloned().unwrap();
    assert_eq!(request.path, "/rest/getLyricsBySongId");
    assert_eq!(request.query_value("id"), "s1");
    assert_eq!(request.query_value("enhanced"), "true");
}

#[tokio::test(flavor = "multi_thread")]
async fn result_does_not_arrive_after_the_future_is_dropped() {
    // The C++ test deletes the context object of the callback. Here the task that waits for the answer ends.
    // The request is sent when the call is made. So it reaches the server in both cases. No result arrives.
    let server = MockServer::start().await;
    server.set_handler(|_| json(ok_body("")));

    let client = client_for(&server.url());
    let called = Arc::new(Mutex::new(false));
    let task = {
        let (pending, called) = (client.ping(None), Arc::clone(&called));
        tokio::spawn(async move {
            let _ = pending.await;
            *called.lock().unwrap() = true;
        })
    };
    task.abort();
    for _ in 0..200 {
        if server.requests().len() == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(server.requests().len(), 1);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(!*called.lock().unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn offline_gate_blocks_normal_calls_and_lets_ping_bypass() {
    let server = MockServer::start().await;
    server.set_handler(|_| json(ok_body("")));

    let transport = api_transport();
    transport.set_blocked(true);
    let client = SubsonicClient::new(profile_for(&server.url()), PASSWORD, Arc::clone(&transport));

    let blocked = client.get_artists().await.unwrap_err();
    assert_eq!(blocked.kind, ErrorKind::Offline);
    assert!(server.requests().is_empty());

    let info = client.ping(None).await.unwrap();
    assert_eq!(info.server_type, "mock");
    assert_eq!(server.requests().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ping_timeout_reports_network_timeout() {
    let server = MockServer::start().await;
    server.set_handler(|_| MockResponse {
        delay: Duration::from_millis(300),
        ..json(ok_body(""))
    });

    let client = client_for(&server.url());
    let error = client
        .ping(Some(Duration::from_millis(50)))
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Network);
    assert_eq!(error.code, network_code::TIMEOUT);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_without_redirects_gets_the_redirect_answer() {
    use flutterplay_api::{ApiTransport, ConfirmedOrigins, Gate, HttpRequest, ReqwestTransport};

    let target = MockServer::start().await;
    target.set_handler(|_| json("{}"));
    let location = format!("{}/target", target.url());
    let server = MockServer::start().await;
    server.set_handler(move |_| MockResponse::status(302).with_header("Location", &location));
    let url = Url::parse(&format!("{}/start", server.url())).unwrap();

    // The target is another http origin, so the user must confirm it for the redirect to go on.
    let confirmed = ConfirmedOrigins::default();
    let mut target_profile = profile_for(&target.url());
    target_profile.confirm_plain_http();
    confirmed.set_profile(&target_profile);
    let transport = ApiTransport::new(Arc::new(
        ReqwestTransport::with_confirmed_origins(tokio::runtime::Handle::current(), confirmed)
            .expect("the HTTP client starts"),
    ));
    let response = transport
        .fetch(
            HttpRequest::get(url.clone(), None).without_redirects(),
            Gate::Respect,
        )
        .await
        .unwrap();
    assert_eq!(response.status, 302);
    assert_eq!(response.url, url);
    assert!(target.requests().is_empty());

    // The default request follows the redirect.
    let followed = transport
        .fetch(HttpRequest::get(url, None), Gate::Respect)
        .await
        .unwrap();
    assert_eq!(followed.status, 200);
    assert_eq!(target.requests().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn too_many_redirects_reports_network_error() {
    let server = MockServer::start().await;
    let url = server.url();
    server.set_handler(move |_| {
        MockResponse::status(302).with_header("Location", &format!("{url}/rest/ping"))
    });

    let client = client_for(&server.url());
    let error = client.ping(None).await.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Network);
    assert_eq!(error.code, network_code::TOO_MANY_REDIRECTS);
}
