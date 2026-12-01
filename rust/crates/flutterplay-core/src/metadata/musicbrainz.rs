// SPDX-License-Identifier: GPL-3.0-or-later
//! MusicBrainz Web Service v2 client with strict >= 1 request/second rate limiting.

use std::sync::Arc;
use std::time::{Duration, Instant};

use flutterplay_api::{ApiTransport, Gate, HttpTransport, Url};
use flutterplay_types::ErrorKind;
use serde_json::Value;
use tokio::sync::Mutex;

use super::{DEFAULT_TIMEOUT, append_raw_path, checked_web_address, is_uuid, metadata_get};

/// Detailed artist links and tags returned by `GET /ws/2/artist/{mbid}?inc=url-rels+tags&fmt=json`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct MusicBrainzArtist {
    pub mbid: String,
    pub wikidata_id: Option<String>,
    pub wikipedia_url: Option<String>,
    pub last_fm_url: Option<String>,
    pub tags: Vec<String>,
}

pub(crate) struct MusicBrainzClient {
    transport: Arc<ApiTransport>,
    base_url: Url,
    allow_plain_http: bool,
    timeout: Duration,
    /// Minimum spacing between consecutive requests (MusicBrainz policy: 1 req/sec).
    min_interval: Duration,
    last_request: Mutex<Option<Instant>>,
}

impl MusicBrainzClient {
    pub(crate) const DEFAULT_BASE_URL: &'static str = "https://musicbrainz.org";
    pub(crate) const DEFAULT_MIN_INTERVAL: Duration = Duration::from_millis(1050);

    pub(crate) fn new(transport: Arc<dyn HttpTransport>) -> Self {
        Self {
            transport: ApiTransport::new(transport),
            base_url: Url::parse(Self::DEFAULT_BASE_URL).expect("valid MusicBrainz URL"),
            allow_plain_http: false,
            timeout: DEFAULT_TIMEOUT,
            min_interval: Self::DEFAULT_MIN_INTERVAL,
            last_request: Mutex::new(None),
        }
    }

    /// Enforce strict rate limiting across concurrent callers.
    async fn wait_rate_limit(&self) {
        if self.min_interval.is_zero() {
            return;
        }
        let mut last = self.last_request.lock().await;
        if let Some(prev) = *last {
            let elapsed = prev.elapsed();
            if elapsed < self.min_interval {
                tokio::time::sleep(self.min_interval - elapsed).await;
            }
        }
        *last = Some(Instant::now());
    }

    async fn get_json(&self, url: Url) -> Option<Value> {
        if !self.allow_plain_http && url.scheme() != "https" {
            return None;
        }
        self.wait_rate_limit().await;
        let request = metadata_get(url, self.timeout).without_redirects();
        match self.transport.fetch(request, Gate::Respect).await {
            Ok(response) if response.status == 200 => {
                serde_json::from_slice::<Value>(&response.body).ok()
            }
            Err(error) if error.kind == ErrorKind::Http && error.code == 404 => None,
            _ => None,
        }
    }

    /// Search for an artist by name and return the best matching MusicBrainz UUID (score >= 90).
    pub(crate) async fn search_artist(&self, name: &str) -> Option<String> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        let mut url = append_raw_path(&self.base_url, "ws/2/artist/");
        let query = format!("artist:\"{}\"", escape_lucene(name));
        {
            let mut pairs = url.query_pairs_mut();
            pairs.clear();
            pairs.append_pair("query", &query);
            pairs.append_pair("fmt", "json");
            pairs.append_pair("limit", "5");
        }
        let json = self.get_json(url).await?;
        parse_artist_search(&json, name)
    }

    /// Look up an artist by MBID with `inc=url-rels+tags`.
    pub(crate) async fn lookup_artist(&self, mbid: &str) -> Option<MusicBrainzArtist> {
        let mbid = mbid.trim();
        if !is_uuid(mbid) {
            return None;
        }
        let mut url = append_raw_path(&self.base_url, &format!("ws/2/artist/{mbid}"));
        {
            let mut pairs = url.query_pairs_mut();
            pairs.clear();
            pairs.append_pair("inc", "url-rels+tags");
            pairs.append_pair("fmt", "json");
        }
        let json = self.get_json(url).await?;
        parse_artist_lookup(&json, mbid)
    }

    /// Search for a release group by album title and artist name and return the best MBID.
    pub(crate) async fn search_release_group(
        &self,
        album_title: &str,
        artist_name: &str,
    ) -> Option<String> {
        let album_title = album_title.trim();
        let artist_name = artist_name.trim();
        if album_title.is_empty() {
            return None;
        }
        let mut url = append_raw_path(&self.base_url, "ws/2/release-group/");
        let query = if artist_name.is_empty() {
            format!("releasegroup:\"{}\"", escape_lucene(album_title))
        } else {
            format!(
                "releasegroup:\"{}\" AND artist:\"{}\"",
                escape_lucene(album_title),
                escape_lucene(artist_name)
            )
        };
        {
            let mut pairs = url.query_pairs_mut();
            pairs.clear();
            pairs.append_pair("query", &query);
            pairs.append_pair("fmt", "json");
            pairs.append_pair("limit", "5");
        }
        let json = self.get_json(url).await?;
        parse_release_group_search(&json, album_title)
    }
}

