// SPDX-License-Identifier: GPL-3.0-or-later
//! System tray icon trait for desktop platforms.

use std::sync::Arc;

/// One item of the menu of the tray icon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayMenuItem {
    /// Identifier that `TrayEvent::MenuTriggered` returns.
    pub id: String,
    /// Text of the item, already translated.
    pub label: String,
    /// Name of an icon of the icon theme. An empty name means no icon.
    pub icon: String,
    /// A disabled item cannot be triggered.
    pub enabled: bool,
}

/// One entry of the menu of the tray icon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayMenuEntry {
    Item(TrayMenuItem),
    Separator,
}

/// Event sent from the system tray icon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayEvent {
    AvailableChanged(bool),
    ActivateRequested,
    SecondaryActivateRequested,
    /// The user scrolled on the icon. A positive value is up.
    ScrollRequested(i32),
    /// The user chose an enabled item of the menu. The value is the `id` of the item.
    MenuTriggered(String),
}

/// Controls the system tray icon on desktop platforms.
///
/// The handler can run on any thread. The owner of the handler moves the event to its own thread.
pub trait Tray: Send + Sync {
    /// True when a system tray is there to show the icon.
    fn is_available(&self) -> bool;
    fn set_tooltip(&self, title: &str, subtitle: &str);
    /// Replace the menu of the icon. Call it again when the text or the state of an item changes.
    fn set_menu(&self, entries: Vec<TrayMenuEntry>);
    fn set_event_handler(&self, handler: Option<Arc<dyn Fn(TrayEvent) + Send + Sync>>);
}
