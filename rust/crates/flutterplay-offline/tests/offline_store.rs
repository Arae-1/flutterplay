// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of tst_offlinestore.cpp.

use std::collections::HashSet;

use flutterplay_offline::{
    FileState, FinishedFile, OfflineError, OfflineErrorCode, OfflineStore, PinKind, RemoteState,
    ServerFileInfo,
};
use flutterplay_store::{LIBRARY_MIGRATIONS, LibraryStore, statements_of};
use flutterplay_types::{Album, Artist, LyricCue, LyricLine, Song, StructuredLyrics};
use rusqlite::Connection;
use tempfile::TempDir;

struct Fixture {
    library: LibraryStore,
}

impl Fixture {
    fn new() -> Self {
        let mut library = LibraryStore::new();
        library.open_in_memory().expect("open in-memory store");
        Self { library }
    }

    fn store(&self) -> OfflineStore<'_> {
        OfflineStore::new(&self.library)
    }
}

fn ids(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn column(library: &LibraryStore, sql: &str) -> Vec<String> {
    let conn = library.connection().unwrap();
    let mut stmt = conn.prepare(sql).unwrap();
    let rows = stmt.query_map([], |row| row.get::<_, String>(0)).unwrap();
    rows.map(|r| r.unwrap()).collect()
}

fn finished(song_id: &str, quality: &str, path: &str) -> FinishedFile {
    FinishedFile {
        song_id: song_id.to_owned(),
        path: if path.is_empty() {
            format!("media/00/00/{song_id}.flac")
        } else {
            path.to_owned()
        },
        size: 1000,
        suffix: "flac".to_owned(),
        content_type: "audio/flac".to_owned(),
        quality: quality.to_owned(),
        server: ServerFileInfo {
            size: 1000,
            suffix: "flac".to_owned(),
            marker: "2026-01-01T00:00:00Z".to_owned(),
        },
    }
}

fn make_song(id: &str, album_id: &str, artist_id: &str, cover_art_id: &str) -> Song {
    Song {
        id: id.to_owned(),
        title: format!("title {id}"),
        album_id: album_id.to_owned(),
        album_name: format!("album {album_id}"),
        artist_id: artist_id.to_owned(),
        cover_art_id: cover_art_id.to_owned(),
        ..Song::default()
    }
}

fn make_album(id: &str, artist_id: &str, cover_art_id: &str) -> Album {
    Album {
        id: id.to_owned(),
        name: format!("album {id}"),
        artist_id: artist_id.to_owned(),
        cover_art_id: cover_art_id.to_owned(),
        ..Album::default()
    }
}

fn make_artist(id: &str) -> Artist {
    Artist {
        id: id.to_owned(),
        name: format!("artist {id}"),
        ..Artist::default()
    }
}

#[test]
fn the_part_validator_stays_until_the_file_is_final_or_the_song_changes() {
    let f = Fixture::new();
    let s = f.store();
    s.pin_song("s1", "One", "c1").unwrap();
    s.mark_downloading("s1").unwrap();
    s.set_part_validator("s1", "Thu, 01 Oct 2026 08:00:00 GMT")
        .unwrap();
    assert_eq!(
        s.file("s1").unwrap().unwrap().part_validator,
        "Thu, 01 Oct 2026 08:00:00 GMT"
    );

    s.reset_interrupted().unwrap();
    assert_eq!(
        s.file("s1").unwrap().unwrap().part_validator,
        "Thu, 01 Oct 2026 08:00:00 GMT"
    );

    s.record_finished(&finished("s1", "original", "")).unwrap();
    assert!(s.file("s1").unwrap().unwrap().part_validator.is_empty());

    s.set_part_validator("s1", "x").unwrap();
    s.mark_changed("s1").unwrap();
    assert!(s.file("s1").unwrap().unwrap().part_validator.is_empty());
}

#[test]
fn a_lost_file_leaves_no_path_and_is_queued_again() {
    let f = Fixture::new();
    let s = f.store();
    s.pin_song("s1", "One", "c1").unwrap();
    s.pin_song("s2", "Two", "c2").unwrap();
    s.record_finished(&finished("s1", "original", "")).unwrap();
    s.record_finished(&finished("s2", "original", "")).unwrap();
    assert_eq!(s.playable_paths().unwrap().len(), 2);
    assert_eq!(
        s.playable_paths().unwrap().get("s1").unwrap(),
        "media/00/00/s1.flac"
    );

    s.mark_file_lost("s1").unwrap();
    let file = s.file("s1").unwrap().unwrap();
    assert!(!file.has_file());
    assert_eq!(file.state, FileState::Queued);
    assert_eq!(file.size, 0);
    assert!(file.quality.is_empty());
    assert!(s.playable_file("s1").unwrap().is_none());
    let keys: Vec<String> = s.playable_paths().unwrap().into_keys().collect();
    assert_eq!(keys, ids(&["s2"]));
    assert_eq!(s.files_to_download(10).unwrap().len(), 1);

    s.mark_file_lost("s1").unwrap();
    assert_eq!(s.file("s1").unwrap().unwrap().state, FileState::Queued);
}

#[test]
fn only_needed_songs_are_in_the_playable_paths() {
    let f = Fixture::new();
    let s = f.store();
    s.pin_song("s1", "One", "c1").unwrap();
    s.record_finished(&finished("s1", "original", "")).unwrap();
    s.unpin(PinKind::Song, "s1").unwrap();
    assert!(s.playable_paths().unwrap().is_empty());
}

#[test]
fn a_stored_text_that_is_not_a_code_reads_as_unknown() {
    let f = Fixture::new();
    let s = f.store();
    s.pin_song("s1", "One", "c1").unwrap();
    s.mark_failed("s1", OfflineError::new(OfflineErrorCode::HttpError, 503))
        .unwrap();
    assert_eq!(
        s.file("s1").unwrap().unwrap().error,
        OfflineError::new(OfflineErrorCode::HttpError, 503)
    );
    f.library
        .connection()
        .unwrap()
        .execute(
            "UPDATE offline_file SET error = 'The server answered with the HTTP status 500.'",
            [],
        )
        .unwrap();
    assert_eq!(
        s.file("s1").unwrap().unwrap().error.code(),
        OfflineErrorCode::Unknown
    );
    s.mark_downloading("s1").unwrap();
    assert!(s.file("s1").unwrap().unwrap().error.is_none());
}

#[test]
fn a_stopped_download_goes_back_to_the_queue_and_keeps_its_part_information() {
    let f = Fixture::new();
    let s = f.store();
    s.pin_song("s1", "One", "c1").unwrap();
    s.mark_downloading("s1").unwrap();
    s.set_part_validator("s1", "v").unwrap();
    s.requeue("s1").unwrap();
    let file = s.file("s1").unwrap().unwrap();
    assert_eq!(file.state, FileState::Queued);
    assert_eq!(file.part_validator, "v");

    s.mark_failed("s1", OfflineError::with_code(OfflineErrorCode::Network))
        .unwrap();
    s.requeue("s1").unwrap();
    assert_eq!(s.file("s1").unwrap().unwrap().state, FileState::Failed);
}

#[test]
fn the_counts_of_the_needed_files_have_the_sizes() {
    let mut f = Fixture::new();
    let mut one = make_song("s1", "al", "ar", "");
    one.size = 500;
    let mut two = make_song("s2", "al", "ar", "");
    two.size = 700;
    let mut three = make_song("s3", "al", "ar", "");
    three.size = 900;
    f.library.upsert_songs(&[one, two, three], 1).unwrap();

    let s = f.store();
    s.pin(PinKind::Album, "al", "Album", "", &ids(&["s1", "s2", "s3"]))
        .unwrap();
    s.record_finished(&finished("s1", "original", "")).unwrap();
    s.mark_downloading("s2").unwrap();
    s.mark_failed("s3", OfflineError::with_code(OfflineErrorCode::Network))
        .unwrap();

    let counts = s.file_counts().unwrap();
    assert_eq!(counts.queued, 0);
    assert_eq!(counts.downloading, 1);
    assert_eq!(counts.ready, 1);
    assert_eq!(counts.failed, 1);
    assert_eq!(counts.ready_bytes, 1000);
    assert_eq!(counts.pending_bytes, 1600);

    s.set_members(PinKind::Album, "al", &ids(&["s1"])).unwrap();
    let counts = s.file_counts().unwrap();
    assert_eq!(counts.downloading + counts.failed, 0);
    assert_eq!(counts.ready, 1);
    assert_eq!(counts.pending_bytes, 0);
}

#[test]
fn the_state_of_the_needed_songs_is_read_in_one_query() {
    let f = Fixture::new();
    let s = f.store();
    s.pin(
        PinKind::Album,
        "al",
        "Album",
        "",
        &ids(&["queued", "ready", "failed", "failedWithFile", "dropped"]),
    )
    .unwrap();
    s.record_finished(&finished("ready", "original", ""))
        .unwrap();
    s.mark_failed("failed", OfflineError::with_code(OfflineErrorCode::Network))
        .unwrap();
    s.record_finished(&finished("failedWithFile", "original", ""))
        .unwrap();
    s.mark_failed(
        "failedWithFile",
        OfflineError::new(OfflineErrorCode::HttpError, 503),
    )
    .unwrap();
    s.set_members(
        PinKind::Album,
        "al",
        &ids(&["queued", "ready", "failed", "failedWithFile"]),
    )
    .unwrap();
    assert!(s.file("dropped").unwrap().is_some());

    let songs = s.needed_songs().unwrap();
    assert_eq!(songs.len(), 4);
    assert!(!songs.contains_key("dropped"));

    let queued = songs["queued"];
    assert_eq!(queued.state, FileState::Queued);
    assert!(!queued.has_file);
    assert!(queued.error.is_none());

    let ready = songs["ready"];
    assert_eq!(ready.state, FileState::Ready);
    assert!(ready.has_file);
    assert!(ready.error.is_none());

    let failed = songs["failed"];
    assert_eq!(failed.state, FileState::Failed);
    assert!(!failed.has_file);
    assert_eq!(
        failed.error,
        OfflineError::with_code(OfflineErrorCode::Network)
    );

    let failed_with_file = songs["failedWithFile"];
    assert_eq!(failed_with_file.state, FileState::Failed);
    assert!(failed_with_file.has_file);
    assert_eq!(
        failed_with_file.error,
        OfflineError::new(OfflineErrorCode::HttpError, 503)
    );
}

#[test]
fn a_pin_gets_a_new_name_and_cover() {
    let f = Fixture::new();
    let s = f.store();
    assert!(s.update_pin_info(PinKind::Album, "al", "x", "y").is_err());
    s.pin(PinKind::Album, "al", "Old", "c1", &ids(&["s1"]))
        .unwrap();
    let pinned_at = s
        .pin_by_id(PinKind::Album, "al")
        .unwrap()
        .unwrap()
        .pinned_at;
    s.update_pin_info(PinKind::Album, "al", "New", "c2")
        .unwrap();
    let pin = s.pin_by_id(PinKind::Album, "al").unwrap().unwrap();
    assert_eq!(pin.name, "New");
    assert_eq!(pin.cover_art_id, "c2");
    assert_eq!(pin.pinned_at, pinned_at);
    assert_eq!(
        s.member_song_ids(PinKind::Album, "al").unwrap(),
        ids(&["s1"])
    );
}

#[test]
fn a_pinned_song_is_needed_and_queued() {
    let f = Fixture::new();
    let s = f.store();
    assert!(!s.is_needed("s1").unwrap());
    s.pin_song("s1", "One", "c1").unwrap();
    assert!(s.is_needed("s1").unwrap());
    assert_eq!(s.needed_song_ids().unwrap(), ids(&["s1"]));

    let file = s.file("s1").unwrap().unwrap();
    assert_eq!(file.state, FileState::Queued);
    assert_eq!(file.remote, RemoteState::Current);
    assert!(!file.has_file());
    assert!(file.requested_at > 0);
    assert_eq!(s.files_to_download(10).unwrap().len(), 1);
    assert!(s.playable_file("s1").unwrap().is_none());
}

#[test]
fn a_pin_needs_an_id() {
    let f = Fixture::new();
    let s = f.store();
    assert!(s.pin(PinKind::Album, "", "x", "", &ids(&["s1"])).is_err());
    assert!(s.pins().unwrap().is_empty());
}

#[test]
fn two_pins_that_share_a_song_keep_one_record() {
    let f = Fixture::new();
    let s = f.store();
    s.pin(PinKind::Album, "a1", "Album", "", &ids(&["s1", "s2"]))
        .unwrap();
    s.pin(PinKind::Playlist, "p1", "List", "", &ids(&["s2", "s3"]))
        .unwrap();
    assert_eq!(s.needed_song_ids().unwrap(), ids(&["s1", "s2", "s3"]));
    assert_eq!(s.files_to_download(10).unwrap().len(), 3);

    s.unpin(PinKind::Album, "a1").unwrap();
    assert!(s.is_needed("s2").unwrap());
    assert!(!s.is_needed("s1").unwrap());
    assert_eq!(s.needed_song_ids().unwrap(), ids(&["s2", "s3"]));
    assert_eq!(s.files_to_remove().unwrap().len(), 1);
    assert_eq!(s.files_to_remove().unwrap()[0].song_id, "s1");

    s.unpin(PinKind::Playlist, "p1").unwrap();
    assert!(s.needed_song_ids().unwrap().is_empty());
    assert_eq!(s.files_to_remove().unwrap().len(), 3);
}

#[test]
fn a_song_that_is_removed_from_its_pins_is_not_needed_and_can_be_removed() {
    let f = Fixture::new();
    let s = f.store();
    s.pin(PinKind::Album, "a1", "Album", "", &ids(&["s1"]))
        .unwrap();
    assert!(s.remove_file("s1").is_err());
    assert!(s.file("s1").unwrap().is_some());

    s.unpin(PinKind::Album, "a1").unwrap();
    assert!(s.file("s1").unwrap().is_some());
    s.remove_file("s1").unwrap();
    assert!(s.file("s1").unwrap().is_none());
    s.remove_file("s1").unwrap();
}

#[test]
fn a_song_pinned_alone_and_later_in_an_album_is_kept_when_the_album_loses_it() {
    let f = Fixture::new();
    let s = f.store();
    s.pin_song("s1", "One", "").unwrap();
    s.pin(PinKind::Album, "a1", "Album", "", &ids(&["s1", "s2"]))
        .unwrap();

    s.set_members(PinKind::Album, "a1", &ids(&["s2"])).unwrap();
    assert!(s.is_needed("s1").unwrap());
    assert!(s.files_to_remove().unwrap().is_empty());

    s.unpin(PinKind::Album, "a1").unwrap();
    assert!(s.is_needed("s1").unwrap());
    assert_eq!(s.files_to_remove().unwrap().len(), 1);
    assert_eq!(s.files_to_remove().unwrap()[0].song_id, "s2");

    s.unpin(PinKind::Song, "s1").unwrap();
    assert!(!s.is_needed("s1").unwrap());
}

#[test]
fn a_song_pinned_in_an_album_and_later_alone_is_kept_when_the_album_is_unpinned() {
    let f = Fixture::new();
    let s = f.store();
    s.pin(PinKind::Album, "a1", "Album", "", &ids(&["s1", "s2"]))
        .unwrap();
    s.pin_song("s1", "One", "").unwrap();
    s.unpin(PinKind::Album, "a1").unwrap();
    assert!(s.is_needed("s1").unwrap());
    assert!(!s.is_needed("s2").unwrap());
}

#[test]
fn a_song_that_is_pinned_and_finished_keeps_its_file_when_another_pin_is_added() {
    let f = Fixture::new();
    let s = f.store();
    s.pin_song("s1", "One", "").unwrap();
    s.record_finished(&finished("s1", "original", "")).unwrap();
    s.pin(PinKind::Album, "a1", "Album", "", &ids(&["s1", "s2"]))
        .unwrap();
    assert_eq!(s.file("s1").unwrap().unwrap().state, FileState::Ready);
    assert_eq!(s.files_to_download(10).unwrap().len(), 1);
    assert_eq!(s.files_to_download(10).unwrap()[0].song_id, "s2");
}

#[test]
fn a_song_that_is_unpinned_and_pinned_again_keeps_its_record() {
    let f = Fixture::new();
    let s = f.store();
    s.pin_song("s1", "One", "").unwrap();
    s.record_finished(&finished("s1", "original", "")).unwrap();
    s.unpin(PinKind::Song, "s1").unwrap();
    assert!(s.playable_file("s1").unwrap().is_none());
    s.pin_song("s1", "One", "").unwrap();
    assert!(s.playable_file("s1").unwrap().is_some());
    assert!(s.files_to_remove().unwrap().is_empty());
}

#[test]
fn members_can_change_and_a_playlist_may_hold_a_song_twice() {
    let f = Fixture::new();
    let s = f.store();
    s.pin(
        PinKind::Playlist,
        "p1",
        "List",
        "",
        &ids(&["s2", "s1", "s2", "s3"]),
    )
    .unwrap();
    assert_eq!(
        s.member_song_ids(PinKind::Playlist, "p1").unwrap(),
        ids(&["s2", "s1", "s3"])
    );
    assert_eq!(
        s.pin_by_id(PinKind::Playlist, "p1")
            .unwrap()
            .unwrap()
            .song_count,
        3
    );

    s.set_members(PinKind::Playlist, "p1", &ids(&["s3", "s4"]))
        .unwrap();
    assert_eq!(
        s.member_song_ids(PinKind::Playlist, "p1").unwrap(),
        ids(&["s3", "s4"])
    );
    let mut to_remove: Vec<String> = s
        .files_to_remove()
        .unwrap()
        .into_iter()
        .map(|f| f.song_id)
        .collect();
    to_remove.sort();
    assert_eq!(to_remove, ids(&["s1", "s2"]));
    assert_eq!(s.files_to_download(10).unwrap().len(), 2);
}

#[test]
fn members_of_a_pin_that_does_not_exist_cannot_be_set() {
    let f = Fixture::new();
    let s = f.store();
    assert!(
        s.set_members(PinKind::Album, "none", &ids(&["s1"]))
            .is_err()
    );
    assert!(s.needed_song_ids().unwrap().is_empty());
}

#[test]
fn a_pin_of_another_kind_with_the_same_id_is_another_pin() {
    let f = Fixture::new();
    let s = f.store();
    s.pin(PinKind::Album, "x", "A", "", &ids(&["s1"])).unwrap();
    s.pin(PinKind::Playlist, "x", "P", "", &ids(&["s2"]))
        .unwrap();
    assert_eq!(s.pins().unwrap().len(), 2);
    s.unpin(PinKind::Album, "x").unwrap();
    assert_eq!(s.needed_song_ids().unwrap(), ids(&["s2"]));
}

#[test]
fn pinning_again_updates_the_name_and_keeps_the_time() {
    let f = Fixture::new();
    let s = f.store();
    s.pin(PinKind::Album, "a1", "Old", "c1", &ids(&["s1"]))
        .unwrap();
    let first = s
        .pin_by_id(PinKind::Album, "a1")
        .unwrap()
        .unwrap()
        .pinned_at;
    s.pin(PinKind::Album, "a1", "New", "c2", &ids(&["s1", "s2"]))
        .unwrap();
    let pin = s.pin_by_id(PinKind::Album, "a1").unwrap().unwrap();
    assert_eq!(pin.name, "New");
    assert_eq!(pin.cover_art_id, "c2");
    assert_eq!(pin.pinned_at, first);
    assert_eq!(pin.song_count, 2);
}

#[test]
fn the_states_of_a_download() {
    let f = Fixture::new();
    let s = f.store();
    s.pin_song("s1", "One", "").unwrap();
    s.mark_downloading("s1").unwrap();
    assert_eq!(s.file("s1").unwrap().unwrap().state, FileState::Downloading);
    assert!(s.files_to_download(10).unwrap().is_empty());
    s.set_progress("s1", 400).unwrap();
    assert_eq!(s.file("s1").unwrap().unwrap().bytes_done, 400);

    s.mark_failed("s1", OfflineError::with_code(OfflineErrorCode::Network))
        .unwrap();
    assert_eq!(s.file("s1").unwrap().unwrap().state, FileState::Failed);
    assert_eq!(
        s.file("s1").unwrap().unwrap().error,
        OfflineError::with_code(OfflineErrorCode::Network)
    );
    assert!(s.files_to_download(10).unwrap().is_empty());
    s.set_progress("s1", 999).unwrap();
    assert_eq!(s.file("s1").unwrap().unwrap().bytes_done, 400);

    s.retry_failed().unwrap();
    assert_eq!(s.file("s1").unwrap().unwrap().state, FileState::Queued);
    assert!(s.file("s1").unwrap().unwrap().error.is_none());
    assert_eq!(s.files_to_download(10).unwrap().len(), 1);

    s.mark_downloading("s1").unwrap();
    s.record_finished(&finished("s1", "original", "")).unwrap();
    let ready = s.file("s1").unwrap().unwrap();
    assert_eq!(ready.state, FileState::Ready);
    assert!(ready.has_file());
    assert_eq!(ready.size, 1000);
    assert_eq!(ready.bytes_done, 1000);
    assert_eq!(ready.quality, "original");
    assert_eq!(ready.server.marker, "2026-01-01T00:00:00Z");
    assert_eq!(ready.content_type, "audio/flac");
    assert!(ready.finished_at > 0);
    assert!(s.playable_file("s1").unwrap().is_some());
    assert_eq!(s.playable_song_ids().unwrap(), ids(&["s1"]));
}

#[test]
fn a_download_that_was_running_is_queued_again_after_a_restart() {
    let f = Fixture::new();
    let s = f.store();
    s.pin(PinKind::Album, "a1", "A", "", &ids(&["s1", "s2"]))
        .unwrap();
    s.mark_downloading("s1").unwrap();
    s.mark_failed("s2", OfflineError::with_code(OfflineErrorCode::Network))
        .unwrap();
    s.reset_interrupted().unwrap();
    assert_eq!(s.file("s1").unwrap().unwrap().state, FileState::Queued);
    assert_eq!(s.file("s2").unwrap().unwrap().state, FileState::Failed);
}

#[test]
fn the_first_request_is_downloaded_first_and_the_limit_is_kept() {
    let f = Fixture::new();
    let s = f.store();
    s.pin_song("b", "B", "").unwrap();
    s.pin_song("a", "A", "").unwrap();
    s.pin_song("c", "C", "").unwrap();
    let two = s.files_to_download(2).unwrap();
    assert_eq!(two.len(), 2);
    assert_eq!(two[0].song_id, "b");
    assert_eq!(two[1].song_id, "a");
    assert!(s.files_to_download(0).unwrap().is_empty());
}

#[test]
fn a_file_that_has_another_path_reports_the_old_path() {
    let f = Fixture::new();
    let s = f.store();
    s.pin_song("s1", "One", "").unwrap();
    let replaced = s.record_finished(&finished("s1", "original", "")).unwrap();
    assert!(replaced.is_empty());

    let replaced = s.record_finished(&finished("s1", "original", "")).unwrap();
    assert!(replaced.is_empty());

    let other = finished("s1", "mp3@192", "media/00/00/s1.mp3");
    let replaced = s.record_finished(&other).unwrap();
    assert_eq!(replaced, "media/00/00/s1.flac");
    assert_eq!(s.file("s1").unwrap().unwrap().path, "media/00/00/s1.mp3");
    assert_eq!(
        s.known_paths().unwrap(),
        HashSet::from(["media/00/00/s1.mp3".to_owned()])
    );
}

#[test]
fn a_finished_file_needs_a_record() {
    let f = Fixture::new();
    let s = f.store();
    assert!(
        s.record_finished(&finished("none", "original", ""))
            .is_err()
    );
}

#[test]
fn a_song_that_changed_on_the_server_stays_playable_and_is_downloaded_again() {
    let f = Fixture::new();
    let s = f.store();
    s.pin_song("s1", "One", "").unwrap();
    s.record_finished(&finished("s1", "original", "")).unwrap();
    s.mark_changed("s1").unwrap();

    let file = s.file("s1").unwrap().unwrap();
    assert_eq!(file.remote, RemoteState::Changed);
    assert_eq!(file.state, FileState::Queued);
    assert!(file.has_file());
    assert!(s.playable_file("s1").unwrap().is_some());
    assert_eq!(s.files_to_download(10).unwrap().len(), 1);
    assert_eq!(
        s.pin_by_id(PinKind::Song, "s1")
            .unwrap()
            .unwrap()
            .changed_count,
        1
    );

    s.record_finished(&finished("s1", "original", "")).unwrap();
    assert_eq!(s.file("s1").unwrap().unwrap().remote, RemoteState::Current);
    assert_eq!(s.file("s1").unwrap().unwrap().state, FileState::Ready);
    assert_eq!(
        s.pin_by_id(PinKind::Song, "s1")
            .unwrap()
            .unwrap()
            .changed_count,
        0
    );
}

#[test]
fn a_song_without_a_file_is_not_marked_changed() {
    let f = Fixture::new();
    let s = f.store();
    s.pin_song("s1", "One", "").unwrap();
    s.mark_changed("s1").unwrap();
    assert_eq!(s.file("s1").unwrap().unwrap().remote, RemoteState::Current);
    s.mark_changed("none").unwrap();
}

#[test]
fn a_song_that_is_missing_on_the_server_stays_and_is_not_downloaded() {
    let f = Fixture::new();
    let s = f.store();
    s.pin(PinKind::Album, "a1", "A", "", &ids(&["s1", "s2"]))
        .unwrap();
    s.record_finished(&finished("s1", "original", "")).unwrap();
    s.mark_missing("s1").unwrap();
    s.mark_missing("s2").unwrap();

    assert_eq!(s.file("s1").unwrap().unwrap().remote, RemoteState::Missing);
    assert!(s.playable_file("s1").unwrap().is_some());
    assert!(s.files_to_download(10).unwrap().is_empty());
    assert!(s.files_to_remove().unwrap().is_empty());
    assert!(s.is_needed("s1").unwrap());
    assert_eq!(
        s.pin_by_id(PinKind::Album, "a1")
            .unwrap()
            .unwrap()
            .missing_count,
        2
    );

    s.set_members(PinKind::Album, "a1", &ids(&["s1", "s2", "s3"]))
        .unwrap();
    assert_eq!(s.file("s1").unwrap().unwrap().remote, RemoteState::Missing);

    s.mark_present("s2").unwrap();
    assert_eq!(s.file("s2").unwrap().unwrap().remote, RemoteState::Current);
    let mut to_dl: Vec<String> = s
        .files_to_download(10)
        .unwrap()
        .into_iter()
        .map(|f| f.song_id)
        .collect();
    to_dl.sort();
    assert_eq!(to_dl, ids(&["s2", "s3"]));
}

#[test]
fn a_missing_mark_only_changes_with_the_unpin() {
    let f = Fixture::new();
    let s = f.store();
    s.pin_song("s1", "One", "").unwrap();
    s.record_finished(&finished("s1", "original", "")).unwrap();
    s.mark_missing("s1").unwrap();
    s.mark_changed("s1").unwrap();
    assert_eq!(s.file("s1").unwrap().unwrap().remote, RemoteState::Missing);
    s.record_finished(&finished("s1", "original", "")).unwrap();
    assert_eq!(s.file("s1").unwrap().unwrap().remote, RemoteState::Missing);
    s.unpin(PinKind::Song, "s1").unwrap();
    assert_eq!(s.files_to_remove().unwrap().len(), 1);
}

#[test]
fn a_new_quality_queues_the_files_of_another_quality() {
    let f = Fixture::new();
    let s = f.store();
    s.pin(
        PinKind::Album,
        "a1",
        "A",
        "",
        &ids(&["s1", "s2", "s3", "s4"]),
    )
    .unwrap();
    s.record_finished(&finished("s1", "original", "")).unwrap();
    s.record_finished(&finished("s2", "mp3@192", "")).unwrap();
    s.record_finished(&finished("s3", "original", "")).unwrap();
    s.mark_missing("s3").unwrap();

    assert_eq!(s.requeue_for_quality("mp3@192").unwrap(), 1);
    assert_eq!(s.file("s1").unwrap().unwrap().state, FileState::Queued);
    assert!(s.file("s1").unwrap().unwrap().has_file());
    assert_eq!(s.file("s1").unwrap().unwrap().quality, "original");
    assert_eq!(s.file("s2").unwrap().unwrap().state, FileState::Ready);
    assert_eq!(s.file("s3").unwrap().unwrap().state, FileState::Ready);
    assert_eq!(s.requeue_for_quality("mp3@192").unwrap(), 0);
}

#[test]
fn the_summary_of_a_pin_counts_the_states() {
    let f = Fixture::new();
    let s = f.store();
    s.pin(
        PinKind::Album,
        "a1",
        "Album",
        "cov",
        &ids(&["s1", "s2", "s3", "s4", "s5"]),
    )
    .unwrap();
    s.record_finished(&finished("s1", "original", "")).unwrap();
    s.record_finished(&finished("s2", "original", "")).unwrap();
    s.mark_changed("s2").unwrap();
    s.mark_failed("s3", OfflineError::with_code(OfflineErrorCode::Network))
        .unwrap();
    s.mark_missing("s1").unwrap();
    s.mark_downloading("s4").unwrap();

    let pin = s.pin_by_id(PinKind::Album, "a1").unwrap().unwrap();
    assert_eq!(pin.name, "Album");
    assert_eq!(pin.song_count, 5);
    assert_eq!(pin.playable_count, 2);
    assert_eq!(pin.pending_count, 3);
    assert_eq!(pin.failed_count, 1);
    assert_eq!(pin.changed_count, 1);
    assert_eq!(pin.missing_count, 1);
    assert_eq!(pin.bytes, 2000);
    assert!(s.pin_by_id(PinKind::Album, "none").unwrap().is_none());
}

#[test]
fn the_list_of_pins_is_sorted_by_name_and_a_pin_without_members_is_listed() {
    let f = Fixture::new();
    let s = f.store();
    s.pin(PinKind::Playlist, "p1", "beta", "", &[]).unwrap();
    s.pin(PinKind::Album, "a1", "Alpha", "", &ids(&["s1"]))
        .unwrap();
    s.pin_song("s9", "Gamma", "").unwrap();
    let pins = s.pins().unwrap();
    assert_eq!(pins.len(), 3);
    assert_eq!(pins[0].name, "Alpha");
    assert_eq!(pins[1].name, "beta");
    assert_eq!(pins[1].song_count, 0);
    assert_eq!(pins[2].name, "Gamma");
    assert_eq!(pins[2].kind, PinKind::Song);
}

#[test]
fn a_library_sync_keeps_the_rows_that_a_pin_needs() {
    let mut f = Fixture::new();
    let first = f.library.next_generation().unwrap();
    f.library
        .upsert_artists(
            &[
                make_artist("ar1"),
                make_artist("ar2"),
                make_artist("ar3"),
                make_artist("ar4"),
            ],
            first,
        )
        .unwrap();
    f.library
        .upsert_albums(
            &[
                make_album("al1", "ar1", ""),
                make_album("al2", "ar2", ""),
                make_album("al3", "ar3", ""),
                make_album("al4", "ar4", ""),
            ],
            first,
        )
        .unwrap();
    f.library
        .upsert_songs(
            &[
                make_song("s1", "al1", "ar1", ""),
                make_song("s2", "al2", "ar2", ""),
                make_song("s3", "al3", "ar3", ""),
                make_song("s4", "al4", "ar4", ""),
            ],
            first,
        )
        .unwrap();
    {
        let s = f.store();
        s.pin_song("s1", "One", "").unwrap();
        s.pin(PinKind::Album, "al2", "Two", "", &[]).unwrap();
    }

    let second = f.library.next_generation().unwrap();
    f.library.prune(second).unwrap();

    assert_eq!(
        f.library
            .songs_by_ids(&ids(&["s1", "s2", "s3", "s4"]))
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        column(&f.library, "SELECT id FROM album ORDER BY id"),
        ids(&["al1", "al2"])
    );
    assert_eq!(
        column(&f.library, "SELECT id FROM artist ORDER BY id"),
        ids(&["ar1", "ar2"])
    );

    {
        let s = f.store();
        s.unpin(PinKind::Song, "s1").unwrap();
        s.unpin(PinKind::Album, "al2").unwrap();
    }
    let third = f.library.next_generation().unwrap();
    f.library.prune(third).unwrap();
    assert!(column(&f.library, "SELECT id FROM song").is_empty());
    assert!(column(&f.library, "SELECT id FROM album").is_empty());
    assert!(column(&f.library, "SELECT id FROM artist").is_empty());
}

#[test]
fn a_pruned_song_that_a_pin_needs_keeps_its_album_and_artist() {
    let mut f = Fixture::new();
    let first = f.library.next_generation().unwrap();
    f.library
        .upsert_artists(&[make_artist("ar1"), make_artist("ar2")], first)
        .unwrap();
    f.library
        .upsert_albums(&[make_album("al1", "ar1", "")], first)
        .unwrap();
    f.library
        .upsert_songs(&[make_song("s1", "al1", "ar2", "")], first)
        .unwrap();
    f.store()
        .pin(PinKind::Playlist, "p1", "List", "", &ids(&["s1"]))
        .unwrap();
    let next = f.library.next_generation().unwrap();
    f.library.prune(next).unwrap();
    assert_eq!(
        column(&f.library, "SELECT id FROM artist ORDER BY id"),
        ids(&["ar1", "ar2"])
    );
    assert_eq!(column(&f.library, "SELECT id FROM album"), ids(&["al1"]));
}

#[test]
fn the_covers_of_the_needed_items_are_listed() {
    let mut f = Fixture::new();
    let first = f.library.next_generation().unwrap();
    f.library
        .upsert_albums(
            &[
                make_album("al1", "ar1", "cov-al1"),
                make_album("al9", "ar1", "cov-al9"),
            ],
            first,
        )
        .unwrap();
    f.library
        .upsert_songs(
            &[
                make_song("s1", "al1", "ar1", "cov-s1"),
                make_song("s2", "al1", "ar1", ""),
                make_song("s3", "", "", ""),
                make_song("s9", "al9", "ar1", "cov-s9"),
            ],
            first,
        )
        .unwrap();
    let s = f.store();
    s.pin(
        PinKind::Playlist,
        "p1",
        "List",
        "cov-p1",
        &ids(&["s1", "s2", "s3"]),
    )
    .unwrap();
    s.pin(PinKind::Album, "al9", "Nine", "", &[]).unwrap();
    assert_eq!(
        s.needed_cover_art_ids().unwrap(),
        ids(&["al1", "cov-al9", "cov-p1", "cov-s1", "s3"])
    );
}

#[test]
fn lyrics_are_kept_for_a_needed_song_and_go_with_the_record() {
    let f = Fixture::new();
    let s = f.store();
    assert!(s.set_lyrics("s1", None, "server").is_err());
    s.pin(PinKind::Album, "a1", "A", "", &ids(&["s1", "s2"]))
        .unwrap();
    assert_eq!(s.songs_without_lyrics().unwrap(), ids(&["s1", "s2"]));

    let lyrics = StructuredLyrics {
        synced: true,
        offset_ms: 0,
        language: "eng".to_owned(),
        kind: String::new(),
        lines: vec![
            LyricLine {
                start_ms: 0,
                text: "first line".to_owned(),
                cues: Vec::new(),
            },
            LyricLine {
                start_ms: 2500,
                text: "second line with \"quotes\" and ü".to_owned(),
                cues: Vec::new(),
            },
        ],
    };
    s.set_lyrics("s1", Some(&lyrics), "lrclib").unwrap();
    s.set_lyrics("s2", None, "server").unwrap();
    assert!(s.songs_without_lyrics().unwrap().is_empty());

    let stored = s.lyrics("s1").unwrap().unwrap();
    assert!(stored.found);
    assert_eq!(stored.source, "lrclib");
    assert!(stored.lyrics.synced);
    assert_eq!(stored.lyrics.language, "eng");
    assert_eq!(stored.lyrics.lines, lyrics.lines);

    let none = s.lyrics("s2").unwrap().unwrap();
    assert!(!none.found);
    assert!(none.lyrics.lines.is_empty());
    assert!(s.lyrics("other").unwrap().is_none());

    s.set_lyrics("s1", None, "server").unwrap();
    assert!(!s.lyrics("s1").unwrap().unwrap().found);

    s.unpin(PinKind::Album, "a1").unwrap();
    s.remove_file("s1").unwrap();
    assert!(s.lyrics("s1").unwrap().is_none());
    assert!(s.lyrics("s2").unwrap().is_some());
}

#[test]
fn a_database_of_the_old_schema_gets_the_tables_and_keeps_its_data() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("library.sqlite");
    {
        let conn = Connection::open(&path).unwrap();
        for script in &LIBRARY_MIGRATIONS[..2] {
            for stmt in statements_of(script) {
                conn.execute(&stmt, []).unwrap();
            }
        }
        conn.pragma_update(None, "user_version", 2i64).unwrap();
        conn.execute(
            "INSERT INTO song(id, album_id, album_name, artist_id, artist_name, title, sort_key, track_no, disc_no, \
             duration_ms, year, genre, suffix, bitrate, size, path, cover_art_id, starred_at, rating, play_count, seen) \
             VALUES('old-song', 'al', 'Album', 'ar', 'Artist', 'Old title', 'old title', 1, 1, 1000, 2000, 'Rock', \
             'flac', 900, 5000, 'a/b.flac', 'cv', '', 0, 0, 1)",
            [],
        )
        .unwrap();
    }

    {
        let mut library = LibraryStore::new();
        library.open(&path).unwrap();
        let songs = library.songs_by_ids(&ids(&["old-song"])).unwrap();
        assert_eq!(songs.len(), 1);
        assert_eq!(songs[0].title, "Old title");
        assert_eq!(songs[0].size, 5000);

        let store = OfflineStore::new(&library);
        store.pin_song("old-song", "Old title", "cv").unwrap();
        store
            .record_finished(&finished("old-song", "original", ""))
            .unwrap();
        let version: i64 = library
            .connection()
            .unwrap()
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, LIBRARY_MIGRATIONS.len() as i64);
    }
    {
        let mut library = LibraryStore::new();
        library.open(&path).unwrap();
        let store = OfflineStore::new(&library);
        assert!(store.playable_file("old-song").unwrap().is_some());
        assert_eq!(store.pins().unwrap().len(), 1);
        assert_eq!(library.songs_by_ids(&ids(&["old-song"])).unwrap().len(), 1);
    }
}

