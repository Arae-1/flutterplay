// SPDX-License-Identifier: GPL-3.0-or-later
//! The bare songs of the queue have no artist id and no album id. They get their data from the server. The entry changes in place.

use super::*;
use flutterplay_types::Song;

const TWO_BARE_ENTRIES: &str = r#"{"subsonic-response":{"status":"ok","version":"1.16.1","playQueue":{"current":"s1","position":0,"entry":[{"id":"s1","title":"One","duration":300},{"id":"s2","title":"Two","duration":200}]}}}"#;

const SONG_ANSWER: &str = r#"{"subsonic-response":{"status":"ok","version":"1.16.1","song":{"id":"s1","title":"Server title","artist":"Server artist","album":"Server album","artistId":"ar1","albumId":"al1","duration":111,"replayGain":{"trackGain":-6.0,"trackPeak":1.0}}}}"#;

const SONG_REFUSAL: &str = r#"{"subsonic-response":{"status":"failed","version":"1.16.1","error":{"code":70,"message":"Data not found"}}}"#;

#[test]
fn a_bare_song_gets_its_artist_album_and_replay_gain_and_keeps_its_texts() {
    let transport = RecordingTransport::ok();
    transport.route(
        "getPlayQueue",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","playQueue":{"current":"s1","position":0,"entry":[{"id":"s1","title":"One","duration":300}]}}}"#,
    );
    transport.route("getSong", SONG_ANSWER);
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.until("the filled entry", |h| {
        h.queue.first().is_some_and(|e| e.song.artist_id == "ar1")
    });
    let song = &harness.queue[0].song;
    assert_eq!(song.album_id, "al1");
    assert_eq!(song.replay_gain_track_gain, -6.0);
    // The group texts and the length of the bare entry stay.
    assert_eq!(song.title, "One");
    assert_eq!(song.duration_ms, 300_000);
    assert_eq!(song.artist_name, "Server artist");
    assert_eq!(transport.queries_of("getSong").len(), 1);
}

#[test]
fn a_song_that_nobody_gives_is_not_asked_again_after_an_edit_of_the_queue() {
    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", TWO_BARE_ENTRIES);
    transport.route("getSong", SONG_REFUSAL);
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.until_requests("getSong", 2);
    harness.until("the queue", |h| h.queue.len() == 2);
    harness.core.send(Command::QueueMove {
        entry_id: harness.queue[1].id,
        to: 0,
    });
    harness.until("the move", |h| h.queue[0].song.id == "s2");
    assert_eq!(transport.queries_of("getSong").len(), 2);
    assert!(harness.queue.iter().all(|e| e.song.artist_id.is_empty()));
}

#[test]
fn a_song_with_an_artist_id_is_not_asked_for() {
    let transport = RecordingTransport::ok();
    transport.route(
        "getPlayQueue",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","playQueue":{"current":"s1","position":0,"entry":[{"id":"s1","title":"One","duration":300},{"id":"s2","title":"Two","duration":200,"artistId":"ar2","albumId":"al2"}]}}}"#,
    );
    transport.route("getSong", SONG_ANSWER);
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.until("the filled entry", |h| {
        h.queue.first().is_some_and(|e| e.song.artist_id == "ar1")
    });
    harness.core.send(Command::QueueMove {
        entry_id: harness.queue[1].id,
        to: 0,
    });
    harness.until("the move", |h| h.queue[0].song.id == "s2");
    assert_eq!(transport.queries_of("getSong").len(), 1);
    assert_eq!(harness.queue[0].song.artist_id, "ar2");
}

/// The second entry is bare and the server refuses it. The first entry has its artist and album.
const FULL_AND_BARE_ENTRIES: &str = r#"{"subsonic-response":{"status":"ok","version":"1.16.1","playQueue":{"current":"s1","position":0,"entry":[{"id":"s1","title":"One","duration":300,"artistId":"ar1","albumId":"al1"},{"id":"s2","title":"Two","duration":200}]}}}"#;

/// True when the player last set a next track. False when it cleared one. None before the first call.
fn last_next_is_set(calls: &Arc<Mutex<PlayerCalls>>) -> Option<bool> {
    calls
        .lock()
        .expect("lock")
        .nexts
        .last()
        .map(Option::is_some)
}

#[test]
fn a_song_that_nobody_gives_is_armed_as_next_again_after_the_queue_is_replaced() {
    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", FULL_AND_BARE_ENTRIES);
    transport.route("getSong", SONG_REFUSAL);
    let (mut harness, calls) =
        Harness::connected_recording(Arc::clone(&transport), &[], PlayerCaps::default());
    harness.until("the queue", |h| h.queue.len() == 2);
    harness.until_requests("getSong", 1);
    harness.core.send(Command::PlayIndex(0));
    harness.until("the first song loads", |_| {
        !last_load_url(&calls).is_empty()
    });
    engine_events(&calls).state(EngineState::Ready);
    harness.until("the bare song is armed as next", |_| {
        last_next_is_set(&calls) == Some(true)
    });

    // The same songs replace the queue. Nobody gives the bare song. So the core does not ask again. The song must still end its wait.
    let songs: Vec<Song> = harness.queue.iter().map(|e| e.song.clone()).collect();
    let armed_before = calls.lock().expect("lock").nexts.len();
    harness.core.send(Command::PlaySongs { songs, start: 0 });
    harness.until("the bare song is armed again", |_| {
        let calls = calls.lock().expect("lock");
        calls.nexts.len() > armed_before && calls.nexts.last().is_some_and(Option::is_some)
    });
    assert_eq!(transport.queries_of("getSong").len(), 1);
}
