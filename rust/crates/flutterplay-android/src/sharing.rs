// SPDX-License-Identifier: GPL-3.0-or-later
//! Queue and playlist code encoding, decoding, lookup, and export for Android.

use std::collections::HashSet;

use flutterplay_core::{PlaylistExport, PlaylistExportError};
use flutterplay_queue::{DecodedQueueCode, QueueCode, QueueCodeError};

use crate::library::SongRow;

/// Why encoding or decoding a queue or playlist code failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum ShareCodeError {
    #[error("The text is not a queue or playlist code.")]
    NotACode,
    #[error("The code uses a newer format version.")]
    NewerVersion,
    #[error("The code is damaged or has an invalid checksum.")]
    Damaged,
    #[error("The code or song list is too large.")]
    TooLarge,
    #[error("The code contains no songs.")]
    NoSongs,
    #[error("The code contains an invalid song ID.")]
    InvalidId,
    #[error("The file cannot be read or written.")]
    Unreadable,
}

impl From<QueueCodeError> for ShareCodeError {
    fn from(error: QueueCodeError) -> Self {
        match error {
            QueueCodeError::NotACode => Self::NotACode,
            QueueCodeError::NewerVersion => Self::NewerVersion,
            QueueCodeError::Damaged => Self::Damaged,
            QueueCodeError::TooLarge => Self::TooLarge,
            QueueCodeError::NoSongs => Self::NoSongs,
            QueueCodeError::InvalidId => Self::InvalidId,
            QueueCodeError::Unreadable => Self::Unreadable,
        }
    }
}

/// Decoded queue or playlist code: optional playlist name and song IDs in order.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DecodedShareCode {
    /// Playlist name, or empty for a plain queue code.
    pub name: String,
    pub ids: Vec<String>,
}

impl From<DecodedQueueCode> for DecodedShareCode {
    fn from(decoded: DecodedQueueCode) -> Self {
        Self {
            name: decoded.name,
            ids: decoded.ids,
        }
    }
}

/// Result of resolving shared song IDs against the local library cache and server.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ShareLookupView {
    pub found: Vec<SongRow>,
    pub missing_count: u32,
    pub resolved_count: u32,
}

/// How resolved shared songs should be applied in the app.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum ShareApplyMode {
    ReplaceAndPlay,
    PlayNext,
    Append,
    CreatePlaylist { name: String },
}

/// Result of exporting a playlist as a shareable code.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum PlaylistExportView {
    Copied { name: String, code: String },
    Saved { path: String },
    Failed { error: ShareCodeError },
}

impl From<&PlaylistExport> for PlaylistExportView {
    fn from(export: &PlaylistExport) -> Self {
        match export {
            PlaylistExport::Copied { name, code } => Self::Copied {
                name: name.clone(),
                code: code.clone(),
            },
            PlaylistExport::Saved { path } => Self::Saved { path: path.clone() },
            PlaylistExport::Failed(error) => Self::Failed {
                error: match error {
                    PlaylistExportError::Code(code_error) => (*code_error).into(),
                    PlaylistExportError::FileWrite => ShareCodeError::Unreadable,
                },
            },
        }
    }
}

/// Encode song IDs into an `flutterplay-queue:1:...` share code.
#[uniffi::export]
pub fn encode_queue_code(ids: Vec<String>) -> Result<String, ShareCodeError> {
    QueueCode::encode(&ids).map_err(ShareCodeError::from)
}

/// Encode a playlist name and song IDs into an `flutterplay-playlist:1:...` share code.
#[uniffi::export]
pub fn encode_playlist_code(name: String, ids: Vec<String>) -> Result<String, ShareCodeError> {
    QueueCode::encode_playlist(&name, &ids).map_err(ShareCodeError::from)
}

/// Decode a queue or playlist code into its song IDs.
#[uniffi::export]
pub fn decode_queue_code(text: String) -> Result<Vec<String>, ShareCodeError> {
    QueueCode::decode(&text)
        .map(|decoded| decoded.ids)
        .map_err(ShareCodeError::from)
}

/// Decode a queue or playlist code into its optional playlist name and song IDs.
#[uniffi::export]
pub fn decode_share_code(text: String) -> Result<DecodedShareCode, ShareCodeError> {
    QueueCode::decode(&text)
        .map(DecodedShareCode::from)
        .map_err(ShareCodeError::from)
}

/// Count unique non-empty IDs in the same order/dedup fashion as `Core::share_lookup`.
pub(crate) fn unique_non_empty_count(ids: &[String]) -> usize {
    let mut seen = HashSet::new();
    ids.iter()
        .filter(|id| !id.is_empty() && seen.insert(id.as_str()))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_code_roundtrip_preserves_ids() {
        let ids = vec!["s1".to_owned(), "s2".to_owned(), "track-3_a".to_owned()];
        let code = encode_queue_code(ids.clone()).expect("encode");
        assert!(code.starts_with("flutterplay-queue:1:"));
        let decoded = decode_queue_code(format!("  \"{code}\"  ")).expect("decode");
        assert_eq!(decoded, ids);
    }

    #[test]
    fn playlist_code_roundtrip_preserves_name_and_ids() {
        let ids = vec!["s10".to_owned(), "s20".to_owned()];
        let code = encode_playlist_code("Road Trip".to_owned(), ids.clone()).expect("encode");
        assert!(code.starts_with("flutterplay-playlist:1:"));
        let decoded = decode_share_code(code).expect("decode");
        assert_eq!(decoded.name, "Road Trip");
        assert_eq!(decoded.ids, ids);
    }

    #[test]
    fn decode_queue_code_reports_typed_errors() {
        assert_eq!(encode_queue_code(Vec::new()), Err(ShareCodeError::NoSongs));
        assert_eq!(
            decode_queue_code("not a code".to_owned()),
            Err(ShareCodeError::NotACode)
        );
        assert_eq!(
            decode_queue_code("flutterplay-queue:99:AAAA".to_owned()),
            Err(ShareCodeError::NewerVersion)
        );
        assert_eq!(
            decode_queue_code("flutterplay-queue:1:not-valid-data".to_owned()),
            Err(ShareCodeError::Damaged)
        );
    }
}
