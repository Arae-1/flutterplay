//! The rules of `Scrobbler` (the scrobbling switch and the private mode) that need no Qt. It is the Rust port of the rules of the
//! C++ class `Scrobbler` (`src/ui/glue/scrobbler.cpp`). The core keeps the plays. The object shows the state of the core.

/// True when plays are recorded now: the function is on and the private mode is off.
pub fn is_recording(enabled: bool, private_mode: bool) -> bool {
    enabled && !private_mode
}

#[cfg(test)]
mod tests {
    use super::is_recording;

    #[test]
    fn plays_are_recorded_only_when_the_function_is_on_and_the_private_mode_is_off() {
        assert!(is_recording(true, false));
        assert!(!is_recording(true, true));
        assert!(!is_recording(false, false));
        assert!(!is_recording(false, true));
    }
}
