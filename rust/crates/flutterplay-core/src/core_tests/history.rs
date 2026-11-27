// SPDX-License-Identifier: GPL-3.0-or-later
//! The play history through the core: the query and the command `ClearPlays`.

use flutterplay_store::{PlayHistoryStore, SortSpec, sort_field};

use super::{Harness, block_on, group_song};
use crate::Command;
use crate::testing::RecordingTransport;

/// Write three plays. The song `a` is in the library cache with a new title, and the songs `b` and `c` are not.
fn seed(harness: &Harness) {
    let server = harness.core.current_server().expect("a set-up server");
    server
        .library
        .run_now(|store| {
            let mut cached = group_song("a");
            cached.title = "Cached A".to_owned();
            store.upsert_songs(&[cached], 1)?;
            let plays = PlayHistoryStore::new(store);
            plays.add(&group_song("a"), 1_000)?;
            plays.add(&group_song("c"), 2_000)?;
            plays.add(&group_song("b"), 3_000)
        })
        .expect("the plays are stored");
}

#[test]
fn the_history_comes_in_the_order_of_the_sort_with_the_songs_of_the_cache() {
    let harness = Harness::connected(RecordingTransport::ok());
    seed(&harness);
    let newest_first = block_on(
        harness
            .core
            .play_history(SortSpec::new(sort_field::TIME, true)),
    )
    .expect("the history");
    let ids: Vec<&str> = newest_first.iter().map(|e| e.song.id.as_str()).collect();
    assert_eq!(ids, ["b", "c", "a"]);
    // The song of the library cache replaces the copy of the history.
    assert_eq!(newest_first[2].song.title, "Cached A");
    assert_eq!(newest_first[0].song.title, "Title b");
    assert_eq!(newest_first[0].played_at_ms, 3_000);

    let by_title = block_on(
        harness
            .core
            .play_history(SortSpec::new(sort_field::TITLE, false)),
    )
    .expect("the history");
    let ids: Vec<&str> = by_title.iter().map(|e| e.song.id.as_str()).collect();
    assert_eq!(ids, ["a", "b", "c"]);
}

#[test]
fn clear_plays_deletes_the_history_and_tells_the_ui() {
    let mut harness = Harness::connected(RecordingTransport::ok());
    seed(&harness);
    let before = harness.revision;
    harness.core.send(Command::ClearPlays);
    harness.until("the notice", |h| h.revision > before);
    let plays = block_on(harness.core.play_history(SortSpec::default())).expect("the history");
    assert!(plays.is_empty());
}
