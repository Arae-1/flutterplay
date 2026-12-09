// SPDX-License-Identifier: GPL-3.0-or-later
//! Cover Art Archive client (`https://coverartarchive.org`).
//!
//! Cover Art Archive responds with HTTP 307 Temporary Redirect to `archive.org`,
//! so requests intentionally keep bounded redirects enabled (without downgrading HTTPS to HTTP).

use std::sync::Arc;
use std::time::Duration;

use flutterplay_api::{ApiTransport, Gate, HttpTransport, Url};
use flutterplay_types::ErrorKind;

use super::{
    DEFAULT_TIMEOUT, append_raw_path, is_uuid, is_valid_image_payload, metadata_image_get,
};

pub(crate) struct CoverArtArchiveClient {
    transport: Arc<ApiTransport>,
    base_url: Url,
    allow_plain_http: bool,
    timeout: Duration,
}

impl CoverArtArchiveClient {
    pub(crate) const DEFAULT_BASE_URL: &'static str = "https://coverartarchive.org";

    pub(crate) fn new(transport: Arc<dyn HttpTransport>) -> Self {
        Self {
            transport: ApiTransport::new(transport),
            base_url: Url::parse(Self::DEFAULT_BASE_URL).expect("valid Cover Art Archive URL"),
            allow_plain_http: false,
            timeout: DEFAULT_TIMEOUT,
        }
    }

    /// Choose the Cover Art Archive thumbnail endpoint for a requested pixel size.
    /// `size == 0` requests full-resolution artwork (`front-1200`).
    pub(crate) fn size_variant(size: i32) -> &'static str {
        match size {
            1..=250 => "front-250",
            251..=600 => "front-500",
            _ => "front-1200",
        }
    }

    /// Build the public HTTPS URL for a MusicBrainz release-group front cover thumbnail.
    pub(crate) fn release_group_front_url(&self, mbid: &str, size: i32) -> Option<String> {
        let mbid = mbid.trim();
        if !is_uuid(mbid) {
            return None;
        }
        let variant = Self::size_variant(size);
        let url = append_raw_path(&self.base_url, &format!("release-group/{mbid}/{variant}"));
        if !self.allow_plain_http && url.scheme() != "https" {
            return None;
        }
        Some(url.to_string())
    }

    /// Download front cover art for a MusicBrainz release-group MBID.
    /// Returns `None` on 404, invalid MBID, non-image payload, oversized payload (> 10 MiB), or transport failure.
    pub(crate) async fn fetch_release_group_front(&self, mbid: &str, size: i32) -> Option<Vec<u8>> {
        let url_str = self.release_group_front_url(mbid, size)?;
        let url = Url::parse(&url_str).ok()?;
        // Keep follow_redirects = true because Cover Art Archive issues HTTP 307 to archive.org.
        let request = metadata_image_get(url, self.timeout);
        match self.transport.fetch(request, Gate::Respect).await {
            Ok(response) if response.status == 200 => {
                let content_type = response.header("Content-Type").unwrap_or_default();
                if is_valid_image_payload(content_type, &response.body) {
                    Some(response.body)
                } else {
                    None
                }
            }
            Err(error) if error.kind == ErrorKind::Http && error.code == 404 => None,
            _ => None,
        }
    }

    /// Verify that Cover Art Archive has front cover art for `mbid` and return its public URL.
    pub(crate) async fn verify_release_group_front_url(
        &self,
        mbid: &str,
        size: i32,
    ) -> Option<String> {
        let url = self.release_group_front_url(mbid, size)?;
        self.fetch_release_group_front(mbid, size).await?;
        Some(url)
    }
}

#[cfg(test)]
impl CoverArtArchiveClient {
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
    use crate::metadata::MAX_IMAGE_BYTES;
    use crate::testing::RecordingTransport;

    const RG_MBID: &str = "b1392450-e666-3926-a536-22c65f834433";

    #[test]
    fn size_variant_selects_expected_thumbnail_size() {
        assert_eq!(CoverArtArchiveClient::size_variant(128), "front-250");
        assert_eq!(CoverArtArchiveClient::size_variant(250), "front-250");
        assert_eq!(CoverArtArchiveClient::size_variant(251), "front-500");
        assert_eq!(CoverArtArchiveClient::size_variant(500), "front-500");
        assert_eq!(CoverArtArchiveClient::size_variant(600), "front-500");
        assert_eq!(CoverArtArchiveClient::size_variant(800), "front-1200");
        assert_eq!(CoverArtArchiveClient::size_variant(0), "front-1200");
    }

    #[tokio::test]
    async fn fetch_release_group_front_allows_redirects_and_returns_image_bytes() {
        let transport = RecordingTransport::ok();
        transport.route_typed("front-500", "GIF89a-fake-image", "image/gif");
        let client = CoverArtArchiveClient::new(transport.clone());

        let bytes = client
            .fetch_release_group_front(RG_MBID, 500)
            .await
            .expect("cover bytes");
        assert!(bytes.starts_with(b"GIF89a"));

        let requests = transport.requests_of("front-500");
        assert_eq!(requests.len(), 1);
        assert!(
            requests[0].follow_redirects,
            "Cover Art Archive requires following 307 redirects to archive.org"
        );
    }

    #[tokio::test]
    async fn non_image_404_and_oversized_responses_are_rejected() {
        let transport = RecordingTransport::ok();
        transport.route_status("front-500", "Not Found", 404);
        let client = CoverArtArchiveClient::new(transport.clone());
        assert!(
            client
                .fetch_release_group_front(RG_MBID, 500)
                .await
                .is_none()
        );

        transport.route_status("front-500", "<html>not an image</html>", 200);
        transport.route_typed("front-500", "<html>not an image</html>", "text/html");
        assert!(
            client
                .fetch_release_group_front(RG_MBID, 500)
                .await
                .is_none()
        );

        // Oversized payload check via helper
        let oversized = vec![0u8; MAX_IMAGE_BYTES + 1];
        assert!(!is_valid_image_payload("image/jpeg", &oversized));
    }
}
