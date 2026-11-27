//! The rules of the ReplayGain object of the settings page: the numbers of the modes. It is the Rust port of the rules of the C++ class
//! `ReplayGain` (`src/ui/glue/replaygain.cpp`) that need no Qt. The Qt object is in the crate `flutterplay_desktop` (module `replay_gain`).

use flutterplay_playback::ReplayGainMode;

/// The number of a mode: 0 off, 1 track, 2 album, 3 auto (the order of the C++ enum).
pub fn mode_number(mode: ReplayGainMode) -> i32 {
    match mode {
        ReplayGainMode::Off => 0,
        ReplayGainMode::Track => 1,
        ReplayGainMode::Album => 2,
        ReplayGainMode::Auto => 3,
    }
}

/// The mode of a number. `None` for a number outside 0 to 3: the object then keeps its mode.
pub fn mode_of(number: i32) -> Option<ReplayGainMode> {
    match number {
        0 => Some(ReplayGainMode::Off),
        1 => Some(ReplayGainMode::Track),
        2 => Some(ReplayGainMode::Album),
        3 => Some(ReplayGainMode::Auto),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_numbers_of_the_modes_are_the_order_of_the_c_enum() {
        for number in 0..4 {
            assert_eq!(mode_number(mode_of(number).expect("mode")), number);
        }
        assert_eq!(mode_of(4), None);
        assert_eq!(mode_of(-1), None);
    }
}
