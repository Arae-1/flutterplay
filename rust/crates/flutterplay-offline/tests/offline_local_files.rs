// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of tst_offlinelocalfiles.cpp.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use flutterplay_offline::{OfflineLocalFiles, OfflineStorage};

#[test]
fn a_song_has_an_absolute_path_in_the_folder_of_the_profile() {
    let files = OfflineLocalFiles::new();
    files.set_storage("/data/offline", "profile-1");
    let relative = OfflineStorage::relative_song_path("song 1", "flac");
    files.set_files(HashMap::from([("song 1".to_owned(), relative.clone())]));
    assert!(files.has_song("song 1"));
    assert_eq!(
        files.song_path("song 1"),
        format!("/data/offline/profile-1/{relative}")
    );
    assert!(files.song_path("other").is_empty());
    assert_eq!(files.count(), 1);
}

#[test]
fn a_new_folder_changes_their_paths() {
    let files = OfflineLocalFiles::new();
    files.set_storage("/old", "p");
    files.set_files(HashMap::from([(
        "a".to_owned(),
        OfflineStorage::relative_song_path("a", "mp3"),
    )]));

    let events = Arc::new(Mutex::new(Vec::<Vec<String>>::new()));
    let events_ref = Arc::clone(&events);
    files.set_listener(Some(Arc::new(move |ids| {
        events_ref.lock().unwrap().push(ids);
    })));

    files.set_storage("/new folder/ä", "p");
    let captured = events.lock().unwrap().clone();
    assert_eq!(captured.len(), 1);
    assert_eq!(captured[0], vec!["a".to_owned()]);
    assert!(files.song_path("a").starts_with("/new folder/ä/p/media/"));
}

#[test]
fn without_a_folder_there_are_no_paths() {
    let files = OfflineLocalFiles::new();
    files.set_files(HashMap::from([(
        "a".to_owned(),
        OfflineStorage::relative_song_path("a", "mp3"),
    )]));
    assert!(files.song_path("a").is_empty());
    assert!(files.cover_path("c").is_empty());

    files.set_storage("/x", "p");
    assert!(!files.song_path("a").is_empty());
    assert!(!files.cover_path("c").is_empty());

    files.set_storage("/x", "../p");
    assert!(files.song_path("a").is_empty());
}

#[test]
fn a_path_that_is_not_in_the_layout_is_left_out() {
    let files = OfflineLocalFiles::new();
    files.set_storage("/x", "p");
    files.set_files(HashMap::from([
        ("a".to_owned(), "../../etc/passwd".to_owned()),
        ("b".to_owned(), String::new()),
    ]));
    assert_eq!(files.count(), 0);
}

#[test]
fn the_signal_names_the_songs_that_changed() {
    let files = OfflineLocalFiles::new();
    files.set_storage("/x", "p");
    let path = |id: &str| OfflineStorage::relative_song_path(id, "mp3");

    let events = Arc::new(Mutex::new(Vec::<Vec<String>>::new()));
    let events_ref = Arc::clone(&events);
    files.set_listener(Some(Arc::new(move |ids| {
        events_ref.lock().unwrap().push(ids);
    })));

    files.set_files(HashMap::from([
        ("a".to_owned(), path("a")),
        ("b".to_owned(), path("b")),
    ]));
    assert_eq!(events.lock().unwrap().len(), 1);

    files.set_files(HashMap::from([
        ("a".to_owned(), path("a")),
        ("b".to_owned(), path("b")),
    ]));
    assert_eq!(events.lock().unwrap().len(), 1);

    files.set_files(HashMap::from([
        ("b".to_owned(), path("b")),
        ("c".to_owned(), path("c")),
    ]));
    {
        let guard = events.lock().unwrap();
        assert_eq!(guard.len(), 2);
        let mut ids = guard.last().unwrap().clone();
        ids.sort();
        assert_eq!(ids, vec!["a".to_owned(), "c".to_owned()]);
    }

    files.remove("b");
    assert_eq!(events.lock().unwrap().len(), 3);
    assert!(!files.has_song("b"));

    files.remove("b");
    assert_eq!(events.lock().unwrap().len(), 3);
}
