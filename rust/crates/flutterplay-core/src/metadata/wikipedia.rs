// SPDX-License-Identifier: GPL-3.0-or-later
//! Wikidata + Wikipedia REST API client for artist biographies, Wikipedia URLs, and portrait images.

use std::fmt::Write as _;
use std::sync::Arc;
use std::time::Duration;

use flutterplay_api::{ApiTransport, Gate, HttpTransport, Url};
use md5::{Digest, Md5};
use serde_json::Value;

use super::{
    DEFAULT_TIMEOUT, append_raw_path, checked_web_address, encode_path_segment, metadata_get,
};

/// Information extracted from Wikidata (`wbgetentities`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct WikidataEntity {
    pub enwiki_title: Option<String>,
    pub p18_image_url: Option<String>,
}

/// Information extracted from Wikipedia REST API (`/api/rest_v1/page/summary/{title}`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct WikipediaSummary {
    pub biography: String,
    pub wikipedia_url: String,
    pub image_url: String,
}

pub(crate) struct WikipediaClient {
    transport: Arc<ApiTransport>,
    wikidata_base_url: Url,
    wikipedia_base_url: Url,
    allow_plain_http: bool,
    timeout: Duration,
}

impl WikipediaClient {
    pub(crate) const DEFAULT_WIKIDATA_BASE_URL: &'static str = "https://www.wikidata.org";
    pub(crate) const DEFAULT_WIKIPEDIA_BASE_URL: &'static str = "https://en.wikipedia.org";

    pub(crate) fn new(transport: Arc<dyn HttpTransport>) -> Self {
        Self {
            transport: ApiTransport::new(transport),
            wikidata_base_url: Url::parse(Self::DEFAULT_WIKIDATA_BASE_URL)
                .expect("valid Wikidata URL"),
            wikipedia_base_url: Url::parse(Self::DEFAULT_WIKIPEDIA_BASE_URL)
                .expect("valid Wikipedia URL"),
            allow_plain_http: false,
            timeout: DEFAULT_TIMEOUT,
        }
    }

    async fn get_json(&self, url: Url, allow_redirects: bool) -> Option<Value> {
        if !self.allow_plain_http && url.scheme() != "https" {
            return None;
        }
        let mut request = metadata_get(url, self.timeout);
        if !allow_redirects {
            request = request.without_redirects();
        }
        match self.transport.fetch(request, Gate::Respect).await {
            Ok(response) if response.status == 200 => {
                serde_json::from_slice::<Value>(&response.body).ok()
            }
            _ => None,
        }
    }

    /// Fetch English Wikipedia title and P18 Wikimedia Commons thumbnail URL for a Wikidata QID.
    pub(crate) async fn fetch_from_wikidata(&self, qid: &str) -> Option<WikidataEntity> {
        let qid = qid.trim();
        if !is_valid_qid(qid) {
            return None;
        }
        let mut url = append_raw_path(&self.wikidata_base_url, "w/api.php");
        {
            let mut pairs = url.query_pairs_mut();
            pairs.clear();
            pairs.append_pair("action", "wbgetentities");
            pairs.append_pair("ids", qid);
            pairs.append_pair("props", "claims|sitelinks");
            pairs.append_pair("format", "json");
        }
        let json = self.get_json(url, false).await?;
        parse_wikidata_entity(&json, qid)
    }

    /// Fetch plain-text extract, desktop Wikipedia URL, and thumbnail image URL from Wikipedia REST v1.
    pub(crate) async fn fetch_page_summary(&self, title: &str) -> Option<WikipediaSummary> {
        let title = title.trim();
        if title.is_empty() {
            return None;
        }
        let normalized = title.replace(' ', "_");
        let encoded = encode_path_segment(&normalized);
        let url = append_raw_path(
            &self.wikipedia_base_url,
            &format!("api/rest_v1/page/summary/{encoded}"),
        );
        // Wikipedia REST API may redirect normalized/alias titles (301/302).
        let json = self.get_json(url, true).await?;
        parse_page_summary(&json)
    }
}

fn is_valid_qid(qid: &str) -> bool {
    qid.len() >= 2 && qid.starts_with('Q') && qid[1..].bytes().all(|b| b.is_ascii_digit())
}

/// Format a Wikimedia Commons filename from Wikidata P18 into a 500px MD5-sharded thumbnail URL.
pub(crate) fn commons_thumb_url(filename: &str) -> Option<String> {
    let normalized = filename.trim().replace(' ', "_");
    if normalized.is_empty() || normalized.contains('/') {
        return None;
    }
    let digest = Md5::digest(normalized.as_bytes());
    let mut hex = String::with_capacity(32);
    for byte in digest {
        let _ = write!(hex, "{byte:02x}");
    }
    let a = &hex[0..1];
    let b = &hex[0..2];
    let encoded = encode_path_segment(&normalized);
    let url = format!(
        "https://upload.wikimedia.org/wikipedia/commons/thumb/{a}/{b}/{encoded}/500px-{encoded}"
    );
    checked_web_address(&url)
}

