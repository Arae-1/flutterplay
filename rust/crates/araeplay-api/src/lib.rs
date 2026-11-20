// SPDX-License-Identifier: GPL-3.0-or-later
//! Clients for the OpenSubsonic API and the Navidrome native API.
//!
//! The crate has no Qt types, no global state, and no fixed file paths. The HTTP exchange goes through the trait `HttpTransport`,
//! so the platform can give its own (tests do). The clients are runtime-agnostic: a call returns a future that any executor can poll.

pub mod htmltext;
mod json;
pub mod native_parser;
pub mod query;
pub mod redaction;
pub mod subsonic_auth;
pub mod subsonic_parser;

/// A JSON object, as the parsers take it.
pub type JsonObject = serde_json::Map<String, serde_json::Value>;
