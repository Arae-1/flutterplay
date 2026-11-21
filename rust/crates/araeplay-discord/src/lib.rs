// SPDX-License-Identifier: GPL-3.0-or-later
//! Discord Rich Presence for the core.
//!
//! The crate holds the protocol of the local socket of Discord, the rules that build the activity from the state of the playback, the client
//! that keeps the connection, and the observer that keeps the activity equal to the playback. It has no Qt types and no fixed paths: the
//! caller gives the folders of the socket. The client needs a running tokio runtime.

mod activity;
mod client;
mod observer;
pub mod protocol;
mod rate_limiter;
mod text;

pub use activity::{
    Activity, PresenceSettings, PresenceState, PresenceStateKind, PresenceStatusText,
    PresenceTemplates, PresenceTimer, build_activity,
};
pub use client::{DiscordClient, State, default_socket_directories};
pub use observer::{
    Clock, PlaybackEvent, PlaybackSource, PresenceObserver, SystemClock, track_from_song,
};
pub use rate_limiter::RateLimiter;
pub use text::{
    MAX_FIELD_LENGTH, MIN_FIELD_LENGTH, TrackInfo, expand_template, fit_field_text,
    placeholder_names, render_field,
};
