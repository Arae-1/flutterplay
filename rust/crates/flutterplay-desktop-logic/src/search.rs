//! The rules of `Search`, the search of the library on the server or in the offline cache. It is the Rust port of the rules of the C++
//! class `Search` (`src/ui/glue/search.cpp`) that need no Qt. The Qt object is in the crate `flutterplay_desktop` (module `search`).

/// True when the server of the session changed since the known number. A number that the object has not seen yet is not a change: the
/// first observed number is the baseline.
pub fn server_changed(known: Option<u64>, epoch: u64) -> bool {
    known.is_some_and(|old| old != epoch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_number_is_the_baseline_and_a_new_number_is_a_change() {
        assert!(!server_changed(None, 7));
        assert!(!server_changed(Some(7), 7));
        assert!(server_changed(Some(7), 8));
    }
}
