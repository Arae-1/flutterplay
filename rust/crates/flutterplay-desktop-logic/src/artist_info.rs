//! The rules of the cached artist information (`ArtistInfoSource`). It is the Rust port of the rules of the C++ class
//! `ArtistInfoSource` (`src/ui/glue/artistinfosource.cpp`) that need no Qt. The Qt object is in the crate `flutterplay_desktop`
//! (module `artist_info_source`).

use flutterplay_core::ARTIST_INFO_LIFETIME_MS;

/// True when an answer that the cache got at `fetched_at_ms` is still current at `now_ms`. An uncached answer (0) is not current.
pub fn is_current(fetched_at_ms: i64, now_ms: i64) -> bool {
    fetched_at_ms > 0 && now_ms - fetched_at_ms < ARTIST_INFO_LIFETIME_MS
}

/// True when `ArtistInfoSource` should re-read the local store after `Core::refresh_artist_info` returned `None`.
/// Online, `None` means the store already holds a current answer (for example, written by an earlier request whose generation was
/// superseded), so an object without a current local copy must read it back from the store.
pub fn should_reload_after_skipped_fetch(offline: bool, fetched_at_ms: i64, now_ms: i64) -> bool {
    !offline && !is_current(fetched_at_ms, now_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uncached_or_expired_artist_info_is_not_current() {
        let now = 100_000_000_000;
        assert!(!is_current(0, now));
        assert!(is_current(now - ARTIST_INFO_LIFETIME_MS + 1, now));
        assert!(!is_current(now - ARTIST_INFO_LIFETIME_MS, now));
    }

    #[test]
    fn skipped_fetch_reloads_when_online_without_a_current_local_copy() {
        let now = 100_000_000_000;
        assert!(should_reload_after_skipped_fetch(false, 0, now));
        assert!(should_reload_after_skipped_fetch(
            false,
            now - ARTIST_INFO_LIFETIME_MS,
            now,
        ));
        assert!(!should_reload_after_skipped_fetch(
            false,
            now - ARTIST_INFO_LIFETIME_MS + 1,
            now,
        ));
        assert!(!should_reload_after_skipped_fetch(true, 0, now));
    }
}
