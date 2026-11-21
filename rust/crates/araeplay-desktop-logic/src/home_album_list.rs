//! The rules of the list of albums of one kind on the Home page. It is the Rust port of the rules of the C++ class `HomeAlbumList`
//! (`src/ui/glue/homealbumlist.cpp`) that need no Qt. The Qt object is in the crate `araeplay_desktop` (module `home_album_list`).

use araeplay_core::home_list_lifetime_ms;

/// The kinds of the lists, in the order of the page.
pub const KINDS: [&str; 4] = ["recent", "frequent", "newest", "random"];

/// True when a list that the cache got at `fetched_at_ms` is still current at `now_ms`. A list that the cache does not hold (0) is not
/// current, so the model asks the server for it.
pub fn is_current(fetched_at_ms: i64, now_ms: i64, kind: &str) -> bool {
    fetched_at_ms > 0 && now_ms - fetched_at_ms < home_list_lifetime_ms(kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: i64 = 60_000;

    #[test]
    fn the_kinds_are_the_four_of_the_page() {
        assert_eq!(KINDS, ["recent", "frequent", "newest", "random"]);
    }

    #[test]
    fn a_list_that_the_cache_does_not_hold_is_not_current() {
        assert!(!is_current(0, 1_000_000, "recent"));
    }

    #[test]
    fn a_list_is_current_until_its_lifetime_has_passed() {
        let now = 10_000_000;
        // The recent and frequent lists last one minute, the newest five minutes, the random list 30 minutes.
        assert!(is_current(now - MINUTE + 1, now, "recent"));
        assert!(!is_current(now - MINUTE, now, "recent"));
        assert!(is_current(now - 4 * MINUTE, now, "newest"));
        assert!(!is_current(now - 5 * MINUTE, now, "newest"));
        assert!(is_current(now - 29 * MINUTE, now, "random"));
        assert!(!is_current(now - 30 * MINUTE, now, "random"));
    }
}
