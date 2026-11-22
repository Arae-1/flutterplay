// SPDX-License-Identifier: GPL-3.0-or-later
//! The pure rules of the global shortcuts model and activation dispatch.
//!
//! This module ports the non-Qt logic of `GlobalShortcuts` (`src/ui/glue/globalshortcuts.cpp`).
//! It builds the model rows over `GLOBAL_ACTIONS`, dispatches pressed shortcut activations to
//! core commands or window requests, and tracks shortcut texts and desktop configure fallbacks.

use araeplay_core::{Command, PlayerState};
use araeplay_platform::{GLOBAL_ACTIONS, ShortcutActivation, ShortcutBinding, Shortcuts};

use crate::playback_controller::{step_speed_command, step_volume_command};

/// The role number for the action identifier (`Qt::UserRole + 1`).
pub const ID_ROLE: i32 = 257;
/// The role number for the action label.
pub const LABEL_ROLE: i32 = 258;
/// The role number for the active shortcut sequence text.
pub const SEQUENCE_ROLE: i32 = 259;

/// The model role names in the order of the C++ `GlobalShortcuts::Role` enum.
pub const ROLE_NAMES: [(i32, &str); 3] = [
    (ID_ROLE, "id"),
    (LABEL_ROLE, "label"),
    (SEQUENCE_ROLE, "sequence"),
];

/// Provides translated labels for global shortcut actions.
pub trait ShortcutLabels {
    /// Return the label for `action_id`, or `default_label` in English.
    fn label(&self, action_id: &str, default_label: &str) -> String;
}

/// Default English labels from `GLOBAL_ACTIONS`.
#[derive(Debug, Clone, Copy, Default)]
pub struct EnglishShortcutLabels;

impl ShortcutLabels for EnglishShortcutLabels {
    fn label(&self, _action_id: &str, default_label: &str) -> String {
        default_label.to_owned()
    }
}

/// One row of the global shortcuts list model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalShortcutEntry {
    pub id: &'static str,
    pub label: String,
    pub sequence: String,
}

/// What a global shortcut activation does.
#[derive(Debug, Clone, PartialEq)]
pub enum ShortcutAction {
    /// Send a command to the playback core.
    Core(Command),
    /// Show, raise, and activate the main window.
    ShowApp,
    /// Open or toggle the mini player window.
    ShowMiniPlayer,
}

/// Result of calling `set_global_shortcut`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SetShortcutOutcome {
    /// True when the shortcut backend accepted the change.
    pub accepted: bool,
    /// Row index whose sequence text changed immediately.
    pub changed_row: Option<usize>,
    /// True when the user asked to clear a shortcut and the backend requires the desktop configure dialog.
    pub open_configure: bool,
}

/// Result of calling `reset_all`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResetAllOutcome {
    /// Row indexes whose sequence text changed immediately.
    pub changed_rows: Vec<usize>,
    /// True when the backend cannot clear shortcuts directly and requires the desktop configure dialog.
    pub open_configure: bool,
}

/// Dispatch one global shortcut action identifier using the current player state.
pub fn dispatch_action(action_id: &str, player: &PlayerState) -> Option<ShortcutAction> {
    match action_id {
        "playPause" => Some(ShortcutAction::Core(Command::TogglePlayPause)),
        "next" => Some(ShortcutAction::Core(Command::Next)),
        "previous" => Some(ShortcutAction::Core(Command::Previous)),
        "stop" => Some(ShortcutAction::Core(Command::Stop)),
        "volumeUp" => step_volume_command(player.volume, 1).map(ShortcutAction::Core),
        "volumeDown" => step_volume_command(player.volume, -1).map(ShortcutAction::Core),
        "speedUp" => {
            step_speed_command(player.speed, player.speed_locked, 1).map(ShortcutAction::Core)
        }
        "speedDown" => {
            step_speed_command(player.speed, player.speed_locked, -1).map(ShortcutAction::Core)
        }
        "showWindow" => Some(ShortcutAction::ShowApp),
        "showMiniPlayer" => Some(ShortcutAction::ShowMiniPlayer),
        "sleepTimer" => Some(ShortcutAction::Core(Command::ToggleSleepTimer)),
        _ => None,
    }
}

/// Dispatch a global shortcut activation event. The application acts on presses only.
pub fn dispatch_activation(
    activation: &ShortcutActivation,
    player: &PlayerState,
) -> Option<ShortcutAction> {
    if !activation.pressed {
        return None;
    }
    dispatch_action(&activation.action_id, player)
}

