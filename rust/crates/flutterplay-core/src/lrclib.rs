// SPDX-License-Identifier: GPL-3.0-or-later
//! Client for the service lrclib.net (`GET /api/get`).
//!
//! Privacy: the client has its own transport wrapper. It never sends the address, the credentials, or a token of the Navidrome server.
//! A request holds only the artist, the title, the album, the length of the song, and the User-Agent.
//! The client does not follow a redirect. A redirect counts as a failure.

use std::sync::Arc;
use std::time::Duration;

use flutterplay_api::{ApiTransport, Gate, HttpRequest, HttpTransport, Url};
use flutterplay_lrc::{parse_lrc, split_plain_lyrics};
use flutterplay_types::ErrorKind;
use serde_json::Value;

use crate::lyrics::{Lyrics, LyricsSource};

/// The service accepts a length from 1 to 3600 seconds.
const MAX_DURATION_SECONDS: i64 = 3600;

/// What the service needs to know about a song.
pub(crate) struct LrclibQuery<'a> {
    pub artist: &'a str,
    pub title: &'a str,
    pub album: &'a str,
    pub duration_ms: i64,
}

/// The answer of the service. "Not found" and "failed" differ.
/// A song that has no lyrics gets a final answer. A failed request can work next time.
/// A failed request has a network error, a time-out, a redirect, an HTTP error, or an answer that is not valid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LrclibAnswer {
    Found(Lyrics),
    NotFound,
    Failed,
}

pub(crate) struct LrclibClient {
    transport: Arc<ApiTransport>,
    /// The base address of the service. Tests replace it.
    base_url: Url,
    /// The client refuses an address that is not https. Only tests set this to true.
    allow_plain_http: bool,
    timeout: Duration,
}

impl LrclibClient {
    pub(crate) const DEFAULT_BASE_URL: &'static str = "https://lrclib.net";
    pub(crate) const DEFAULT_TIMEOUT: Duration = Duration::from_millis(8000);

    /// A client for the service on the internet. It has its own transport wrapper. It has no gate and no API observer.
    pub(crate) fn new(transport: Arc<dyn HttpTransport>) -> Self {
        Self {
            transport: ApiTransport::new(transport),
            base_url: Url::parse(Self::DEFAULT_BASE_URL)
                .expect("the address of the service is valid"),
            allow_plain_http: false,
            timeout: Self::DEFAULT_TIMEOUT,
        }
    }

    /// A client for the service at `address`. `None` selects the service on the internet.
    /// Only an address from the configuration allows plain http, for example a local test server.
    #[cfg(any(test, feature = "test-hooks"))]
    pub(crate) fn with_address(transport: Arc<dyn HttpTransport>, address: Option<&str>) -> Self {
        match address {
            None => Self::new(transport),
            Some(address) => Self {
                base_url: Url::parse(address).expect("the configured address of lrclib is valid"),
                allow_plain_http: true,
                ..Self::new(transport)
            },
        }
    }

    /// The request address for a query.
    pub(crate) fn request_url(&self, query: &LrclibQuery<'_>) -> Url {
        let mut url = self.base_url.clone();
        let path = url.path().trim_end_matches('/').to_owned();
        url.set_path(&format!("{path}/api/get"));
        {
            let mut parameters = url.query_pairs_mut();
            parameters.clear();
            parameters.append_pair("artist_name", query.artist);
            parameters.append_pair("track_name", query.title);
            if !query.album.is_empty() {
                parameters.append_pair("album_name", query.album);
            }
            // The length in whole seconds, rounded. The service accepts 1 to 3600 seconds.
            let seconds = (query.duration_ms as f64 / 1000.0).round() as i64;
            if (1..=MAX_DURATION_SECONDS).contains(&seconds) {
                parameters.append_pair("duration", &seconds.to_string());
            }
        }
        url
    }

    pub(crate) async fn get(&self, query: &LrclibQuery<'_>) -> LrclibAnswer {
        let url = self.request_url(query);
        if query.artist.is_empty()
            || query.title.is_empty()
            || (!self.allow_plain_http && url.scheme() != "https")
        {
            return LrclibAnswer::Failed;
        }
        let request = HttpRequest::get(url.clone(), Some(self.timeout)).without_redirects();
        match self.transport.fetch(request, Gate::Respect).await {
            // The transport sorts a status from 400 as an error. The status 404 is the answer "no lyrics".
            Err(error) if error.kind == ErrorKind::Http && error.code == 404 => {
                LrclibAnswer::NotFound
            }
            Err(_) => LrclibAnswer::Failed,
            // A redirect answer (for example the status 302) and a status other than 200 are failures.
            Ok(response) if response.status != 200 || response.url != url => LrclibAnswer::Failed,
            Ok(response) => parse_record(&response.body),
        }
    }
}

