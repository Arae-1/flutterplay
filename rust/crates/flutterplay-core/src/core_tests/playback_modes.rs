// SPDX-License-Identifier: GPL-3.0-or-later
//! The play modes through the core: the shuffle style, auto-continue, and the repeat count.

use super::*;
use flutterplay_queue::{RepeatMode, ShuffleStyle};

const RANDOM_ANSWER: &str = r#"{"subsonic-response":{"status":"ok","version":"1.16.1","randomSongs":{"song":[{"id":"s2","title":"Title s2","duration":200},{"id":"s3","title":"Title s3","duration":200}]}}}"#;

const SIMILAR_ANSWER: &str = r#"{"subsonic-response":{"status":"ok","version":"1.16.1","similarSongs2":{"song":[{"id":"s4","title":"Title s4","duration":200}]}}}"#;

const NO_SIMILAR_ANSWER: &str =
    r#"{"subsonic-response":{"status":"ok","version":"1.16.1","similarSongs2":{}}}"#;

/// A queue of two songs. The second song has an artist. So auto-continue asks for the similar songs first.
const QUEUE_WITH_ARTIST: &str = r#"{"subsonic-response":{"status":"ok","version":"1.16.1","playQueue":{"current":"s2","position":0,"entry":[{"id":"s1","title":"Title s1","duration":200},{"id":"s2","title":"Title s2","duration":200,"artistId":"ar1"}]}}}"#;

fn queued_ids(harness: &Harness) -> Vec<String> {
    harness
        .queue
        .iter()
        .map(|entry| entry.song.id.clone())
        .collect()
}

/// Play the last song of the queue and let it start.
fn play_last_song(harness: &mut Harness, calls: &Arc<Mutex<PlayerCalls>>) -> Arc<dyn PlayerEvents> {
    harness.core.send(Command::PlayIndex(1));
    harness.until("the last song", |_| last_load_url(calls).contains("id=s2"));
    let events = engine_events(calls);
    events.state(EngineState::Ready);
    harness.until("playing", |h| h.player.playing);
    events
}

#[test]
fn the_play_modes_reach_the_player_state_and_the_repeat_count_is_limited() {
    let mut harness = Harness::connected(RecordingTransport::ok());
    harness.until("the defaults", |h| h.player.repeat_count == 1);
    assert_eq!(harness.player.shuffle_style, ShuffleStyle::Random);
    assert!(!harness.player.auto_continue);

    harness
        .core
        .send(Command::SetShuffleStyle(ShuffleStyle::ByAlbum));
    harness.core.send(Command::SetAutoContinue(true));
    harness.until("the style and auto-continue", |h| {
        h.player.shuffle_style == ShuffleStyle::ByAlbum && h.player.auto_continue
    });

    harness.core.send(Command::SetRepeatCount(99));
    harness.until("the count is at most 10", |h| h.player.repeat_count == 10);
    harness.core.send(Command::SetRepeatCount(-1));
    harness.until("the count is at least 0", |h| h.player.repeat_count == 0);
    harness.core.send(Command::SetRepeatCount(5));
    harness.until("the count is 5", |h| h.player.repeat_count == 5);

    harness.core.send(Command::SetAutoContinue(false));
    harness.until("auto-continue is off", |h| !h.player.auto_continue);
}

#[test]
fn the_repeat_count_repeats_the_song_in_repeat_one_mode() {
    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", &play_queue_answer(&["s1", "s2"], "s1", 0));
    let (mut harness, calls) = Harness::connected_recording(transport, &[], PlayerCaps::default());
    harness.until("the restored queue", |h| h.queue.len() == 2);
    harness.core.send(Command::PlayIndex(0));
    harness.until("the first song", |_| {
        last_load_url(&calls).contains("id=s1")
    });
    let events = engine_events(&calls);
    events.state(EngineState::Ready);
    harness.until("playing", |h| h.player.playing);

    harness.core.send(Command::SetRepeatCount(2));
    harness.core.send(Command::SetRepeat(RepeatMode::One));
    harness.until("the repeat mode and the count", |h| {
        h.player.repeat == RepeatMode::One && h.player.repeat_count == 2
    });

    // Two repeats of the song follow the first play. The third end moves on to the next song.
    let loads_of_first = |calls: &Arc<Mutex<PlayerCalls>>| {
        calls
            .lock()
            .expect("lock")
            .loads
            .iter()
            .filter(|load| load.url.contains("id=s1"))
            .count()
    };
    for expected in [2, 3] {
        events.state(EngineState::Ended);
        harness.until("the repeat", |_| loads_of_first(&calls) == expected);
        events.state(EngineState::Ready);
    }
    events.state(EngineState::Ended);
    harness.until("the next song", |h| h.player.queue_index == Some(1));
    assert_eq!(loads_of_first(&calls), 3);
}

