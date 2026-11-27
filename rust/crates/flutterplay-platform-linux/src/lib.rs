// SPDX-License-Identifier: GPL-3.0-or-later
//! Linux adapters for the platform traits of `flutterplay_platform`.
//!
//! The crate has no Qt and no KDE types.
//! The caller passes the application name and the service name. So the crate has no fixed names.

pub mod discovery;
pub mod icon;
pub mod mpris;
pub mod notify;
pub mod paths;
pub mod portal_shortcuts;
pub mod secret;
pub mod tray;

pub use paths::{PathsError, XdgPaths};
pub use secret::SecretServiceStore;
