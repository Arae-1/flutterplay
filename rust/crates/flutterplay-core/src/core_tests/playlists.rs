//! The playlist writes of the core, on the mock transport (`playlist_writes`). The server answers with fixed bodies.
//! The cache of the library is the one of the harness. A created playlist is in it, so the moves and the deletes find it.

use super::*;

const PLAYLIST_CREATED: &str = r#"{"subsonic-response":{"status":"ok","version":"1.16.1","playlist":{"id":"p9","name":"Mix","owner":"user","public":false,"songCount":2,"duration":0}}}"#;
const PLAYLIST_NOT_PUBLIC: &str = r#"{"subsonic-response":{"status":"ok","version":"1.16.1","playlist":{"id":"p9","name":"Mix","owner":"user","public":false,"songCount":0,"duration":0}}}"#;

fn playlist_answer(transport: &RecordingTransport, body: &str) {
    transport.route("createPlaylist", body);
}

#[test]
fn a_new_playlist_gets_the_songs_and_the_cache_changes() {
    let transport = RecordingTransport::ok();
    playlist_answer(&transport, PLAYLIST_CREATED);
    let mut harness = Harness::connected(Arc::clone(&transport));
    let revision = harness.revision;
    harness.core.send(Command::PlaylistCreate {
        name: "  Mix  ".to_owned(),
        public: false,
        song_ids: vec!["s1".to_owned(), "s2".to_owned()],
    });
    harness.until("the event", |h| !h.playlist_events.is_empty());
    assert_eq!(
        harness.playlist_events[0],
        crate::PlaylistEvent::Created {
            id: "p9".to_owned(),
            name: "Mix".to_owned(),
        }
    );
    harness.until("the cache change", |h| h.revision > revision);
    let calls = transport.queries_of("createPlaylist");
    assert_eq!(calls.len(), 1);
    assert!(calls[0].contains("name=Mix"), "{}", calls[0]);
    assert!(
        calls[0].contains("songId=s1") && calls[0].contains("songId=s2"),
        "{}",
        calls[0]
    );
    assert!(harness.playlist_failures.is_empty());
}

#[test]
fn a_public_playlist_gets_a_second_call_when_the_server_made_it_private() {
    let transport = RecordingTransport::ok();
    playlist_answer(&transport, PLAYLIST_NOT_PUBLIC);
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.core.send(Command::PlaylistCreate {
        name: "Mix".to_owned(),
        public: true,
        song_ids: Vec::new(),
    });
    harness.until("the event", |h| !h.playlist_events.is_empty());
    let calls = transport.queries_of("updatePlaylist");
    assert_eq!(calls.len(), 1);
    assert!(calls[0].contains("public=true"), "{}", calls[0]);
    assert!(calls[0].contains("playlistId=p9"), "{}", calls[0]);
}

#[test]
fn an_empty_name_does_nothing_and_a_rename_is_trimmed() {
    let transport = RecordingTransport::ok();
    playlist_answer(&transport, PLAYLIST_CREATED);
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.core.send(Command::PlaylistCreate {
        name: "   ".to_owned(),
        public: false,
        song_ids: Vec::new(),
    });
    harness.core.send(Command::PlaylistRename {
        id: "p9".to_owned(),
        name: "  ".to_owned(),
    });
    harness.core.send(Command::PlaylistRename {
        id: "p9".to_owned(),
        name: "  New name  ".to_owned(),
    });
    harness.until("the rename", |h| !h.playlist_events.is_empty());
    assert_eq!(
        harness.playlist_events[0],
        crate::PlaylistEvent::Renamed {
            id: "p9".to_owned(),
            name: "New name".to_owned(),
        }
    );
    assert!(transport.queries_of("createPlaylist").is_empty());
    let calls = transport.queries_of("updatePlaylist");
    assert_eq!(calls.len(), 1);
    assert!(
        calls[0].contains("name=New+name") || calls[0].contains("name=New%20name"),
        "{}",
        calls[0]
    );
}

#[test]
fn a_refused_playlist_write_gives_the_error_and_no_event() {
    let transport = RecordingTransport::ok();
    transport.route("updatePlaylist", SERVER_REFUSAL);
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.core.send(Command::PlaylistSetPublic {
        id: "p9".to_owned(),
        public: true,
    });
    harness.until("the refusal", |h| !h.playlist_failures.is_empty());
    assert_eq!(harness.playlist_failures[0].api_code, 70);
    assert!(harness.playlist_events.is_empty());
}

#[test]
fn offline_mode_refuses_a_playlist_write_with_a_notice_and_no_call() {
    let transport = RecordingTransport::ok();
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.core.send(Command::SetOfflineMode(true));
    harness.until("offline", |h| h.offline.kind == OfflineKind::Manual);
    harness.core.send(Command::PlaylistAddSongs {
        id: "p9".to_owned(),
        song_ids: vec!["s1".to_owned()],
    });
    harness.until("the notice", |h| {
        h.notices.contains(&crate::NoticeCode::OfflineNotPossible)
    });
    assert!(transport.queries_of("updatePlaylist").is_empty());
    assert!(harness.playlist_events.is_empty());
}

