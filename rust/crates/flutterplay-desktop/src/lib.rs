//! The desktop UI of flutterplay: the cxx-qt objects that the QML pages use.
//!
//! The C++ app links this crate while the cutover to Rust is in progress. The QML types of this crate register in the QML module of the
//! C++ app (`local.arae.flutterplay.app`) through `QML_FOREIGN` in `src/ui/qmltypes.h`. The crate has no QML module of its own.

// Links the crate that gives all cxx bridges the same build of cxx. See its Cargo.toml.
use flutterplay_cxx_unify as _;

pub mod annotations;
pub mod app_entry;
pub mod app_settings;
mod app_shortcuts;
pub mod artist_info_source;
pub mod backend;
pub mod bookmarks;
pub mod cover;
pub mod discord;
pub mod dynamic_theme;
pub mod equalizer;
pub mod global_shortcuts;
pub mod group_browser;
pub mod group_members_model;
mod group_models;
pub mod group_notifier;
pub mod group_playback;
pub mod group_queue_model;
pub mod group_suggestions_model;
pub mod group_text;
pub mod home_album_list;
pub mod http_api_link;
mod library_handle;
pub mod library_model;
pub mod listening_stats;
pub mod lyrics;
pub mod mpris_link;
pub mod notifier;
pub mod offline;
mod offline_mode;
pub mod offline_text;
pub mod play_history_core;
pub mod play_queue_model;
pub mod playback;
pub mod playback_controller;
pub mod playback_modes;
pub mod playlists;
#[cfg(any(test, feature = "test-hooks"))]
pub mod probe;
pub mod qt_support;
pub mod queue_schedule;
pub mod queue_sharing;
pub mod radio;
pub mod replay_gain;
pub mod runtime;
#[cfg(any(test, feature = "test-hooks"))]
mod scripted_player;
pub mod scrobbler;
pub mod search;
mod silent_player;
pub mod sleep_timer;
pub mod song_links;
pub mod sort_options;
mod sort_spec;
mod stream_format;
#[cfg(any(test, feature = "test-hooks"))]
pub mod testing;
pub mod tray;
pub mod visualiser;
#[cfg(any(test, feature = "test-hooks"))]
pub mod visualiser_cost;
pub mod visualiser_geometry;
pub mod visualiser_item;
mod write_queue;
