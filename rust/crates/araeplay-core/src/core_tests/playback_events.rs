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
