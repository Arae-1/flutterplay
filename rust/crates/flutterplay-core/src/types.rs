// SPDX-License-Identifier: GPL-3.0-or-later
//! The plain data that crosses the core boundary: configuration, commands, updates, and errors.
//! The core sends codes and values. It sends no translated text.

use std::fmt;
use std::sync::Arc;

use flutterplay_api::HttpTransport;
use flutterplay_group_sync::Clock;
pub use flutterplay_platform::StreamInfo;
use flutterplay_platform::{
    AnalysisFrame, AudioPlayer, DiscoveryBrowser, DiscoveryPublisher, Paths, PlayerEvents,
    SecretStore,
};
use flutterplay_queue::{PlayOrderEntry, QueueEntry, RepeatMode, ShuffleStyle};
use flutterplay_types::{ApiError, ErrorKind, ItemKind, Song};

pub use flutterplay_group::{
    CommandResult as GroupCommandResult, GroupMode, GroupPlaybackRole as GroupRole,
    GuestTransportError as GroupError, NoticeAction as GroupMemberAction, SuggestionEnd,
};
pub use flutterplay_offline::{
    FileProgress, MoveProgress, Overview, PinError, PinKind, RootProblem, StopReason,
    StorageMoveError,
};
pub use flutterplay_playback::{
    EqSettings, EqualizerPreset, ReplayGainMode, ReplayGainSettings, SleepTimerMode,
};

use crate::listdiff::ListDiff;
use crate::stream_urls::StreamQuality;

/// The settings of the core itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreConfig {
    /// The number of threads of the runtime that the core owns.
    pub worker_threads: usize,
    /// The timings of the write queue of the server (the scrobbles and the other writes). The product uses the defaults.
    #[cfg(any(test, feature = "test-hooks"))]
    pub write_timings: WriteTimings,
    /// The address of lrclib.net. `None` is the service on the internet.
    /// A test sets a local address with plain http. The product keeps `None`.
    #[cfg(any(test, feature = "test-hooks"))]
    pub lrclib_address: Option<String>,
    /// Test hooks of the offline downloads. The product keeps the defaults.
    #[cfg(any(test, feature = "test-hooks"))]
    pub offline_hooks: OfflineHooks,
}

impl Default for CoreConfig {
    fn default() -> Self {
        Self {
            worker_threads: 1,
            #[cfg(any(test, feature = "test-hooks"))]
            write_timings: WriteTimings::default(),
            #[cfg(any(test, feature = "test-hooks"))]
            lrclib_address: None,
            #[cfg(any(test, feature = "test-hooks"))]
            offline_hooks: OfflineHooks::default(),
        }
    }
}

/// Test hooks of the offline downloads: the wait between two retries, the interval of the server probe, and the free space of the folder.
/// `None` keeps the value of the product.
#[cfg(any(test, feature = "test-hooks"))]
#[derive(Clone, Default)]
pub struct OfflineHooks {
    pub retry_delays_ms: Option<Vec<i32>>,
    pub probe_interval_ms: Option<u64>,
    pub free_bytes: Option<flutterplay_offline::FreeSpaceFn>,
    /// Counts the syncs that start. A test reads it.
    pub sync_starts: Option<std::sync::Arc<std::sync::atomic::AtomicUsize>>,
}

#[cfg(any(test, feature = "test-hooks"))]
impl std::fmt::Debug for OfflineHooks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OfflineHooks")
            .field("retry_delays_ms", &self.retry_delays_ms)
            .field("probe_interval_ms", &self.probe_interval_ms)
            .field("free_bytes", &self.free_bytes.is_some())
            .field("sync_starts", &self.sync_starts.is_some())
            .finish()
    }
}

#[cfg(any(test, feature = "test-hooks"))]
impl PartialEq for OfflineHooks {
    fn eq(&self, other: &Self) -> bool {
        self.retry_delays_ms == other.retry_delays_ms
            && self.probe_interval_ms == other.probe_interval_ms
            && match (&self.free_bytes, &other.free_bytes) {
                (Some(a), Some(b)) => std::sync::Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
            && match (&self.sync_starts, &other.sync_starts) {
                (Some(a), Some(b)) => std::sync::Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
    }
}

#[cfg(any(test, feature = "test-hooks"))]
impl Eq for OfflineHooks {}

/// The timings of the write queue: the wait after a connection failure, and the pause between two sent writes.
#[cfg(any(test, feature = "test-hooks"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WriteTimings {
    pub retry_delay_ms: u64,
    pub gap_ms: u64,
}

#[cfg(any(test, feature = "test-hooks"))]
impl Default for WriteTimings {
    fn default() -> Self {
        Self {
            retry_delay_ms: flutterplay_offline::WriteQueue::RETRY_DELAY_MS,
            gap_ms: flutterplay_offline::WriteQueue::GAP_MS,
        }
    }
}

/// Create the audio player. The core gives it the sink for the events of the player.
pub type PlayerFactory = Box<dyn FnOnce(Arc<dyn PlayerEvents>) -> Arc<dyn AudioPlayer> + Send>;

/// The clock of the group. Only the difference between two readings has a meaning.
/// The clock of a position sample of the player shall be the same clock as this clock.
pub type GroupClock = Arc<dyn Clock + Send + Sync>;

/// What the core needs for a group. The clock belongs to the platform: the core never reads a system clock.
#[derive(Clone)]
pub struct GroupPlatform {
    pub clock: GroupClock,
    /// Announces the group of the host on the network. Without it the host is not announced.
    pub publisher: Option<Arc<dyn DiscoveryPublisher>>,
    /// Finds the groups on the network. Without it the device cannot search.
    pub browser: Option<Arc<dyn DiscoveryBrowser>>,
}

/// The parts that the platform gives to the core.
pub struct Platform {
    pub paths: Arc<dyn Paths>,
    pub secrets: Arc<dyn SecretStore>,
    pub player: PlayerFactory,
    /// The second player for the crossfade. Without it, the core cannot crossfade. The crossfade time has no effect.
    /// The core gives it the sink for its events, as it does for the first player.
    pub secondary_player: Option<PlayerFactory>,
    /// The HTTP transport. `None` selects the transport on reqwest.
    pub transport: Option<Arc<dyn HttpTransport>>,
    /// The group. Without it the device cannot host a group and cannot join one.
    pub group: Option<GroupPlatform>,
    /// The clock of the play time for scrobbling. The real clock is the default (`system_tracker_clock`).
    pub tracker_clock: TrackerClockHandle,
    /// The clock of the sleep timer. Only `monotonic_ms` is used. The real clock is the default (`system_tracker_clock`).
    pub sleep_clock: TrackerClockHandle,
}

/// The clock of the play tracker, shared by the core.
pub type TrackerClockHandle = std::sync::Arc<dyn flutterplay_playback::TrackerClock + Send + Sync>;

/// The real clock of the play tracker.
pub fn system_tracker_clock() -> TrackerClockHandle {
    std::sync::Arc::new(flutterplay_playback::SystemTrackerClock::new())
}

/// The reason for a failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    /// An API call failed. The `ErrorKind` tells why.
    Api(ErrorKind),
    NoServer,
    /// The action needs the server, and the core is in offline mode.
    Offline,
    /// The application database cannot open. The detail is the reason.
    AppDatabaseOpenFailed,
    PasswordNotSaved,
    /// The saved password cannot be read from the secret store. The detail is the reason.
    SecretReadFailed,
    SecretWriteFailed,
    /// The address or the user name is missing or not valid.
    ServerInputInvalid,
    PasswordMissing,
    ProfileSaveFailed,
    /// A folder cannot be created. The detail is the path.
    FolderCreateFailed,
    LibraryOpenFailed,
    /// The background task of a query ended before it gave an answer.
    TaskFailed,
    /// The server cannot save plays. The detail is the reason.
    PlaysNotSaved,
    /// The server cannot be reached, and its library cache never synced. There is nothing to show.
    NoCachedLibrary,
    /// The requested item was not found in the local cache or on the server.
    NotFound,
}

