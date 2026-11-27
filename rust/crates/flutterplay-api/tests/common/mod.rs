// SPDX-License-Identifier: GPL-3.0-or-later
//! A small HTTP server on the loopback interface for tests. It is the Rust port of the C++ `MockHttpServer`.
//! It handles one request for each connection. With TLS it uses the self-signed test certificate of the C++ tests.
#![allow(dead_code)]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use flutterplay_api::query::{decode_component, parse_query};
use flutterplay_api::{ApiTransport, ReqwestTransport};
use flutterplay_types::ServerProfile;
use rustls::ServerConfig;
use rustls::crypto::aws_lc_rs::default_provider;
use rustls_pki_types::pem::PemObject;
use rustls_pki_types::{CertificateDer, PrivateKeyDer};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::task::JoinSet;
use tokio_rustls::TlsAcceptor;

pub const USER: &str = "ann";
pub const PASSWORD: &str = "correct horse";

const TEST_CERTIFICATE: &[u8] = include_bytes!("../data/testcert.pem");
const TEST_KEY: &[u8] = include_bytes!("../data/testkey.pem");

#[derive(Debug, Clone, Default)]
pub struct MockRequest {
    pub method: String,
    pub path: String,
    /// The items of the query, decoded.
    pub query: Vec<(String, String)>,
    /// The names are in lower case.
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

impl MockRequest {
    pub fn query_value(&self, key: &str) -> String {
        self.query_values(key)
            .into_iter()
            .next()
            .unwrap_or_default()
    }

    pub fn query_values(&self, key: &str) -> Vec<String> {
        self.query
            .iter()
            .filter(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
            .collect()
    }

    pub fn has_query_item(&self, key: &str) -> bool {
        self.query.iter().any(|(k, _)| k == key)
    }

    pub fn header(&self, name: &str) -> &str {
        self.headers.get(name).map_or("", String::as_str)
    }

    /// The items of the body, when it is a form.
    pub fn body_items(&self) -> Vec<(String, String)> {
        parse_query(&String::from_utf8_lossy(&self.body))
    }

    pub fn body_value(&self, key: &str) -> String {
        self.body_items()
            .into_iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
            .unwrap_or_default()
    }

    pub fn has_body_item(&self, key: &str) -> bool {
        self.body_items().iter().any(|(k, _)| k == key)
    }

    pub fn body_values(&self, key: &str) -> Vec<String> {
        self.body_items()
            .into_iter()
            .filter(|(k, _)| k == key)
            .map(|(_, v)| v)
            .collect()
    }
}

#[derive(Debug, Clone)]
pub struct MockResponse {
    pub status: u16,
    pub body: Vec<u8>,
    pub content_type: String,
    pub headers: Vec<(String, String)>,
    /// The server waits this long before it sends the answer.
    pub delay: Duration,
    /// The answer has no "Content-Length". The body goes out in chunks ("Transfer-Encoding: chunked").
    pub unsized_body: bool,
    /// For an unsized answer: the rate of the body in bytes each second. 0 sends the whole body at once.
    pub bytes_per_second: usize,
    /// The server sends only this many bytes of the body and then closes the connection.
    pub cut_body_after: Option<usize>,
}

impl Default for MockResponse {
    fn default() -> Self {
        Self {
            status: 200,
            body: Vec::new(),
            content_type: "application/json".to_owned(),
            headers: Vec::new(),
            delay: Duration::ZERO,
            unsized_body: false,
            bytes_per_second: 0,
            cut_body_after: None,
        }
    }
}

impl MockResponse {
    /// A JSON answer with the status 200.
    pub fn json(body: impl Into<Vec<u8>>) -> Self {
        Self {
            body: body.into(),
            ..Self::default()
        }
    }

    /// An answer with a status and the body "".
    pub fn status(status: u16) -> Self {
        Self {
            status,
            ..Self::default()
        }
    }

