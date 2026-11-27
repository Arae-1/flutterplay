// SPDX-License-Identifier: GPL-3.0-or-later
//! The notices of a star. A star writes the library cache. The core must tell the UI about the change (`LibraryChanged`).
//! Otherwise the lists keep the old flag until another change comes.

use flutterplay_types::ItemKind;

use super::{Harness, queue_of_two, song_of_row};
use crate::Command;

#[test]
fn a_star_raises_the_library_notice_and_the_request_goes_to_the_server() {
    let mut harness = Harness::connected(queue_of_two());
    harness.until("the restored queue", |h| h.queue.len() == 2);
    let before = harness.revision;
    harness.core.send(Command::Star {
        kind: ItemKind::Song,
        id: "s2".to_owned(),
    });
    harness.until("the star in the queue", |h| {
        !song_of_row(h, 1).starred_at.is_empty()
    });
    harness.until("the notice of the library change", |h| h.revision > before);
    let calls = harness.until_requests("star", 1);
    assert!(calls[0].contains("id=s2"), "{}", calls[0]);
    assert!(harness.failures.is_empty());
}
