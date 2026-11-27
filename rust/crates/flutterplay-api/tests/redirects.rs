// SPDX-License-Identifier: GPL-3.0-or-later
//! The redirect rules of the reqwest transport for addresses without TLS.

mod common;

use std::sync::Arc;

use common::{MockResponse, MockServer};
use flutterplay_api::{
    ApiTransport, ConfirmedOrigins, Gate, HttpRequest, HttpResponse, ReqwestTransport,
    redirect_policy,
};
use flutterplay_types::{ApiError, ErrorKind, ServerProfile, network_code};
use tokio::runtime::Handle;
use url::Url;

fn transport(confirmed: ConfirmedOrigins) -> Arc<ApiTransport> {
    let reqwest = ReqwestTransport::with_confirmed_origins(Handle::current(), confirmed)
        .expect("the HTTP client starts");
    ApiTransport::new(Arc::new(reqwest))
}

/// A server that redirects every request to `location`.
async fn redirecting_to(location: String) -> MockServer {
    let server = MockServer::start().await;
    server.set_handler(move |_| MockResponse::status(302).with_header("Location", &location));
    server
}

/// A server that answers every request with the status 200.
async fn answering() -> MockServer {
    let server = MockServer::start().await;
    server.set_handler(|_| MockResponse::json("{}"));
    server
}

async fn get(
    transport: &ApiTransport,
    server: &MockServer,
    path: &str,
) -> Result<HttpResponse, ApiError> {
    let url = Url::parse(&format!("{}{path}", server.url())).unwrap();
    transport
        .fetch(HttpRequest::get(url, None), Gate::Respect)
        .await
}

fn confirmed_profile(address: &str) -> ServerProfile {
    let mut profile = ServerProfile::new(address, "ann");
    profile.confirm_plain_http();
    profile
}

fn assert_unconfirmed_redirect(result: Result<HttpResponse, ApiError>) {
    let error = result.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Network);
    assert_eq!(error.code, network_code::UNCONFIRMED_REDIRECT);
    assert!(error.detail.contains("did not confirm"), "{}", error.detail);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_redirect_to_an_unconfirmed_http_origin_is_blocked() {
    let target = answering().await;
    let source = redirecting_to(format!("{}/target", target.url())).await;
    let confirmed = ConfirmedOrigins::default();
    confirmed.set_profile(&confirmed_profile(&source.url()));

    assert_unconfirmed_redirect(get(&transport(confirmed), &source, "/start").await);
    assert!(target.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_redirect_to_a_confirmed_http_origin_is_followed() {
    let target = answering().await;
    let source = redirecting_to(format!("{}/target", target.url())).await;
    let confirmed = ConfirmedOrigins::default();
    confirmed.set_profile(&confirmed_profile(&target.url()));

    let response = get(&transport(confirmed), &source, "/start").await.unwrap();
    assert_eq!(response.status, 200);
    assert_eq!(target.requests().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_address_that_the_user_did_not_confirm_does_not_count() {
    let target = answering().await;
    let source = redirecting_to(format!("{}/target", target.url())).await;
    let confirmed = ConfirmedOrigins::default();
    confirmed.set_profile(&ServerProfile::new(target.url(), "ann"));

    assert_unconfirmed_redirect(get(&transport(confirmed), &source, "/start").await);
    assert!(target.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_profile_replaces_the_confirmed_origin() {
    let target = answering().await;
    let source = redirecting_to(format!("{}/target", target.url())).await;
    let confirmed = ConfirmedOrigins::default();
    let transport = transport(confirmed.clone());

    confirmed.set_profile(&confirmed_profile(&target.url()));
    assert_eq!(
        get(&transport, &source, "/start").await.unwrap().status,
        200
    );

    confirmed.set_profile(&confirmed_profile(&source.url()));
    assert_unconfirmed_redirect(get(&transport, &source, "/start").await);

    confirmed.set_profile(&confirmed_profile(&target.url()));
    confirmed.clear();
    assert_unconfirmed_redirect(get(&transport, &source, "/start").await);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_redirect_inside_the_same_origin_is_followed() {
    let server = MockServer::start().await;
    server.set_handler(|request| {
        if request.path == "/start" {
            MockResponse::status(302).with_header("Location", "/target")
        } else {
            MockResponse::json("{}")
        }
    });

    let response = get(&transport(ConfirmedOrigins::default()), &server, "/start")
        .await
        .unwrap();
    assert_eq!(response.status, 200);
    assert!(response.url.path().ends_with("/target"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_redirect_from_http_to_https_is_followed() {
    let target = MockServer::start_tls().await;
    target.set_handler(|_| MockResponse::json("{}"));
    let source = redirecting_to(format!("{}/target", target.url())).await;

    // The mock server has a self-signed certificate. The redirect reaches the TLS handshake, so the policy let it pass.
    let error = get(&transport(ConfirmedOrigins::default()), &source, "/start")
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Certificate, "{error}");
}

/// A client with the shared redirect rule that accepts the self-signed certificate of the mock server.
/// The transport of the app never does this, so the two cases with TLS use this client.
fn lenient_client(confirmed: ConfirmedOrigins) -> reqwest::Client {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::custom(move |attempt| {
            redirect_policy(attempt, &confirmed)
        }))
        .tls_danger_accept_invalid_certs(true)
        .no_proxy()
        .build()
        .expect("the HTTP client starts")
}

/// The texts of an error and of its causes.
fn chain_text(error: &(dyn std::error::Error + 'static)) -> String {
    let mut parts = vec![error.to_string()];
    let mut source = error.source();
    while let Some(cause) = source {
        parts.push(cause.to_string());
        source = cause.source();
    }
    parts.join(": ")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_redirect_from_https_to_http_is_blocked() {
    let target = answering().await;
    let source = MockServer::start_tls().await;
    let location = format!("{}/target", target.url());
    source.set_handler(move |_| MockResponse::status(302).with_header("Location", &location));
    let confirmed = ConfirmedOrigins::default();
    confirmed.set_profile(&confirmed_profile(&target.url()));

    let error = lenient_client(confirmed)
        .get(format!("{}/start", source.url()))
        .send()
        .await
        .unwrap_err();
    assert!(chain_text(&error).contains("Insecure redirect"), "{error}");
    assert!(target.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_redirect_from_http_to_https_reaches_the_target() {
    let target = MockServer::start_tls().await;
    target.set_handler(|_| MockResponse::json("{}"));
    let source = redirecting_to(format!("{}/target", target.url())).await;

    let response = lenient_client(ConfirmedOrigins::default())
        .get(format!("{}/start", source.url()))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(target.requests().len(), 1);
}