/// An error with a code, the English detail of the lower layer, and the number of an API error or HTTP status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreError {
    pub code: ErrorCode,
    pub detail: String,
    pub api_code: i32,
}

impl CoreError {
    pub fn new(code: ErrorCode, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
            api_code: 0,
        }
    }

    pub fn not_found(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::NotFound, detail)
    }

    /// True when the server refused the user name or the password.
    pub fn is_auth(&self) -> bool {
        self.code == ErrorCode::Api(ErrorKind::Auth)
    }
}

impl From<ApiError> for CoreError {
    fn from(error: ApiError) -> Self {
        Self {
            code: ErrorCode::Api(error.kind),
            detail: error.detail,
            api_code: error.code,
        }
    }
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.code, self.detail)
    }
}

impl std::error::Error for CoreError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SessionPhase {
    /// The setup form is needed.
    #[default]
    NoServer,
    /// A connect attempt runs.
    Connecting,
    /// A server is set up. The library is available.
    Ready,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SyncPhase {
    #[default]
    Idle,
    Checking,
    Artists,
    Albums,
    Songs,
    Genres,
    Playlists,
    Starred,
}

/// The state of the connection to the server and of the library sync.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SessionState {
    pub phase: SessionPhase,
    /// The address and the user name of the saved profile, or of the last form input.
    pub server_url: String,
    pub profile_name: String,
    pub user_name: String,
    /// The name for the title of the sidebar.
    pub server_name: String,
    pub uses_plain_http: bool,
    /// A connect attempt waits for the confirmation of a connection without encryption.
    pub awaiting_plain_http: bool,
    /// The reason that the last connect attempt or the start failed.
    pub error: Option<CoreError>,
    pub sync_phase: SyncPhase,
    /// Progress of the step. `sync_total` is -1 when it is not known.
    pub sync_done: i32,
    pub sync_total: i32,
    /// The reason that the last sync failed. The cache stays usable.
    pub sync_error: Option<CoreError>,
    /// The time of the last sync that ended without an error, as UTC text (`2026-11-20T10:00:00Z`).
    pub last_sync: Option<String>,
    /// The core waits for the first answer of the server (or for the offline mode) before the first sync.
    pub awaiting_server: bool,
    /// A sync runs. Before the first sync, the core waits for the first answer of the server. False when no server is set up.
    pub syncing: bool,
    /// Changes when a server is set up or discarded.
    /// A list that belongs to one server reads again when the number changes. Such a list is the search results, the home lists,
    /// or the information about an artist. `Update::LibraryChanged` also comes for a change of the rows.
    pub server_epoch: u64,
    /// The number of writes (marks, plays, the saved queue) that wait for the server. 0 when no server is set up.
    pub pending_writes: i32,
}

impl SessionState {
    /// True when the last sync failed because the server refused the user name or the password.
    pub fn sync_needs_sign_in(&self) -> bool {
        self.sync_error.as_ref().is_some_and(CoreError::is_auth)
    }
}

/// The offline mode of the application.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OfflineKind {
    /// The requests go to the server.
    #[default]
    Online,
    /// The user chose offline mode. It stays until the user changes it.
    Manual,
    /// The server cannot be reached. A probe of the server ends the state by itself.
    Automatic,
}

/// The state of the offline mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OfflineState {
    pub kind: OfflineKind,
    /// A probe of the server runs.
    pub probing: bool,
}

impl OfflineState {
    /// True in both offline states.
    pub fn is_offline(&self) -> bool {
        self.kind != OfflineKind::Online
    }
}

