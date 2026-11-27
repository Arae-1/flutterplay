// SPDX-License-Identifier: GPL-3.0-or-later
//! Global shortcut registry trait for desktop platforms.

use std::sync::Arc;

/// The global actions of the application, in the order of the settings page: the identifier and the
/// default English text. The desktop code translates the text.
pub const GLOBAL_ACTIONS: [(&str, &str); 11] = [
    ("playPause", "Play/Pause"),
    ("next", "Next Song"),
    ("previous", "Previous Song"),
    ("stop", "Stop"),
    ("volumeUp", "Volume Up"),
    ("volumeDown", "Volume Down"),
    ("speedUp", "Speed Up"),
    ("speedDown", "Speed Down"),
    ("showWindow", "Show flutterplay"),
    ("showMiniPlayer", "Show Mini Player"),
    ("sleepTimer", "Sleep Timer"),
];

/// Shortcut assignment for one action identifier.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ShortcutBinding {
    pub action_id: String,
    pub sequence: String,
}

/// A press or a release of a global shortcut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutActivation {
    pub action_id: String,
    /// True for a press. The application acts on a press only.
    pub pressed: bool,
    /// Time of the event in milliseconds, from the desktop service.
    pub timestamp_ms: u64,
}

/// Manages global keyboard shortcuts on desktop platforms.
///
/// The handlers can run on any thread. The owner of a handler moves the event to its own thread.
pub trait Shortcuts: Send + Sync {
    /// True when a global shortcut service is there.
    fn is_available(&self) -> bool;
    /// Register an action with no default key. `description` is the translated text that the
    /// desktop shows to the user.
    fn register_action(&self, action_id: &str, description: &str);
    /// The active shortcut of the action, or an empty text.
    fn shortcut(&self, action_id: &str) -> String;
    /// Ask for the shortcut `sequence` (portable text, for example `Meta+P`). Return true when the
    /// service accepts the request. The active shortcut can differ: read it with `shortcut`.
    fn set_shortcut(&self, action_id: &str, sequence: &str) -> bool;
    /// The service changed the shortcut of an action.
    fn set_change_handler(&self, handler: Option<Arc<dyn Fn(ShortcutBinding) + Send + Sync>>);
    /// The user pressed or released a shortcut.
    fn set_activation_handler(
        &self,
        handler: Option<Arc<dyn Fn(ShortcutActivation) + Send + Sync>>,
    );
}
