// SPDX-License-Identifier: GPL-3.0-or-later
//! Clients for the OpenSubsonic API and the Navidrome native API.
//!
//! The crate has no Qt types, no global state, and no fixed file paths.
//! The HTTP exchange goes through the trait [`HttpTransport`].
//! The platform gives its own implementation. The tests do too.
//! The clients are runtime-agnostic. A call sends its request at once.
//! The call returns a future that any executor can poll.
//! Dropping the future does not stop the request. It never runs a callback.
//! The default transport on reqwest (feature `reqwest-transport`) takes a tokio runtime handle from the caller.

pub mod htmltext;
mod json;
pub mod native_client;
pub mod native_parser;
pub mod native_playlists;
pub mod query;
pub mod redaction;
#[cfg(feature = "reqwest-transport")]
pub mod reqwest_transport;
pub mod subsonic_auth;
pub mod subsonic_client;
pub mod subsonic_parser;
pub mod transport;

pub use native_client::{NativeClient, NativeListRequest, NativePage};
pub use native_playlists::{
    NativePlaylist, create_smart_playlist, delete_playlist, get_playlist, list_playlists,
    update_smart_playlist, validate_smart_playlist_rules,
};
#[cfg(feature = "reqwest-transport")]
pub use reqwest_transport::{ConfirmedOrigins, ReqwestTransport, redirect_policy};
pub use subsonic_client::SubsonicClient;
pub use transport::{
    ApiObserver, ApiTransport, BoxFuture, Gate, HttpRequest, HttpResponse, HttpTransport, Method,
    TransportError, TransportErrorKind,
};
pub use url::Url;

/// A JSON object, as the parsers take it.
pub type JsonObject = serde_json::Map<String, serde_json::Value>;
