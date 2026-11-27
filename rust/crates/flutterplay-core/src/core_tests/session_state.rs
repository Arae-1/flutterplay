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
