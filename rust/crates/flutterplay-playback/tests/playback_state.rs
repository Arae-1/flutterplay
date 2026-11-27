// SPDX-License-Identifier: GPL-3.0-or-later

use flutterplay_playback::{PlaybackState, derive_playback_state};

#[test]
fn derive_matches_all_cases() {
    let cases = [
        ("idle", false, false, false, PlaybackState::Stopped),
        (
            "idle, pause property set",
            false,
            false,
            true,
            PlaybackState::Stopped,
        ),
        ("loading", false, true, false, PlaybackState::Loading),
        (
            "loading, held paused",
            false,
            true,
            true,
            PlaybackState::Loading,
        ),
        ("playing", true, false, false, PlaybackState::Playing),
        ("paused", true, false, true, PlaybackState::Paused),
    ];
    for (name, file_loaded, loading, paused, expected) in cases {
        assert_eq!(
            derive_playback_state(file_loaded, loading, paused),
            expected,
            "case failed: {name}"
        );
    }
}
