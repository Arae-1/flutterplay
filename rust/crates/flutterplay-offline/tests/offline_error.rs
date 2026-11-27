// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of tst_offlineerror.cpp.

use std::collections::HashSet;

use flutterplay_offline::{OfflineError, OfflineErrorCode};

#[test]
fn no_error_has_an_empty_key() {
    assert!(OfflineError::none().is_none());
    assert!(OfflineError::none().key().is_empty());
    assert!(OfflineError::from_key("").is_none());
}

#[test]
fn every_code_gives_the_same_code_back() {
    let mut keys = HashSet::new();
    for code in [
        OfflineErrorCode::Unknown,
        OfflineErrorCode::DiskFull,
        OfflineErrorCode::WriteError,
        OfflineErrorCode::HttpError,
        OfflineErrorCode::ServerError,
        OfflineErrorCode::RefusedBody,
        OfflineErrorCode::TooSmall,
        OfflineErrorCode::Network,
        OfflineErrorCode::Truncated,
        OfflineErrorCode::Cancelled,
        OfflineErrorCode::NotInLibrary,
        OfflineErrorCode::Database,
    ] {
        let error = OfflineError::with_code(code);
        assert!(!error.is_none());
        let key = error.key();
        assert!(!key.is_empty());
        assert!(keys.insert(key.clone()), "The keys are not unique: {key}");
        assert_eq!(OfflineError::from_key(&key), error);
    }
}

#[test]
fn the_keys_are_stable() {
    assert_eq!(
        OfflineError::with_code(OfflineErrorCode::DiskFull).key(),
        "disk-full"
    );
    assert_eq!(
        OfflineError::with_code(OfflineErrorCode::WriteError).key(),
        "write-error"
    );
    assert_eq!(
        OfflineError::with_code(OfflineErrorCode::ServerError).key(),
        "server-error"
    );
    assert_eq!(
        OfflineError::with_code(OfflineErrorCode::RefusedBody).key(),
        "refused-body"
    );
    assert_eq!(
        OfflineError::with_code(OfflineErrorCode::TooSmall).key(),
        "too-small"
    );
    assert_eq!(
        OfflineError::with_code(OfflineErrorCode::Network).key(),
        "network"
    );
    assert_eq!(
        OfflineError::with_code(OfflineErrorCode::Truncated).key(),
        "truncated"
    );
    assert_eq!(
        OfflineError::with_code(OfflineErrorCode::Unknown).key(),
        "unknown"
    );
}

#[test]
fn an_http_error_keeps_its_status() {
    let error = OfflineError::new(OfflineErrorCode::HttpError, 503);
    assert_eq!(error.key(), "http-error:503");
    assert_eq!(OfflineError::from_key("http-error:503").status(), 503);
    assert_eq!(OfflineError::from_key("http-error").status(), 0);
    assert_eq!(
        OfflineError::from_key("http-error:x").code(),
        OfflineErrorCode::HttpError
    );
    assert_eq!(
        OfflineError::new(OfflineErrorCode::Network, 503).status(),
        0
    );
}

#[test]
fn a_text_that_is_not_a_key_reads_as_unknown() {
    for old in [
        "The server answered with the HTTP status 500.",
        "Cancelled",
        "x",
    ] {
        let error = OfflineError::from_key(old);
        assert_eq!(error.code(), OfflineErrorCode::Unknown);
        assert_eq!(error.status(), 0);
    }
}