/// Normalize user input for a global shortcut sequence.
pub fn normalize_sequence_text(sequence: &str) -> &str {
    sequence.trim()
}

/// Holds the rows and active sequences of the global shortcuts model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalShortcutsModel {
    available: bool,
    entries: Vec<GlobalShortcutEntry>,
}

impl Default for GlobalShortcutsModel {
    fn default() -> Self {
        Self::new(false, &EnglishShortcutLabels)
    }
}

impl GlobalShortcutsModel {
    /// Build the model rows over `GLOBAL_ACTIONS` in registration order.
    pub fn new(available: bool, labels: &impl ShortcutLabels) -> Self {
        let entries = GLOBAL_ACTIONS
            .iter()
            .map(|&(id, default_label)| GlobalShortcutEntry {
                id,
                label: labels.label(id, default_label),
                sequence: String::new(),
            })
            .collect();
        Self { available, entries }
    }

    /// Return true when the global shortcut service is available.
    pub fn is_available(&self) -> bool {
        self.available
    }

    /// Return all entries in registration order.
    pub fn entries(&self) -> &[GlobalShortcutEntry] {
        &self.entries
    }

    /// Return the number of rows in the model.
    pub fn row_count(&self) -> usize {
        self.entries.len()
    }

    /// Return the row index for `id`, or `None` for an unknown identifier.
    pub fn row_of(&self, id: &str) -> Option<usize> {
        self.entries.iter().position(|entry| entry.id == id)
    }

    /// Return the role text for `row` and `role`, or `None` when out of range.
    pub fn data(&self, row: usize, role: i32) -> Option<&str> {
        let entry = self.entries.get(row)?;
        match role {
            ID_ROLE => Some(entry.id),
            LABEL_ROLE => Some(&entry.label),
            SEQUENCE_ROLE => Some(&entry.sequence),
            _ => None,
        }
    }

    /// Return the active sequence text for `id`, or an empty string.
    pub fn sequence(&self, id: &str) -> &str {
        self.row_of(id)
            .map(|row| self.entries[row].sequence.as_str())
            .unwrap_or("")
    }

    /// Register all actions with `shortcuts` when the service is available.
    ///
    /// Return the row indexes whose active sequence changed at registration.
    pub fn register_all(&mut self, shortcuts: &dyn Shortcuts) -> Vec<usize> {
        if !self.available || !shortcuts.is_available() {
            return Vec::new();
        }
        let mut changed = Vec::new();
        for (row, entry) in self.entries.iter_mut().enumerate() {
            shortcuts.register_action(entry.id, &entry.label);
            let actual = shortcuts.shortcut(entry.id);
            if entry.sequence != actual {
                entry.sequence = actual;
                changed.push(row);
            }
        }
        changed
    }

    /// Apply a sequence change from the desktop shortcut service.
    ///
    /// Return the changed row index when the stored sequence changed.
    pub fn apply_binding(&mut self, binding: &ShortcutBinding) -> Option<usize> {
        let row = self.row_of(&binding.action_id)?;
        if self.entries[row].sequence == binding.sequence {
            return None;
        }
        self.entries[row].sequence = binding.sequence.clone();
        Some(row)
    }

    /// Ask `shortcuts` to set `sequence` for `id`.
    ///
    /// If `sequence` trims to empty and the backend refuses clearing, `open_configure` is true.
    pub fn set_global_shortcut(
        &mut self,
        shortcuts: &dyn Shortcuts,
        id: &str,
        sequence: &str,
    ) -> SetShortcutOutcome {
        if !self.available || !shortcuts.is_available() {
            return SetShortcutOutcome::default();
        }
        let Some(row) = self.row_of(id) else {
            return SetShortcutOutcome::default();
        };
        let normalized = normalize_sequence_text(sequence);
        let ok = shortcuts.set_shortcut(id, normalized);
        let actual = shortcuts.shortcut(id);
        let changed_row = if self.entries[row].sequence != actual {
            self.entries[row].sequence = actual;
            Some(row)
        } else {
            None
        };
        SetShortcutOutcome {
            accepted: ok,
            changed_row,
            open_configure: !ok && normalized.is_empty(),
        }
    }

