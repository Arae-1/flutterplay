//! The values of the play modes that the core keeps, and the feed of the object `PlaybackModes`.
//!
//! The core sends the values in each `Update::Player`. Command completion (`Update::CommandDone`) reconciles any optimistic
//! changes when the core treated a command as a no-op or rejected it.

use flutterplay_core::{CommandId, PlayerState, Update};
use flutterplay_queue::{MIN_REPEAT_COUNT, PlaybackModes as Modes, ShuffleStyle};

use crate::dispatcher::Delta;
use crate::sent::{SentCommand, ack_sent, apply_core_value};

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

/// One update of the core for `PlaybackModes`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModesFeed {
    Values(ModesValues),
    CommandDone(CommandId),
}

/// The updates for `PlaybackModes`, in core order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ModesDelta(pub Vec<ModesFeed>);

impl Delta for ModesDelta {
    fn merge(&mut self, newer: Self) {
        self.0.extend(newer.0);
    }
}

/// The filter of the dispatcher: the play modes of each player update and command acknowledgements.
pub fn modes_delta(update: &Update) -> Option<ModesDelta> {
    match update {
        Update::Player(state) => Some(ModesDelta(vec![ModesFeed::Values(ModesValues::of(state))])),
        Update::CommandDone(id) => Some(ModesDelta(vec![ModesFeed::CommandDone(*id)])),
        _ => None,
    }
}

/// Optimistic and core-authoritative play mode state for `PlaybackModes`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModesState {
    pub modes: Modes,
    core_stop_after_current: bool,
    core_shuffle_style: ShuffleStyle,
    core_auto_continue: bool,
    core_repeat_count: i32,
    stop_sent: Vec<SentCommand<bool>>,
    style_sent: Vec<SentCommand<ShuffleStyle>>,
    auto_sent: Vec<SentCommand<bool>>,
    count_sent: Vec<SentCommand<i32>>,
}

impl Default for ModesState {
    fn default() -> Self {
        Self {
            modes: Modes::default(),
            core_stop_after_current: false,
            core_shuffle_style: ShuffleStyle::Random,
            core_auto_continue: false,
            core_repeat_count: MIN_REPEAT_COUNT,
            stop_sent: Vec::new(),
            style_sent: Vec::new(),
            auto_sent: Vec::new(),
            count_sent: Vec::new(),
        }
    }
}

/// Which properties of `PlaybackModes` changed after an update or optimistic edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ModesChanges {
    pub stop_after_current: bool,
    pub shuffle_style: bool,
    pub auto_continue: bool,
    pub repeat_count: bool,
}

impl ModesState {
    pub fn set_stop_after_current(&mut self, stop: bool, cmd_id: Option<CommandId>) -> bool {
        if self.modes.set_stop_after_current(stop) {
            self.stop_sent.push(SentCommand::new(cmd_id, stop));
            true
        } else {
            false
        }
    }

    pub fn set_shuffle_style(&mut self, style: ShuffleStyle, cmd_id: Option<CommandId>) -> bool {
        if self.modes.set_shuffle_style(style) {
            self.style_sent.push(SentCommand::new(cmd_id, style));
            true
        } else {
            false
        }
    }

    pub fn set_auto_continue(&mut self, auto_continue: bool, cmd_id: Option<CommandId>) -> bool {
        if self.modes.set_auto_continue(auto_continue) {
            self.auto_sent.push(SentCommand::new(cmd_id, auto_continue));
            true
        } else {
            false
        }
    }

    pub fn set_repeat_count(&mut self, count: i32, cmd_id: Option<CommandId>) -> bool {
        if self.modes.set_repeat_count(count) {
            self.count_sent
                .push(SentCommand::new(cmd_id, self.modes.repeat_count()));
            true
        } else {
            false
        }
    }

