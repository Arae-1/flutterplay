// SPDX-License-Identifier: GPL-3.0-or-later
//! Error codes for offline downloads, pins, and storage moves.

use std::fmt;

/// The reason why the file of a song could not be made.
///
/// The database stores the key text (see [`OfflineError::key`]).
/// Unknown text gives [`OfflineErrorCode::Unknown`].
/// This type never holds a request URL or a login token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum OfflineErrorCode {
    #[default]
    None,
    Unknown,
    DiskFull,
    WriteError,
    HttpError,
    ServerError,
    RefusedBody,
    TooSmall,
    Network,
    Truncated,
    Cancelled,
    NotInLibrary,
    Database,
}

const KEY_TABLE: &[(OfflineErrorCode, &str)] = &[
    (OfflineErrorCode::Unknown, "unknown"),
    (OfflineErrorCode::DiskFull, "disk-full"),
    (OfflineErrorCode::WriteError, "write-error"),
    (OfflineErrorCode::HttpError, "http-error"),
    (OfflineErrorCode::ServerError, "server-error"),
    (OfflineErrorCode::RefusedBody, "refused-body"),
    (OfflineErrorCode::TooSmall, "too-small"),
    (OfflineErrorCode::Network, "network"),
    (OfflineErrorCode::Truncated, "truncated"),
    (OfflineErrorCode::Cancelled, "cancelled"),
    (OfflineErrorCode::NotInLibrary, "not-in-library"),
    (OfflineErrorCode::Database, "database"),
];

/// Coded offline download error with optional HTTP status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, thiserror::Error)]
pub struct OfflineError {
    code: OfflineErrorCode,
    status: i32,
}

impl OfflineError {
    /// Create a new error with `code` and optional HTTP `status`.
    /// Only [`OfflineErrorCode::HttpError`] keeps the `status`. Other codes store `0`.
    pub fn new(code: OfflineErrorCode, status: i32) -> Self {
        Self {
            code,
            status: if code == OfflineErrorCode::HttpError {
                status
            } else {
                0
            },
        }
    }

    /// Create an error with no HTTP status.
    pub fn with_code(code: OfflineErrorCode) -> Self {
        Self::new(code, 0)
    }

    /// Create the empty no-error value.
    pub fn none() -> Self {
        Self::default()
    }

    /// Parse a stored error key. An empty string returns [`OfflineError::none`].
    pub fn from_key(key: &str) -> Self {
        if key.is_empty() {
            return Self::none();
        }
        let (name, rest) = match key.split_once(':') {
            Some((name, rest)) => (name, Some(rest)),
            None => (key, None),
        };
        for &(code, text) in KEY_TABLE {
            if name == text {
                let status = rest.and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
                return Self::new(code, status);
            }
        }
        Self::with_code(OfflineErrorCode::Unknown)
    }

    /// Return the error code.
    pub fn code(&self) -> OfflineErrorCode {
        self.code
    }

    /// Return the HTTP status for [`OfflineErrorCode::HttpError`], or `0` otherwise.
    pub fn status(&self) -> i32 {
        self.status
    }

    /// Return `true` when there is no error.
    pub fn is_none(&self) -> bool {
        self.code == OfflineErrorCode::None
    }

    /// Return the stable storage key for this error.
    pub fn key(&self) -> String {
        if self.code == OfflineErrorCode::None {
            return String::new();
        }
        let name = KEY_TABLE
            .iter()
            .find(|&&(code, _)| code == self.code)
            .map_or("unknown", |&(_, text)| text);
        if self.code == OfflineErrorCode::HttpError && self.status > 0 {
            format!("{name}:{}", self.status)
        } else {
            name.to_owned()
        }
    }
}

impl fmt::Display for OfflineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_none() {
            f.write_str("none")
        } else {
            f.write_str(&self.key())
        }
    }
}

/// Reason why a pin operation failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, thiserror::Error)]
pub enum PinError {
    #[default]
    #[error("none")]
    None,
    #[error("no server")]
    NoServer,
    #[error("busy")]
    Busy,
    #[error("unreachable")]
    Unreachable,
    #[error("not found")]
    NotFound,
    #[error("server error")]
    ServerError,
    #[error("database error")]
    Database,
    /// The new songs do not fit in the download limit (`OfflineManager::set_limit_bytes`).
    #[error("over the limit")]
    OverLimit,
}

/// Reason why moving the offline storage folder failed or did not start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, thiserror::Error)]
pub enum StorageMoveError {
    #[default]
    #[error("none")]
    None,
    #[error("not absolute")]
    NotAbsolute,
    #[error("same folder")]
    SameFolder,
    #[error("nested folder")]
    Nested,
    #[error("not usable")]
    NotUsable,
    #[error("copy failed")]
    CopyFailed,
    #[error("old folder not removed")]
    OldNotRemoved,
}
