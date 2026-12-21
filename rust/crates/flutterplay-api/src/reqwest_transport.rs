// SPDX-License-Identifier: GPL-3.0-or-later
//! The default [`HttpTransport`]: reqwest with rustls.
//!
//! The rules are the rules of the C++ transport (Qt network access).
//! Redirects are followed up to 50 times. They are never followed from https to http.
//! A redirect from an http address to another http origin is followed only when the user confirmed that origin.
//! The time-out is a time without progress. The certificate is always checked. No proxy is used.

use std::collections::HashSet;
use std::error::Error as StdError;
use std::fmt;
use std::io;
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use flutterplay_types::{ApiError, ErrorKind, ServerProfile, network_code};
use reqwest::redirect::{Action, Attempt, Policy};
use rustls::{CertificateError, Error as TlsError};
use tokio::runtime::Handle;
use tokio::time::timeout;
use url::{Origin, Url};

use crate::transport::{
    BoxFuture, HttpRequest, HttpResponse, HttpTransport, Method, TransportError,
};

/// The most redirects that a request follows (the limit of Qt).
const MAX_REDIRECTS: usize = 50;

/// The http origins that the user confirmed. The owner of the transport keeps a clone and updates it.
/// The set is empty at the start, so a redirect to another http origin stops until the owner confirms the origin.
#[derive(Clone, Default)]
pub struct ConfirmedOrigins(Arc<RwLock<HashSet<Origin>>>);

impl ConfirmedOrigins {
    /// Replace the set with the origin of the profile, when the profile uses http and the user confirmed its address.
    /// The rule of the confirmation is the rule of the profile.
    pub fn set_profile(&self, profile: &ServerProfile) {
        let mut origins = self.0.write().unwrap_or_else(PoisonError::into_inner);
        origins.clear();
        if profile.uses_plain_http()
            && !profile.needs_plain_http_confirmation()
            && let Ok(url) = Url::parse(&profile.base_url)
        {
            origins.insert(url.origin());
        }
    }

    /// Remove all origins.
    pub fn clear(&self) {
        self.0
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    fn contains(&self, url: &Url) -> bool {
        self.0
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(&url.origin())
    }
}

/// Why the redirect policy stopped a request.
#[derive(Debug)]
enum RedirectStop {
    TooMany,
    Insecure,
    Unconfirmed,
}

impl fmt::Display for RedirectStop {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::TooMany => "Too many redirects",
            Self::Insecure => "Insecure redirect: the server redirects from https to http",
            Self::Unconfirmed => {
                "Blocked redirect: the server redirects to an http address that you did not confirm"
            }
        })
    }
}

impl StdError for RedirectStop {}

/// The redirect rule of every reqwest client of the app, for the API and for the downloads. The URL of a request holds the login token,
/// so a redirect shall not take it to an origin that the user did not confirm. The rule:
/// - stop after 50 redirects,
/// - stop a redirect from https to http,
/// - stop a redirect from an http address to another http origin that `confirmed` does not hold,
/// - follow all other redirects.
///
/// A stopped redirect is an error of the request. The transport gives it a network code (`network_code`).
pub fn redirect_policy(attempt: Attempt<'_>, confirmed: &ConfirmedOrigins) -> Action {
    if attempt.previous().len() >= MAX_REDIRECTS {
        return attempt.error(RedirectStop::TooMany);
    }
    let target = attempt.url();
    if target.scheme() == "http"
        && let Some(source) = attempt.previous().last()
    {
        if source.scheme() == "https" {
            return attempt.error(RedirectStop::Insecure);
        }
        if source.origin() != target.origin() && !confirmed.contains(target) {
            return attempt.error(RedirectStop::Unconfirmed);
        }
    }
    attempt.follow()
}

/// The transport on reqwest. It runs each exchange as a task of the tokio runtime.
/// The caller gives the runtime with a handle. So the transport does not assume who owns the runtime.
#[derive(Clone)]
pub struct ReqwestTransport {
    client: reqwest::Client,
    /// The client for a request that does not follow redirects, created on first use.
    client_without_redirects: Arc<Mutex<Option<reqwest::Client>>>,
    handle: Handle,
}

fn build_client(policy: Policy) -> Result<reqwest::Client, ApiError> {
    reqwest::Client::builder()
        .pool_max_idle_per_host(2)
        .redirect(policy)
        .build()
        .map_err(|error| {
            ApiError::new(
                ErrorKind::Network,
                format!("The HTTP client cannot start: {}", chain_text(&error)),
                network_code::UNKNOWN,
            )
        })
}