#[test]
fn a_move_changes_the_cache_and_then_sends_the_whole_list() {
    let transport = RecordingTransport::ok();
    playlist_answer(&transport, PLAYLIST_CREATED);
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.core.send(Command::PlaylistCreate {
        name: "Mix".to_owned(),
        public: false,
        song_ids: vec!["s1".to_owned(), "s2".to_owned(), "s3".to_owned()],
    });
    harness.until("the event", |h| !h.playlist_events.is_empty());
    harness.core.send(Command::PlaylistMove {
        id: "p9".to_owned(),
        from: 2,
        to: 0,
    });
    // The cache changes first. The server gets the new order of all songs.
    harness.until("the list on the server", |_| {
        transport.queries_of("createPlaylist").len() == 2
    });
    let calls = transport.queries_of("createPlaylist");
    let replace = &calls[1];
    assert!(replace.contains("playlistId=p9"), "{replace}");
    let order: Vec<usize> = ["s3", "s1", "s2"]
        .iter()
        .map(|id| replace.find(&format!("songId={id}")).unwrap_or(usize::MAX))
        .collect();
    assert!(order[0] < order[1] && order[1] < order[2], "{replace}");
    // No event for a move that works.
    assert_eq!(harness.playlist_events.len(), 1);
}

#[test]
fn a_move_with_rows_that_do_not_exist_sends_no_call() {
    let transport = RecordingTransport::ok();
    playlist_answer(&transport, PLAYLIST_CREATED);
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.core.send(Command::PlaylistCreate {
        name: "Mix".to_owned(),
        public: false,
        song_ids: vec!["s1".to_owned()],
    });
    harness.until("the event", |h| !h.playlist_events.is_empty());
    harness.core.send(Command::PlaylistMove {
        id: "p9".to_owned(),
        from: 0,
        to: 5,
    });
    harness.core.send(Command::PlaylistDelete {
        id: "p9".to_owned(),
    });
    harness.until("the delete", |h| h.playlist_events.len() == 2);
    assert_eq!(transport.queries_of("createPlaylist").len(), 1);
    assert_eq!(
        harness.playlist_events[1],
        crate::PlaylistEvent::Deleted {
            id: "p9".to_owned(),
            name: "Mix".to_owned(),
        }
    );
}

#[test]
fn an_export_gives_the_code_and_a_playlist_without_songs_gives_an_error() {
    let transport = RecordingTransport::ok();
    playlist_answer(&transport, PLAYLIST_CREATED);
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.core.send(Command::PlaylistCreate {
        name: "Mix".to_owned(),
        public: false,
        song_ids: vec!["s1".to_owned(), "s2".to_owned()],
    });
    harness.until("the event", |h| !h.playlist_events.is_empty());
    harness.core.send(Command::PlaylistExport {
        id: "p9".to_owned(),
        file: None,
    });
    harness.until("the code", |h| !h.playlist_exports.is_empty());
    match &harness.playlist_exports[0] {
        crate::PlaylistExport::Copied { name, code } => {
            assert_eq!(name, "Mix");
            assert!(code.starts_with("flutterplay-playlist:1:"), "{code}");
        }
        other => panic!("unexpected export {other:?}"),
    }
    // The canned answer gives the same id, so this create replaces the songs of "p9" with none.
    harness.core.send(Command::PlaylistCreate {
        name: "Empty".to_owned(),
        public: false,
        song_ids: Vec::new(),
    });
    harness.until("the second event", |h| h.playlist_events.len() == 2);
    harness.core.send(Command::PlaylistExport {
        id: "p9".to_owned(),
        file: None,
    });
    harness.until("the error", |h| h.playlist_exports.len() == 2);
    assert_eq!(
        harness.playlist_exports[1],
        crate::PlaylistExport::Failed(crate::PlaylistExportError::Code(
            flutterplay_queue::QueueCodeError::NoSongs
        ))
    );
}

#[test]
fn an_export_to_a_file_that_cannot_be_written_gives_a_file_error() {
    let transport = RecordingTransport::ok();
    playlist_answer(&transport, PLAYLIST_CREATED);
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.core.send(Command::PlaylistCreate {
        name: "Mix".to_owned(),
        public: false,
        song_ids: vec!["s1".to_owned()],
    });
    harness.until("the event", |h| !h.playlist_events.is_empty());
    let missing_dir = std::env::temp_dir()
        .join("flutterplay-core-no-such-dir")
        .join("fav.flutterplay-playlist");
    harness.core.send(Command::PlaylistExport {
        id: "p9".to_owned(),
        file: Some(missing_dir.to_string_lossy().into_owned()),
    });
    harness.until("the file error", |h| !h.playlist_exports.is_empty());
    assert_eq!(
        harness.playlist_exports[0],
        crate::PlaylistExport::Failed(crate::PlaylistExportError::FileWrite)
    );
}

#[test]
fn a_playlist_of_the_queue_takes_the_songs_of_the_queue() {
    let transport = queue_of_two();
    playlist_answer(&transport, PLAYLIST_CREATED);
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.until("the restored queue", |h| h.queue.len() == 2);
    harness.core.send(Command::PlaylistCreateFromQueue {
        name: "From queue".to_owned(),
        public: false,
    });
    harness.until("the event", |h| !h.playlist_events.is_empty());
    let calls = transport.queries_of("createPlaylist");
    assert_eq!(calls.len(), 1);
    assert!(
        calls[0].contains("name=From+queue") || calls[0].contains("name=From%20queue"),
        "{}",
        calls[0]
    );
    assert!(
        calls[0].contains("songId=s1") && calls[0].contains("songId=s2"),
        "{}",
        calls[0]
    );
}
