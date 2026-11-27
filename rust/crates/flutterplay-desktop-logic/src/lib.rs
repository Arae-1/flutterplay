//! The plain Rust part of the desktop UI of flutterplay.
//!
//! The crate `flutterplay_desktop` holds the cxx-qt objects. A test binary of that crate cannot link, because the objects need the C++ glue
//! that only the CMake build links. So the rules that do not need Qt live here, and `cargo test` checks them:
//!
//! - `app_settings`: the stored settings of the application, the defaults, the limits, and the file rules,
//! - `app_shortcuts`: the actions, the defaults, and the conflicts of the shortcuts,
//! - `artist_info`: when the cached information about an artist is current,
//! - `backend`: the texts, the view, and the signals of `Backend` and its parts, and the small value helpers of the session,
//! - `discord`: the settings, the playback mirror, and the previews of Discord Rich Presence,
//! - `runtime`: the core, the update stream, and the pump thread,
//! - `dispatcher`: who gets which update, and the mailbox that keeps the latest value,
//! - `rows`: how a `ListDiff` changes the rows of a model, and in which order the model tells Qt,
//! - `fields`: the names and values of the fields of a song, an album, and an artist,
//! - `global_shortcuts`: the rows, the activation dispatch, and the text rules of the global shortcuts,
//! - `group_browser`: the roles and the changes of the list of the groups on the network,
//! - `group_models`: the roles and the values of the lists of a group (members, queue, suggestions),
//! - `group_notifier`: the rules and the rate limit of the notifications of a group,
//! - `group_playback`: the changes of the properties of the group object, and the limits of the offset,
//! - `history`: the rules of the model of the play history,
//! - `home_album_list`: when an album list of the Home page is current,
//! - `sort_options`: the fields, the texts, and the orders of the sort menus,
//! - `stream_format`: the texts about the audio stream,
//! - `tray`: the menu entries, the tooltip, the events, and the close guard of the system tray,
//! - `listening_stats`: the periods of the statistics and the fields of their rows,
//! - `dynamic_theme`: the state of the dynamic colours: the covers, the palettes, and the scheme in use,
//! - `lyrics`: the state of the lyrics module: the lookups, the current line, the seek, and the rich text of a line,
//! - `mpris_link`: the MPRIS state and command mapping without Qt or D-Bus,
//! - `notifier`: the song gate, the cover wait state, and the error deduplication of `Notifier`,
//! - `offline_text`: which text the reasons of the offline cache give (the words are in the shim),
//! - `radio`: the roles of a station, and the checks of the input of a station,
//! - `scrobbler`: when plays are recorded (the function is on and the private mode is off),
//! - `session_watch`: the server number, the library state, and the offline mode that the list objects watch,
//! - `sleep_timer`: the texts and the kinds of the sleep timer, from its state,
//! - `search`: when a search of the library changes its results (the server changed),
//! - `song_query`: the query of the songs of a list,
//! - `visualiser`: the settings, the timer rules, and the picture data of the visualiser,
//! - `visualiser_geometry`: the triangles of the pictures of the visualiser.

pub mod annotations;
pub mod app_settings;
pub mod app_shortcuts;
pub mod artist_info;
pub mod backend;
pub mod bookmarks;
pub mod discord;
pub mod dispatcher;
pub mod dynamic_theme;
pub mod equalizer;
pub mod fields;
pub mod global_shortcuts;
pub mod group_browser;
pub mod group_models;
pub mod group_notifier;
pub mod group_playback;
pub mod history;
pub mod home_album_list;
pub mod library_model;
pub mod listening_stats;
pub mod lyrics;
pub mod mpris_link;
pub mod notifier;
pub mod offline;
pub mod offline_pins;
pub mod offline_text;
pub mod play_queue;
pub mod playback;
pub mod playback_controller;
pub mod playback_modes;
pub mod playlists;
pub mod queue_schedule;
pub mod queue_sharing;
pub mod radio;
pub mod replay_gain;
pub mod rows;
pub mod runtime;
pub mod scrobbler;
pub mod search;
pub mod sent;
pub mod session_watch;
pub mod sleep_timer;
pub mod song_links;
pub mod song_query;
pub mod sort_options;
pub mod stream_format;
pub mod tray;
pub mod visualiser;
pub mod visualiser_geometry;
