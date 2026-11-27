// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of tst_nativeclient.cpp against the mock HTTP server.

mod common;

use std::sync::{Arc, Mutex};

use common::{MockRequest, MockResponse, MockServer, PASSWORD, USER, api_transport, profile_for};
use flutterplay_api::{NativeClient, NativeListRequest};
use flutterplay_types::{ErrorKind, ServerProfile};
use serde_json::Value;

fn json(body: impl Into<Vec<u8>>, status: u16) -> MockResponse {
    MockResponse {
        status,
        body: body.into(),
        ..MockResponse::default()
    }
}

#[derive(Default)]
struct NavidromeState {
    logins: i32,
    valid_token: String,
    refreshed_token_to_send: String,
    refresh_header_name: String,
    total_count: i32,
}

/// A server that accepts one password and gives out numbered tokens.
struct FakeNavidrome {
    state: Arc<Mutex<NavidromeState>>,
}

impl FakeNavidrome {
    fn new(server: &MockServer) -> Self {
        let state = Arc::new(Mutex::new(NavidromeState {
            refresh_header_name: "X-ND-Authorization".to_owned(),
            total_count: 5,
            ..NavidromeState::default()
        }));
        let shared = Arc::clone(&state);
        server.set_handler(move |request| Self::handle(&shared, request));
        Self { state }
    }

    fn logins(&self) -> i32 {
        self.state.lock().unwrap().logins
    }

    fn set_valid_token(&self, token: &str) {
        self.state.lock().unwrap().valid_token = token.to_owned();
    }

    fn set_refresh(&self, header_name: &str, token: &str) {
        let mut state = self.state.lock().unwrap();
        state.refresh_header_name = header_name.to_owned();
        state.refreshed_token_to_send = token.to_owned();
    }

    fn set_total_count(&self, count: i32) {
        self.state.lock().unwrap().total_count = count;
    }