    /// Ask `shortcuts` to clear all shortcuts.
    ///
    /// If the backend refuses every clear request, `open_configure` is true.
    pub fn reset_all(&mut self, shortcuts: &dyn Shortcuts) -> ResetAllOutcome {
        if !self.available || !shortcuts.is_available() {
            return ResetAllOutcome::default();
        }
        let mut changed_rows = Vec::new();
        let mut any_accepted = false;
        for (row, entry) in self.entries.iter_mut().enumerate() {
            if shortcuts.set_shortcut(entry.id, "") {
                any_accepted = true;
            }
            let actual = shortcuts.shortcut(entry.id);
            if entry.sequence != actual {
                entry.sequence = actual;
                changed_rows.push(row);
            }
        }
        ResetAllOutcome {
            changed_rows,
            open_configure: !any_accepted,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playback_controller::VOLUME_STEP;
    use crate::tray::scroll_volume_command;
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};

    struct FakeShortcuts {
        available: bool,
        portal_mode: bool,
        registered: Mutex<Vec<(String, String)>>,
        triggers: Mutex<BTreeMap<String, String>>,
    }

    impl FakeShortcuts {
        fn classic(available: bool) -> Self {
            Self {
                available,
                portal_mode: false,
                registered: Mutex::new(Vec::new()),
                triggers: Mutex::new(BTreeMap::new()),
            }
        }

        fn portal() -> Self {
            Self {
                available: true,
                portal_mode: true,
                registered: Mutex::new(Vec::new()),
                triggers: Mutex::new(BTreeMap::new()),
            }
        }

        fn registered(&self) -> Vec<(String, String)> {
            self.registered.lock().unwrap().clone()
        }
    }

    impl Shortcuts for FakeShortcuts {
        fn is_available(&self) -> bool {
            self.available
        }

        fn register_action(&self, action_id: &str, description: &str) {
            self.registered
                .lock()
                .unwrap()
                .push((action_id.to_owned(), description.to_owned()));
        }

        fn shortcut(&self, action_id: &str) -> String {
            self.triggers
                .lock()
                .unwrap()
                .get(action_id)
                .cloned()
                .unwrap_or_default()
        }

        fn set_shortcut(&self, action_id: &str, sequence: &str) -> bool {
            if !self.available {
                return false;
            }
            if self.portal_mode && sequence.is_empty() {
                return false;
            }
            let mut triggers = self.triggers.lock().unwrap();
            if sequence.is_empty() {
                triggers.remove(action_id);
            } else {
                triggers.insert(action_id.to_owned(), sequence.to_owned());
            }
            true
        }

        fn set_change_handler(&self, _handler: Option<Arc<dyn Fn(ShortcutBinding) + Send + Sync>>) {
        }

        fn set_activation_handler(
            &self,
            _handler: Option<Arc<dyn Fn(ShortcutActivation) + Send + Sync>>,
        ) {
        }
    }

    // Port of `theActionsHaveTheNamesAndTextsAndNoKey`.
    #[test]
    fn the_actions_have_the_names_and_texts_and_no_key() {
        let registry = FakeShortcuts::classic(true);
        let mut model = GlobalShortcutsModel::new(true, &EnglishShortcutLabels);
        let changed = model.register_all(&registry);
        assert!(changed.is_empty());

        let ids: Vec<&str> = model.entries().iter().map(|entry| entry.id).collect();
        let labels: Vec<&str> = model
            .entries()
            .iter()
            .map(|entry| entry.label.as_str())
            .collect();
        assert_eq!(
            ids,
            [
                "playPause",
                "next",
                "previous",
                "stop",
                "volumeUp",
                "volumeDown",
                "speedUp",
                "speedDown",
                "showWindow",
                "showMiniPlayer",
                "sleepTimer",
            ]
        );
        assert_eq!(
            labels,
            [
                "Play/Pause",
                "Next Song",
                "Previous Song",
                "Stop",
                "Volume Up",
                "Volume Down",
                "Speed Up",
                "Speed Down",
                "Show araeplay",
                "Show Mini Player",
                "Sleep Timer",
            ]
        );
        assert!(
            model
                .entries()
                .iter()
                .all(|entry| entry.sequence.is_empty())
        );
        assert_eq!(registry.registered().len(), 11);
        assert_eq!(model.data(0, ID_ROLE), Some("playPause"));
        assert_eq!(model.data(0, LABEL_ROLE), Some("Play/Pause"));
        assert_eq!(model.data(0, SEQUENCE_ROLE), Some(""));
        assert_eq!(model.data(11, ID_ROLE), None);
        assert_eq!(model.data(0, 999), None);
        assert_eq!(
            ROLE_NAMES,
            [
                (ID_ROLE, "id"),
                (LABEL_ROLE, "label"),
                (SEQUENCE_ROLE, "sequence"),
            ]
        );
    }

    // Port of `thePlaybackActionsReachTheController`.
    #[test]
    fn the_playback_actions_reach_the_controller() {
        let player = PlayerState::default();
        assert_eq!(
            dispatch_action("playPause", &player),
            Some(ShortcutAction::Core(Command::TogglePlayPause))
        );
        assert_eq!(
            dispatch_action("next", &player),
            Some(ShortcutAction::Core(Command::Next))
        );
        assert_eq!(
            dispatch_action("previous", &player),
            Some(ShortcutAction::Core(Command::Previous))
        );
        assert_eq!(
            dispatch_action("stop", &player),
            Some(ShortcutAction::Core(Command::Stop))
        );
        assert_eq!(dispatch_action("unknown", &player), None);
    }

    // Port of `theSpeedActionsStepAndClamp`.
    #[test]
    fn the_speed_actions_step_and_clamp() {
        let player = PlayerState {
            speed: 1.0,
            ..PlayerState::default()
        };
        assert_eq!(
            dispatch_action("speedUp", &player),
            Some(ShortcutAction::Core(Command::SetSpeed(1.05)))
        );
        assert_eq!(
            dispatch_action("speedDown", &player),
            Some(ShortcutAction::Core(Command::SetSpeed(0.95)))
        );

        let at_max = PlayerState {
            speed: 4.0,
            ..PlayerState::default()
        };
        assert_eq!(dispatch_action("speedUp", &at_max), None);

        let locked = PlayerState {
            speed: 1.0,
            speed_locked: true,
            ..PlayerState::default()
        };
        assert_eq!(dispatch_action("speedUp", &locked), None);
        assert_eq!(dispatch_action("speedDown", &locked), None);
    }

    // Port of `theVolumeActionsStepAndClamp`.
    #[test]
    fn the_volume_actions_step_and_clamp() {
        let mid = PlayerState {
            volume: 50,
            ..PlayerState::default()
        };
        assert_eq!(
            dispatch_action("volumeUp", &mid),
            Some(ShortcutAction::Core(Command::SetVolume(55)))
        );
        assert_eq!(
            dispatch_action("volumeDown", &mid),
            Some(ShortcutAction::Core(Command::SetVolume(45)))
        );

        let near_max = PlayerState {
            volume: 98,
            ..PlayerState::default()
        };
        assert_eq!(
            dispatch_action("volumeUp", &near_max),
            Some(ShortcutAction::Core(Command::SetVolume(100)))
        );

        let near_min = PlayerState {
            volume: 3,
            ..PlayerState::default()
        };
        assert_eq!(
            dispatch_action("volumeDown", &near_min),
            Some(ShortcutAction::Core(Command::SetVolume(0)))
        );

        let at_min = PlayerState {
            volume: 0,
            ..PlayerState::default()
        };
        assert_eq!(dispatch_action("volumeDown", &at_min), None);
    }

    // Port of `theVolumeStepIsTheStepOfTheTray`.
    #[test]
    fn the_volume_step_is_the_step_of_the_tray() {
        let player = PlayerState {
            volume: 50,
            ..PlayerState::default()
        };
        assert_eq!(
            scroll_volume_command(50, 120),
            Some(Command::SetVolume(50 + VOLUME_STEP))
        );
        assert_eq!(
            dispatch_action("volumeUp", &player),
            Some(ShortcutAction::Core(Command::SetVolume(50 + VOLUME_STEP)))
        );
    }

    // Port of `showMiniPlayerSendsTheSignal`, `sleepTimerSendsTheSignal`, and `showWindowShowsTheWindow`.
    #[test]
    fn window_mini_player_and_sleep_timer_actions_dispatch() {
        let player = PlayerState::default();
        assert_eq!(
            dispatch_action("showWindow", &player),
            Some(ShortcutAction::ShowApp)
        );
        assert_eq!(
            dispatch_action("showMiniPlayer", &player),
            Some(ShortcutAction::ShowMiniPlayer)
        );
        assert_eq!(
            dispatch_action("sleepTimer", &player),
            Some(ShortcutAction::Core(Command::ToggleSleepTimer))
        );
    }

    #[test]
    fn activation_acts_on_press_only() {
        let player = PlayerState::default();
        let release = ShortcutActivation {
            action_id: "playPause".to_owned(),
            pressed: false,
            timestamp_ms: 100,
        };
        assert_eq!(dispatch_activation(&release, &player), None);

        let press = ShortcutActivation {
            action_id: "playPause".to_owned(),
            pressed: true,
            timestamp_ms: 101,
        };
        assert_eq!(
            dispatch_activation(&press, &player),
            Some(ShortcutAction::Core(Command::TogglePlayPause))
        );
    }

    // Port of `withoutTheServiceNothingIsRegistered`.
    #[test]
    fn without_the_service_nothing_is_registered() {
        let registry = FakeShortcuts::classic(false);
        let mut model = GlobalShortcutsModel::new(false, &EnglishShortcutLabels);
        assert!(!model.is_available());
        assert!(model.register_all(&registry).is_empty());
        assert!(registry.registered().is_empty());
        assert_eq!(
            model.set_global_shortcut(&registry, "playPause", "Meta+P"),
            SetShortcutOutcome::default()
        );
        assert_eq!(model.reset_all(&registry), ResetAllOutcome::default());
        assert_eq!(model.row_count(), 11);

        // Actions still dispatch when the global service is absent.
        let player = PlayerState {
            volume: 50,
            ..PlayerState::default()
        };
        assert_eq!(
            dispatch_action("volumeUp", &player),
            Some(ShortcutAction::Core(Command::SetVolume(55)))
        );
    }

    // Port of `globalShortcutsCanBeReadSetClearedAndReset`.
    #[test]
    fn global_shortcuts_can_be_read_set_cleared_and_reset() {
        let registry = FakeShortcuts::classic(true);
        let mut model = GlobalShortcutsModel::new(true, &EnglishShortcutLabels);
        assert!(model.is_available());
        assert_eq!(model.row_count(), 11);
        assert_eq!(model.entries().len(), 11);
        assert_eq!(model.sequence("playPause"), "");
        assert_eq!(model.sequence("missing"), "");

        let outcome = model.set_global_shortcut(&registry, "playPause", " Meta+P ");
        assert_eq!(
            outcome,
            SetShortcutOutcome {
                accepted: true,
                changed_row: Some(0),
                open_configure: false,
            }
        );
        assert_eq!(model.sequence("playPause"), "Meta+P");
        assert_eq!(model.data(0, SEQUENCE_ROLE), Some("Meta+P"));

        // An external change updates the model row.
        assert_eq!(
            model.apply_binding(&ShortcutBinding {
                action_id: "next".to_owned(),
                sequence: "Meta+N".to_owned(),
            }),
            Some(1)
        );
        assert_eq!(
            model.apply_binding(&ShortcutBinding {
                action_id: "next".to_owned(),
                sequence: "Meta+N".to_owned(),
            }),
            None
        );
        assert_eq!(model.sequence("next"), "Meta+N");
        // Syncing the fake registry with the external change before reset.
        registry.set_shortcut("next", "Meta+N");

        // Clear one shortcut.
        let cleared = model.set_global_shortcut(&registry, "playPause", "   ");
        assert_eq!(
            cleared,
            SetShortcutOutcome {
                accepted: true,
                changed_row: Some(0),
                open_configure: false,
            }
        );
        assert_eq!(model.sequence("playPause"), "");
        assert_eq!(model.sequence("next"), "Meta+N");

        // Reset all global shortcuts.
        let reset = model.reset_all(&registry);
        assert_eq!(
            reset,
            ResetAllOutcome {
                changed_rows: vec![1],
                open_configure: false,
            }
        );
        assert_eq!(model.sequence("next"), "");
    }

    #[test]
    fn portal_clear_and_reset_request_the_configure_dialog() {
        let portal = FakeShortcuts::portal();
        let mut model = GlobalShortcutsModel::new(true, &EnglishShortcutLabels);
        model.register_all(&portal);

        let set = model.set_global_shortcut(&portal, "playPause", "Meta+P");
        assert!(set.accepted);
        assert!(!set.open_configure);
        assert_eq!(model.sequence("playPause"), "Meta+P");

        // Clearing an action asks the caller to open the portal configure dialog.
        let clear = model.set_global_shortcut(&portal, "playPause", "");
        assert_eq!(
            clear,
            SetShortcutOutcome {
                accepted: false,
                changed_row: None,
                open_configure: true,
            }
        );
        assert_eq!(model.sequence("playPause"), "Meta+P");

        // Resetting all asks the caller to open the portal configure dialog.
        let reset = model.reset_all(&portal);
        assert_eq!(
            reset,
            ResetAllOutcome {
                changed_rows: Vec::new(),
                open_configure: true,
            }
        );
    }
}