/// The state of the downloads of the offline files.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DownloadsState {
    pub overview: Overview,
    /// The files that are in transfer or wait for a retry.
    pub active: Vec<FileProgress>,
    pub stop_reason: StopReason,
    /// The downloader runs and has work.
    pub running: bool,
    pub paused: bool,
    /// The user chose the folder of the offline files.
    pub storage_chosen: bool,
    /// The offline files move to a new folder.
    pub moving: bool,
    /// The progress of the move. All values are 0 when no move runs.
    pub move_progress: MoveProgress,
    /// The pin that waits for the choice of the folder. The core starts it after `Command::ConfirmFolder`.
    pub pending_pin: Option<PinRequest>,
    /// Counts the changes of the pins and of the sync. The pin list changed, a pin was removed, or a sync ended.
    /// A change that moves no count still makes a new state. An example is a removed pin whose songs another pin needs. So the UI reads the pins again.
    /// So the UI reads the pins again.
    pub revision: u64,
    /// The quality of the next downloads, as the key of the settings (`original` or `mp3@192`).
    pub quality_key: String,
}

/// A request to make an item available offline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinRequest {
    pub kind: PinKind,
    pub item_id: String,
}

/// The settings of the offline files, as the UI stores them. They have the same values as `Command::SetOfflineSettings`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredOfflineSettings {
    /// Empty when the folder is the default folder.
    pub storage_directory: String,
    pub quality_key: String,
    pub storage_chosen: bool,
}

/// A pin that the core could not store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinFailure {
    pub kind: PinKind,
    pub item_id: String,
    pub error: PinError,
}

/// The state of the equalizer.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EqualizerState {
    pub settings: EqSettings,
    /// The id of the built-in or user preset that has the same preamp and gains as the settings.
    /// A built-in preset wins over a user preset.
    pub current_preset: Option<String>,
}

/// The state of the sleep timer. The UI makes the texts from these values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SleepTimerState {
    pub mode: SleepTimerMode,
    /// The seconds that are left in the mode `Time`. 0 in the other modes.
    pub remaining_seconds: i32,
    /// The volume goes down before the end of the timer.
    pub fading: bool,
    /// The minutes of the last timer that the user started. A toggle starts it again.
    pub last_minutes: i32,
    /// A timer with a time can start.
    pub time_available: bool,
    /// A timer that ends at the end of the song, the album, or the queue can start.
    pub end_available: bool,
}

/// One extra scrobble account configured for the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScrobbleAccountInfo {
    pub id: String,
    pub base_url: String,
    pub user_name: String,
    pub enabled: bool,
}

/// The state of scrobbling.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ScrobbleState {
    /// Scrobble plays. On by default.
    pub enabled: bool,
    /// No scrobbles while this is on.
    pub private_mode: bool,
    /// The plays that wait for the server.
    pub pending_count: i32,
    /// The reason that plays cannot be stored. The write queue and the old store of plays give it.
    pub error: Option<CoreError>,
    /// Extra scrobble accounts for the active server.
    pub accounts: Vec<ScrobbleAccountInfo>,
}

/// The reason that the song did not play. The UI builds the text from the code and the detail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerErrorCode {
    /// The audio engine reported an error. The detail is its text, with the query of each address removed.
    Engine,
    /// No song at the current row has a stream address or a file. The detail is empty.
    NoPlayableStream,
}

/// The error of the player. It stays until the current song changes or the user dismisses it (`Command::DismissPlayerError`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerError {
    pub code: PlayerErrorCode,
    pub detail: String,
}

/// The state of the player. It is a full value, sent at most 20 times a second.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlayerState {
    pub playing: bool,
    pub loading: bool,
    pub song: Option<Song>,
    pub current_entry_id: u64,
    pub queue_index: Option<usize>,
    /// The position of the last sample, with the clock of the platform at the same instant (0 when the platform gave none).
    /// The UI extrapolates between the samples.
    pub position_ms: i64,
    pub position_clock_ns: i64,
    pub duration_ms: i64,
    pub volume: i32,
    pub muted: bool,
    pub speed: f64,
    /// The pitch correction of the user. On: the pitch stays the same when the speed changes.
    pub pitch_correction: bool,
    /// True while the group owns the speed. The speed and the pitch correction of the user return when the group ends.
    pub speed_locked: bool,
    pub has_next: bool,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    /// The seconds of the crossfade between two songs. 0 means off.
    pub crossfade_seconds: i32,
    /// The playback stops after the current song ends. The sleep timer and the user set this flag.
    /// The controller clears the flag when it stops.
    pub stop_after_current: bool,
    /// The way that the shuffle puts the songs in order.
    pub shuffle_style: ShuffleStyle,
    /// When the queue ends, the core adds similar songs and goes on.
    pub auto_continue: bool,
    /// How many times the repeat mode "one" plays the current song again. The value is from 1 to 10.
    pub repeat_count: i32,
    /// The last song did not play. `None` when there is no such error.
    pub error: Option<PlayerError>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeCode {
    /// The queue skipped songs that cannot play. The detail is the number.
    SongsSkipped,
    NoSongCanPlay,
    /// A pin, a bookmark, or a radio station is not possible in offline mode.
    OfflineNotPossible,
    /// The server stored a bookmark. The detail is the id of the song.
    BookmarkSaved,
    /// The server deleted a bookmark. The detail is the id of the song.
    BookmarkDeleted,
    /// The address of a radio station is not an http or https address with a host.
    RadioAddressInvalid,
    /// The server queued songs for a new download in the quality of the settings. The detail is the number of the songs.
    RedownloadQueued,
    /// All songs have the quality of the settings already.
    RedownloadNothingToDo,
    /// The library cache failed. So the core could not queue the songs.
    RedownloadFailed,
    /// The user must choose the folder of the offline files first. The core did not start the pin.
    FolderChoiceNeeded,
    /// The name or the stream address of a radio station is missing or not valid. The core sent nothing to the server.
    RadioInputInvalid,
    /// The home page address of a radio station is not an http or https address with a host.
    RadioHomePageInvalid,
    /// The server created a radio station.
    RadioStationCreated,
    /// The server changed a radio station. The detail is the id of the station.
    RadioStationUpdated,
    /// The server deleted a radio station. The detail is the id of the station.
    RadioStationDeleted,
    /// The action is not possible in a group: the radio station would replace the queue of the group.
    NotAvailableInGroup,
    /// The host controls the queue of the group, so this device cannot play the song.
    HostControlsGroup,
    /// The server has no song that is like the song or the album of the request.
    NoSimilarSongs,
    /// Similar songs are not possible in offline mode. The request of `Command::PlaySimilar` did nothing.
    SimilarOffline,
}

