// SPDX-License-Identifier: GPL-3.0-or-later
//! The HTTP layer of the API clients.
//!
//! Two parts share the work:
//! - The trait [`HttpTransport`] does one HTTP exchange. The platform gives the implementation.
//!   The default is `ReqwestTransport`. A test gives a fake. The trait knows nothing about the API.
//! - [`ApiTransport`] wraps a transport. It keeps the offline gate. It sorts each failure into an [`ApiError`] kind.
//!   It removes secrets from the text of the errors. It tells the observer about the result of each API request.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use flutterplay_types::{ApiError, ApiResult, ErrorKind};
use url::Url;

use crate::redaction::redact_text;

/// The time that a transfer can make no progress before the request fails.
pub const TRANSFER_TIMEOUT: Duration = Duration::from_millis(20_000);

/// The name that a request gives as its client.
pub const USER_AGENT: &str = "flutterplay";

/// The text of the error for a request that the offline gate stopped. It has no address, because the address of a request holds the login token.
const OFFLINE_TEXT: &str = "The application is in offline mode.";

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send + 'static>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
    Delete,
}

/// One HTTP request. The transport sends it as it is.
#[derive(Debug, Clone)]
pub struct HttpRequest {
    pub method: Method,
    pub url: Url,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// The transfer is stopped when it makes no progress for this time (the time-out of the C++ code, the transfer time-out of Qt).
    pub timeout: Duration,
    /// When false, the transport does not follow a redirect. The answer is the redirect answer (for example the status 302).
    pub follow_redirects: bool,
}

impl HttpRequest {
    /// A GET request with the standard settings (time-out and client name). A `timeout` replaces the standard time-out.
    pub fn get(url: Url, timeout: Option<Duration>) -> Self {
        Self {
            method: Method::Get,
            url,
            headers: vec![("User-Agent".to_owned(), USER_AGENT.to_owned())],
            body: Vec::new(),
            timeout: timeout
                .filter(|timeout| !timeout.is_zero())
                .unwrap_or(TRANSFER_TIMEOUT),
            follow_redirects: true,
        }
    }

    /// The transport does not follow a redirect for this request. A redirect answer is the result.
    pub fn without_redirects(mut self) -> Self {
        self.follow_redirects = false;
        self
    }

    /// A POST request with a JSON body.
    pub fn post_json(url: Url, body: Vec<u8>, timeout: Option<Duration>) -> Self {
        Self::post(url, body, "application/json", timeout)
    }

    /// A PUT request with a JSON body.
    pub fn put_json(url: Url, body: Vec<u8>, timeout: Option<Duration>) -> Self {
        let mut request = Self::post(url, body, "application/json", timeout);
        request.method = Method::Put;
        request
    }

    /// A DELETE request with the standard settings.
    pub fn delete(url: Url, timeout: Option<Duration>) -> Self {
        let mut request = Self::get(url, timeout);
        request.method = Method::Delete;
        request
    }

    /// A POST request with a body in the format application/x-www-form-urlencoded.
    pub fn post_form(url: Url, body: Vec<u8>, timeout: Option<Duration>) -> Self {
        Self::post(url, body, "application/x-www-form-urlencoded", timeout)
    }

    fn post(url: Url, body: Vec<u8>, content_type: &str, timeout: Option<Duration>) -> Self {
        let mut request = Self::get(url, timeout);
        request.method = Method::Post;
        request
            .headers
            .push(("Content-Type".to_owned(), content_type.to_owned()));
        request.body = body;
        request
    }

    /// Add a header (for example the token of the native API).
    pub fn with_header(mut self, name: &str, value: String) -> Self {
        self.headers.push((name.to_owned(), value));
        self
    }

    /// Replace the `User-Agent` header on this request.
    pub fn with_user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.headers
            .retain(|(name, _)| !name.eq_ignore_ascii_case("User-Agent"));
        self.headers
            .push(("User-Agent".to_owned(), user_agent.into()));
        self
    }
}