fn text_of<'a>(record: &'a serde_json::Map<String, Value>, key: &str) -> &'a str {
    record.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn parse_record(body: &[u8]) -> LrclibAnswer {
    let Ok(Value::Object(record)) = serde_json::from_slice::<Value>(body) else {
        return LrclibAnswer::Failed;
    };
    if record.get("instrumental").and_then(Value::as_bool) == Some(true) {
        return LrclibAnswer::NotFound;
    }
    // The synced lyrics are better. A text without a valid time stamp falls back to the plain text.
    let lines = parse_lrc(text_of(&record, "syncedLyrics"));
    if !lines.is_empty() {
        return LrclibAnswer::Found(Lyrics {
            synced: true,
            lines,
            source: LyricsSource::Lrclib,
        });
    }
    let lines = split_plain_lyrics(text_of(&record, "plainLyrics"));
    if lines.is_empty() {
        return LrclibAnswer::NotFound;
    }
    LrclibAnswer::Found(Lyrics {
        synced: false,
        lines,
        source: LyricsSource::Lrclib,
    })
}

#[cfg(test)]
impl LrclibClient {
    /// A client for a test: another address, and the plain http that a local test server uses.
    pub(crate) fn for_test(
        transport: Arc<dyn HttpTransport>,
        base_url: &str,
        allow_plain_http: bool,
    ) -> Self {
        Self {
            base_url: Url::parse(base_url).expect("a valid address"),
            allow_plain_http,
            ..Self::new(transport)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::RecordingTransport;

    fn query(duration_ms: i64) -> LrclibQuery<'static> {
        LrclibQuery {
            artist: "Some Artist",
            title: "Some Title",
            album: "",
            duration_ms,
        }
    }

    fn client(transport: &Arc<RecordingTransport>) -> LrclibClient {
        LrclibClient::new(transport.clone())
    }

    #[test]
    fn the_request_has_the_artist_the_title_and_the_rounded_length() {
        let transport = RecordingTransport::ok();
        let client = client(&transport);
        let url = client.request_url(&LrclibQuery {
            album: "An Album",
            ..query(215_500)
        });
        assert_eq!(url.scheme(), "https");
        assert_eq!(url.host_str(), Some("lrclib.net"));
        assert_eq!(url.path(), "/api/get");
        let pairs: Vec<(String, String)> = url
            .query_pairs()
            .map(|(key, value)| (key.into_owned(), value.into_owned()))
            .collect();
        assert_eq!(
            pairs,
            [
                ("artist_name".to_owned(), "Some Artist".to_owned()),
                ("track_name".to_owned(), "Some Title".to_owned()),
                ("album_name".to_owned(), "An Album".to_owned()),
                ("duration".to_owned(), "216".to_owned()),
            ]
        );
        // Without an album, and with a length that the service does not accept, the request leaves them out.
        for duration_ms in [0, 400, 3_600_600] {
            let url = client.request_url(&query(duration_ms));
            let text = url.query().unwrap_or_default();
            assert!(
                !text.contains("album_name") && !text.contains("duration"),
                "{text}"
            );
        }
        assert!(
            client
                .request_url(&query(3_600_400))
                .query()
                .is_some_and(|text| text.contains("duration=3600"))
        );
    }

    #[test]
    fn a_base_address_with_a_path_keeps_the_path() {
        let transport = RecordingTransport::ok();
        let client = LrclibClient::for_test(transport, "https://example.org/lrc/", false);
        assert_eq!(client.request_url(&query(0)).path(), "/lrc/api/get");
    }

    #[test]
    fn the_defaults_are_https_and_eight_seconds() {
        let transport = RecordingTransport::ok();
        let client = client(&transport);
        assert_eq!(client.base_url.as_str(), "https://lrclib.net/");
        assert!(!client.allow_plain_http);
        assert_eq!(client.timeout, Duration::from_millis(8000));
    }

    async fn answer(body: &str) -> LrclibAnswer {
        let transport = RecordingTransport::ok();
        transport.route("get", body);
        client(&transport).get(&query(0)).await
    }

    #[tokio::test]
    async fn the_synced_lyrics_come_first_then_the_plain_lyrics() {
        let LrclibAnswer::Found(synced) =
            answer(r#"{"syncedLyrics":"[00:01.00]one\n[00:02.00]two","plainLyrics":"x"}"#).await
        else {
            panic!("found");
        };
        assert!(synced.synced);
        assert_eq!(synced.source, LyricsSource::Lrclib);
        assert_eq!(synced.lines.len(), 2);
        // A text without a time stamp falls back to the plain text.
        let LrclibAnswer::Found(plain) =
            answer(r#"{"syncedLyrics":"no stamp","plainLyrics":"one\ntwo\nthree"}"#).await
        else {
            panic!("found");
        };
        assert!(!plain.synced);
        assert_eq!(plain.lines.len(), 3);
    }

    #[tokio::test]
    async fn an_instrumental_record_and_a_record_without_lyrics_are_not_found() {
        assert_eq!(
            answer(r#"{"instrumental":true,"plainLyrics":"x"}"#).await,
            LrclibAnswer::NotFound
        );
        assert_eq!(
            answer(r#"{"syncedLyrics":null,"plainLyrics":""}"#).await,
            LrclibAnswer::NotFound
        );
    }

    #[tokio::test]
    async fn an_answer_that_is_no_record_is_a_failure() {
        assert_eq!(answer("not json").await, LrclibAnswer::Failed);
        assert_eq!(answer("[1,2]").await, LrclibAnswer::Failed);
    }

    #[tokio::test]
    async fn an_empty_artist_or_title_and_an_address_that_is_not_https_make_no_request() {
        let transport = RecordingTransport::ok();
        let client = client(&transport);
        for (artist, title) in [("", "Title"), ("Artist", "")] {
            let query = LrclibQuery {
                artist,
                title,
                album: "",
                duration_ms: 0,
            };
            assert_eq!(client.get(&query).await, LrclibAnswer::Failed);
        }
        let plain = LrclibClient::for_test(transport.clone(), "http://127.0.0.1:9", false);
        assert_eq!(plain.get(&query(0)).await, LrclibAnswer::Failed);
        assert!(transport.queries_of("get").is_empty());
        // A test client can allow plain http.
        let allowed = LrclibClient::for_test(transport.clone(), "http://127.0.0.1:9", true);
        allowed.get(&query(0)).await;
        assert_eq!(transport.queries_of("get").len(), 1);
    }

    #[tokio::test]
    async fn the_status_404_is_not_found_and_another_status_is_a_failure() {
        let transport = RecordingTransport::ok();
        transport.route_status("get", "", 404);
        assert_eq!(
            client(&transport).get(&query(0)).await,
            LrclibAnswer::NotFound
        );
        for status in [500, 403, 302, 204] {
            transport.route_status("get", "{}", status);
            assert_eq!(
                client(&transport).get(&query(0)).await,
                LrclibAnswer::Failed,
                "{status}"
            );
        }
        transport.fail_endpoint("get", true);
        assert_eq!(
            client(&transport).get(&query(0)).await,
            LrclibAnswer::Failed
        );
    }

    #[tokio::test]
    async fn an_answer_from_another_address_is_a_redirect_and_a_failure() {
        let transport = RecordingTransport::ok();
        transport.route("get", r#"{"plainLyrics":"redirected"}"#);
        transport.answer_from("get", "https://elsewhere.example/api/get");
        assert_eq!(
            client(&transport).get(&query(0)).await,
            LrclibAnswer::Failed
        );
    }

    #[tokio::test]
    async fn the_request_does_not_follow_redirects_and_has_no_secret() {
        let transport = RecordingTransport::ok();
        let client = client(&transport);
        client.get(&query(0)).await;
        let requests = transport.requests_of("get");
        assert_eq!(requests.len(), 1);
        assert!(!requests[0].follow_redirects);
        assert!(requests[0].headers.iter().all(|(name, _)| {
            let name = name.to_ascii_lowercase();
            name != "authorization" && name != "cookie"
        }));
        assert_eq!(
            requests[0]
                .headers
                .iter()
                .find(|(name, _)| name == "User-Agent")
                .map(|(_, value)| value.as_str()),
            Some("flutterplay")
        );
        assert_eq!(requests[0].timeout, Duration::from_millis(8000));
    }
}