/// An event for the user, with a code and the parameters. The UI translates it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub code: NoticeCode,
    pub detail: String,
}

/// The kind of mark that a write could not set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkChange {
    Star,
    Unstar,
    Rating,
}

/// The answer of `Command::PlaylistExport`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaylistExport {
    /// The code of the playlist, for the clipboard. The name is the stored name.
    Copied {
        name: String,
        code: String,
    },
    /// The code is in the file at this path.
    Saved {
        path: String,
    },
    Failed(PlaylistExportError),
}

/// Why a playlist export failed: the code cannot be made, or the file cannot be written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaylistExportError {
    Code(flutterplay_queue::QueueCodeError),
    FileWrite,
}

/// What a playlist write changed. The UI shows the text of the event and emits its signal.
/// The names are the stored names. A name is empty when the cache has none. The UI then uses its own name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaylistEvent {
    /// The server made the playlist. An empty `id` means that the server gave none: the UI reads the playlists again and shows the text.
    Created {
        id: String,
        name: String,
    },
    Renamed {
        id: String,
        name: String,
    },
    /// The public state changed.
    Visibility {
        id: String,
        public: bool,
    },
    SongsAdded {
        id: String,
        name: String,
        count: usize,
    },
    SongRemoved {
        id: String,
        name: String,
    },
    Deleted {
        id: String,
        name: String,
    },
    /// A smart playlist's metadata or rules were updated on the server.
    SmartUpdated {
        id: String,
        name: String,
    },
}

/// The value of a mark: a time stamp text for a star, a number for a rating.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mark {
    Star(String),
    Rating(i32),
}

/// The server refused a mark. The core has put the earlier value back. The UI shows the reason with the name of the item.
/// `previous` is the value that the core put back. The UI puts the same value in its copies of the item.
#[derive(Debug, Clone, PartialEq)]
pub struct MarkFailure {
    pub change: MarkChange,
    pub kind: ItemKind,
    pub item_id: String,
    pub error: CoreError,
    pub previous: Mark,
}

/// A song of a group. The text comes from the device that put the song in the queue.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GroupSong {
    pub song_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// The length that the server of the other device gave. 0 when it is not known.
    pub duration_ms: i64,
}

/// An item of the queue of the group. The item id is the same on all devices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupQueueItem {
    pub item_id: u64,
    pub song: GroupSong,
    /// The name of the member that put the song in the queue.
    pub added_by: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupMember {
    /// 0 is the host.
    pub member_id: u32,
    pub name: String,
}

/// A song that a member suggests in the mode "host controls".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupSuggestion {
    pub suggestion_id: u64,
    pub member_id: u32,
    pub member_name: String,
    pub song: GroupSong,
}

/// The state of the group of this device, as the group knows it. Outside of a group the lists are empty.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupState {
    pub role: GroupRole,
    /// True when this device hosts a group, or has joined one.
    pub in_group: bool,
    /// True while a join is under way.
    pub joining: bool,
    /// True while a member has lost the connection to the host and joins again. `in_group` stays true.
    pub reconnecting: bool,
    /// False while the core cannot host or join a group (offline mode, or no group in the platform).
    pub available: bool,
    pub mode: GroupMode,
    /// True when the user can change the queue and the transport. A member cannot in the mode "host controls".
    pub can_control: bool,
    pub group_name: String,
    /// The join key of the host. Empty for a member.
    pub join_key: String,
    /// The listening port of the host, or the connected host port for a member. 0 when not in a group.
    pub port: u16,
    /// The connected host address for a member, or `None` when hosting or not in a group.
    pub host_address: Option<String>,
    /// The id of this device in the group. 0 for the host.
    pub self_id: u32,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    /// The output of this device is muted. The mute ends when the device leaves.
    pub muted: bool,
    pub latency_offset_ms: i32,
    /// Member: the probe at the join says that the group may use another server.
    pub other_server_suspected: bool,
    pub current_item_id: u64,
    /// The item that plays after the current one, and that every device loads early (gapless). 0 when there is none.
    pub upcoming_item_id: u64,
    pub playing: bool,
    pub members: Vec<GroupMember>,
    pub queue: Vec<GroupQueueItem>,
    pub suggestions: Vec<GroupSuggestion>,
}

impl Default for GroupState {
    fn default() -> Self {
        Self {
            role: GroupRole::None,
            in_group: false,
            joining: false,
            reconnecting: false,
            available: true,
            mode: GroupMode::default(),
            can_control: true,
            group_name: String::new(),
            join_key: String::new(),
            port: 0,
            host_address: None,
            self_id: 0,
            shuffle: false,
            repeat: RepeatMode::default(),
            muted: false,
            latency_offset_ms: 0,
            other_server_suspected: false,
            current_item_id: 0,
            upcoming_item_id: 0,
            playing: false,
            members: Vec::new(),
            queue: Vec::new(),
            suggestions: Vec::new(),
        }
    }
}

/// Whether a group that the device found on the network can be joined.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoundGroupStatus {
    Joinable,
    /// The group uses an unknown discovery format.
    VersionMismatch,
    /// The host closed the join window.
    Locked,
}

/// A group of another device that the search on the network found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundGroup {
    /// A key that is unique for the group on the network.
    pub key: String,
    /// The name of the group. When the group has no name, the name of the host.
    pub name: String,
    pub addresses: Vec<std::net::IpAddr>,
    pub port: u16,
    pub member_count: i32,
    pub status: FoundGroupStatus,
    /// The host name of the device that announces the group. The browser shows it when the group has no name.
    pub host_name: String,
    /// The version of the record of the group on the network.
    pub protocol_version: i32,
}