/// The answer to a request, with any HTTP status.
#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    /// The reason phrase of the status line, for example "Not Found". It can be empty.
    pub reason: String,
    /// The address of the answer: the address of the request after the redirects.
    pub url: Url,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpResponse {
    /// The value of a header. The name is compared without case.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

/// How an exchange failed before an answer came.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportErrorKind {
    /// The TLS handshake failed because the certificate is not valid. The text is the first reason.
    /// For example: "The certificate is self-signed, and untrusted".
    Certificate,
    /// The TLS handshake failed for another reason. The text is the text of the TLS layer.
    /// A transport whose TLS layer finds that the peer does not speak TLS gives a text with the words "wrong version number". The first bytes are not a TLS record in that case.
    TlsHandshake,
    /// No connection, a refused connection, a lost connection, a time-out, or a redirect that is not allowed.
    /// The `code` is a number of [`flutterplay_types::network_code`].
    Network,
}

/// The failure of an exchange. The text can hold the address of the request: [`ApiTransport`] removes the secrets from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransportError {
    pub kind: TransportErrorKind,
    pub text: String,
    /// For the kind `Network`: the number of `network_code`. Else 0.
    pub code: i32,
    /// The address at the time of the failure, when it differs from the address of the request (after a redirect).
    pub url: Option<Url>,
}

impl TransportError {
    pub fn network(text: impl Into<String>, code: i32) -> Self {
        Self {
            kind: TransportErrorKind::Network,
            text: text.into(),
            code,
            url: None,
        }
    }

    pub fn certificate(detail: impl Into<String>) -> Self {
        Self {
            kind: TransportErrorKind::Certificate,
            text: detail.into(),
            code: 0,
            url: None,
        }
    }

    pub fn tls_handshake(text: impl Into<String>) -> Self {
        Self {
            kind: TransportErrorKind::TlsHandshake,
            text: text.into(),
            code: 0,
            url: None,
        }
    }
}

/// One HTTP exchange. The platform gives the implementation.
///
/// The request goes out when `send` is called, not when the returned future is first polled. The future only delivers the result.
/// A caller that drops the future does not stop the exchange.
/// A call that changes data on the server (a scrobble, a saved queue) reaches the server.
/// This is true also when the caller loses interest. The C++ client has the same rule.
///
/// The transport follows redirects (up to 50). It does not follow a redirect from https to http.
/// A request that says `follow_redirects` false gets the redirect answer itself.
/// It reports each HTTP status as an `HttpResponse`.
/// It does not decide if a status is an error. It never ignores a certificate error.
pub trait HttpTransport: Send + Sync {
    fn send(&self, request: HttpRequest) -> BoxFuture<Result<HttpResponse, TransportError>>;
}

/// Told about the result of each API request that went through [`ApiTransport::fetch_api`]. The error is `None` for a request that worked.
pub type ApiObserver = Arc<dyn Fn(Option<&ApiError>) + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    /// The request does not go out while the transport is blocked.
    Respect,
    /// The request goes out also while the transport is blocked. Only the health probe of the offline mode uses it.
    Bypass,
}

/// The gate, the error classification, and the observer around an [`HttpTransport`].
///
/// The gate: while the transport is blocked (the offline mode of the application), a request is not sent.
/// The caller gets the error of the kind `Offline`. A request with the mode `Bypass` goes through. This is the one place that blocks the network.
pub struct ApiTransport {
    inner: Arc<dyn HttpTransport>,
    state: Arc<State>,
}

/// The state that a pending request reads when its answer comes.
#[derive(Default)]
struct State {
    blocked: AtomicBool,
    observer: Mutex<Option<ApiObserver>>,
}

