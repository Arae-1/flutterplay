// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests for Navidrome smart playlist rules validation and native REST CRUD.

mod common;

use std::sync::{Arc, Mutex};

use common::{MockRequest, MockResponse, MockServer, PASSWORD, USER, api_transport, profile_for};
use flutterplay_api::{
    NativeClient, create_smart_playlist, delete_playlist, get_playlist, list_playlists,
    update_smart_playlist, validate_smart_playlist_rules,
};
use flutterplay_types::ErrorKind;
use serde_json::{Value, json};

fn json_response(body: impl Into<Vec<u8>>, status: u16) -> MockResponse {
    MockResponse {
        status,
        body: body.into(),
        content_type: "application/json".to_owned(),
        ..MockResponse::default()
    }
}

#[test]
fn validate_rules_accepts_valid_shapes() {
    let valid_cases = [
        r#"{"all":[{"is":{"loved":true}}]}"#,
        r#"{"any":[{"contains":{"genre":"Rock"}},{"gt":{"year":2000}}]}"#,
        r#"{"all":[{"any":[{"startsWith":{"artist":"A"}},{"endsWith":{"title":"Live"}}]},{"isNot":{"genre":"Podcast"}}],"sort":"year","order":"desc","limit":50,"limitPercent":25,"offset":0,"refreshDelay":"1h"}"#,
        r#"{"all":[{"isPresent":{"bpm":true}},{"isMissing":{"lyrics":true}},{"inTheRange":{"year":[1990,1999]}},{"inTheLast":{"lastPlayed":30}},{"notInTheLast":{"dateAdded":7}},{"inPlaylist":{"id":"p1"}},{"notInPlaylist":{"id":"p2"}},{"before":{"dateAdded":"2025-01-01"}},{"after":{"dateAdded":"2020-01-01"}},{"lt":{"playCount":5}},{"notContains":{"comment":"skip"}}]}"#,
    ];
    for case in valid_cases {
        let parsed = validate_smart_playlist_rules(case);
        assert!(parsed.is_ok(), "expected valid rules: {case} -> {parsed:?}");
    }
}

#[test]
fn validate_rules_rejects_invalid_shapes() {
    let invalid_cases = [
        "not json",
        "[]",
        "{}",
        r#"{"all":[]}"#,
        r#"{"any":[]}"#,
        r#"{"all":[{"is":{"loved":true}}],"any":[{"is":{"loved":false}}]}"#,
        r#"{"all":[{"badOp":{"loved":true}}]}"#,
        r#"{"all":[{"is":{"loved":true},"gt":{"year":2000}}]}"#,
        r#"{"all":[{"is":{}}]}"#,
        r#"{"all":[{"is":{"loved":true}}],"order":"up"}"#,
        r#"{"all":[{"is":{"loved":true}}],"limitPercent":0}"#,
        r#"{"all":[{"is":{"loved":true}}],"limitPercent":101}"#,
        r#"{"all":[{"is":{"loved":true}}],"limitPercent":"50"}"#,
        r#"{"all":[{"all":[]}]}"#,
    ];
    for case in invalid_cases {
        let err = validate_smart_playlist_rules(case).expect_err(&format!("should reject: {case}"));
        assert_eq!(err.kind, ErrorKind::Parse, "case: {case}");
    }
}

#[derive(Default)]
struct FakePlaylistState {
    logins: i32,
    valid_token: String,
    refreshed_token: String,
    playlists: Vec<Value>,
}

