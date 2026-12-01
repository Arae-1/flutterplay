// SPDX-License-Identifier: GPL-3.0-or-later
//! ListenBrainz Labs API client for similar artists.

use std::sync::Arc;
use std::time::Duration;

use flutterplay_api::{ApiTransport, Gate, HttpTransport, Url};
use serde_json::Value;

use super::{DEFAULT_TIMEOUT, append_raw_path, is_uuid, metadata_get};

/// A similar artist returned by ListenBrainz Labs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SimilarArtistHit {
    pub name: String,
    pub mbid: String,
    pub score: i64,
}

pub(crate) struct ListenBrainzClient {
    transport: Arc<ApiTransport>,
    base_url: Url,
    allow_plain_http: bool,
    timeout: Duration,
}

impl ListenBrainzClient {
    pub(crate) const DEFAULT_BASE_URL: &'static str = "https://labs.api.listenbrainz.org";
    pub(crate) const SIMILAR_ALGORITHM: &'static str = "session_based_days_7500_session_300_contribution_5_threshold_10_limit_100_filter_True_skip_30";

    pub(crate) fn new(transport: Arc<dyn HttpTransport>) -> Self {
        Self {
            transport: ApiTransport::new(transport),
            base_url: Url::parse(Self::DEFAULT_BASE_URL).expect("valid ListenBrainz URL"),
            allow_plain_http: false,
            timeout: DEFAULT_TIMEOUT,
        }
    }

    /// Fetch similar artists for a MusicBrainz artist UUID, ordered by descending similarity score.
    pub(crate) async fn similar_artists(&self, mbid: &str) -> Vec<SimilarArtistHit> {
        let mbid = mbid.trim();
        if !is_uuid(mbid) {
            return Vec::new();
        }
        let mut url = append_raw_path(&self.base_url, "similar-artists/json");
        {
            let mut pairs = url.query_pairs_mut();
            pairs.clear();
            pairs.append_pair("artist_mbids", mbid);
            pairs.append_pair("algorithm", Self::SIMILAR_ALGORITHM);
        }
        if !self.allow_plain_http && url.scheme() != "https" {
            return Vec::new();
        }
        let request = metadata_get(url, self.timeout).without_redirects();
        let Ok(response) = self.transport.fetch(request, Gate::Respect).await else {
            return Vec::new();
        };
        if response.status != 200 {
            return Vec::new();
        }
        let Ok(json) = serde_json::from_slice::<Value>(&response.body) else {
            return Vec::new();
        };
        parse_similar_artists(&json)
    }
}

pub(crate) fn parse_similar_artists(json: &Value) -> Vec<SimilarArtistHit> {
    let Some(items) = json.as_array() else {
        return Vec::new();
    };
    let mut hits: Vec<SimilarArtistHit> = items
        .iter()
        .filter_map(|item| {
            let name = item.get("name")?.as_str()?.trim();
            if name.is_empty() {
                return None;
            }
            let mbid = item
                .get("artist_mbid")
                .or_else(|| item.get("mbid"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|id| is_uuid(id))
                .map(str::to_ascii_lowercase)
                .unwrap_or_default();
            let score = item
                .get("score")
                .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f.round() as i64)))
                .unwrap_or(0);
            Some(SimilarArtistHit {
                name: name.to_owned(),
                mbid,
                score,
            })
        })
        .collect();
    hits.sort_by_key(|a| std::cmp::Reverse(a.score));
    hits
}

#[cfg(test)]
impl ListenBrainzClient {
    pub(crate) fn for_test(
        transport: Arc<dyn HttpTransport>,
        base_url: &str,
        allow_plain_http: bool,
    ) -> Self {
        Self {
            base_url: Url::parse(base_url).expect("valid test URL"),
            allow_plain_http,
            ..Self::new(transport)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::RecordingTransport;

    const MBID: &str = "a74b1b7f-71a5-4011-9441-d0b5e4122711";

    #[tokio::test]
    async fn similar_artists_parses_and_sorts_by_score_descending() {
        let transport = RecordingTransport::ok();
        transport.route(
            "json",
            r#"[
                {"name": "Blur", "artist_mbid": "ba853904-ae25-4ebb-89d6-c44cfbd71bd2", "score": 520},
                {"name": "Thom Yorke", "artist_mbid": "8ed2e0b3-aa4c-4e13-bec3-dc7393ed4d6b", "score": 1240},
                {"name": "", "artist_mbid": "bad", "score": 9999}
            ]"#,
        );
        let client = ListenBrainzClient::new(transport.clone());
        let hits = client.similar_artists(MBID).await;
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].name, "Thom Yorke");
        assert_eq!(hits[0].score, 1240);
        assert_eq!(hits[1].name, "Blur");
        assert_eq!(hits[1].score, 520);

        let queries = transport.queries_of("json");
        assert_eq!(queries.len(), 1);
        assert!(queries[0].contains(&format!("artist_mbids={MBID}")));
        assert!(queries[0].contains("algorithm=session_based_days_7500"));
    }

    #[tokio::test]
    async fn invalid_mbid_makes_no_request() {
        let transport = RecordingTransport::ok();
        let client = ListenBrainzClient::new(transport.clone());
        assert!(client.similar_artists("not-a-uuid").await.is_empty());
        assert!(transport.queries_of("json").is_empty());
    }
}
