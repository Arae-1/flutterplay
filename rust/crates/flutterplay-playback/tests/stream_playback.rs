// SPDX-License-Identifier: GPL-3.0-or-later

mod common;

use std::sync::{Arc, Mutex};

use common::{FakeControllerRig, make_songs};
use flutterplay_playback::{ControllerEvent, DeckPlayer, PlaybackState};

#[test]
fn next_song_of_the_server_loads_before_the_song_ends_and_starts_without_a_stop() {
    let mut rig = FakeControllerRig::new(false);
    let requested = Arc::new(Mutex::new(Vec::new()));
    let req_ref = requested.clone();
    rig.controller
        .set_stream_url_provider(Some(Box::new(move |song| {
            let url = format!(
                "http://127.0.0.1:4533/rest/stream?id={}&format=raw&t=tok123",
                song.id
            );
            req_ref.lock().expect("lock").push(song.id.clone());
            url
        })));
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["s0-0-0", "s0-0-1", "s0-0-2"], 3000)));

    rig.play_and_load();
    assert_eq!(rig.primary.playback_state(), PlaybackState::Playing);
    assert!(
        requested
            .lock()
            .expect("lock")
            .contains(&"s0-0-1".to_owned())
    );
    assert_eq!(rig.controller.queue().current_index(), Some(0));
    assert!(rig.controller.is_playing());

    rig.primary.clear_histories();
    rig.finish_active_track();
    rig.finish_active_track();
    assert_eq!(rig.controller.queue().current_index(), Some(2));
    assert!(
        !rig.primary
            .state_history()
            .contains(&PlaybackState::Stopped)
    );
    assert!(
        !rig.primary
            .state_history()
            .contains(&PlaybackState::Loading)
    );
    assert!(rig.controller.is_playing());
    assert_eq!(rig.primary.continues_history(), vec![true, true]);

    rig.finish_active_track();
    assert!(!rig.controller.is_playing());
}

#[test]
fn plays_the_stream_of_the_server() {
    let mut rig = FakeControllerRig::new(false);
    let requested = Arc::new(Mutex::new(Vec::new()));
    let req_ref = requested.clone();
    rig.controller
        .set_stream_url_provider(Some(Box::new(move |song| {
            let url = format!(
                "http://127.0.0.1:4533/rest/stream?id={}&format=raw",
                song.id
            );
            req_ref.lock().expect("lock").push(url.clone());
            url
        })));
    rig.primary.set_track_duration_ms(
        "http://127.0.0.1:4533/rest/stream?id=s0-0-0&format=raw",
        20_000,
    );
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["s0-0-0"], 0)));

    rig.play_and_load();
    assert_eq!(rig.primary.playback_state(), PlaybackState::Playing);
    rig.emit_active_position(600);
    assert!(rig.controller.position_ms() > 500);
    assert!(rig.controller.duration_ms() > 19_000);
    let urls = requested.lock().expect("lock");
    assert_eq!(urls.len(), 1);
    assert!(urls[0].contains("id=s0-0-0"));
    assert!(urls[0].contains("format=raw"));
}

#[test]
fn failure_messages_hold_no_login_token() {
    let mut rig = FakeControllerRig::new(false);
    let token = "secret-login-token-42";
    let bad_url = format!("http://127.0.0.1:4533/rest/stream?u=user&t={token}&s=salt&id=s0-0-0");
    rig.primary.set_failing_url(&bad_url);
    rig.controller
        .set_stream_url_provider(Some(Box::new(move |_| bad_url.clone())));
    rig.controller
        .mutate_queue(|q| q.append(make_songs(&["s0-0-0"], 20_000)));

    rig.play_and_load();
    assert!(!rig.controller.is_playing());
    let errors: Vec<String> = rig
        .events
        .iter()
        .filter_map(|e| match e {
            ControllerEvent::ErrorOccurred(msg) => Some(msg.clone()),
            _ => None,
        })
        .collect();
    assert!(!errors.is_empty());
    for line in errors {
        assert!(!line.contains(token), "token leaked in error: {line}");
        assert!(line.contains("?<redacted>"));
    }
}
