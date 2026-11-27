// SPDX-License-Identifier: GPL-3.0-or-later
//! A transport for the unit tests: it records the requests and answers each one with a fixed body.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use flutterplay_api::{BoxFuture, HttpRequest, HttpResponse, HttpTransport, TransportError};

pub(crate) struct RecordingTransport {
    requests: Mutex<Vec<(String, String)>>,
    body: String,
    /// The body for an endpoint. An endpoint without a route gets `body`.
    routes: Mutex<HashMap<String, String>>,
    /// The number of pings that still get an answer. After them, a ping fails like a lost connection. `None` means no limit.
    pings_left: Mutex<Option<usize>>,
    /// The time that the answer of an endpoint waits.
    delays: Mutex<HashMap<String, std::time::Duration>>,
    /// The value of the header Content-Type for an endpoint.
    content_types: Mutex<HashMap<String, String>>,
    /// The endpoints that fail like a lost connection.
    failing: Mutex<std::collections::HashSet<String>>,
    /// The requests as the transport got them, with the endpoint.
    raw: Mutex<Vec<(String, HttpRequest)>>,
    /// The HTTP status for an endpoint. An endpoint without an entry gets 200.
    statuses: Mutex<HashMap<String, u16>>,
    /// The address of the answer for an endpoint. An endpoint without an entry gets the address of the request.
    answer_urls: Mutex<HashMap<String, flutterplay_api::Url>>,
    /// The bodies for the requests of an endpoint whose arguments contain a text: (endpoint, text, body). They take priority over `routes`.
    matching: Mutex<Vec<(String, String, String)>>,
}