/// An event of the group for the user. The UI translates it. Names and song data are data, not text of the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupEvent {
    /// `GroupHost` or `GroupJoin` did nothing: the group is not available (offline mode, or no group in the platform).
    Unavailable,
    /// `GroupHost` did not start a group: the device cannot listen, or it is in a group already.
    HostFailed,
    /// `GroupStartBrowsing` did nothing: the platform has no discovery service.
    BrowsingUnavailable,
    /// A member that had lost the connection is in the group again.
    Reconnected,
    /// A member used the transport or cleared the queue.
    MemberAction {
        member_name: String,
        action: GroupMemberAction,
    },
    MemberJoined(String),
    MemberLeft(String),
    SuggestionAdded(GroupSuggestion),
    /// A member in the mode "host controls" used the queue functions. The songs went to the host as suggestions.
    /// The number is the number of songs.
    Suggested(usize),
    SuggestionResolved {
        suggestion: GroupSuggestion,
        end: SuggestionEnd,
    },
    /// A command did not work. For `Stale`, `PlayWins`, and `SeekTaken`, the name is the name of the member whose command won.
    CommandRefused {
        reason: GroupCommandResult,
        winner_name: String,
    },
    /// This device cannot play a song. It stays silent for this song and stays in the group. The reason is the text of the player.
    SongSkippedLocally {
        song_id: String,
        title: String,
        reason: String,
    },
    /// The group ended for this device. The host ended it, the host removed the device, or the connection was lost.
    SessionEnded(GroupError),
    JoinFailed(GroupError),
    JoinKeyRotated(String),
    /// Member: the probe at the join ended. `checked` is the number of songs that gave an answer. The join is never blocked.
    ServerProbeFinished {
        matched: usize,
        checked: usize,
    },
}

/// Monotonically increasing sequence number assigned by `Core::send` for one command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct CommandId(pub u64);

/// What the core pushes to the UI.
#[derive(Debug, Clone, PartialEq)]
pub enum Update {
    /// The core finished processing command `id` and has emitted all resulting state updates.
    CommandDone(CommandId),
    Session(SessionState),
    Player(PlayerState),
    /// A song began to play.
    PlayBegan(Song),
    /// The playback of the song ended.
    PlayEnded,
    /// A seek moved the position to a value in milliseconds.
    Seeked(i64),
    /// The speed of the audio engine changed.
    EngineSpeedChanged(f64),
    /// The stream information of the file that plays changed. A new load sends an empty value first.
    StreamInfo(StreamInfo),
    /// The newest levels of the audio, after `Command::RequestAnalysis`.
    Levels(AnalysisFrame),
    Scrobble(ScrobbleState),
    /// The ReplayGain settings after the limits. The core sends them at the start and after each change.
    ReplayGain(ReplayGainSettings),
    Equalizer(EqualizerState),
    SleepTimer(SleepTimerState),
    /// The sleep timer ended on its own: its time is over, or its scope ended. A cancel does not send it.
    SleepTimerFinished,
    /// The bookmarks on the server changed. The UI reads them again with `Core::bookmarks`.
    BookmarksChanged,
    /// The server refused to store or delete a bookmark.
    BookmarkFailed(CoreError),
    /// The radio stations on the server changed. The UI reads them again with `Core::radio_stations`.
    RadioStationsChanged,
    /// The server refused to create, change, or delete a radio station.
    RadioStationFailed(CoreError),
    /// A playlist write ended. The event says what changed (see `PlaylistEvent`).
    PlaylistDone(PlaylistEvent),
    /// The server refused a playlist write, or a write of the cache failed. The playlist did not change on the server.
    PlaylistFailed(CoreError),
    /// The answer of `Command::PlaylistExport`.
    PlaylistExport(PlaylistExport),
    /// The result of `Command::ExportToDownloads`.
    ExportDone(crate::export::ExportOutcome),
    /// The server refused the request for similar songs. The queue stays as it is.
    SimilarSongsFailed(CoreError),
    Offline(OfflineState),
    /// A probe that the user started with `goOnline` got no answer from the server. The state stays as it is.
    GoOnlineFailed(ApiError),
    Downloads(DownloadsState),
    PinFailed(PinFailure),
    /// The settings of the offline files changed in the core (the user chose a folder, or a move ended). The UI shall store them.
    OfflineSettings(StoredOfflineSettings),
    /// The folder that `Command::ConfirmFolder` got is not usable. The pin request stays.
    FolderRejected(RootProblem),
    /// A move of the offline files ended, or it did not start. `cancelled` is true when the user stopped it.
    StorageMoveFinished {
        ok: bool,
        cancelled: bool,
        error: StorageMoveError,
    },
    MarkFailed(MarkFailure),
    Queue(ListDiff<QueueEntry>),
    /// The ids of the entries after the current song, in the order in which they play. The shuffle and the style of the queue set this order.
    /// The core sends it after a change of the queue, of the current song, or of the shuffle.
    QueueOrder(Vec<u64>),
    /// The full play order of the queue. It has the entry ids and whether each entry can play, in the order in which they play.
    /// The core sends it when the play order or the playability changes.
    PlayOrder(Vec<PlayOrderEntry>),
    /// The library cache changed. The UI pulls its pages again.
    LibraryChanged {
        revision: u64,
    },
    Notice(Notice),
    /// The state of the group, sent after each change.
    Group(GroupState),
    GroupEvent(GroupEvent),
    /// The groups on the network, while the search runs. The list is complete: it replaces the earlier list.
    GroupsFound(Vec<FoundGroup>),
}

