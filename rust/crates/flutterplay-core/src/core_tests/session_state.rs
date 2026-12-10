// SPDX-License-Identifier: GPL-3.0-or-later
//! The fields of `SessionState` that the UI objects of the library read.

use flutterplay_types::{ErrorKind, ItemKind};

use super::Harness;
use std::sync::Arc;

use crate::testing::RecordingTransport;
use crate::{Command, CoreError, ErrorCode, OfflineKind, SessionPhase, SessionState};

#[test]
fn the_sync_flag_is_set_while_the_core_waits_for_the_server() {
    let mut harness = Harness::connected(RecordingTransport::ok());
    harness.until("the end of the wait", |h| {
        // The wait counts as a sync that runs, in every state that the UI sees.
        assert!(!h.session.awaiting_server || h.session.syncing);
        !h.session.awaiting_server
    });
    // The mock server gives no scan status: the sync ends with an error and runs no more.
    harness.until("the end of the sync", |h| {
        h.session.sync_error.is_some() && !h.session.syncing
    });
}

#[test]
fn the_server_number_changes_with_a_new_server_and_with_the_end_of_the_server() {
    let mut harness = Harness::connected(RecordingTransport::ok());
    harness.until("a server number", |h| h.session.server_epoch > 0);
    let first = harness.session.server_epoch;
    harness.core.send(Command::SignInAgain);
    harness.until("the setup form", |h| {
        h.session.phase == SessionPhase::NoServer
    });
    assert_ne!(harness.session.server_epoch, first);
    assert!(!harness.session.syncing);
    assert_eq!(harness.session.pending_writes, 0);
}

#[test]
fn the_number_of_waiting_writes_follows_the_write_queue() {
    let mut harness = Harness::connected(RecordingTransport::ok());
    harness.until("the end of the wait", |h| !h.session.awaiting_server);
    harness.core.send(Command::SetOfflineMode(true));
    harness.until("the manual state", |h| {
        h.offline.kind == OfflineKind::Manual
    });
    harness.core.send(Command::Star {
        kind: ItemKind::Song,
        id: "s1".to_owned(),
    });
    harness.until("one waiting write", |h| h.session.pending_writes == 1);
    harness.core.send(Command::SetOfflineMode(false));
    harness.until("no waiting write", |h| h.session.pending_writes == 0);
    assert_eq!(harness.transport.queries_of("star").len(), 1);
}

#[test]
fn a_refused_login_in_the_sync_needs_a_new_sign_in() {
    let mut state = SessionState::default();
    assert!(!state.sync_needs_sign_in());
    state.sync_error = Some(CoreError::new(ErrorCode::Api(ErrorKind::Network), ""));
    assert!(!state.sync_needs_sign_in());
    state.sync_error = Some(CoreError::new(ErrorCode::Api(ErrorKind::Auth), ""));
    assert!(state.sync_needs_sign_in());
}

#[test]
fn a_go_online_that_finds_no_server_sends_the_failure_and_stays_automatic() {
    let transport = RecordingTransport::ok();
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.until("the end of the wait", |h| !h.session.awaiting_server);
    harness.core.send(Command::SetOfflineMode(true));
    harness.until("the manual state", |h| {
        h.offline.kind == OfflineKind::Manual
    });
    transport.fail_endpoint("ping", true);
    harness.core.send(Command::SetOfflineMode(false));
    harness.until("the failure", |h| h.go_online_failures == 1);
    assert_eq!(harness.offline.kind, OfflineKind::Automatic);
}

fn route_empty_library(transport: &RecordingTransport) {
    transport.route(
        "getArtists",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","artists":{"index":[]}}}"#,
    );
    transport.route(
        "getAlbumList2",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","albumList2":{"album":[]}}}"#,
    );
    transport.route(
        "getGenres",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","genres":{"genre":[]}}}"#,
    );
    transport.route(
        "getPlaylists",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","playlists":{"playlist":[]}}}"#,
    );
    transport.route(
        "getStarred2",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","starred2":{}}}"#,
    );
}