    fn handle(state: &Mutex<NavidromeState>, request: &MockRequest) -> MockResponse {
        let mut state = state.lock().unwrap();
        if request.path == "/auth/login" {
            let body: Value = serde_json::from_slice(&request.body).unwrap_or(Value::Null);
            let user = body.get("username").and_then(Value::as_str).unwrap_or("");
            let password = body.get("password").and_then(Value::as_str).unwrap_or("");
            if user != USER || password != PASSWORD {
                return json(r#"{"error":"Invalid username or password"}"#, 401);
            }
            state.logins += 1;
            state.valid_token = format!("token-{}", state.logins);
            let reply = format!(
                r#"{{"id":"u1","username":"ann","isAdmin":false,"token":"{}","subsonicSalt":"abc","subsonicToken":"def"}}"#,
                state.valid_token
            );
            return json(reply, 200);
        }
        let expected = format!("Bearer {}", state.valid_token);
        if request.header("x-nd-authorization") != expected {
            return json(r#"{"error":"Not authenticated"}"#, 401);
        }
        let mut response = json(r#"[{"id":"s1"},{"id":"s2"}]"#, 200)
            .with_header("X-Total-Count", &state.total_count.to_string());
        if !state.refreshed_token_to_send.is_empty() {
            response =
                response.with_header(&state.refresh_header_name, &state.refreshed_token_to_send);
        }
        response
    }
}

fn song_request(start: i32, end: i32) -> NativeListRequest {
    NativeListRequest {
        resource: "song".to_owned(),
        start,
        end,
        sort: "id".to_owned(),
        descending: false,
        filters: Vec::new(),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn login_sends_credentials_and_keeps_the_token() {
    let server = MockServer::start().await;
    let _navidrome = FakeNavidrome::new(&server);

    let client = NativeClient::new(profile_for(&server.url()), PASSWORD, api_transport());
    assert!(!client.is_logged_in());
    let token = client.login().await.unwrap();
    assert_eq!(token, "token-1");
    assert!(client.is_logged_in());

    let request = server.requests().into_iter().next().unwrap();
    assert_eq!(request.method, "POST");
    assert!(
        request
            .header("content-type")
            .starts_with("application/json")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn wrong_password_is_an_auth_error() {
    let server = MockServer::start().await;
    let _navidrome = FakeNavidrome::new(&server);

    let client = NativeClient::new(profile_for(&server.url()), "wrong", api_transport());
    let error = client.login().await.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Auth);
    assert_eq!(error.code, 401);
    assert!(!client.is_logged_in());
}

#[tokio::test(flavor = "multi_thread")]
async fn login_answer_without_token_is_a_parse_error() {
    let server = MockServer::start().await;
    server.set_handler(|_| json(r#"{"id":"u1"}"#, 200));

    let client = NativeClient::new(profile_for(&server.url()), PASSWORD, api_transport());
    let error = client.login().await.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Parse);
}

#[tokio::test(flavor = "multi_thread")]
async fn list_logs_in_first_and_reads_the_total_count() {
    let server = MockServer::start().await;
    let navidrome = FakeNavidrome::new(&server);
    navidrome.set_total_count(9876);

    let client = NativeClient::new(profile_for(&server.url()), PASSWORD, api_transport());
    let page = client.list(&song_request(500, 1000)).await.unwrap();
    assert_eq!(page.items.len(), 2);
    assert_eq!(page.total_count, 9876);
    assert_eq!(navidrome.logins(), 1);

    let request = server.requests().last().cloned().unwrap();
    assert_eq!(request.path, "/api/song");
    assert_eq!(request.query_value("_start"), "500");
    assert_eq!(request.query_value("_end"), "1000");
    assert_eq!(request.query_value("_sort"), "id");
    assert_eq!(request.query_value("_order"), "ASC");
}

#[tokio::test(flavor = "multi_thread")]
async fn list_sends_descending_order_and_filters() {
    let server = MockServer::start().await;
    let _navidrome = FakeNavidrome::new(&server);

    let client = NativeClient::new(profile_for(&server.url()), PASSWORD, api_transport());
    let mut request = song_request(0, 2);
    request.descending = true;
    request
        .filters
        .push(("album_id".to_owned(), "al1".to_owned()));
    client.list(&request).await.unwrap();

    let sent = server.requests().last().cloned().unwrap();
    assert_eq!(sent.query_value("_order"), "DESC");
    assert_eq!(sent.query_value("album_id"), "al1");
}

#[tokio::test(flavor = "multi_thread")]
async fn second_list_reuses_the_token() {
    let server = MockServer::start().await;
    let navidrome = FakeNavidrome::new(&server);

    let client = NativeClient::new(profile_for(&server.url()), PASSWORD, api_transport());
    for _ in 0..2 {
        client.list(&song_request(0, 2)).await.unwrap();
    }
    assert_eq!(navidrome.logins(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn refused_token_causes_one_new_login() {
    let server = MockServer::start().await;
    let navidrome = FakeNavidrome::new(&server);

    let client = NativeClient::new(profile_for(&server.url()), PASSWORD, api_transport());
    client.list(&song_request(0, 2)).await.unwrap();

    // The server no longer accepts the token that the client holds.
    navidrome.set_valid_token("expired");
    client.list(&song_request(0, 2)).await.unwrap();
    assert_eq!(navidrome.logins(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn refused_token_after_new_login_is_an_error() {
    let server = MockServer::start().await;
    server.set_handler(|request| {
        if request.path == "/auth/login" {
            json(r#"{"token":"t"}"#, 200)
        } else {
            json("{}", 401)
        }
    });

    let client = NativeClient::new(profile_for(&server.url()), PASSWORD, api_transport());
    let error = client.list(&song_request(0, 2)).await.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Auth);
    // The client logged in for this call. It does not log in again when the server refuses the new token.
    assert_eq!(server.requests().len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn refreshed_token_replaces_the_old_token() {
    // The rows of refreshedTokenReplacesTheOldToken_data(): name, header name, header value.
    let rows = [
        (
            "upper case name, raw token",
            "X-ND-Authorization",
            "token-refreshed",
        ),
        (
            "server name, raw token",
            "X-Nd-Authorization",
            "token-refreshed",
        ),
        (
            "lower case name, raw token",
            "x-nd-authorization",
            "token-refreshed",
        ),
        (
            "bearer token",
            "X-Nd-Authorization",
            "Bearer token-refreshed",
        ),
    ];
    for (name, header_name, header_value) in rows {
        let server = MockServer::start().await;
        let navidrome = FakeNavidrome::new(&server);
        navidrome.set_refresh(header_name, header_value);

        let client = NativeClient::new(profile_for(&server.url()), PASSWORD, api_transport());
        client.list(&song_request(0, 2)).await.expect(name);

        navidrome.set_valid_token("token-refreshed");
        navidrome.set_refresh(header_name, "");
        client.list(&song_request(0, 2)).await.expect(name);
        assert_eq!(navidrome.logins(), 1, "{name}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn missing_total_count_header_gives_minus_one() {
    let server = MockServer::start().await;
    server.set_handler(|request| {
        if request.path == "/auth/login" {
            json(r#"{"token":"t"}"#, 200)
        } else {
            json("[]", 200)
        }
    });

    let client = NativeClient::new(profile_for(&server.url()), PASSWORD, api_transport());
    let page = client.list(&song_request(0, 2)).await.unwrap();
    assert_eq!(page.total_count, -1);
}

#[tokio::test(flavor = "multi_thread")]
async fn list_answer_that_is_not_an_array_is_a_parse_error() {
    let server = MockServer::start().await;
    server.set_handler(|request| {
        if request.path == "/auth/login" {
            json(r#"{"token":"t"}"#, 200)
        } else {
            json(r#"{"error":"x"}"#, 200)
        }
    });

    let client = NativeClient::new(profile_for(&server.url()), PASSWORD, api_transport());
    let error = client.list(&song_request(0, 2)).await.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Parse);
}

#[tokio::test(flavor = "multi_thread")]
async fn server_error_is_reported_as_http_error() {
    let server = MockServer::start().await;
    server.set_handler(|request| {
        if request.path == "/auth/login" {
            json(r#"{"token":"t"}"#, 200)
        } else {
            json("{}", 500)
        }
    });

    let client = NativeClient::new(profile_for(&server.url()), PASSWORD, api_transport());
    let error = client.list(&song_request(0, 2)).await.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Http);
    assert_eq!(error.code, 500);
}

#[tokio::test(flavor = "multi_thread")]
async fn debug_and_errors_hold_no_secrets() {
    let server = MockServer::start().await;
    let _navidrome = FakeNavidrome::new(&server);

    let mut profile = profile_for(&server.url());
    profile.base_url = format!(
        "http://{USER}:{PASSWORD}@{}",
        server.url().trim_start_matches("http://")
    );
    let client = NativeClient::new(
        ServerProfile::new(server.url(), USER),
        PASSWORD,
        api_transport(),
    );
    let token = client.login().await.unwrap();
    let debug = format!("{client:?}");
    assert!(!debug.contains(PASSWORD), "{debug}");
    assert!(!debug.contains(&token), "{debug}");

    let bad_client = NativeClient::new(profile, "wrong", api_transport());
    let error = bad_client.login().await.unwrap_err();
    assert!(!error.detail.contains(PASSWORD), "{}", error.detail);
}