    pub fn with_header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }
}

type Handler = Box<dyn Fn(&MockRequest) -> MockResponse + Send + Sync>;

struct Shared {
    handler: Mutex<Option<Handler>>,
    requests: Mutex<Vec<MockRequest>>,
}

pub struct MockServer {
    port: u16,
    tls: bool,
    shared: Arc<Shared>,
    task: tokio::task::JoinHandle<()>,
}

impl MockServer {
    /// Start to listen on a free port of the loopback interface.
    pub async fn start() -> Self {
        Self::start_with(false).await
    }

    pub async fn start_tls() -> Self {
        Self::start_with(true).await
    }

    async fn start_with(tls: bool) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .expect("the test server can listen");
        let port = listener
            .local_addr()
            .expect("the listener has an address")
            .port();
        let shared = Arc::new(Shared {
            handler: Mutex::new(None),
            requests: Mutex::new(Vec::new()),
        });
        let acceptor = tls.then(tls_acceptor);
        let task = tokio::spawn(accept_loop(listener, acceptor, Arc::clone(&shared)));
        Self {
            port,
            tls,
            shared,
            task,
        }
    }

    /// Stop to listen. A later request to the address fails with "connection refused". The connections that are open end.
    pub fn stop(&self) {
        self.task.abort();
    }

    /// The base address of the server, for example "http://127.0.0.1:41234".
    pub fn url(&self) -> String {
        format!(
            "{}://127.0.0.1:{}",
            if self.tls { "https" } else { "http" },
            self.port
        )
    }

    pub fn set_handler(
        &self,
        handler: impl Fn(&MockRequest) -> MockResponse + Send + Sync + 'static,
    ) {
        *self.shared.handler.lock().unwrap() = Some(Box::new(handler));
    }

    /// All requests that the server has received, in order.
    pub fn requests(&self) -> Vec<MockRequest> {
        self.shared.requests.lock().unwrap().clone()
    }

    pub fn clear_requests(&self) {
        self.shared.requests.lock().unwrap().clear();
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn tls_acceptor() -> TlsAcceptor {
    let certificates = vec![
        CertificateDer::from_pem_slice(TEST_CERTIFICATE).expect("the test certificate is valid"),
    ];
    let key = PrivateKeyDer::from_pem_slice(TEST_KEY).expect("the test key is valid");
    let config = ServerConfig::builder_with_provider(Arc::new(default_provider()))
        .with_safe_default_protocol_versions()
        .expect("the protocol versions are supported")
        .with_no_client_auth()
        .with_single_cert(certificates, key)
        .expect("the test certificate fits the key");
    TlsAcceptor::from(Arc::new(config))
}

async fn accept_loop(listener: TcpListener, acceptor: Option<TlsAcceptor>, shared: Arc<Shared>) {
    // The tasks of the connections end with this task: a `JoinSet` aborts its tasks when it is dropped.
    let mut connections = JoinSet::new();
    loop {
        let Ok((stream, _)) = listener.accept().await else {
            continue;
        };
        let acceptor = acceptor.clone();
        let shared = Arc::clone(&shared);
        connections.spawn(async move {
            match acceptor {
                Some(acceptor) => {
                    if let Ok(stream) = acceptor.accept(stream).await {
                        serve(stream, false, &shared).await;
                    }
                }
                None => serve(stream, true, &shared).await,
            }
        });
    }
}

fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        206 => "Partial Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        416 => "Range Not Satisfiable",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "Status",
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// Read one request from the buffer when it is complete.
fn parse_request(buffer: &[u8]) -> Option<MockRequest> {
    let header_end = find(buffer, b"\r\n\r\n")?;
    let head = String::from_utf8_lossy(&buffer[..header_end]).into_owned();
    let mut lines = head.split('\n');
    let request_line = lines.next()?.trim();
    let mut parts = request_line.split(' ');
    let method = parts.next()?.to_owned();
    let target = parts.next()?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut request = MockRequest {
        method,
        path: decode_component(path),
        query: parse_query(query),
        ..MockRequest::default()
    };
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            request
                .headers
                .insert(name.trim().to_lowercase(), value.trim().to_owned());
        }
    }
    let length: usize = request
        .headers
        .get("content-length")
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    let body = &buffer[header_end + 4..];
    if body.len() < length {
        return None;
    }
    request.body = body[..length].to_vec();
    Some(request)
}