impl ReqwestTransport {
    /// Make a transport that runs its exchanges on the runtime of the handle. The runtime needs the time driver.
    ///
    /// # Errors
    /// Returns an error when the TLS layer cannot start (for example the system has no usable certificate store).
    pub fn new(handle: Handle) -> Result<Self, ApiError> {
        Self::with_confirmed_origins(handle, ConfirmedOrigins::default())
    }

    /// Like [`Self::new`]. A redirect from an http address to another http origin goes on when the set holds the other origin.
    ///
    /// # Errors
    /// Returns an error when the TLS layer cannot start.
    pub fn with_confirmed_origins(
        handle: Handle,
        confirmed: ConfirmedOrigins,
    ) -> Result<Self, ApiError> {
        Ok(Self {
            client: build_client(Policy::custom(move |attempt| {
                redirect_policy(attempt, &confirmed)
            }))?,
            client_without_redirects: Arc::new(Mutex::new(None)),
            handle,
        })
    }

    fn client_without_redirects(&self) -> Result<reqwest::Client, TransportError> {
        let mut slot = self
            .client_without_redirects
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(client) = slot.as_ref() {
            return Ok(client.clone());
        }
        let client = build_client(Policy::none())
            .map_err(|error| TransportError::network(error.detail, error.code))?;
        *slot = Some(client.clone());
        Ok(client)
    }
}

impl HttpTransport for ReqwestTransport {
    fn send(&self, request: HttpRequest) -> BoxFuture<Result<HttpResponse, TransportError>> {
        let client = if request.follow_redirects {
            self.client.clone()
        } else {
            match self.client_without_redirects() {
                Ok(client) => client,
                Err(error) => return Box::pin(async move { Err(error) }),
            }
        };
        let task = self.handle.spawn(exchange(client, request));
        Box::pin(async move {
            task.await.unwrap_or_else(|_| {
                Err(TransportError::network(
                    "The request was stopped.",
                    network_code::OPERATION_CANCELED,
                ))
            })
        })
    }
}

/// One exchange: send the request, then read the body. The time-out counts the time without progress.
async fn exchange(
    client: reqwest::Client,
    request: HttpRequest,
) -> Result<HttpResponse, TransportError> {
    let limit = request.timeout;
    let url = request.url.clone();
    let mut builder = match request.method {
        Method::Get => client.get(request.url),
        Method::Post => client.post(request.url).body(request.body),
        Method::Put => client.put(request.url).body(request.body),
        Method::Delete => client.delete(request.url),
    };
    for (name, value) in &request.headers {
        builder = builder.header(name.as_str(), value.as_str());
    }
    let mut response = match timeout(limit, builder.send()).await {
        Ok(Ok(response)) => response,
        Ok(Err(error)) => return Err(map_error(error, &url)),
        Err(_) => return Err(timed_out()),
    };
    let status = response.status();
    let final_url = response.url().clone();
    let headers = response
        .headers()
        .iter()
        .filter_map(|(name, value)| {
            value
                .to_str()
                .ok()
                .map(|value| (name.as_str().to_owned(), value.to_owned()))
        })
        .collect();
    let mut body = Vec::new();
    loop {
        match timeout(limit, response.chunk()).await {
            Ok(Ok(Some(chunk))) => body.extend_from_slice(&chunk),
            Ok(Ok(None)) => break,
            Ok(Err(error)) => return Err(map_error(error, &final_url)),
            Err(_) => return Err(timed_out()),
        }
    }
    Ok(HttpResponse {
        status: status.as_u16(),
        reason: status.canonical_reason().unwrap_or_default().to_owned(),
        url: final_url,
        headers,
        body,
    })
}

fn timed_out() -> TransportError {
    TransportError::network("Connection timed out", network_code::TIMEOUT)
}

