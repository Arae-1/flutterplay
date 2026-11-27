// SPDX-License-Identifier: GPL-3.0-or-later

use flutterplay_playback::is_scrobble_due;

#[test]
fn is_scrobble_due_matches_all_cases() {
    let cases = [
        ("short song", 30_000_i64, 30_000_i64, false),
        ("before half", 59_000, 120_000, false),
        ("at half", 60_000, 120_000, true),
        ("long song before 4 minutes", 239_000, 600_000, false),
        ("long song at 4 minutes", 240_000, 600_000, true),
    ];

    for (name, played, duration, due) in cases {
        assert_eq!(
            is_scrobble_due(played, duration),
            due,
            "case failed: {name}"
        );
    }
}
