// SPDX-License-Identifier: GPL-3.0-or-later
//! Scrobble threshold rule. The file matches `scrobblerule.*` of the C++ code.

/// Minimum song duration in milliseconds for a scrobble.
pub const MINIMUM_SCROBBLE_DURATION_MS: i64 = 30_000;

/// Maximum played time threshold in milliseconds for long songs.
pub const MAXIMUM_SCROBBLE_THRESHOLD_MS: i64 = 4 * 60 * 1000;

/// Return `true` when a song counts as played.
///
/// The song must be longer than 30 seconds.
/// The listener must have played at least half of the song, or at least 4 minutes of it.
pub const fn is_scrobble_due(played_ms: i64, duration_ms: i64) -> bool {
    if duration_ms <= MINIMUM_SCROBBLE_DURATION_MS {
        return false;
    }
    played_ms >= duration_ms / 2 || played_ms >= MAXIMUM_SCROBBLE_THRESHOLD_MS
}
