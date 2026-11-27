// SPDX-License-Identifier: GPL-3.0-or-later
//! The error of the player stays until the user dismisses it. The detail has no query of the address.

use super::*;

#[test]
fn an_engine_error_stays_until_the_user_dismisses_it_and_has_no_address_query() {
    let transport = RecordingTransport::ok();
    transport.route(
        "getPlayQueue",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","playQueue":{"current":"s1","position":0,"entry":[{"id":"s1","title":"One","duration":300,"artist":"A","artistId":"ar1","albumId":"al1"}]}}}"#,
    );
    let (mut harness, calls) = Harness::connected_recording(transport, &[], PlayerCaps::default());
    harness.until("the queue", |h| h.queue.len() == 1);
    harness.core.send(Command::PlayIndex(0));
    harness.until("the load", |_| !last_load_url(&calls).is_empty());
    engine_events(&calls).state(EngineState::Error(
        "https://music.example/rest/stream?id=s1&token=abc123 cannot open".to_owned(),
    ));
    harness.until("the error", |h| h.player.error.is_some());
    let error = harness.player.error.clone().expect("the error");
    assert_eq!(error.code, crate::PlayerErrorCode::Engine);
    assert!(error.detail.contains("cannot open"), "{}", error.detail);
    assert!(!error.detail.contains("abc123"), "{}", error.detail);
    assert!(!harness.player.playing);

    harness.core.send(Command::DismissPlayerError);
    harness.until("the dismissal", |h| h.player.error.is_none());
}