impl RecordingTransport {
    /// Answers each request with the status "ok" and no data.
    pub(crate) fn ok() -> Arc<Self> {
        Self::answering(r#"{"subsonic-response":{"status":"ok","version":"1.16.1"}}"#)
    }

    pub(crate) fn answering(body: &str) -> Arc<Self> {
        Arc::new(Self {
            requests: Mutex::new(Vec::new()),
            body: body.to_owned(),
            routes: Mutex::default(),
            pings_left: Mutex::new(None),
            delays: Mutex::default(),
            content_types: Mutex::default(),
            failing: Mutex::default(),
            raw: Mutex::default(),
            statuses: Mutex::default(),
            answer_urls: Mutex::default(),
            matching: Mutex::default(),
        })
    }

    /// Answer the requests of an endpoint with a body.
    pub(crate) fn route(&self, endpoint: &str, body: &str) {
        self.routes
            .lock()
            .expect("lock")
            .insert(endpoint.to_owned(), body.to_owned());
    }

    /// Answer the requests of an endpoint whose arguments contain `text` with a body. Such a route takes priority over `route`.
    pub(crate) fn route_matching(&self, endpoint: &str, text: &str, body: &str) {
        self.matching.lock().expect("lock").push((
            endpoint.to_owned(),
            text.to_owned(),
            body.to_owned(),
        ));
    }

    /// Answer the requests of an endpoint with a body and a content type.
    pub(crate) fn route_typed(&self, endpoint: &str, body: &str, content_type: &str) {
        self.route(endpoint, body);
        self.content_types
            .lock()
            .expect("lock")
            .insert(endpoint.to_owned(), content_type.to_owned());
    }

    /// Answer the requests of an endpoint with a body and an HTTP status.
    pub(crate) fn route_status(&self, endpoint: &str, body: &str, status: u16) {
        self.route(endpoint, body);
        self.statuses
            .lock()
            .expect("lock")
            .insert(endpoint.to_owned(), status);
    }

    /// Let the answers of an endpoint come from another address, as after a redirect.
    pub(crate) fn answer_from(&self, endpoint: &str, url: &str) {
        self.answer_urls
            .lock()
            .expect("lock")
            .insert(endpoint.to_owned(), url.parse().expect("a valid address"));
    }

    /// The requests of an endpoint as the transport got them.
    pub(crate) fn requests_of(&self, endpoint: &str) -> Vec<HttpRequest> {
        self.raw
            .lock()
            .expect("lock")
            .iter()
            .filter(|(name, _)| name == endpoint)
            .map(|(_, request)| request.clone())
            .collect()
    }

    /// Make the requests of an endpoint fail like a lost connection, or stop that.
    pub(crate) fn fail_endpoint(&self, endpoint: &str, fail: bool) {
        let mut failing = self.failing.lock().expect("lock");
        if fail {
            failing.insert(endpoint.to_owned());
        } else {
            failing.remove(endpoint);
        }
    }

    /// Make the answers of an endpoint wait for the time.
    pub(crate) fn delay(&self, endpoint: &str, time: std::time::Duration) {
        self.delays
            .lock()
            .expect("lock")
            .insert(endpoint.to_owned(), time);
    }

    /// Let `count` pings work, then make each ping fail like a lost connection.
    pub(crate) fn fail_pings_after(&self, count: usize) {
        *self.pings_left.lock().expect("lock") = Some(count);
    }

    /// The arguments (the query and the body) of each request of an endpoint, in the order of the requests.
    pub(crate) fn queries_of(&self, endpoint: &str) -> Vec<String> {
        self.requests
            .lock()
            .expect("lock")
            .iter()
            .filter(|(name, _)| name == endpoint)
            .map(|(_, arguments)| arguments.clone())
            .collect()
    }
}

impl HttpTransport for RecordingTransport {
    fn send(&self, request: HttpRequest) -> BoxFuture<Result<HttpResponse, TransportError>> {
        let endpoint = request
            .url
            .path_segments()
            .and_then(|mut segments| segments.next_back())
            .unwrap_or_default()
            .to_owned();
        let arguments = format!(
            "{}&{}",
            request.url.query().unwrap_or_default(),
            String::from_utf8_lossy(&request.body)
        );
        self.requests
            .lock()
            .expect("lock")
            .push((endpoint.clone(), arguments.clone()));
        self.raw
            .lock()
            .expect("lock")
            .push((endpoint.clone(), request.clone()));
        if endpoint == "ping" {
            let mut left = self.pings_left.lock().expect("lock");
            if let Some(count) = left.as_mut() {
                if *count == 0 {
                    return Box::pin(async {
                        Err(TransportError::network(
                            "no connection",
                            flutterplay_types::network_code::CONNECTION_REFUSED,
                        ))
                    });
                }
                *count -= 1;
            }
        }
        if self.failing.lock().expect("lock").contains(&endpoint) {
            return Box::pin(async {
                Err(TransportError::network(
                    "no connection",
                    flutterplay_types::network_code::CONNECTION_REFUSED,
                ))
            });
        }
        let content_type = self
            .content_types
            .lock()
            .expect("lock")
            .get(&endpoint)
            .cloned();
        let matched = self
            .matching
            .lock()
            .expect("lock")
            .iter()
            .find(|(name, text, _)| *name == endpoint && arguments.contains(text.as_str()))
            .map(|(_, _, body)| body.clone());
        let body = matched
            .or_else(|| self.routes.lock().expect("lock").get(&endpoint).cloned())
            .unwrap_or_else(|| self.body.clone())
            .into_bytes();
        let status = self
            .statuses
            .lock()
            .expect("lock")
            .get(&endpoint)
            .copied()
            .unwrap_or(200);
        let answer_url = self
            .answer_urls
            .lock()
            .expect("lock")
            .get(&endpoint)
            .cloned();
        let delay = self.delays.lock().expect("lock").get(&endpoint).copied();
        Box::pin(async move {
            if let Some(delay) = delay {
                tokio::time::sleep(delay).await;
            }
            Ok(HttpResponse {
                status,
                reason: "Reason".to_owned(),
                url: answer_url.unwrap_or(request.url),
                headers: content_type
                    .map(|value| vec![("Content-Type".to_owned(), value)])
                    .unwrap_or_default(),
                body,
            })
        })
    }
}