fn escape_lucene(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        if matches!(ch, '\\' | '"') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

fn score_of(value: &Value) -> i64 {
    if let Some(n) = value.as_i64() {
        return n;
    }
    if let Some(s) = value.as_str() {
        return s.trim().parse::<i64>().unwrap_or(0);
    }
    0
}

pub(crate) fn parse_artist_search(json: &Value, query_name: &str) -> Option<String> {
    let artists = json.get("artists")?.as_array()?;
    let mut best: Option<(bool, i64, String)> = None;
    for entry in artists {
        let Some(id) = entry.get("id").and_then(Value::as_str).map(str::trim) else {
            continue;
        };
        if !is_uuid(id) {
            continue;
        }
        let score = entry.get("score").map(score_of).unwrap_or(0);
        if score < 90 {
            continue;
        }
        let candidate_name = entry
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let exact = candidate_name.eq_ignore_ascii_case(query_name);
        let replace = match &best {
            None => true,
            Some((best_exact, best_score, _)) => {
                (exact && !*best_exact) || (exact == *best_exact && score > *best_score)
            }
        };
        if replace {
            best = Some((exact, score, id.to_ascii_lowercase()));
        }
    }
    best.map(|(_, _, id)| id)
}

pub(crate) fn parse_artist_lookup(json: &Value, fallback_mbid: &str) -> Option<MusicBrainzArtist> {
    let obj = json.as_object()?;
    let id = obj
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|id| is_uuid(id))
        .unwrap_or(fallback_mbid);
    if !is_uuid(id) {
        return None;
    }

    let mut artist = MusicBrainzArtist {
        mbid: id.to_ascii_lowercase(),
        ..MusicBrainzArtist::default()
    };

    if let Some(relations) = obj.get("relations").and_then(Value::as_array) {
        for rel in relations {
            let rel_type = rel.get("type").and_then(Value::as_str).unwrap_or_default();
            let resource = rel
                .get("url")
                .and_then(|u| u.get("resource"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim();
            if resource.is_empty() {
                continue;
            }
            match rel_type {
                "wikidata" if artist.wikidata_id.is_none() => {
                    artist.wikidata_id = extract_wikidata_qid(resource);
                }
                "wikipedia" if artist.wikipedia_url.is_none() => {
                    artist.wikipedia_url = checked_web_address(resource);
                }
                "last.fm" if artist.last_fm_url.is_none() => {
                    artist.last_fm_url = checked_web_address(resource);
                }
                _ => {}
            }
        }
    }

    if let Some(tags) = obj.get("tags").and_then(Value::as_array) {
        for tag in tags {
            if let Some(name) = tag.get("name").and_then(Value::as_str).map(str::trim)
                && !name.is_empty()
            {
                artist.tags.push(name.to_owned());
            }
        }
    }

    Some(artist)
}

pub(crate) fn parse_release_group_search(json: &Value, album_title: &str) -> Option<String> {
    let groups = json.get("release-groups")?.as_array()?;
    let mut best: Option<(bool, i64, String)> = None;
    for entry in groups {
        let Some(id) = entry.get("id").and_then(Value::as_str).map(str::trim) else {
            continue;
        };
        if !is_uuid(id) {
            continue;
        }
        let score = entry.get("score").map(score_of).unwrap_or(0);
        if score < 85 {
            continue;
        }
        let title = entry
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let exact = title.eq_ignore_ascii_case(album_title);
        let replace = match &best {
            None => true,
            Some((best_exact, best_score, _)) => {
                (exact && !*best_exact) || (exact == *best_exact && score > *best_score)
            }
        };
        if replace {
            best = Some((exact, score, id.to_ascii_lowercase()));
        }
    }
    best.map(|(_, _, id)| id)
}

/// Extract a Wikidata entity ID (e.g. `Q44190`) from a Wikidata URL.
pub(crate) fn extract_wikidata_qid(resource: &str) -> Option<String> {
    let url = Url::parse(resource).ok()?;
    let segment = url.path_segments()?.rfind(|s| !s.is_empty())?;
    let qid = segment.trim();
    if qid.len() >= 2 && qid.starts_with('Q') && qid[1..].bytes().all(|b| b.is_ascii_digit()) {
        Some(qid.to_owned())
    } else {
        None
    }
}

#[cfg(test)]
impl MusicBrainzClient {
    pub(crate) fn for_test(
        transport: Arc<dyn HttpTransport>,
        base_url: &str,
        allow_plain_http: bool,
        min_interval: Duration,
    ) -> Self {
        Self {
            base_url: Url::parse(base_url).expect("valid test URL"),
            allow_plain_http,
            min_interval,
            ..Self::new(transport)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata::USER_AGENT;
    use crate::testing::RecordingTransport;

    const MBID: &str = "a74b1b7f-71a5-4011-9441-d0b5e4122711";

    #[tokio::test]
    async fn search_artist_prefers_exact_match_with_high_score_and_sends_user_agent() {
        let transport = RecordingTransport::ok();
        transport.route(
            "",
            r#"{
                "artists": [
                    {"id": "11111111-1111-4111-8111-111111111111", "name": "Radiohead Tribute", "score": 100},
                    {"id": "a74b1b7f-71a5-4011-9441-d0b5e4122711", "name": "Radiohead", "score": 95},
                    {"id": "22222222-2222-4222-8222-222222222222", "name": "Other", "score": 80}
                ]
            }"#,
        );
        let client = MusicBrainzClient::for_test(
            transport.clone(),
            "https://musicbrainz.org",
            false,
            Duration::ZERO,
        );
        let found = client.search_artist("radiohead").await;
        assert_eq!(found.as_deref(), Some(MBID));

        let requests = transport.requests_of("");
        assert_eq!(requests.len(), 1);
        assert!(!requests[0].follow_redirects);
        assert_eq!(
            requests[0]
                .headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("User-Agent"))
                .map(|(_, v)| v.as_str()),
            Some(USER_AGENT)
        );
        assert!(USER_AGENT.contains("arae@local"));
    }

    #[tokio::test]
    async fn lookup_artist_extracts_wikidata_wikipedia_lastfm_and_tags() {
        let transport = RecordingTransport::ok();
        transport.route(
            MBID,
            r#"{
                "id": "a74b1b7f-71a5-4011-9441-d0b5e4122711",
                "relations": [
                    {"type": "wikidata", "url": {"resource": "https://www.wikidata.org/wiki/Q44190"}},
                    {"type": "wikipedia", "url": {"resource": "https://en.wikipedia.org/wiki/Radiohead"}},
                    {"type": "last.fm", "url": {"resource": "https://www.last.fm/music/Radiohead"}},
                    {"type": "official homepage", "url": {"resource": "javascript:alert(1)"}}
                ],
                "tags": [{"name": "alternative rock"}, {"name": "art rock"}]
            }"#,
        );
        let client = MusicBrainzClient::for_test(
            transport,
            "https://musicbrainz.org",
            false,
            Duration::ZERO,
        );
        let artist = client.lookup_artist(MBID).await.expect("artist");
        assert_eq!(artist.mbid, MBID);
        assert_eq!(artist.wikidata_id.as_deref(), Some("Q44190"));
        assert_eq!(
            artist.wikipedia_url.as_deref(),
            Some("https://en.wikipedia.org/wiki/Radiohead")
        );
        assert_eq!(
            artist.last_fm_url.as_deref(),
            Some("https://www.last.fm/music/Radiohead")
        );
        assert_eq!(artist.tags, vec!["alternative rock", "art rock"]);
    }

    #[tokio::test]
    async fn search_release_group_returns_best_mbid() {
        let transport = RecordingTransport::ok();
        transport.route(
            "",
            r#"{
                "release-groups": [
                    {"id": "b1392450-e666-3926-a536-22c65f834433", "title": "OK Computer", "score": 100},
                    {"id": "33333333-3333-4333-8333-333333333333", "title": "OK Computer OKNOTOK", "score": 92}
                ]
            }"#,
        );
        let client = MusicBrainzClient::for_test(
            transport,
            "https://musicbrainz.org",
            false,
            Duration::ZERO,
        );
        let rg = client
            .search_release_group("OK Computer", "Radiohead")
            .await;
        assert_eq!(rg.as_deref(), Some("b1392450-e666-3926-a536-22c65f834433"));
    }

    #[tokio::test]
    async fn rate_limiter_enforces_minimum_spacing_between_requests() {
        let transport = RecordingTransport::ok();
        let client = MusicBrainzClient::for_test(
            transport,
            "https://musicbrainz.org",
            false,
            Duration::from_millis(60),
        );
        let start = Instant::now();
        let _ = client.search_artist("One").await;
        let _ = client.search_artist("Two").await;
        assert!(
            start.elapsed() >= Duration::from_millis(55),
            "elapsed: {:?}",
            start.elapsed()
        );
    }

    #[tokio::test]
    async fn plain_http_is_refused_in_production_mode() {
        let transport = RecordingTransport::ok();
        let client = MusicBrainzClient::for_test(
            transport.clone(),
            "http://127.0.0.1:9999",
            false,
            Duration::ZERO,
        );
        assert!(client.search_artist("Radiohead").await.is_none());
        assert!(transport.requests_of("").is_empty());
    }
}
