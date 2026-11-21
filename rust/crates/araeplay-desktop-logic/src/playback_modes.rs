//! The values of the play modes that the core keeps, and the feed of the object `PlaybackModes`.
//!
//! The core sends the values in each `Update::Player`. The object takes the newest values. Each update holds all of them, so a newer
//! value replaces an older one.

use araeplay_core::{PlayerState, Update};
use araeplay_queue::ShuffleStyle;

use crate::dispatcher::Delta;

/// The play modes of the player state, as the object `PlaybackModes` holds them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModesValues {
    pub stop_after_current: bool,
    pub shuffle_style: ShuffleStyle,
    pub auto_continue: bool,
    pub repeat_count: i32,
}

impl ModesValues {
    /// The values of a player state.
    pub fn of(state: &PlayerState) -> Self {
        Self {
            stop_after_current: state.stop_after_current,
            shuffle_style: state.shuffle_style,
            auto_continue: state.auto_continue,
            repeat_count: state.repeat_count,
        }
    }
}

/// The newest values of the play modes that the object takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModesDelta(pub ModesValues);

impl Delta for ModesDelta {
    fn merge(&mut self, newer: Self) {
        *self = newer;
    }
}

/// The filter of the dispatcher: the play modes of each player update.
pub fn modes_delta(update: &Update) -> Option<ModesDelta> {
    match update {
        Update::Player(state) => Some(ModesDelta(ModesValues::of(state))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_values_come_from_the_player_state() {
        let state = PlayerState {
            stop_after_current: true,
            shuffle_style: ShuffleStyle::Weighted,
            auto_continue: true,
            repeat_count: 4,
            ..PlayerState::default()
        };
        assert_eq!(
            ModesValues::of(&state),
            ModesValues {
                stop_after_current: true,
                shuffle_style: ShuffleStyle::Weighted,
                auto_continue: true,
                repeat_count: 4,
            }
        );
    }

    #[test]
    fn only_a_player_update_gives_modes() {
        let state = PlayerState {
            repeat_count: 3,
            ..PlayerState::default()
        };
        let delta = modes_delta(&Update::Player(state)).expect("a player update");
        assert_eq!(delta.0.repeat_count, 3);
        assert!(modes_delta(&Update::LibraryChanged { revision: 1 }).is_none());
    }

    #[test]
    fn the_newest_values_replace_the_older_ones() {
        let older = ModesDelta(ModesValues {
            stop_after_current: true,
            shuffle_style: ShuffleStyle::ByAlbum,
            auto_continue: true,
            repeat_count: 2,
        });
        let newer = ModesDelta(ModesValues {
            stop_after_current: false,
            shuffle_style: ShuffleStyle::Random,
            auto_continue: false,
            repeat_count: 5,
        });
        let mut merged = older;
        merged.merge(newer);
        assert_eq!(merged, newer);
    }
}
