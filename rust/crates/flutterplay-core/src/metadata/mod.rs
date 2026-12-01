// SPDX-License-Identifier: GPL-3.0-or-later
//! Multi-provider metadata clients and resolver.
//!
//! Privacy: every third-party client wraps the underlying [`flutterplay_api::HttpTransport`] in its own
//! isolated [`flutterplay_api::ApiTransport`]. No Navidrome server URL, login token, cookie, or API observer
//! is shared with third-party requests. All production requests enforce HTTPS and send a descriptive
//! `User-Agent: araeplay/<version> ( arae@local )`.

pub(crate) mod coverartarchive;
pub(crate) mod listenbrainz;
pub(crate) mod musicbrainz;
pub(crate) mod resolver;
pub(crate) mod theaudiodb;
pub(crate) mod wikipedia;

use std::fmt::Write as _;
use std::time::Duration;

use flutterplay_api::{HttpRequest, Url};

pub(crate) use resolver::MetadataResolver;
pub use resolver::{
    CAA_ALBUM_COVER_PREFIX, EXTERNAL_ARTIST_COVER_PREFIX, caa_album_cover_id,
    external_artist_cover_id,
};

/// Descriptive User-Agent sent to all external metadata services.
pub(crate) const USER_AGENT: &str =
    concat!("araeplay/", env!("CARGO_PKG_VERSION"), " ( arae@local )");

/// Default per-request transfer timeout for external metadata requests.
pub(crate) const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);

/// Maximum accepted image payload size (10 MiB) for external portraits and Cover Art Archive images.
pub(crate) const MAX_IMAGE_BYTES: usize = 10 * 1024 * 1024;

/// Build a GET request for an external metadata provider with the araeplay User-Agent and timeout.
pub(crate) fn metadata_get(url: Url, timeout: Duration) -> HttpRequest {
    HttpRequest::get(url, Some(timeout))
        .with_user_agent(USER_AGENT)
        .with_header("Accept", "application/json".to_owned())
}

/// Build a GET request for an external image with the araeplay User-Agent and timeout.
/// Redirects remain enabled so services like Cover Art Archive (HTTP 307 to archive.org) work.
pub(crate) fn metadata_image_get(url: Url, timeout: Duration) -> HttpRequest {
    HttpRequest::get(url, Some(timeout))
        .with_user_agent(USER_AGENT)
        .with_header("Accept", "image/*,*/*;q=0.8".to_owned())
}

/// Return true when `text` is a canonical 36-character UUID (8-4-4-4-12 hex digits).
pub(crate) fn is_uuid(text: &str) -> bool {
    let groups: Vec<&str> = text.split('-').collect();
    groups.len() == 5
        && groups.iter().zip([8, 4, 4, 4, 12]).all(|(group, length)| {
            group.len() == length && group.bytes().all(|b| b.is_ascii_hexdigit())
        })
}

/// Validate a web URL (must parse and use `http` or `https` with a host).
pub(crate) fn checked_web_address(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parsed = Url::parse(trimmed).ok()?;
    match parsed.scheme() {
        "http" | "https" if parsed.has_host() => Some(parsed.to_string()),
        _ => None,
    }
}

/// Percent-encode a single URL path segment (RFC 3986 unreserved characters kept literal).
pub(crate) fn encode_path_segment(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for byte in segment.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(byte as char);
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// Return true when `bytes` begins with the magic header of a common raster image format
/// (JPEG, PNG, GIF, WebP, BMP, AVIF/HEIF).
pub(crate) fn looks_like_image(bytes: &[u8]) -> bool {
    // JPEG: FF D8 FF
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return true;
    }
    // PNG: 89 50 4E 47 0D 0A 1A 0A
    if bytes.len() >= 8 && &bytes[..8] == b"\x89PNG\r\n\x1A\n" {
        return true;
    }
    // GIF: GIF87a or GIF89a
    if bytes.len() >= 6 && (&bytes[..6] == b"GIF87a" || &bytes[..6] == b"GIF89a") {
        return true;
    }
    // WebP: RIFF....WEBP
    if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return true;
    }
    // BMP: BM
    if bytes.len() >= 2 && &bytes[..2] == b"BM" {
        return true;
    }
    // ISO BMFF (AVIF / HEIF): ....ftyp
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        return true;
    }
    false
}

/// Validate that a downloaded image response is non-empty, within `MAX_IMAGE_BYTES`, and is image data.
pub(crate) fn is_valid_image_payload(content_type: &str, body: &[u8]) -> bool {
    if body.is_empty() || body.len() > MAX_IMAGE_BYTES {
        return false;
    }
    let lower = content_type.to_ascii_lowercase();
    if lower.starts_with("image/") {
        return true;
    }
    looks_like_image(body)
}

/// Append a raw (already-encoded) path suffix onto a base URL without double-encoding percent signs.
pub(crate) fn append_raw_path(base: &Url, suffix: &str) -> Url {
    let mut url = base.clone();
    let base_path = url.path().trim_end_matches('/').to_owned();
    let suffix = suffix.trim_start_matches('/');
    url.set_path(&format!("{base_path}/{suffix}"));
    url
}
