// SPDX-License-Identifier: GPL-3.0-or-later
//! The notices of a change of the library cache (`Update::LibraryChanged`).

use std::time::Duration;

use super::Harness;
use crate::testing::RecordingTransport;
use crate::{Command, OfflineKind};

#[test]
fn a_change_of_the_playable_songs_in_offline_mode_reads_the_lists_again_at_most_once_a_second() {
    let mut harness = Harness::connected(RecordingTransport::ok());
    harness.until("the end of the wait", |h| !h.session.awaiting_server);
    harness.core.send(Command::SetOfflineMode(true));
    harness.until("the manual state", |h| {
        h.offline.kind == OfflineKind::Manual
    });
    let before = harness.revision;
    // A new quality of the files sends two notices at once: the first one goes out, and the second one waits.
    harness.core.send(Command::RedownloadAll);
    harness.until("the first notice", |h| h.revision == before + 1);
    harness.until("the second notice", |h| h.revision == before + 2);
    std::thread::sleep(Duration::from_millis(1500));
    harness.until("the end of the wait", |h| h.revision == before + 2);
}

#[test]
fn a_change_of_the_playable_songs_in_online_mode_sends_no_notice() {
    let mut harness = Harness::connected(RecordingTransport::ok());
    harness.until("the end of the sync", |h| {
        !h.session.awaiting_server && !h.session.syncing && h.session.sync_error.is_some()
    });
    let before = harness.revision;
    harness.core.send(Command::RedownloadAll);
    harness.until("a notice about the redownload", |h| {
        h.notices
            .iter()
            .any(|code| *code == crate::NoticeCode::RedownloadNothingToDo)
    });
    std::thread::sleep(Duration::from_millis(300));
    harness.until("no notice", |h| h.revision == before);
}