pub(crate) fn parse_wikidata_entity(json: &Value, qid: &str) -> Option<WikidataEntity> {
    let entity = json.get("entities")?.get(qid)?;
    let enwiki_title = entity
        .get("sitelinks")
        .and_then(|s| s.get("enwiki"))
        .and_then(|w| w.get("title"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    let p18_image_url = entity
        .get("claims")
        .and_then(|c| c.get("P18"))
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(|claim| claim.get("mainsnak"))
        .and_then(|snak| snak.get("datavalue"))
        .and_then(|dv| dv.get("value"))
        .and_then(Value::as_str)
        .and_then(commons_thumb_url);

    if enwiki_title.is_none() && p18_image_url.is_none() {
        return None;
    }
    Some(WikidataEntity {
        enwiki_title,
        p18_image_url,
    })
}

pub(crate) fn parse_page_summary(json: &Value) -> Option<WikipediaSummary> {
    let obj = json.as_object()?;
    let biography = obj
        .get("extract")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default()
        .to_owned();
    let image_url = obj
        .get("thumbnail")
        .and_then(|t| t.get("source"))
        .and_then(Value::as_str)
        .and_then(checked_web_address)
        .unwrap_or_default();
    let wikipedia_url = obj
        .get("content_urls")
        .and_then(|c| c.get("desktop"))
        .and_then(|d| d.get("page"))
        .and_then(Value::as_str)
        .and_then(checked_web_address)
        .unwrap_or_default();

    if biography.is_empty() && image_url.is_empty() && wikipedia_url.is_empty() {
        return None;
    }
    Some(WikipediaSummary {
        biography,
        wikipedia_url,
        image_url,
    })
}

/// Extract an English Wikipedia page title from a Wikipedia article URL (e.g. `https://en.wikipedia.org/wiki/Radiohead`).
pub(crate) fn title_from_wikipedia_url(raw_url: &str) -> Option<String> {
    let url = Url::parse(raw_url).ok()?;
    let host = url.host_str()?;
    if !host.ends_with("wikipedia.org") {
        return None;
    }
    let path = url.path();
    let title = path.strip_prefix("/wiki/")?;
    if title.is_empty() {
        return None;
    }
    Some(percent_decode_utf8(title))
}

fn percent_decode_utf8(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
impl WikipediaClient {
    pub(crate) fn for_test(
        transport: Arc<dyn HttpTransport>,
        wikidata_base_url: &str,
        wikipedia_base_url: &str,
        allow_plain_http: bool,
    ) -> Self {
        Self {
            wikidata_base_url: Url::parse(wikidata_base_url).expect("valid test URL"),
            wikipedia_base_url: Url::parse(wikipedia_base_url).expect("valid test URL"),
            allow_plain_http,
            ..Self::new(transport)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::RecordingTransport;

    #[test]
    fn commons_thumb_url_computes_md5_shards_and_encodes_spaces() {
        // MD5("Radiohead_2006.jpg") -> check deterministic sharding and URL encoding
        let url = commons_thumb_url("Radiohead 2006.jpg").expect("thumb url");
        assert!(url.starts_with("https://upload.wikimedia.org/wikipedia/commons/thumb/"));
        assert!(url.ends_with("/Radiohead_2006.jpg/500px-Radiohead_2006.jpg"));
        // Verify MD5 shard of "A.jpg": md5("A.jpg") = 824e... -> /8/82/
        let a_url = commons_thumb_url("A.jpg").expect("a url");
        let digest = Md5::digest(b"A.jpg");
        let prefix = format!(
            "https://upload.wikimedia.org/wikipedia/commons/thumb/{:x}/{:02x}/A.jpg/500px-A.jpg",
            digest[0] >> 4,
            digest[0]
        );
        assert_eq!(a_url, prefix);
    }

    #[tokio::test]
    async fn fetch_from_wikidata_parses_sitelink_and_p18() {
        let transport = RecordingTransport::ok();
        transport.route(
            "api.php",
            r#"{
                "entities": {
                    "Q44190": {
                        "sitelinks": {"enwiki": {"title": "Radiohead"}},
                        "claims": {
                            "P18": [{
                                "mainsnak": {
                                    "datavalue": {"value": "Radiohead 2006.jpg"}
                                }
                            }]
                        }
                    }
                }
            }"#,
        );
        let client = WikipediaClient::new(transport);
        let entity = client.fetch_from_wikidata("Q44190").await.expect("entity");
        assert_eq!(entity.enwiki_title.as_deref(), Some("Radiohead"));
        assert!(
            entity
                .p18_image_url
                .as_deref()
                .is_some_and(|u| u.contains("500px-Radiohead_2006.jpg"))
        );
    }

    #[tokio::test]
    async fn fetch_page_summary_parses_extract_thumbnail_and_desktop_url() {
        let transport = RecordingTransport::ok();
        transport.route(
            "Radiohead",
            r#"{
                "extract": "Radiohead are an English rock band formed in Abingdon, Oxfordshire, in 1985.",
                "thumbnail": {"source": "https://upload.wikimedia.org/wikipedia/commons/thumb/a/ab/Radiohead.jpg/320px-Radiohead.jpg"},
                "content_urls": {"desktop": {"page": "https://en.wikipedia.org/wiki/Radiohead"}}
            }"#,
        );
        let client = WikipediaClient::new(transport);
        let summary = client
            .fetch_page_summary("Radiohead")
            .await
            .expect("summary");
        assert!(
            summary
                .biography
                .starts_with("Radiohead are an English rock band")
        );
        assert_eq!(
            summary.wikipedia_url,
            "https://en.wikipedia.org/wiki/Radiohead"
        );
        assert_eq!(
            summary.image_url,
            "https://upload.wikimedia.org/wikipedia/commons/thumb/a/ab/Radiohead.jpg/320px-Radiohead.jpg"
        );
    }

    #[test]
    fn title_from_wikipedia_url_decodes_percent_encoding() {
        assert_eq!(
            title_from_wikipedia_url("https://en.wikipedia.org/wiki/Bj%C3%B6rk").as_deref(),
            Some("Björk")
        );
        assert_eq!(
            title_from_wikipedia_url("https://example.com/wiki/Foo"),
            None
        );
    }
}