#[test]
fn a_sync_while_server_is_scanning_does_not_skip_the_next_refresh() {
    let transport = RecordingTransport::ok();
    route_empty_library(&transport);
    transport.route(
        "getScanStatus",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","scanStatus":{"scanning":true,"count":10,"lastScan":"2026-01-01T00:00:00Z"}}}"#,
    );
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.until("the first sync ends", |h| {
        !h.session.awaiting_server && !h.session.syncing && h.session.last_sync.is_some()
    });
    assert_eq!(transport.queries_of("getArtists").len(), 1);

    // The scan finishes with the same lastScan string; a non-forced refresh must still sync
    // because the previous sync observed scanning == true and did not mark content_complete.
    transport.route(
        "getScanStatus",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","scanStatus":{"scanning":false,"count":12,"lastScan":"2026-01-01T00:00:00Z"}}}"#,
    );
    let before = harness.revision;
    harness.core.send(Command::Refresh { force: false });
    harness.until("the second sync ends", |h| {
        h.revision > before && !h.session.syncing
    });
    assert_eq!(transport.queries_of("getScanStatus").len(), 2);
    assert_eq!(transport.queries_of("getArtists").len(), 2);

    // Now that a completed non-scanning sync recorded lastScan, another non-forced refresh skips content sync.
    let before = harness.revision;
    harness.core.send(Command::Refresh { force: false });
    harness.until("the third sync ends", |h| {
        h.revision > before && !h.session.syncing
    });
    assert_eq!(transport.queries_of("getScanStatus").len(), 3);
    assert_eq!(transport.queries_of("getArtists").len(), 2);
}

#[test]
fn a_forced_refresh_expires_cached_home_lists() {
    let transport = RecordingTransport::ok();
    route_empty_library(&transport);
    transport.route(
        "getScanStatus",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","scanStatus":{"scanning":false,"count":1,"lastScan":"2026-01-01T00:00:00Z"}}}"#,
    );
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.until("the first sync ends", |h| {
        !h.session.awaiting_server && !h.session.syncing && h.session.last_sync.is_some()
    });

    transport.route(
        "getAlbumList2",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","albumList2":{"album":[{"id":"al1","name":"One","artist":"A","artistId":"ar1","songCount":1,"duration":60}]}}}"#,
    );
    transport.route(
        "getAlbum",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","album":{"id":"al1","name":"One","artist":"A","artistId":"ar1","songCount":1,"duration":60,"song":[]}}}"#,
    );
    let fetched = tokio::runtime::Runtime::new()
        .expect("runtime")
        .block_on(harness.core.refresh_home_albums("newest".to_owned(), false))
        .expect("home albums")
        .expect("fetched list");
    assert!(fetched.fetched_at_ms > 0);
    assert_eq!(fetched.albums.len(), 1);

    let before = harness.revision;
    harness.core.send(Command::Refresh { force: true });
    harness.until("the forced sync ends", |h| {
        h.revision > before && !h.session.syncing
    });

    let cached = tokio::runtime::Runtime::new()
        .expect("runtime")
        .block_on(harness.core.home_albums("newest".to_owned()))
        .expect("cached home albums");
    assert_eq!(cached.fetched_at_ms, 0);
    assert_eq!(cached.albums.len(), 1);
}

#[test]
fn rescan_calls_start_scan_and_forces_library_sync() {
    let transport = RecordingTransport::ok();
    route_empty_library(&transport);
    transport.route(
        "getScanStatus",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","scanStatus":{"scanning":false,"count":1,"lastScan":"2026-01-01T00:00:00Z"}}}"#,
    );
    transport.route(
        "startScan",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","scanStatus":{"scanning":false,"count":2,"lastScan":"2026-01-01T00:00:00Z"}}}"#,
    );
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.until("the first sync ends", |h| {
        !h.session.awaiting_server && !h.session.syncing && h.session.last_sync.is_some()
    });
    assert_eq!(transport.queries_of("getArtists").len(), 1);

    let before = harness.revision;
    harness.core.send(Command::Rescan);
    harness.until("the rescan sync ends", |h| {
        h.revision > before && !h.session.syncing
    });
    assert_eq!(transport.queries_of("startScan").len(), 1);
    assert_eq!(transport.queries_of("getArtists").len(), 2);
    assert_eq!(harness.session.sync_error, None);
}

#[test]
fn rescan_still_syncs_when_start_scan_fails() {
    let transport = RecordingTransport::ok();
    route_empty_library(&transport);
    transport.route(
        "getScanStatus",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","scanStatus":{"scanning":false,"count":1,"lastScan":"2026-01-01T00:00:00Z"}}}"#,
    );
    transport.route(
        "startScan",
        r#"{"subsonic-response":{"status":"failed","version":"1.16.1","error":{"code":50,"message":"User is not authorized"}}}"#,
    );
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.until("the first sync ends", |h| {
        !h.session.awaiting_server && !h.session.syncing && h.session.last_sync.is_some()
    });
    assert_eq!(transport.queries_of("getArtists").len(), 1);

    let before = harness.revision;
    harness.core.send(Command::Rescan);
    harness.until("the rescan sync ends despite startScan failure", |h| {
        h.revision > before && !h.session.syncing
    });
    assert_eq!(transport.queries_of("startScan").len(), 1);
    assert_eq!(transport.queries_of("getArtists").len(), 2);
    assert_eq!(harness.session.sync_error, None);
}
