// SPDX-License-Identifier: GPL-3.0-or-later
//! The bare songs of the queue (no artist id and no album id) get their data from the server, and the entry changes in place.

use super::*;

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