#[test]
fn auto_continue_adds_random_songs_that_are_not_queued_at_the_end_of_the_queue() {
    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", &play_queue_answer(&["s1", "s2"], "s1", 0));
    transport.route("getRandomSongs", RANDOM_ANSWER);
    let (mut harness, calls) =
        Harness::connected_recording(Arc::clone(&transport), &[], PlayerCaps::default());
    harness.until("the restored queue", |h| h.queue.len() == 2);
    harness.core.send(Command::SetAutoContinue(true));
    harness.until("auto-continue", |h| h.player.auto_continue);

    let events = play_last_song(&mut harness, &calls);
    events.state(EngineState::Ended);
    harness.until("the added song", |h| h.queue.len() == 3);
    assert_eq!(queued_ids(&harness), ["s1", "s2", "s3"]);
    assert_eq!(transport.queries_of("getRandomSongs").len(), 1);
    assert!(transport.queries_of("getSimilarSongs2").is_empty());
}

#[test]
fn without_auto_continue_the_end_of_the_queue_adds_no_songs() {
    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", &play_queue_answer(&["s1", "s2"], "s1", 0));
    transport.route("getRandomSongs", RANDOM_ANSWER);
    let (mut harness, calls) =
        Harness::connected_recording(Arc::clone(&transport), &[], PlayerCaps::default());
    harness.until("the restored queue", |h| h.queue.len() == 2);

    let events = play_last_song(&mut harness, &calls);
    events.state(EngineState::Ended);
    harness.until("stopped", |h| !h.player.playing);
    assert_eq!(queued_ids(&harness), ["s1", "s2"]);
    assert!(transport.queries_of("getRandomSongs").is_empty());
}

#[test]
fn auto_continue_takes_the_similar_songs_of_the_artist_first() {
    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", QUEUE_WITH_ARTIST);
    transport.route("getSimilarSongs2", SIMILAR_ANSWER);
    transport.route("getRandomSongs", RANDOM_ANSWER);
    let (mut harness, calls) =
        Harness::connected_recording(Arc::clone(&transport), &[], PlayerCaps::default());
    harness.until("the restored queue", |h| h.queue.len() == 2);
    harness.core.send(Command::SetAutoContinue(true));
    harness.until("auto-continue", |h| h.player.auto_continue);

    let events = play_last_song(&mut harness, &calls);
    events.state(EngineState::Ended);
    harness.until("the similar song", |h| h.queue.len() == 3);
    assert_eq!(queued_ids(&harness), ["s1", "s2", "s4"]);
    assert_eq!(transport.queries_of("getSimilarSongs2").len(), 1);
    assert!(transport.queries_of("getRandomSongs").is_empty());
}

#[test]
fn auto_continue_takes_random_songs_when_the_artist_has_no_similar_songs() {
    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", QUEUE_WITH_ARTIST);
    transport.route("getSimilarSongs2", NO_SIMILAR_ANSWER);
    transport.route("getRandomSongs", RANDOM_ANSWER);
    let (mut harness, calls) =
        Harness::connected_recording(Arc::clone(&transport), &[], PlayerCaps::default());
    harness.until("the restored queue", |h| h.queue.len() == 2);
    harness.core.send(Command::SetAutoContinue(true));
    harness.until("auto-continue", |h| h.player.auto_continue);

    let events = play_last_song(&mut harness, &calls);
    events.state(EngineState::Ended);
    harness.until("the random song", |h| h.queue.len() == 3);
    assert_eq!(queued_ids(&harness), ["s1", "s2", "s3"]);
    assert_eq!(transport.queries_of("getSimilarSongs2").len(), 1);
    assert_eq!(transport.queries_of("getRandomSongs").len(), 1);
}

#[test]
fn stop_after_current_takes_the_next_song_from_the_player_and_stops_at_the_end() {
    let transport = RecordingTransport::ok();
    transport.route(
        "getPlayQueue",
        &play_queue_answer(&["s1", "s2", "s3"], "s1", 0),
    );
    let (mut harness, calls) = Harness::connected_recording(transport, &[], PlayerCaps::default());
    harness.until("the restored queue", |h| h.queue.len() == 3);
    harness.core.send(Command::PlayIndex(0));
    harness.until("the first song", |_| {
        last_load_url(&calls).contains("id=s1")
    });
    let events = engine_events(&calls);
    events.state(EngineState::Ready);
    harness.until("playing", |h| h.player.playing);
    let last_next = |calls: &Arc<Mutex<PlayerCalls>>| {
        calls
            .lock()
            .expect("lock")
            .nexts
            .last()
            .cloned()
            .flatten()
            .map(|next| next.url)
    };
    harness.until("the second song waits in the player", |_| {
        last_next(&calls).is_some_and(|url| url.contains("id=s2"))
    });

    // The flag takes the second song from the player. A second change brings it back, and a third takes it away again.
    harness.core.send(Command::SetStopAfterCurrent(true));
    harness.until("no next song", |_| last_next(&calls).is_none());
    harness.core.send(Command::SetStopAfterCurrent(false));
    harness.until("the next song again", |_| last_next(&calls).is_some());
    harness.core.send(Command::SetStopAfterCurrent(true));
    harness.until("no next song again", |_| last_next(&calls).is_none());

    events.state(EngineState::Ended);
    harness.until("stopped on the next song", |h| {
        !h.player.playing && h.player.queue_index == Some(1) && !h.player.stop_after_current
    });
}
