// SPDX-License-Identifier: GPL-3.0-or-later

use flutterplay_store::{LibraryStore, PlayQueueCopy, PlayQueueCopyStore};
use flutterplay_types::Song;
use tempfile::TempDir;

fn song_with_id(id: &str) -> Song {
    Song {
        id: id.to_owned(),
        title: format!("Title {id}"),
        ..Song::default()
    }
}

fn ids_of(songs: &[Song]) -> Vec<String> {
    songs.iter().map(|s| s.id.clone()).collect()
}

#[test]
fn nothing_is_stored_at_first() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let copy = PlayQueueCopyStore::new(&library).load().expect("load");
    assert!(copy.is_empty());
    assert_eq!(copy.saved_at_ms, 0);
}

#[test]
fn a_saved_copy_comes_back_and_the_last_save_wins() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let store = PlayQueueCopyStore::new(&library);
    store
        .save(&PlayQueueCopy {
            song_ids: vec!["a".to_owned(), "b".to_owned(), "a".to_owned()],
            current_index: 2,
            position_ms: 1234,
            saved_at_ms: 99,
        })
        .expect("save");
    store
        .save(&PlayQueueCopy {
            song_ids: vec!["x".to_owned(), "y".to_owned()],
            current_index: 1,
            position_ms: 4321,
            saved_at_ms: 100,
        })
        .expect("save");

    let copy = store.load().expect("load");
    assert_eq!(copy.song_ids, vec!["x", "y"]);
    assert_eq!(copy.current_index, 1);
    assert_eq!(copy.position_ms, 4321);
    assert_eq!(copy.saved_at_ms, 100);
}

#[test]
fn an_empty_queue_removes_the_copy() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let store = PlayQueueCopyStore::new(&library);
    store
        .save(&PlayQueueCopy {
            song_ids: vec!["a".to_owned()],
            current_index: 0,
            position_ms: 0,
            saved_at_ms: 1,
        })
        .expect("save");
    store.save(&PlayQueueCopy::default()).expect("clear");
    assert!(store.load().expect("load").is_empty());
}

#[test]
fn the_copy_stays_after_a_new_start() {
    let dir = TempDir::new().expect("tempdir");
    let path = dir.path().join("library.sqlite");
    {
        let mut library = LibraryStore::new();
        library.open(&path).expect("open");
        PlayQueueCopyStore::new(&library)
            .save(&PlayQueueCopy {
                song_ids: vec!["a".to_owned(), "b".to_owned()],
                current_index: 1,
                position_ms: 77,
                saved_at_ms: 5,
            })
            .expect("save");
    }
    let mut library = LibraryStore::new();
    library.open(&path).expect("reopen");
    let copy = PlayQueueCopyStore::new(&library).load().expect("load");
    assert_eq!(copy.song_ids, vec!["a", "b"]);
    assert_eq!(copy.current_index, 1);
    assert_eq!(copy.position_ms, 77);
}

#[test]
fn a_row_that_is_not_valid_gives_an_empty_copy() {
    let mut library = LibraryStore::new();
    library.open_in_memory().expect("open");
    let conn = library.connection().expect("conn");
    conn.execute(
        "INSERT INTO play_queue_copy VALUES(1, 'not json', 0, 0, 1)",
        [],
    )
    .expect("insert");
    assert!(
        PlayQueueCopyStore::new(&library)
            .load()
            .expect("load")
            .is_empty()
    );
    conn.execute("UPDATE play_queue_copy SET song_ids = '[\"a\", 5]'", [])
        .expect("update");
    assert!(
        PlayQueueCopyStore::new(&library)
            .load()
            .expect("load")
            .is_empty()
    );
}

#[test]
fn the_queue_keeps_the_order_the_duplicates_and_the_current_song() {
    let known = vec![song_with_id("a"), song_with_id("b"), song_with_id("c")];
    let copy = PlayQueueCopy {
        song_ids: vec![
            "b".to_owned(),
            "a".to_owned(),
            "b".to_owned(),
            "c".to_owned(),
        ],
        current_index: 2,
        position_ms: 900,
        saved_at_ms: 1,
    };
    let queue = PlayQueueCopyStore::to_queue(&copy, &known);
    assert_eq!(ids_of(&queue.songs), copy.song_ids);
    assert_eq!(queue.current_index, 2);
    assert_eq!(queue.position_ms, 900);
}

#[test]
fn unknown_songs_are_left_out_and_the_current_index_follows() {
    let known = vec![song_with_id("a"), song_with_id("c")];

    let queue = PlayQueueCopyStore::to_queue(
        &PlayQueueCopy {
            song_ids: vec![
                "x".to_owned(),
                "a".to_owned(),
                "y".to_owned(),
                "c".to_owned(),
            ],
            current_index: 3,
            position_ms: 50,
            saved_at_ms: 1,
        },
        &known,
    );
    assert_eq!(ids_of(&queue.songs), vec!["a", "c"]);
    assert_eq!(queue.current_index, 1);
    assert_eq!(queue.position_ms, 50);

    let queue = PlayQueueCopyStore::to_queue(
        &PlayQueueCopy {
            song_ids: vec![
                "x".to_owned(),
                "a".to_owned(),
                "y".to_owned(),
                "c".to_owned(),
            ],
            current_index: 2,
            position_ms: 50,
            saved_at_ms: 1,
        },
        &known,
    );
    assert_eq!(queue.current_index, 1);
    assert_eq!(queue.position_ms, 0);

    let queue = PlayQueueCopyStore::to_queue(
        &PlayQueueCopy {
            song_ids: vec!["a".to_owned(), "c".to_owned(), "z".to_owned()],
            current_index: 2,
            position_ms: 50,
            saved_at_ms: 1,
        },
        &known,
    );
    assert_eq!(queue.current_index, 1);
    assert_eq!(queue.position_ms, 0);
}

#[test]
fn a_queue_without_known_songs_is_empty() {
    let queue = PlayQueueCopyStore::to_queue(
        &PlayQueueCopy {
            song_ids: vec!["x".to_owned()],
            current_index: 0,
            position_ms: 5,
            saved_at_ms: 1,
        },
        &[],
    );
    assert!(queue.songs.is_empty());
    assert_eq!(queue.current_index, -1);
}
