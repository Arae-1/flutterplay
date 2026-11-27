// SPDX-License-Identifier: GPL-3.0-or-later
//! Play, append, and play next by song id. A song that the library cache lacks comes from the server. The order and the start row
//! of the request stay the same.

use super::{Harness, group_song};
use crate::testing::RecordingTransport;
use crate::{Command, OfflineKind};
use flutterplay_types::Song;

/// A server answer to `getSong` for the song with the id.
fn song_answer(id: &str, title: &str) -> String {
    format!(
        r#"{{"subsonic-response":{{"status":"ok","version":"1.16.1","song":{{"id":"{id}","title":"{title}","artist":"Far artist","album":"Far album","artistId":"ar9","albumId":"al9","duration":180}}}}}}"#
    )
}

const SONG_REFUSAL: &str = r#"{"subsonic-response":{"status":"failed","version":"1.16.1","error":{"code":70,"message":"Data not found"}}}"#;

/// Write songs into the library cache, as a sync does.
fn seed(harness: &Harness, songs: Vec<Song>) {
    let server = harness.core.current_server().expect("a set-up server");
    server
        .library
        .run_now(move |store| store.upsert_songs(&songs, 1))
        .expect("the write");
}

fn ids_of(harness: &Harness) -> Vec<&str> {
    harness
        .queue
        .iter()
        .map(|entry| entry.song.id.as_str())
        .collect()
}

#[test]
fn a_song_that_the_cache_lacks_comes_from_the_server_and_plays() {
    let transport = RecordingTransport::ok();
    transport.route("getSong", &song_answer("far", "Far song"));
    let mut harness = Harness::connected(transport.clone());
    harness.core.send(Command::Play {
        song_ids: vec!["far".to_owned()],
        start: 0,
    });
    harness.until("the song plays", |h| {
        h.player.song.as_ref().is_some_and(|song| song.id == "far")
    });
    assert_eq!(harness.queue[0].song.title, "Far song");
    assert_eq!(harness.queue[0].song.artist_name, "Far artist");
    let queries = transport.queries_of("getSong");
    assert_eq!(queries.len(), 1, "{queries:?}");
    assert!(queries[0].contains("id=far"), "{queries:?}");
}

#[test]
fn the_order_and_the_start_row_hold_when_the_cache_lacks_some_songs() {
    let transport = RecordingTransport::ok();
    transport.route_matching("getSong", "id=far-1", &song_answer("far-1", "Far one"));
    transport.route_matching("getSong", "id=far-2", &song_answer("far-2", "Far two"));
    transport.route("getSong", SONG_REFUSAL);
    let mut harness = Harness::connected(transport.clone());
    seed(&harness, vec![group_song("cached")]);
    harness.core.send(Command::Play {
        song_ids: vec![
            "cached".to_owned(),
            "far-1".to_owned(),
            "no-such".to_owned(),
            "far-2".to_owned(),
        ],
        // The row of "far-2" in the request: the row counts the unknown id.
        start: 3,
    });
    harness.until("the song plays", |h| {
        h.player
            .song
            .as_ref()
            .is_some_and(|song| song.id == "far-2")
    });
    assert_eq!(ids_of(&harness), ["cached", "far-1", "far-2"]);
    assert_eq!(harness.player.queue_index, Some(2));
    assert_eq!(transport.queries_of("getSong").len(), 3);
}

#[test]
fn a_song_that_nobody_gives_is_dropped_and_the_next_command_still_runs() {
    let transport = RecordingTransport::ok();
    transport.route("getSong", SONG_REFUSAL);
    let mut harness = Harness::connected(transport.clone());
    seed(&harness, vec![group_song("cached")]);
    harness.core.send(Command::Play {
        song_ids: vec!["no-such".to_owned()],
        start: 0,
    });
    harness.core.send(Command::QueueAppend {
        song_ids: vec!["cached".to_owned()],
    });
    harness.until("the append", |h| ids_of(h) == ["cached"]);
    assert!(harness.player.song.is_none());
    assert_eq!(transport.queries_of("getSong").len(), 1);
}

#[test]
fn a_command_that_comes_during_a_lookup_waits_for_it() {
    let transport = RecordingTransport::ok();
    transport.route("getSong", &song_answer("far", "Far song"));
    let mut harness = Harness::connected(transport.clone());
    seed(&harness, vec![group_song("cached")]);
    // The play waits for the server. The append sent after it must still come after the played song.
    harness.core.send(Command::Play {
        song_ids: vec!["far".to_owned()],
        start: 0,
    });
    harness.core.send(Command::QueueAppend {
        song_ids: vec!["cached".to_owned()],
    });
    harness.until("the queue", |h| ids_of(h) == ["far", "cached"]);
}

#[test]
fn play_next_with_a_song_that_the_cache_lacks_puts_it_after_the_current_one() {
    let transport = RecordingTransport::ok();
    transport.route("getSong", &song_answer("far", "Far song"));
    let mut harness = Harness::connected(transport);
    seed(&harness, vec![group_song("cached")]);
    harness.core.send(Command::Play {
        song_ids: vec!["cached".to_owned()],
        start: 0,
    });
    harness.until("the first song plays", |h| {
        h.player
            .song
            .as_ref()
            .is_some_and(|song| song.id == "cached")
    });
    harness.core.send(Command::QueuePlayNext {
        song_ids: vec!["far".to_owned()],
    });
    harness.until("the play next", |h| ids_of(h) == ["cached", "far"]);
}

#[test]
fn offline_the_missing_song_is_dropped_and_the_server_is_not_asked() {
    let transport = RecordingTransport::ok();
    transport.route("getSong", &song_answer("far", "Far song"));
    let mut harness = Harness::connected(transport.clone());
    seed(&harness, vec![group_song("cached")]);
    harness.core.send(Command::SetOfflineMode(true));
    harness.until("the manual state", |h| {
        h.offline.kind == OfflineKind::Manual
    });
    harness.core.send(Command::Play {
        song_ids: vec!["far".to_owned()],
        start: 0,
    });
    harness.core.send(Command::QueueAppend {
        song_ids: vec!["cached".to_owned()],
    });
    harness.until("the append", |h| ids_of(h) == ["cached"]);
    assert!(transport.queries_of("getSong").is_empty());
}

#[test]
fn play_shuffled_turns_the_shuffle_on_and_plays_one_song_of_the_list() {
    let mut harness = Harness::connected(RecordingTransport::ok());
    let ids: Vec<String> = (0..12).map(|number| format!("song-{number}")).collect();
    seed(&harness, ids.iter().map(|id| group_song(id)).collect());
    harness.core.send(Command::PlayShuffled {
        song_ids: ids.clone(),
    });
    harness.until("the shuffled play", |h| {
        h.player.shuffle && h.player.song.is_some()
    });
    assert_eq!(ids_of(&harness), ids);
    let start = harness.player.queue_index.expect("a current row");
    assert_eq!(
        harness.player.song.as_ref().map(|song| song.id.as_str()),
        Some(ids[start].as_str())
    );
}
