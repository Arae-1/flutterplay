// SPDX-License-Identifier: GPL-3.0-or-later
//! Integration tests for bookmarks in `CoreHandle`.

use flutterplay_testserver::{FakeServerOptions, StateUpdate};

use crate::notices::{FailureReason, NoticeView};
use crate::test_support::{Fixture, block_on, wait_for};

#[test]
fn bookmarks_crud_and_play_bookmark_work_end_to_end() {
    let fixture = Fixture::start(FakeServerOptions::default());
    let albums = fixture.albums(1);
    let song_ids = fixture.song_ids(&albums[0].id);
    assert!(!song_ids.is_empty());
    let song_id = song_ids[0].clone();

    let initial = block_on(fixture.handle.bookmarks()).expect("initial bookmarks");
    assert!(initial.is_empty());

    // Start playing the song, then bookmark current position.
    fixture.handle.play_songs(vec![song_id.clone()], 0);
    wait_for("song in queue", || {
        fixture.collector.queue_song_ids() == vec![song_id.as_str()]
    });

    fixture.handle.bookmark_current("  chorus  ".to_owned());
    wait_for("bookmark saved notice", || {
        fixture
            .collector
            .notices()
            .contains(&NoticeView::BookmarkSaved)
    });
    assert!(
        fixture.collector.has_bookmarks_changed(),
        "expected BookmarksChanged update"
    );

    let list = block_on(fixture.handle.bookmarks()).expect("bookmarks after bookmark_current");
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].song.id, song_id);
    assert_eq!(list[0].comment, "chorus");

    // Update position using create_bookmark.
    fixture
        .handle
        .create_bookmark(song_id.clone(), 42_000, "verse 2".to_owned());
    wait_for("updated bookmark", || {
        block_on(fixture.handle.bookmarks())
            .map(|items| {
                items.len() == 1 && items[0].position_ms == 42_000 && items[0].comment == "verse 2"
            })
            .unwrap_or(false)
    });

    // Play bookmark.
    block_on(fixture.handle.play_bookmark(song_id.clone(), 42_000)).expect("play_bookmark");
    wait_for("player at bookmark position", || {
        fixture
            .collector
            .last_player()
            .is_some_and(|p| p.position_ms == 42_000)
    });

    // Delete bookmark.
    fixture.handle.delete_bookmark(song_id.clone());
    wait_for("bookmark deleted notice", || {
        fixture
            .collector
            .notices()
            .contains(&NoticeView::BookmarkDeleted)
    });
    let after_delete = block_on(fixture.handle.bookmarks()).expect("bookmarks after delete");
    assert!(after_delete.is_empty());

    // Failing bookmark request emits BookmarkFailed notice.
    fixture
        .runtime
        .block_on(fixture.server.set_state(&StateUpdate {
            failing_endpoint: Some("createBookmark".to_owned()),
            ..StateUpdate::default()
        }))
        .expect("set state");
    fixture
        .handle
        .create_bookmark(song_id, 10_000, "fail".to_owned());
    wait_for("bookmark failed notice", || {
        fixture.collector.notices().iter().any(|n| {
            matches!(
                n,
                NoticeView::BookmarkFailed {
                    reason: FailureReason::Refused
                }
            )
        })
    });
}
