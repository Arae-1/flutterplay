// SPDX-License-Identifier: GPL-3.0-or-later
//! Global shortcut registry trait for desktop platforms.

use std::sync::Arc;

/// Shortcut assignment for one action identifier.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ShortcutBinding {
    pub action_id: String,
    pub sequence: String,
}

/// Manages global keyboard shortcuts on desktop platforms.
pub trait Shortcuts: Send + Sync {
    fn is_available(&self) -> bool;
    fn register_action(&self, action_id: &str);
    fn shortcut(&self, action_id: &str) -> String;
    fn set_shortcut(&self, action_id: &str, sequence: &str) -> bool;
    fn set_change_handler(&self, handler: Option<Arc<dyn Fn(ShortcutBinding) + Send + Sync>>);
}