    pub fn apply_feeds(&mut self, feeds: Vec<ModesFeed>) -> ModesChanges {
        let before = self.modes;
        for feed in feeds {
            match feed {
                ModesFeed::Values(values) => {
                    let mut shown_stop = self.modes.stop_after_current();
                    let mut shown_style = self.modes.shuffle_style();
                    let mut shown_auto = self.modes.auto_continue();
                    let mut shown_count = self.modes.repeat_count();
                    let incoming_count = {
                        let mut clamped = Modes::default();
                        clamped.set_repeat_count(values.repeat_count);
                        clamped.repeat_count()
                    };
                    apply_core_value(
                        &mut self.stop_sent,
                        &mut shown_stop,
                        &mut self.core_stop_after_current,
                        values.stop_after_current,
                    );
                    apply_core_value(
                        &mut self.style_sent,
                        &mut shown_style,
                        &mut self.core_shuffle_style,
                        values.shuffle_style,
                    );
                    apply_core_value(
                        &mut self.auto_sent,
                        &mut shown_auto,
                        &mut self.core_auto_continue,
                        values.auto_continue,
                    );
                    apply_core_value(
                        &mut self.count_sent,
                        &mut shown_count,
                        &mut self.core_repeat_count,
                        incoming_count,
                    );
                    self.modes.set_stop_after_current(shown_stop);
                    self.modes.set_shuffle_style(shown_style);
                    self.modes.set_auto_continue(shown_auto);
                    self.modes.set_repeat_count(shown_count);
                }
                ModesFeed::CommandDone(done_id) => {
                    let mut shown_stop = self.modes.stop_after_current();
                    let mut shown_style = self.modes.shuffle_style();
                    let mut shown_auto = self.modes.auto_continue();
                    let mut shown_count = self.modes.repeat_count();
                    ack_sent(
                        &mut self.stop_sent,
                        &mut shown_stop,
                        self.core_stop_after_current,
                        done_id,
                    );
                    ack_sent(
                        &mut self.style_sent,
                        &mut shown_style,
                        self.core_shuffle_style,
                        done_id,
                    );
                    ack_sent(
                        &mut self.auto_sent,
                        &mut shown_auto,
                        self.core_auto_continue,
                        done_id,
                    );
                    ack_sent(
                        &mut self.count_sent,
                        &mut shown_count,
                        self.core_repeat_count,
                        done_id,
                    );
                    self.modes.set_stop_after_current(shown_stop);
                    self.modes.set_shuffle_style(shown_style);
                    self.modes.set_auto_continue(shown_auto);
                    self.modes.set_repeat_count(shown_count);
                }
            }
        }
        ModesChanges {
            stop_after_current: self.modes.stop_after_current() != before.stop_after_current(),
            shuffle_style: self.modes.shuffle_style() != before.shuffle_style(),
            auto_continue: self.modes.auto_continue() != before.auto_continue(),
            repeat_count: self.modes.repeat_count() != before.repeat_count(),
        }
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
    fn player_and_command_done_updates_give_modes() {
        let state = PlayerState {
            repeat_count: 3,
            ..PlayerState::default()
        };
        let delta = modes_delta(&Update::Player(state)).expect("a player update");
        assert_eq!(
            delta.0,
            vec![ModesFeed::Values(ModesValues {
                stop_after_current: false,
                shuffle_style: ShuffleStyle::Random,
                auto_continue: false,
                repeat_count: 3,
            })]
        );
        let ack = modes_delta(&Update::CommandDone(CommandId(7))).expect("command done");
        assert_eq!(ack.0, vec![ModesFeed::CommandDone(CommandId(7))]);
        assert!(modes_delta(&Update::LibraryChanged { revision: 1 }).is_none());
    }

    #[test]
    fn the_feeds_keep_their_order_when_merged() {
        let mut merged = ModesDelta(vec![ModesFeed::Values(ModesValues {
            stop_after_current: true,
            shuffle_style: ShuffleStyle::ByAlbum,
            auto_continue: true,
            repeat_count: 2,
        })]);
        merged.merge(ModesDelta(vec![ModesFeed::CommandDone(CommandId(4))]));
        assert_eq!(merged.0.len(), 2);
    }

    #[test]
    fn command_done_reconciles_ignored_mode_changes() {
        let mut state = ModesState::default();
        assert!(state.set_stop_after_current(true, Some(CommandId(1))));
        assert!(state.set_repeat_count(5, Some(CommandId(2))));
        let changes = state.apply_feeds(vec![ModesFeed::CommandDone(CommandId(2))]);
        assert!(changes.stop_after_current);
        assert!(changes.repeat_count);
        assert!(!state.modes.stop_after_current());
        assert_eq!(state.modes.repeat_count(), 1);
    }
}