impl State {
    fn observer(&self) -> Option<ApiObserver> {
        self.observer
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

impl ApiTransport {
    pub fn new(inner: Arc<dyn HttpTransport>) -> Arc<Self> {
        Arc::new(Self {
            inner,
            state: Arc::new(State::default()),
        })
    }

    /// Block the requests or let them go out again.
    pub fn set_blocked(&self, blocked: bool) {
        self.state.blocked.store(blocked, Ordering::SeqCst);
    }

    pub fn is_blocked(&self) -> bool {
        self.state.blocked.load(Ordering::SeqCst)
    }

    /// Set the function that learns the result of each API request (not of a cover or a stream), or `None` for none.
    pub fn set_api_observer(&self, observer: Option<ApiObserver>) {
        *self
            .state
            .observer
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = observer;
    }

    /// Start a request. The request goes out now (unless the gate stops it). The result is the body or the classified error.
    /// The reads of covers and streams use this function, so a slow cover or a slow stream never counts as a failure of the server.
    pub fn fetch(
        &self,
        request: HttpRequest,
        gate: Gate,
    ) -> impl Future<Output = ApiResult<HttpResponse>> + Send + use<> {
        let request_url = request.url.clone();
        let pending = if self.is_blocked() && gate == Gate::Respect {
            None
        } else {
            Some(self.inner.send(request))
        };
        async move {
            let Some(pending) = pending else {
                return Err(offline_error());
            };
            classify(&request_url, pending.await)
        }
    }

    /// Like [`fetch`](Self::fetch) for a request of the API. The observer learns the result. The API clients use this function.
    pub fn fetch_api(
        &self,
        request: HttpRequest,
        gate: Gate,
    ) -> impl Future<Output = ApiResult<HttpResponse>> + Send + use<> {
        let pending = self.fetch(request, gate);
        let state = Arc::clone(&self.state);
        async move {
            let result = pending.await;
            if let Some(observer) = state.observer() {
                observer(result.as_ref().err());
            }
            result
        }
    }
}

impl std::fmt::Debug for ApiTransport {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ApiTransport")
            .field("blocked", &self.is_blocked())
            .finish_non_exhaustive()
    }
}

/// Append a path to the path of the base address. Example: base "https://host/nd", path "rest/ping".
pub fn append_path(base: &Url, path: &str) -> Url {
    let mut url = base.clone();
    let base_path = url.path().trim_end_matches('/').to_owned();
    url.set_path(&format!("{base_path}/{path}"));
    url
}

fn offline_error() -> ApiError {
    ApiError::new(ErrorKind::Offline, OFFLINE_TEXT, 0)
}

/// True when the text of a failed handshake shows that the peer did not answer with TLS.
/// OpenSSL gives these texts when the first bytes of the answer are not a TLS record. An example is the text of an HTTP error.
fn shows_plain_peer(text: &str) -> bool {
    let text = text.to_lowercase();
    [
        "wrong version number",
        "packet length too long",
        "unknown protocol",
        "http request",
    ]
    .iter()
    .any(|reason| text.contains(reason))
}

/// True when the server answered a plain HTTP request on a TLS port.
/// Such servers give an HTTP 400 with a text about the request and HTTPS.
/// For example: "Client sent an HTTP request to an HTTPS server." (Go) or "The plain HTTP request was sent to HTTPS port" (nginx).
fn is_plain_request_on_tls_port(status: u16, body: &[u8]) -> bool {
    fn contains(body: &[u8], needle: &[u8]) -> bool {
        body.windows(needle.len()).any(|window| window == needle)
    }
    status == 400 && contains(body, b"HTTP request") && contains(body, b"HTTPS")
}

/// Sort the outcome of an exchange: the answer with a good status, or the error of the right kind. The text of an error never holds a secret.
fn classify(
    request_url: &Url,
    outcome: Result<HttpResponse, TransportError>,
) -> ApiResult<HttpResponse> {
    match outcome {
        Ok(response) if response.status < 400 => Ok(response),
        Ok(response) => {
            let status = i32::from(response.status);
            let text = redact_text(&format!(
                "Error transferring {} - server replied: {}",
                response.url, response.reason
            ));
            if response.url.scheme() == "http"
                && is_plain_request_on_tls_port(response.status, &response.body)
            {
                return Err(ApiError::new(ErrorKind::NeedsTls, text, status));
            }
            if response.status == 401 || response.status == 403 {
                return Err(ApiError::new(ErrorKind::Auth, text, status));
            }
            Err(ApiError::new(ErrorKind::Http, text, status))
        }
        Err(error) => match error.kind {
            TransportErrorKind::Certificate => Err(ApiError::new(
                ErrorKind::Certificate,
                redact_text(&error.text),
                0,
            )),
            TransportErrorKind::TlsHandshake => {
                let scheme = error.url.as_ref().unwrap_or(request_url).scheme();
                let plain_peer = shows_plain_peer(&error.text) && scheme == "https";
                Err(ApiError::new(
                    if plain_peer {
                        ErrorKind::NotTls
                    } else {
                        ErrorKind::TlsFailed
                    },
                    redact_text(&error.text),
                    0,
                ))
            }
            TransportErrorKind::Network => Err(ApiError::new(
                ErrorKind::Network,
                redact_text(&error.text),
                error.code,
            )),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response(status: u16, url: &str, body: &str) -> HttpResponse {
        HttpResponse {
            status,
            reason: "Reason".to_owned(),
            url: Url::parse(url).unwrap(),
            headers: Vec::new(),
            body: body.as_bytes().to_vec(),
        }
    }

    #[test]
    fn append_path_keeps_the_base_path() {
        let base = Url::parse("https://host/navidrome/").unwrap();
        assert_eq!(
            append_path(&base, "rest/ping").as_str(),
            "https://host/navidrome/rest/ping"
        );
        let plain = Url::parse("http://host:4533").unwrap();
        assert_eq!(
            append_path(&plain, "rest/ping").as_str(),
            "http://host:4533/rest/ping"
        );
    }

    #[test]
    fn http_status_is_sorted_by_kind() {
        let url = Url::parse("http://host/rest/ping?u=ann&t=abc").unwrap();
        for (status, kind) in [
            (401, ErrorKind::Auth),
            (403, ErrorKind::Auth),
            (404, ErrorKind::Http),
            (500, ErrorKind::Http),
        ] {
            let error = classify(&url, Ok(response(status, url.as_str(), ""))).unwrap_err();
            assert_eq!(error.kind, kind);
            assert_eq!(error.code, i32::from(status));
            assert!(!error.detail.contains("abc"), "{}", error.detail);
        }
        assert!(classify(&url, Ok(response(204, url.as_str(), ""))).is_ok());
    }

    #[test]
    fn plain_request_on_a_tls_port_needs_tls() {
        let http = Url::parse("http://host/x").unwrap();
        let body = "Client sent an HTTP request to an HTTPS server.\n";
        assert_eq!(
            classify(&http, Ok(response(400, http.as_str(), body)))
                .unwrap_err()
                .kind,
            ErrorKind::NeedsTls
        );
        assert_eq!(
            classify(&http, Ok(response(400, http.as_str(), "Missing parameter")))
                .unwrap_err()
                .kind,
            ErrorKind::Http
        );
        let https = Url::parse("https://host/x").unwrap();
        assert_eq!(
            classify(&https, Ok(response(400, https.as_str(), body)))
                .unwrap_err()
                .kind,
            ErrorKind::Http
        );
    }

    #[test]
    fn handshake_failures_are_sorted() {
        let https = Url::parse("https://host/x").unwrap();
        let http = Url::parse("http://host/x").unwrap();
        for text in [
            "wrong version number",
            "Packet Length Too Long",
            "unknown protocol",
            "http request",
        ] {
            assert_eq!(
                classify(&https, Err(TransportError::tls_handshake(text)))
                    .unwrap_err()
                    .kind,
                ErrorKind::NotTls,
                "{text}"
            );
            // The text counts only for an https address.
            assert_eq!(
                classify(&http, Err(TransportError::tls_handshake(text)))
                    .unwrap_err()
                    .kind,
                ErrorKind::TlsFailed,
                "{text}"
            );
        }
        assert_eq!(
            classify(
                &https,
                Err(TransportError::tls_handshake("handshake failure"))
            )
            .unwrap_err()
            .kind,
            ErrorKind::TlsFailed
        );
        let certificate = classify(
            &https,
            Err(TransportError::certificate("The certificate has expired")),
        )
        .unwrap_err();
        assert_eq!(
            (certificate.kind, certificate.detail.as_str()),
            (ErrorKind::Certificate, "The certificate has expired")
        );
    }

    #[test]
    fn network_text_is_redacted() {
        let url = Url::parse("http://host/x").unwrap();
        let error = classify(
            &url,
            Err(TransportError::network(
                "error sending request for url (http://host/x?u=ann&t=abc&s=def)",
                1,
            )),
        )
        .unwrap_err();
        assert_eq!((error.kind, error.code), (ErrorKind::Network, 1));
        assert!(
            !error.detail.contains("abc")
                && !error.detail.contains("def")
                && !error.detail.contains("ann"),
            "{}",
            error.detail
        );
    }

    #[test]
    fn gate_and_observer_work_without_an_async_runtime() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};

        struct FakeTransport {
            calls: AtomicUsize,
            status: Mutex<u16>,
        }

        impl HttpTransport for FakeTransport {
            fn send(
                &self,
                request: HttpRequest,
            ) -> BoxFuture<Result<HttpResponse, TransportError>> {
                self.calls.fetch_add(1, Ordering::SeqCst);
                let status = *self.status.lock().unwrap();
                Box::pin(async move {
                    Ok(HttpResponse {
                        status,
                        reason: "Status".to_owned(),
                        url: request.url,
                        headers: Vec::new(),
                        body: b"ok".to_vec(),
                    })
                })
            }
        }

        fn block_on_ready<F: Future>(future: F) -> F::Output {
            const VTABLE: RawWakerVTable =
                RawWakerVTable::new(|p| RawWaker::new(p, &VTABLE), |_| {}, |_| {}, |_| {});
            let waker = unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) };
            let mut context = Context::from_waker(&waker);
            let mut future = std::pin::pin!(future);
            match future.as_mut().poll(&mut context) {
                Poll::Ready(value) => value,
                Poll::Pending => panic!("The fake future did not complete on the first poll."),
            }
        }

