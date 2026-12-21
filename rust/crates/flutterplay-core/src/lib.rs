// SPDX-License-Identifier: GPL-3.0-or-later
//! The core facade of flutterplay: `Core::start`, `Core::send`, the `Update` stream, and the pull queries.
//!
//! The core owns its tokio runtime and one actor task. The actor holds the session, the library sync, and the playback controller.
//! The core sends the state as `Update` values. Commands arrive through `Core::send`. `Core::send` never blocks.
//! The core has no Qt type, no KDE type, and no fixed file path. It has no text for the user. It sends codes and values.

mod core;
#[cfg(test)]
mod core_tests;
mod covers;
mod export;
mod group_control;
#[cfg(test)]
mod group_sim;
mod library;
mod listdiff;
mod lrclib;
mod lyrics;
mod metadata;
mod playlist_writes;
mod queries;
mod queue_filler;
mod queue_sync;
mod quit;
mod scrobble;
mod similar;
mod stream_urls;
mod sync;
#[cfg(test)]
mod testing;
mod types;

/// The version of the core. It is the version of the workspace.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub use core::{Core, UpdateStream, is_plain_http, is_valid_address};
pub use export::{
    ExportOutcome, ExportTarget, build_export_targets, mime_type_for_suffix, run_export,
    sanitize_segment,
};
pub use flutterplay_offline::OfflinePin;
pub use flutterplay_platform::{AudioDeviceInfo, AudioOutputSettings};
pub use flutterplay_playback::TrackerClock;
pub use flutterplay_playback::equalizer;
pub use flutterplay_queue::PlayOrderEntry;
pub use flutterplay_types::{MetadataConfig, MetadataProvider, ServerProfile};
pub use listdiff::ListDiff;
pub use lyrics::{Lyrics, LyricsRequest, LyricsResult, LyricsSource, current_line_index};
pub use metadata::{
    CAA_ALBUM_COVER_PREFIX, EXTERNAL_ARTIST_COVER_PREFIX, caa_album_cover_id,
    external_artist_cover_id,
};
pub use queries::{
    ARTIST_INFO_LIFETIME_MS, ARTIST_INFO_SIMILAR_COUNT, HOME_LIST_SIZE, home_list_lifetime_ms,
};
pub use queries::{SHARE_MAX_FAILURES_IN_ROW, SHARE_MAX_LOOKUPS, SHARE_MAX_PARALLEL};
pub use stream_urls::{
    StreamFormat, StreamQuality, is_transcoded, normalized_http_url, stream_bit_rate,
};
pub use sync::now_iso_utc;
#[cfg(any(test, feature = "test-hooks"))]
pub use types::{OfflineHooks, WriteTimings};
pub use types::{
    ArtistInfoView, Command, CommandId, CoreConfig, CoreError, DownloadsState, EqSettings,
    EqualizerPreset, EqualizerState, ErrorCode, FileProgress, FoundGroup, FoundGroupStatus,
    GroupClock, GroupCommandResult, GroupError, GroupEvent, GroupMember, GroupMemberAction,
    GroupMode, GroupPlatform, GroupQueueItem, GroupRole, GroupSong, GroupState, GroupSuggestion,
    HomeAlbums, Mark, MarkChange, MarkFailure, MoveProgress, Notice, NoticeCode, OfflineKind,
    OfflineState, Overview, PageRequest, PinError, PinFailure, PinKind, PinRequest, Platform,
    PlayerError, PlayerErrorCode, PlayerFactory, PlayerState, ReplayGainMode, ReplayGainSettings,
    RootProblem, ScrobbleAccountInfo, ScrobbleState, SessionPhase, SessionState, ShareLookup,
    SleepTimerMode,
    SleepTimerState, SongDetails, StopReason, StorageMoveError, StoredOfflineSettings,
    SuggestionEnd, SyncPhase, Update,
};
pub use types::{
    PlaylistEvent, PlaylistExport, PlaylistExportError, TrackerClockHandle, system_tracker_clock,
};