/// The texts of an error and of its causes, joined with ": ".
fn chain_text(error: &(dyn StdError + 'static)) -> String {
    let mut parts = vec![error.to_string()];
    let mut source = error.source();
    while let Some(cause) = source {
        parts.push(cause.to_string());
        source = cause.source();
    }
    parts.join(": ")
}

/// The errors of a chain of causes.
/// An `io::Error` that wraps another error shows the wrapped error through `get_ref`.
/// It does not show it through `source`. So the walk reads both.
fn chain<'a>(error: &'a (dyn StdError + 'static)) -> Vec<&'a (dyn StdError + 'static)> {
    let mut errors: Vec<&(dyn StdError + 'static)> = Vec::new();
    let mut current = Some(error);
    while let Some(item) = current {
        errors.push(item);
        if let Some(inner) = item
            .downcast_ref::<io::Error>()
            .and_then(io::Error::get_ref)
        {
            errors.extend(chain(inner));
        }
        current = item.source();
    }
    errors
}

/// The text for a certificate error. The texts match the Qt texts as far as the TLS layer tells them.
fn certificate_text(error: &CertificateError) -> String {
    match error {
        CertificateError::Expired | CertificateError::ExpiredContext { .. } => "The certificate has expired".to_owned(),
        CertificateError::NotValidYet | CertificateError::NotValidYetContext { .. } => "The certificate is not yet valid".to_owned(),
        CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. } => {
            "The host name did not match any of the valid hosts for this certificate".to_owned()
        }
        CertificateError::UnknownIssuer => {
            "The issuer of the certificate is not trusted (the certificate is self-signed, or the authority is unknown)".to_owned()
        }
        CertificateError::BadSignature => "The signature of the certificate is invalid".to_owned(),
        CertificateError::Revoked => "The certificate has been revoked".to_owned(),
        CertificateError::InvalidPurpose | CertificateError::InvalidPurposeContext { .. } => {
            "The supplied certificate is unsuitable for this purpose".to_owned()
        }
        // The verifier gives the reason of some errors as an opaque cause.
        // A certificate that is both a CA certificate and the certificate of the server is how the usual self-signed certificate looks (openssl req -x509).
        CertificateError::Other(cause) if format!("{cause:?}").contains("CaUsedAsEndEntity") => {
            "The certificate is self-signed, and untrusted".to_owned()
        }
        other => format!("The certificate is not valid ({other:?})"),
    }
}

/// Sort a failure of reqwest into the failures of the transport trait.
fn map_error(error: reqwest::Error, url: &Url) -> TransportError {
    let target_url = error.url().cloned().unwrap_or_else(|| url.clone());
    let error = error.without_url();
    let errors = chain(&error);
    let mut mapped = classify_chain(&error, &errors);
    mapped.url = Some(target_url);
    mapped
}

fn classify_chain(error: &reqwest::Error, errors: &[&(dyn StdError + 'static)]) -> TransportError {
    for item in errors {
        if let Some(stop) = item.downcast_ref::<RedirectStop>() {
            let code = match stop {
                RedirectStop::TooMany => network_code::TOO_MANY_REDIRECTS,
                RedirectStop::Insecure => network_code::INSECURE_REDIRECT,
                RedirectStop::Unconfirmed => network_code::UNCONFIRMED_REDIRECT,
            };
            return TransportError::network(stop.to_string(), code);
        }
        if let Some(tls) = item.downcast_ref::<TlsError>() {
            return match tls {
                TlsError::InvalidCertificate(reason) => {
                    TransportError::certificate(certificate_text(reason))
                }
                // The first bytes of the answer are not a TLS record: the peer does not speak TLS.
                TlsError::InvalidMessage(reason) => TransportError::tls_handshake(format!(
                    "wrong version number: the peer did not answer with a TLS record ({reason:?})"
                )),
                other => TransportError::tls_handshake(other.to_string()),
            };
        }
    }
    if error.is_timeout() {
        return timed_out();
    }
    let text = chain_text(error);
    let kinds: Vec<io::ErrorKind> = errors
        .iter()
        .filter_map(|item| item.downcast_ref::<io::Error>())
        .map(io::Error::kind)
        .collect();
    let lower = text.to_lowercase();
    if kinds.contains(&io::ErrorKind::ConnectionRefused) {
        return TransportError::network("Connection refused", network_code::CONNECTION_REFUSED);
    }
    if lower.contains("dns error") || lower.contains("failed to lookup") {
        return TransportError::network("Host not found", network_code::HOST_NOT_FOUND);
    }
    if kinds.contains(&io::ErrorKind::TimedOut) {
        return timed_out();
    }
    if kinds.iter().any(|kind| {
        matches!(
            kind,
            io::ErrorKind::UnexpectedEof
                | io::ErrorKind::ConnectionReset
                | io::ErrorKind::ConnectionAborted
                | io::ErrorKind::BrokenPipe
        )
    }) || lower.contains("connection closed")
    {
        return TransportError::network(
            "Connection closed by the remote host",
            network_code::REMOTE_HOST_CLOSED,
        );
    }
    TransportError::network(text, network_code::UNKNOWN)
}
