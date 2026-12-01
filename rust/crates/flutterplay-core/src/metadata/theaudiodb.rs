// SPDX-License-Identifier: GPL-3.0-or-later
//! TheAudioDB API client (`https://www.theaudiodb.com`).
//!
//! Privacy: custom API keys are never logged or included in error strings.

use std::sync::Arc;
use std::time::Duration;

use flutterplay_api::{ApiTransport, Gate, HttpTransport, Url};
use serde_json::Value;

use super::{
    DEFAULT_TIMEOUT, append_raw_path, checked_web_address, encode_path_segment, is_uuid,
    metadata_get,
};

/// Artist metadata returned by TheAudioDB.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct AudioDbArtist {
    pub biography: String,
    pub image_url: String,
    pub musicbrainz_id: String,
}

pub(crate) struct TheAudioDbClient {
    transport: Arc<ApiTransport>,
    base_url: Url,
    allow_plain_http: bool,
    timeout: Duration,
}

impl TheAudioDbClient {
    pub(crate) const DEFAULT_BASE_URL: &'static str = "https://www.theaudiodb.com";
    pub(crate) const DEFAULT_FREE_KEY: &'static str = "123";

    pub(crate) fn new(transport: Arc<dyn HttpTransport>) -> Self {
        Self {
            transport: ApiTransport::new(transport),
            base_url: Url::parse(Self::DEFAULT_BASE_URL).expect("valid TheAudioDB URL"),
            allow_plain_http: false,
            timeout: DEFAULT_TIMEOUT,
        }
    }

    /// Look up an artist on TheAudioDB.
    /// When `api_key` is non-empty and `mbid` is a valid UUID, queries `artist-mb.php?i={mbid}`.
    /// Otherwise queries `search.php?s={name}` using `api_key` or the public key `"123"`.
    pub(crate) async fn lookup_artist(
        &self,
        name: &str,
        mbid: Option<&str>,
        api_key: &str,
    ) -> Option<AudioDbArtist> {
        let key = api_key.trim();
        let valid_mbid = mbid.map(str::trim).filter(|id| is_uuid(id));
        let url = if !key.is_empty()
            && let Some(id) = valid_mbid
        {
            let encoded_key = encode_path_segment(key);
            let mut url = append_raw_path(
                &self.base_url,
                &format!("api/v1/json/{encoded_key}/artist-mb.php"),
            );
            url.query_pairs_mut().clear().append_pair("i", id);
            url
        } else {
            let name = name.trim();
            if name.is_empty() {
                return None;
            }
            let effective_key = if key.is_empty() {
                Self::DEFAULT_FREE_KEY
            } else {
                key
            };
            let encoded_key = encode_path_segment(effective_key);
            let mut url = append_raw_path(
                &self.base_url,
                &format!("api/v1/json/{encoded_key}/search.php"),
            );
            url.query_pairs_mut().clear().append_pair("s", name);
            url
        };

        if !self.allow_plain_http && url.scheme() != "https" {
            return None;
        }
        let request = metadata_get(url, self.timeout).without_redirects();
        let Ok(response) = self.transport.fetch(request, Gate::Respect).await else {
            return None;
        };
        if response.status != 200 {
            return None;
        }
        let Ok(json) = serde_json::from_slice::<Value>(&response.body) else {
            return None;
        };
        parse_artist_response(&json)
    }
}

pub(crate) fn parse_artist_response(json: &Value) -> Option<AudioDbArtist> {
    let first = json.get("artists")?.as_array()?.first()?.as_object()?;
    let biography = first
        .get("strBiographyEN")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default()
        .to_owned();
    let image_url = first
        .get("strArtistThumb")
        .and_then(Value::as_str)
        .and_then(checked_web_address)
        .unwrap_or_default();
    let musicbrainz_id = first
        .get("strMusicBrainzID")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|id| is_uuid(id))
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();

    if biography.is_empty() && image_url.is_empty() && musicbrainz_id.is_empty() {
        return None;
    }
    Some(AudioDbArtist {
        biography,
        image_url,
        musicbrainz_id,
    })
}

#[cfg(test)]
impl TheAudioDbClient {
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
    async fn uses_search_endpoint_with_default_key_when_no_custom_key() {
        let transport = RecordingTransport::ok();
        transport.route(
            "search.php",
            r#"{
                "artists": [{
                    "strBiographyEN": "English rock band.",
                    "strArtistThumb": "https://www.theaudiodb.com/images/media/artist/thumb/radiohead.jpg",
                    "strMusicBrainzID": "a74b1b7f-71a5-4011-9441-d0b5e4122711"
                }]
            }"#,
        );
        let client = TheAudioDbClient::new(transport.clone());
        let artist = client
            .lookup_artist("Radiohead", Some(MBID), "")
            .await
            .expect("artist");
        assert_eq!(artist.biography, "English rock band.");
        assert_eq!(
            artist.image_url,
            "https://www.theaudiodb.com/images/media/artist/thumb/radiohead.jpg"
        );
        assert_eq!(artist.musicbrainz_id, MBID);

        let requests = transport.requests_of("search.php");
        assert_eq!(requests.len(), 1);
        assert!(
            requests[0]
                .url
                .path()
                .contains("/api/v1/json/123/search.php")
        );
    }

    #[tokio::test]
    async fn uses_mbid_endpoint_when_custom_key_and_mbid_present() {
        let transport = RecordingTransport::ok();
        transport.route(
            "artist-mb.php",
            r#"{
                "artists": [{
                    "strBiographyEN": "Bio via MBID.",
                    "strArtistThumb": "https://www.theaudiodb.com/images/media/artist/thumb/rh.jpg"
                }]
            }"#,
        );
        let client = TheAudioDbClient::new(transport.clone());
        let artist = client
            .lookup_artist("Radiohead", Some(MBID), "customkey42")
            .await
            .expect("artist");
        assert_eq!(artist.biography, "Bio via MBID.");
        let requests = transport.requests_of("artist-mb.php");
        assert_eq!(requests.len(), 1);
        assert!(
            requests[0]
                .url
                .path()
                .contains("/api/v1/json/customkey42/artist-mb.php")
        );
        assert_eq!(requests[0].url.query(), Some(&format!("i={MBID}")[..]));
    }
}
