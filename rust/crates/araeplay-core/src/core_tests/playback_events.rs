// SPDX-License-Identifier: GPL-3.0-or-later
//! Discrete playback events from the controller through the core (`PlayBegan`, `PlayEnded`, `Seeked`, `EngineSpeedChanged`).

use super::*;

#[test]
fn play_began_seeked_and_play_ended_reach_the_ui() {
    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", &play_queue_answer(&["s1", "s2"], "s1", 0));
    let (mut harness, calls) = Harness::connected_recording(transport, &[], PlayerCaps::default());
    harness.until("the queue", |h| h.queue.len() == 2);

    harness.core.send(Command::PlayIndex(0));
    harness.until("play began for s1", |h| {
        h.plays_began.iter().any(|song| song.id == "s1")
    });
    assert_eq!(harness.plays_began.len(), 1);
    assert_eq!(harness.plays_began[0].title, "Title s1");

    harness.until("the load", |_| !last_load_url(&calls).is_empty());
    let events = engine_events(&calls);
    events.state(EngineState::Ready);
    harness.until("playing", |h| h.player.playing);

    harness.core.send(Command::Seek { position_ms: 4_000 });
    harness.until("seeked", |h| h.seeks == [4_000]);

    // A seek past the duration clamps to the song duration.
    harness.core.send(Command::Seek {
        position_ms: 999_000,
    });
    harness.until("clamped seek", |h| h.seeks == [4_000, 200_000]);

    harness.core.send(Command::Stop);
    harness.until("play ended", |h| h.plays_ended == 1);
}

#[test]
fn song_end_and_engine_speed_changes_emit_discrete_updates() {
    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", &play_queue_answer(&["s1"], "s1", 0));
    let (mut harness, calls) = Harness::connected_recording(transport, &[], PlayerCaps::default());
    harness.until("the queue", |h| h.queue.len() == 1);

    harness.core.send(Command::SetSpeed(1.5));
    harness.until("engine speed 1.5", |h| h.engine_speeds == [1.5]);

    harness.core.send(Command::PlayIndex(0));
    harness.until("play began", |h| h.plays_began.len() == 1);
    harness.until("the load", |_| !last_load_url(&calls).is_empty());
    let events = engine_events(&calls);
    events.state(EngineState::Ready);
    harness.until("playing", |h| h.player.playing);

    events.state(EngineState::Ended);
    harness.until("play ended on song finish", |h| h.plays_ended == 1);

    harness.core.send(Command::SetSpeed(1.0));
    harness.until("engine speed 1.0", |h| h.engine_speeds == [1.5, 1.0]);
}

#[test]
fn stale_end_event_after_play_index_does_not_skip_or_halt_new_song() {
    let transport = RecordingTransport::ok();
    transport.route(
        "getPlayQueue",
        &play_queue_answer(&["s1", "s2", "s3"], "s1", 0),
    );
    let (mut harness, calls) = Harness::connected_recording(transport, &[], PlayerCaps::default());
    harness.until("the queue", |h| h.queue.len() == 3);

    harness.core.send(Command::PlayIndex(0));
    harness.until("the load of s1", |_| {
        last_load_url(&calls).contains("id=s1")
    });
    let events = engine_events(&calls);
    events.state(EngineState::Ready);
    harness.until("s1 playing", |h| h.player.playing);
    let stale_token = calls
        .lock()
        .expect("lock")
        .nexts
        .iter()
        .flatten()
        .last()
        .expect("prefetched s2")
        .token;

    harness.core.send(Command::PlayIndex(2));
    harness.until("the load of s3", |_| {
        last_load_url(&calls).contains("id=s3")
    });
    events.track_changed(stale_token);
    events.state(EngineState::Ended);
    events.state(EngineState::Ready);
    harness.until("s3 stays current and playing", |h| {
        h.player.playing && !h.player.loading && h.player.queue_index == Some(2)
    });
    assert_eq!(harness.player.queue_index, Some(2));
    assert!(harness.player.playing);
}