fn setup_fake_server(server: &MockServer) -> Arc<Mutex<FakePlaylistState>> {
    let state = Arc::new(Mutex::new(FakePlaylistState::default()));
    let shared = Arc::clone(&state);
    server.set_handler(move |req: &MockRequest| {
        let mut st = shared.lock().unwrap();
        if req.path == "/auth/login" {
            let body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
            let user = body.get("username").and_then(Value::as_str).unwrap_or("");
            let pw = body.get("password").and_then(Value::as_str).unwrap_or("");
            if user != USER || pw != PASSWORD {
                return json_response(r#"{"error":"bad creds"}"#, 401);
            }
            st.logins += 1;
            st.valid_token = format!("tok-{}", st.logins);
            return json_response(
                serde_json::to_vec(&json!({ "token": st.valid_token })).unwrap(),
                200,
            );
        }

        let expected = format!("Bearer {}", st.valid_token);
        if req.header("x-nd-authorization") != expected {
            return json_response(r#"{"error":"unauthorized"}"#, 401);
        }

        let mut resp = match (req.method.as_str(), req.path.as_str()) {
            ("GET", "/api/playlist") => {
                json_response(serde_json::to_vec(&st.playlists).unwrap(), 200)
            }
            ("POST", "/api/playlist") => {
                let mut body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
                let id = "sp-1".to_owned();
                body["id"] = json!(id);
                body["ownerName"] = json!(USER);
                body["songCount"] = json!(2);
                body["duration"] = json!(123.4);
                st.playlists.push(body.clone());
                json_response(serde_json::to_vec(&body).unwrap(), 200)
            }
            ("GET", path) if path.starts_with("/api/playlist/") => {
                let id = path.trim_start_matches("/api/playlist/");
                match st.playlists.iter().find(|p| p["id"] == id) {
                    Some(p) => json_response(serde_json::to_vec(p).unwrap(), 200),
                    None => json_response(r#"{"error":"not found"}"#, 404),
                }
            }
            ("PUT", path) if path.starts_with("/api/playlist/") => {
                let id = path.trim_start_matches("/api/playlist/");
                let mut body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
                body["id"] = json!(id);
                body["ownerName"] = json!(USER);
                if let Some(slot) = st.playlists.iter_mut().find(|p| p["id"] == id) {
                    *slot = body.clone();
                    json_response(serde_json::to_vec(&body).unwrap(), 200)
                } else {
                    json_response(r#"{"error":"not found"}"#, 404)
                }
            }
            ("DELETE", path) if path.starts_with("/api/playlist/") => {
                let id = path.trim_start_matches("/api/playlist/");
                st.playlists.retain(|p| p["id"] != id);
                json_response(r#"{"id":"deleted"}"#, 200)
            }
            _ => json_response(r#"{"error":"unexpected"}"#, 404),
        };

        if !st.refreshed_token.is_empty() {
            let token = st.refreshed_token.clone();
            st.valid_token = token.clone();
            st.refreshed_token.clear();
            resp = resp.with_header("X-ND-Authorization", &token);
        }
        resp
    });
    state
}

#[tokio::test(flavor = "multi_thread")]
async fn native_playlists_crud_and_token_refresh() {
    let server = MockServer::start().await;
    let state = setup_fake_server(&server);
    let client = NativeClient::new(profile_for(&server.url()), PASSWORD, api_transport());

    let rules = json!({"all":[{"is":{"loved":true}}],"limit":25});
    let created = create_smart_playlist(&client, "Favorites", "Loved songs", true, &rules)
        .await
        .expect("create smart playlist");
    assert_eq!(created.id, "sp-1");
    assert_eq!(created.name, "Favorites");
    assert!(created.is_smart());
    assert_eq!(created.comment, "Loved songs");
    assert!(created.public);
    assert_eq!(created.to_playlist().duration_ms, 123_400);

    // Passive token refresh on next request.
    state.lock().unwrap().refreshed_token = "tok-refreshed".to_owned();
    let listed = list_playlists(&client).await.expect("list playlists");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, "sp-1");
    assert_eq!(state.lock().unwrap().logins, 1);

    // Single re-login on 401.
    state.lock().unwrap().valid_token = "revoked".to_owned();
    let fetched = get_playlist(&client, "sp-1").await.expect("get playlist");
    assert_eq!(fetched.id, "sp-1");
    assert_eq!(state.lock().unwrap().logins, 2);

    // Update smart playlist.
    let updated_rules = json!({"any":[{"gt":{"year":2010}}]});
    let updated = update_smart_playlist(
        &client,
        "sp-1",
        "Recent",
        "Newer tracks",
        false,
        &updated_rules,
    )
    .await
    .expect("update smart playlist");
    assert_eq!(updated.name, "Recent");
    assert!(!updated.public);
    assert!(updated.is_smart());
    assert_eq!(updated.rules, Some(updated_rules));

    // Delete playlist.
    delete_playlist(&client, "sp-1")
        .await
        .expect("delete playlist");
    assert!(list_playlists(&client).await.expect("list").is_empty());
}
