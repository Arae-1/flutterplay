// SPDX-License-Identifier: GPL-3.0-or-later
//! System tray icon trait for desktop platforms.

use std::sync::Arc;

/// Event sent from the system tray icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    AvailableChanged(bool),
    ActivateRequested,
    SecondaryActivateRequested,
    ScrollRequested(i32),
}

/// Controls the system tray icon on desktop platforms.
pub trait Tray: Send + Sync {
    fn is_available(&self) -> bool;
    fn set_tooltip(&self, title: &str, subtitle: &str);
    fn set_event_handler(&self, handler: Option<Arc<dyn Fn(TrayEvent) + Send + Sync>>);
}