/// The input of the UI. A command never returns state.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Test the login and save the profile and the password. The address may omit the scheme. Then `https` is used.
    Connect {
        name: String,
        url: String,
        user_name: String,
        password: String,
    },
    ConfirmPlainHttp,
    CancelPlainHttp,
    /// Read the library from the server again. With `force`, the sync also reads the albums and songs when the server reports no change.
    Refresh {
        force: bool,
    },
    /// Ask the server to scan its library, wait for the scan to finish, and sync the library with `force = true`.
    Rescan,
    /// Go back to the setup form. The profile and the cache stay.
    SignInAgain,
    /// Delete the profile, the saved password, and the cache.
    ForgetServer,
    /// Remove the confirmation of a connection without TLS from the saved profile, and go back to the setup form.
    /// The profile, the password, and the cache stay. The next connect to the address asks for the confirmation again.
    RevokePlainHttp,
    /// Delete all plays of the history of the user. `Update::LibraryChanged` follows, also when the delete fails.
    ClearPlays,
    /// Raise `Update::LibraryChanged` without a write. For a library file that changed outside the core (a test writes it directly).
    NotifyLibraryChanged,
    /// Test hook or settings: set the time between two probes of the server in offline mode, in milliseconds.
    SetOfflineProbeInterval(u64),
    /// Report that the system lost network connectivity. Switches immediately to automatic offline mode
    /// when online and not in a group.
    ReportNetworkLost,
    /// Replace the queue with the songs (ids of the library cache) and play the song at `start`.
    Play {
        song_ids: Vec<String>,
        start: usize,
    },
    /// Turn the shuffle mode on, replace the queue with the songs (ids of the library cache), and play a random song of them.
    PlayShuffled {
        song_ids: Vec<String>,
    },
    /// Replace the queue with these song records, and play the song at `start`.
    /// The records are used as they are. The library is not read (C++ `Playback::playSongList`).
    PlaySongs {
        songs: Vec<Song>,
        start: usize,
    },
    PlayIndex(usize),
    Pause,
    Resume,
    TogglePlayPause,
    Stop,
    Next,
    Previous,
    Seek {
        position_ms: i64,
    },
    SetVolume(i32),
    SetSpeed(f64),
    /// Set the pitch correction of the user. On: the pitch stays the same when the speed changes.
    /// The call has no effect while `PlayerState::speed_locked` is true.
    SetPitchCorrection(bool),
    /// Select an audio output device by engine-specific name (empty selects the default device).
    SetAudioDevice(String),
    /// Enable or disable exclusive audio output mode.
    SetAudioExclusive(bool),
    /// Enable or disable gapless audio playback.
    SetGaplessAudio(bool),
    SetShuffle(bool),
    SetRepeat(RepeatMode),
    /// Set the way that the shuffle puts the songs in order. The play order changes at once when the shuffle is on.
    SetShuffleStyle(ShuffleStyle),
    /// Set the flag "auto-continue". When the queue ends, the core adds similar songs and goes on.
    SetAutoContinue(bool),
    /// Set how many times the repeat mode "one" plays the current song. The value is limited to the range from 1 to 10.
    SetRepeatCount(i32),
    /// Set the flag "stop after the current song". The flag ends when the playback stops.
    SetStopAfterCurrent(bool),
    /// Remove the error of the player (`PlayerState::error`). The error also goes when the current song changes.
    DismissPlayerError,
    /// Switch the measurement of the audio levels on or off (the visualiser).
    SetAnalysisEnabled(bool),
    /// Ask for the newest levels. The answer comes with `Update::Levels`.
    /// A request is ignored while the last request has no answer.
    RequestAnalysis,
    QueueAppend {
        song_ids: Vec<String>,
    },
    QueuePlayNext {
        song_ids: Vec<String>,
    },
    /// Append these song records to the queue. The records are used as they are. The library is not read (C++ `Playback::addSongToQueue`).
    QueueAppendSongs {
        songs: Vec<Song>,
    },
    /// Put these song records after the current song. The records are used as they are. The library is not read (C++ `Playback::playSongNext`).
    QueuePlayNextSongs {
        songs: Vec<Song>,
    },
    QueueRemove {
        entry_ids: Vec<u64>,
    },
    /// Move the entry, so that it ends at row `to`.
    QueueMove {
        entry_id: u64,
        to: usize,
    },
    QueueClear,
    /// Turn the scrobbling of plays on or off.
    SetScrobbleEnabled(bool),
    /// With the private mode on, the core sends no "now playing" and stores no play.
    SetPrivateMode(bool),
    /// Choose manual offline mode (`true`), or leave offline mode (`false`). Leaving probes the server at once, also from the automatic offline state.
    /// The UI sends the stored choice at the start. The core does not store it. The UI reads the choice from `Update::Offline`.
    SetOfflineMode(bool),
    /// Set the settings of the offline files. The UI sends the stored values at the start and after each change.
    /// An invalid directory or quality key gives the defaults.
    SetOfflineSettings {
        storage_directory: String,
        quality_key: String,
        storage_chosen: bool,
    },
    /// Make an album, a playlist, or a song available offline. This is not possible in offline mode.
    /// The core sends `NoticeCode::FolderChoiceNeeded` when the user did not choose a folder.
    Pin {
        kind: PinKind,
        item_id: String,
    },
    Unpin {
        kind: PinKind,
        item_id: String,
    },
    /// Use this folder for the offline files. It is the answer to `NoticeCode::FolderChoiceNeeded`: the core stores the folder
    /// (`Update::OfflineSettings`) and starts the pin that waited. When the folder is already chosen, only the pin starts.
    /// A folder that is not usable gives `Update::FolderRejected`, and the pin stays.
    ConfirmFolder {
        directory: String,
    },
    /// The user closed the dialog of the folder. The pin that waited is dropped.
    CancelFolderChoice,
    /// Move the offline files to another folder. Before the first choice this is the same as `ConfirmFolder`. During a move it does
    /// nothing. The end comes as `Update::StorageMoveFinished`, and the new folder as `Update::OfflineSettings`.
    ChangeStorageDirectory {
        directory: String,
    },
    CancelStorageMove,
    /// Download the files again that do not have the quality of the settings. The answer is a notice.
    RedownloadAll,
    PauseDownloads,
    ResumeDownloads,
    /// Try the failed downloads again.
    RetryFailedDownloads,
    /// Allow the downloads to use the network (`true`), or hold them (`false`, the stop reason `Metered`). The app sends the result of its own
    /// network rule, for example "Download only on Wi-Fi". It is separate from the offline mode (`SetOfflineMode`) and from the pause of the user.
    /// The desktop app never sends it, so its downloads always run.
    SetDownloadNetworkAllowed(bool),
    /// Set the most bytes that the downloaded files of all pins can hold. 0 means no limit. A pin of songs that would go over the limit
    /// gives `PinError::OverLimit`. The limit never deletes files. The core does not store it: the app sends it at each start.
    SetDownloadLimit(i64),
    /// Read the play queue of the server at the start of a session, and put it into the queue.
    SetRestoreQueue(bool),
    /// The seconds between two writes of the queue to the server while a song plays: 5, 10, 15, 30, or 60.
    /// Another value does nothing.
    SetQueueWriteInterval(i32),
    /// The quality of the streams: the most kilobits per second (0, 64, 96, 128, 192, 256, or 320) and the format. Both values
    /// change together, so the next stream address never has the new limit with the old format. A limit that is not in the list
    /// makes the whole command do nothing. The server transcodes a song above the limit or a song of another format. The
    /// address of a stream has no format for the server default. The next stream address of the player has both values.
    SetStreamQuality(StreamQuality),
    /// Look up lyrics on lrclib.net when the server has none. Off by default. The UI sends the stored setting at the start. A
    /// request to lrclib.net holds only the artist, the title, the album, and the length of the song. The core forgets the
    /// lyrics that it kept, so the next lookup uses the new setting.
    SetLookupOnLrclib(bool),
    /// The seconds of the crossfade between two songs, from 0 (off) to 12. The core limits the value.
    /// A crossfade needs `Platform::secondary_player`.
    SetCrossfadeSeconds(i32),
    /// Set the ReplayGain options. The core limits the preamp and the fallback gain to their ranges.
    /// The new gain applies to the song that plays, if the player can change its gain (`AudioPlayer::set_gain`). Else it applies
    /// to the song that loads next.
    SetReplayGain(ReplayGainSettings),
    /// Turn the equalizer on or off.
    /// Start the sleep timer for a time, from 1 to 720 minutes. The core limits the value. The playback pauses at the end.
    /// The volume goes down in the last 5 seconds.
    StartSleepTimer {
        minutes: i32,
    },
    /// Start a sleep timer that stops the playback at the end of the song, of the album, or of the queue.
    /// The modes `Off` and `Time` do nothing.
    StartSleepTimerAtEnd(SleepTimerMode),
    CancelSleepTimer,
    /// Cancel the timer when one runs. Else start it with the minutes of the last timer.
    ToggleSleepTimer,
    /// Store a bookmark for a song at a position on the server. The position is cut at 0. The comment is trimmed.
    /// A bookmark of the same song on the server is replaced. This is not possible in offline mode.
    CreateBookmark {
        song_id: String,
        position_ms: i64,
        comment: String,
    },
    /// Store a bookmark for the current song at the current position. A radio item has no bookmark.
    BookmarkCurrent {
        comment: String,
    },
    DeleteBookmark {
        song_id: String,
    },
    /// Play the song of a bookmark from its position. When the song is the current song, the playback only seeks.
    PlayBookmark {
        song: Box<Song>,
        position_ms: i64,
    },
    /// Replace the queue with songs that are like the song or the album of `id`, and play from the first one. The server gives
    /// up to 50 songs. A `seed` (normally the song of `id`) comes first, and the server songs follow without it. The queue stays as
    /// it is when the server has no similar song (`NoticeCode::NoSimilarSongs`) or refuses the request (`Update::SimilarSongsFailed`).
    /// Not possible in offline mode. A newer command replaces an older one that waits for the server.
    PlaySimilar {
        id: String,
        seed: Option<Box<Song>>,
    },
    /// Play an internet radio station: the queue gets this one item. The id of the item is the id of the station, or the
    /// address when the id is empty. Not possible in offline mode. A station with an address that is not http or https
    /// gives `NoticeCode::RadioAddressInvalid`.
    PlayRadio {
        station_id: String,
        name: String,
        stream_url: String,
        cover_art_id: String,
    },
    /// Create a radio station on the server. The name is trimmed. The stream address must be an http or https address with a host.
    /// The home page address can be empty. Not possible in offline mode.
    CreateRadioStation {
        name: String,
        stream_url: String,
        home_page_url: String,
    },
    /// Change a radio station on the server. The same rules as for `CreateRadioStation` apply. An empty id does nothing.
    UpdateRadioStation {
        id: String,
        name: String,
        stream_url: String,
        home_page_url: String,
    },
    /// Delete a radio station on the server. An empty id does nothing. Not possible in offline mode.
    DeleteRadioStation {
        id: String,
    },
    SetEqualizerEnabled(bool),
    /// Set the preamp in dB. The core limits it to its range.
    SetEqualizerPreamp(f64),
    SetEqualizerAutoHeadroom(bool),
    /// Set the gain of one band in dB, from band 0 (31 Hz) to band 9 (16 kHz). The core limits the gain. Another band does nothing.
    SetEqualizerBand {
        band: usize,
        gain_db: f64,
    },
    /// Set all values of the equalizer. The UI sends the stored settings at the start.
    SetEqualizer(EqSettings),
    /// Take the preamp and the gains of a built-in preset or of a user preset. The enabled flag and the auto headroom stay.
    /// An unknown id does nothing.
    ApplyEqualizerPreset {
        id: String,
    },
    /// The user presets (ids that start with `user:`). The UI keeps and stores them. It sends the list at the start and after each
    /// change. A preset whose id does not start with `user:` is ignored.
    SetEqualizerUserPresets(Vec<EqualizerPreset>),
    /// Star a song, an album, or an artist. The mark shows at once. The write waits for the server when the core is offline.
    Star {
        kind: ItemKind,
        id: String,
    },
    Unstar {
        kind: ItemKind,
        id: String,
    },
    /// Set the rating of a song from 1 to 5. A rating of 0 takes the rating away. Another value is cut to this range.
    SetRating {
        song_id: String,
        rating: i32,
    },
    /// Create a playlist with the songs (ids of the library cache). The name is trimmed; an empty name does nothing. `public` makes the
    /// playlist public: the core makes a second call when the server did not do it. Offline: `NoticeCode::OfflineNotPossible`.
    PlaylistCreate {
        name: String,
        public: bool,
        song_ids: Vec<String>,
    },
    /// Rename a playlist. The name is trimmed. An empty name does nothing.
    PlaylistRename {
        id: String,
        name: String,
    },
    /// Make a playlist public or private.
    PlaylistSetPublic {
        id: String,
        public: bool,
    },
    /// Add songs (ids of the library cache) at the end of a playlist.
    PlaylistAddSongs {
        id: String,
        song_ids: Vec<String>,
    },
    /// Remove the song at a row of a playlist. A row that does not exist does nothing.
    PlaylistRemoveAt {
        id: String,
        row: usize,
    },
    /// Move the song at row `from` to row `to`. The cache changes first, then the server gets the whole list.
    PlaylistMove {
        id: String,
        from: usize,
        to: usize,
    },
    /// Delete a playlist on the server and in the cache.
    PlaylistDelete {
        id: String,
    },
    /// Create a Navidrome smart playlist via the native API.
    SmartPlaylistCreate {
        name: String,
        comment: String,
        public: bool,
        rules_json: String,
    },
    /// Update a Navidrome smart playlist via the native API.
    SmartPlaylistUpdate {
        id: String,
        name: String,
        comment: String,
        public: bool,
        rules_json: String,
    },
    /// Create a playlist with the songs of the play queue, as `PlaylistCreate` does.
    PlaylistCreateFromQueue {
        name: String,
        public: bool,
    },
    /// Encode a playlist of the cache as a code. `file` is the path to write the code to, or None to give the code to the UI.
    PlaylistExport {
        id: String,
        file: Option<String>,
    },
    /// Download a song, album, or playlist into the device Downloads directory.
    /// The result arrives as `Update::ExportDone`.
    ExportToDownloads {
        kind: PinKind,
        item_id: String,
    },
    /// Start a group. The port 0 selects a free port. The group name is the label of the group. The display name is the name
    /// of the host in the member list and in the queue. A start that does not work gives `GroupEvent::HostFailed`. In offline mode
    /// the answer is `GroupEvent::Unavailable`. In a group, the queue of the player is the queue of the group, and the own
    /// queue comes back when the device leaves.
    GroupHost {
        group_name: String,
        display_name: String,
        mode: GroupMode,
        port: u16,
    },
    /// Join the group of a host. The result is `GroupState::in_group`, or `GroupEvent::JoinFailed`.
    GroupJoin {
        address: String,
        port: u16,
        key: String,
        name: String,
    },
    /// Leave the group, or end it when this device is the host.
    GroupLeave,
    /// Host only: change the mode. A member gets `GroupEvent::CommandRefused`.
    GroupSetMode(GroupMode),
    /// Host only: remove a member. The join key changes.
    GroupKick {
        member_id: u32,
    },
    /// Mute the output of this device. The volume and the other devices stay the same. The mute ends when the device leaves.
    GroupSetMute(bool),
    /// The offset of the audio device of this device in milliseconds, from -500 to 500. A positive value plays later audio.
    /// The core limits the value. The UI stores it and sends the stored value at the start.
    GroupSetLatencyOffset(i32),
    /// Send the state of the group again, even when it did not change. A new object of the device uses it.
    GroupResend,
    /// Mode "host controls": suggest a song. The host accepts or rejects. The song keeps its data, so a song that the library lacks is a suggestion too.
    GroupSuggest {
        song: Box<Song>,
    },
    /// Host only: put a suggested song in the queue, at the end or after the current song.
    GroupAccept {
        suggestion_id: u64,
        at_end: bool,
    },
    GroupReject {
        suggestion_id: u64,
    },
    /// Withdraw a suggestion of this device.
    GroupWithdraw {
        suggestion_id: u64,
    },
    /// Remove an item of the queue of the group.
    GroupRemove {
        item_id: u64,
    },
    /// Move an item after another item. The id 0 puts it at the front.
    GroupMove {
        item_id: u64,
        after_item_id: u64,
    },
    /// Play an item of the queue of the group.
    GroupPlayItem {
        item_id: u64,
    },
    GroupClear,
    /// Start the search for groups on the network. The groups come as `Update::GroupsFound`.
    GroupStartBrowsing,
    GroupStopBrowsing,
}

/// A range of rows of a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRequest {
    pub offset: i32,
    pub limit: i32,
}

/// The album list of one kind for the Home page.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HomeAlbums {
    pub albums: Vec<flutterplay_types::Album>,
    /// The time at which the cache got the list, in milliseconds since 1 January 1970. 0 when the cache holds no list of this kind.
    pub fetched_at_ms: i64,
}

/// What the page of an artist shows from the information about the artist.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ArtistInfoView {
    pub stored: flutterplay_store::StoredArtistInfo,
    /// The similar artists that the library has, in the order of the information. The artist itself is left out.
    pub similar_artists: Vec<flutterplay_types::Artist>,
}

/// The answer of `Core::share_lookup`: the songs that the cache or the server gave, and the number of ids that are done.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ShareLookup {
    /// One song for each id that was found, in no order.
    pub found: Vec<flutterplay_types::Song>,
    /// The ids that the cache holds, and the ids that the server answered (found or not).
    pub resolved: usize,
}

/// The answer of `Core::song_details`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SongDetails {
    /// The songs that the cache or the server gave, in the order of the request. A double id gives one song.
    pub found: Vec<flutterplay_types::Song>,
    /// The ids that neither the cache nor the server had, in the order of the request.
    pub missing: Vec<String>,
}