#[test]
fn word_level_lyrics_round_trip_and_keep_legacy_two_element_rows() {
    let f = Fixture::new();
    let s = f.store();
    s.pin_song("s1", "One", "").unwrap();
    s.pin_song("s2", "Two", "").unwrap();

    let lyrics = StructuredLyrics {
        synced: true,
        offset_ms: 0,
        language: "eng".to_owned(),
        kind: String::new(),
        lines: vec![
            LyricLine {
                start_ms: 1000,
                text: "Hello world".to_owned(),
                cues: vec![
                    LyricCue {
                        start_ms: 1000,
                        end_ms: 1400,
                        text: "Hello ".to_owned(),
                    },
                    LyricCue {
                        start_ms: 1400,
                        end_ms: 2000,
                        text: "world".to_owned(),
                    },
                ],
            },
            LyricLine {
                start_ms: 3000,
                text: "Plain line".to_owned(),
                cues: Vec::new(),
            },
        ],
    };
    s.set_lyrics("s1", Some(&lyrics), "server").unwrap();

    let stored = s.lyrics("s1").unwrap().unwrap();
    assert!(stored.found);
    assert_eq!(stored.lyrics.lines, lyrics.lines);

    f.library
        .connection()
        .unwrap()
        .execute(
            "INSERT INTO offline_lyrics(song_id, found, source, synced, language, lines) \
             VALUES('s2', 1, 'server', 1, 'eng', ?1)",
            [r#"[[500,"Legacy line"]]"#],
        )
        .unwrap();

    let legacy = s.lyrics("s2").unwrap().unwrap();
    assert!(legacy.found);
    assert_eq!(
        legacy.lyrics.lines,
        vec![LyricLine {
            start_ms: 500,
            text: "Legacy line".to_owned(),
            cues: Vec::new(),
        }]
    );
}