        let inner = Arc::new(FakeTransport {
            calls: AtomicUsize::new(0),
            status: Mutex::new(200),
        });
        let transport = ApiTransport::new(Arc::clone(&inner) as Arc<dyn HttpTransport>);
        let observed = Arc::new(Mutex::new(Vec::new()));
        let observed_ref = Arc::clone(&observed);
        transport.set_api_observer(Some(Arc::new(move |error| {
            observed_ref.lock().unwrap().push(error.map(|e| e.kind));
        })));

        let url = Url::parse("http://host/rest/ping").unwrap();
        transport.set_blocked(true);
        assert!(transport.is_blocked());

        // Gate::Respect returns Offline without calling the inner transport.
        let blocked =
            block_on_ready(transport.fetch_api(HttpRequest::get(url.clone(), None), Gate::Respect))
                .unwrap_err();
        assert_eq!(blocked.kind, ErrorKind::Offline);
        assert_eq!(inner.calls.load(Ordering::SeqCst), 0);

        // Gate::Bypass reaches the inner transport even when blocked.
        let bypassed =
            block_on_ready(transport.fetch_api(HttpRequest::get(url.clone(), None), Gate::Bypass))
                .unwrap();
        assert_eq!(bypassed.status, 200);
        assert_eq!(inner.calls.load(Ordering::SeqCst), 1);

        // Non-API fetch does not notify the observer.
        *inner.status.lock().unwrap() = 500;
        let non_api =
            block_on_ready(transport.fetch(HttpRequest::get(url, None), Gate::Bypass)).unwrap_err();
        assert_eq!(non_api.kind, ErrorKind::Http);

        assert_eq!(
            *observed.lock().unwrap(),
            vec![Some(ErrorKind::Offline), None]
        );
    }
}