async fn serve<S: AsyncRead + AsyncWrite + Unpin>(mut stream: S, plain: bool, shared: &Shared) {
    let mut buffer = Vec::new();
    let request = loop {
        let mut chunk = [0u8; 4096];
        let Ok(count) = stream.read(&mut chunk).await else {
            return;
        };
        if count == 0 {
            return;
        }
        buffer.extend_from_slice(&chunk[..count]);
        if plain && buffer.first() == Some(&0x16) {
            // A TLS client hello. Many servers answer this with a plain HTTP error, and the client then sees no TLS record.
            let _ = stream
                .write_all(
                    b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .await;
            let _ = stream.shutdown().await;
            return;
        }
        if let Some(request) = parse_request(&buffer) {
            break request;
        }
    };
    shared.requests.lock().unwrap().push(request.clone());
    let response = {
        let handler = shared.handler.lock().unwrap();
        handler
            .as_ref()
            .map_or_else(|| MockResponse::status(404), |handler| handler(&request))
    };
    if !response.delay.is_zero() {
        tokio::time::sleep(response.delay).await;
    }
    if response.unsized_body {
        send_unsized(&mut stream, &response).await;
        return;
    }
    let body = match response.cut_body_after {
        Some(limit) => &response.body[..limit.min(response.body.len())],
        None => &response.body[..],
    };
    let mut reply = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n",
        response.status,
        reason_phrase(response.status),
        response.content_type,
        response.body.len()
    );
    for (name, value) in &response.headers {
        reply.push_str(&format!("{name}: {value}\r\n"));
    }
    reply.push_str("\r\n");
    let mut bytes = reply.into_bytes();
    bytes.extend_from_slice(body);
    let _ = stream.write_all(&bytes).await;
    let _ = stream.shutdown().await;
}

async fn send_unsized<S: AsyncWrite + Unpin>(stream: &mut S, response: &MockResponse) {
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nAccept-Ranges: none\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n",
        response.status,
        reason_phrase(response.status),
        response.content_type
    );
    for (name, value) in &response.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    if stream.write_all(head.as_bytes()).await.is_err() {
        return;
    }
    // A slice is the data of 50 ms.
    let slice_ms = 50;
    let limit = response
        .cut_body_after
        .map_or(response.body.len(), |cut| cut.min(response.body.len()));
    let cut = limit < response.body.len();
    let body = &response.body[..limit];
    let slice_bytes = if response.bytes_per_second > 0 {
        (response.bytes_per_second * slice_ms / 1000).max(1)
    } else {
        body.len().max(1)
    };
    for slice in body.chunks(slice_bytes) {
        let mut chunk = format!("{:x}\r\n", slice.len()).into_bytes();
        chunk.extend_from_slice(slice);
        chunk.extend_from_slice(b"\r\n");
        if stream.write_all(&chunk).await.is_err() {
            return;
        }
        if response.bytes_per_second > 0 {
            tokio::time::sleep(Duration::from_millis(slice_ms as u64)).await;
        }
    }
    if !cut {
        let _ = stream.write_all(b"0\r\n\r\n").await;
    }
    let _ = stream.shutdown().await;
}

/// The transport for a test: the default transport on the runtime of the test.
pub fn api_transport() -> Arc<ApiTransport> {
    let transport =
        ReqwestTransport::new(tokio::runtime::Handle::current()).expect("the HTTP client starts");
    ApiTransport::new(Arc::new(transport))
}

pub fn profile_for(url: &str) -> ServerProfile {
    ServerProfile::new(url, USER)
}
