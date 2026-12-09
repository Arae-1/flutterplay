// SPDX-License-Identifier: GPL-3.0-or-later
//! Serializable JSON data transfer objects for the HTTP and WebSocket API.

use flutterplay_core::{
    ArtistInfoView, CoreError, DownloadsState, EqualizerPreset, EqualizerState, ErrorCode,
    FileProgress, HomeAlbums, Lyrics, LyricsResult, LyricsSource, MoveProgress, Notice, NoticeCode,
    OfflineKind, OfflinePin, OfflineState, Overview, PinKind, PinRequest, PlayOrderEntry,
    PlayerError, PlayerErrorCode, PlayerState, ReplayGainMode, ReplayGainSettings,
    ScrobbleAccountInfo, ScrobbleState, SessionPhase, SessionState, SleepTimerMode,
    SleepTimerState, StopReason, SyncPhase,
};
use flutterplay_offline::{OfflineSnapshot, TransferState};
use flutterplay_platform::StreamInfo;
use flutterplay_queue::{QueueEntry, RepeatMode, ShuffleStyle};
use flutterplay_store::{
    DailyPlayCount, ListeningStatsReport, ListeningSummary, PlayHistoryEntry, StoredArtistInfo,
    TopAlbumStat, TopArtistStat, TopSongStat,
};
use flutterplay_types::{
    Album, Artist, ErrorKind, Genre, InternetRadioStation, ItemKind, LyricCue, LyricLine, Page,
    Playlist, SearchResults, Song,
};
use serde::Serialize;

fn finite_or_none(value: f64) -> Option<f64> {
    value.is_finite().then_some(value)
}

/// JSON representation of a song.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SongDto {
    pub id: String,
    pub title: String,
    pub album_id: String,
    pub album_name: String,
    pub artist_id: String,
    pub artist_name: String,
    pub track_number: i32,
    pub disc_number: i32,
    pub duration_ms: i64,
    pub year: i32,
    pub genre: String,
    pub suffix: String,
    pub bit_rate: i32,
    pub size: i64,
    pub path: String,
    pub cover_art_id: String,
    pub starred_at: String,
    pub rating: i32,
    pub play_count: i64,
    pub updated_at: String,
    pub replay_gain_track_gain: Option<f64>,
    pub replay_gain_album_gain: Option<f64>,
    pub replay_gain_track_peak: Option<f64>,
    pub replay_gain_album_peak: Option<f64>,
    pub replay_gain_base_gain: Option<f64>,
    pub replay_gain_fallback_gain: Option<f64>,
    pub stream_url: String,
}

impl From<&Song> for SongDto {
    fn from(s: &Song) -> Self {
        Self {
            id: s.id.clone(),
            title: s.title.clone(),
            album_id: s.album_id.clone(),
            album_name: s.album_name.clone(),
            artist_id: s.artist_id.clone(),
            artist_name: s.artist_name.clone(),
            track_number: s.track_number,
            disc_number: s.disc_number,
            duration_ms: s.duration_ms,
            year: s.year,
            genre: s.genre.clone(),
            suffix: s.suffix.clone(),
            bit_rate: s.bit_rate,
            size: s.size,
            path: s.path.clone(),
            cover_art_id: s.cover_art_id.clone(),
            starred_at: s.starred_at.clone(),
            rating: s.rating,
            play_count: s.play_count,
            updated_at: s.updated_at.clone(),
            replay_gain_track_gain: finite_or_none(s.replay_gain_track_gain),
            replay_gain_album_gain: finite_or_none(s.replay_gain_album_gain),
            replay_gain_track_peak: finite_or_none(s.replay_gain_track_peak),
            replay_gain_album_peak: finite_or_none(s.replay_gain_album_peak),
            replay_gain_base_gain: finite_or_none(s.replay_gain_base_gain),
            replay_gain_fallback_gain: finite_or_none(s.replay_gain_fallback_gain),
            stream_url: s.stream_url.clone(),
        }
    }
}

/// JSON representation of an album.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AlbumDto {
    pub id: String,
    pub name: String,
    pub sort_name: String,
    pub artist_id: String,
    pub artist_name: String,
    pub year: i32,
    pub genre: String,
    pub song_count: i32,
    pub duration_ms: i64,
    pub cover_art_id: String,
    pub created_at: String,
    pub starred_at: String,
    pub rating: i32,
}

impl From<&Album> for AlbumDto {
    fn from(a: &Album) -> Self {
        Self {
            id: a.id.clone(),
            name: a.name.clone(),
            sort_name: a.sort_name.clone(),
            artist_id: a.artist_id.clone(),
            artist_name: a.artist_name.clone(),
            year: a.year,
            genre: a.genre.clone(),
            song_count: a.song_count,
            duration_ms: a.duration_ms,
            cover_art_id: a.cover_art_id.clone(),
            created_at: a.created_at.clone(),
            starred_at: a.starred_at.clone(),
            rating: a.rating,
        }
    }
}

/// JSON representation of an artist.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ArtistDto {
    pub id: String,
    pub name: String,
    pub sort_name: String,
    pub album_count: i32,
    pub cover_art_id: String,
    pub starred_at: String,
    pub rating: i32,
}

impl From<&Artist> for ArtistDto {
    fn from(a: &Artist) -> Self {
        Self {
            id: a.id.clone(),
            name: a.name.clone(),
            sort_name: a.sort_name.clone(),
            album_count: a.album_count,
            cover_art_id: a.cover_art_id.clone(),
            starred_at: a.starred_at.clone(),
            rating: a.rating,
        }
    }
}

/// JSON representation of a genre.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct GenreDto {
    pub name: String,
    pub song_count: i32,
    pub album_count: i32,
}

impl From<&Genre> for GenreDto {
    fn from(g: &Genre) -> Self {
        Self {
            name: g.name.clone(),
            song_count: g.song_count,
            album_count: g.album_count,
        }
    }
}

/// JSON representation of a playlist.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PlaylistDto {
    pub id: String,
    pub name: String,
    pub owner: String,
    pub is_public: bool,
    pub song_count: i32,
    pub duration_ms: i64,
    pub updated_at: String,
    pub cover_art_id: String,
}

impl From<&Playlist> for PlaylistDto {
    fn from(p: &Playlist) -> Self {
        Self {
            id: p.id.clone(),
            name: p.name.clone(),
            owner: p.owner.clone(),
            is_public: p.is_public,
            song_count: p.song_count,
            duration_ms: p.duration_ms,
            updated_at: p.updated_at.clone(),
            cover_art_id: p.cover_art_id.clone(),
        }
    }
}

/// JSON representation of a queue entry.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct QueueEntryDto {
    pub id: u64,
    pub song: SongDto,
}

impl From<&QueueEntry> for QueueEntryDto {
    fn from(e: &QueueEntry) -> Self {
        Self {
            id: e.id,
            song: SongDto::from(&e.song),
        }
    }
}

/// JSON representation of a play order entry.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct PlayOrderEntryDto {
    pub id: u64,
    pub playable: bool,
}

impl From<&PlayOrderEntry> for PlayOrderEntryDto {
    fn from(e: &PlayOrderEntry) -> Self {
        Self {
            id: e.id,
            playable: e.playable,
        }
    }
}

/// JSON representation of audio stream information.
#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
pub struct StreamInfoDto {
    pub codec: String,
    pub bit_rate: i32,
    pub sample_rate: i32,
    pub channels: i32,
}

impl From<&StreamInfo> for StreamInfoDto {
    fn from(s: &StreamInfo) -> Self {
        Self {
            codec: s.codec.clone(),
            bit_rate: s.bit_rate,
            sample_rate: s.sample_rate,
            channels: s.channels,
        }
    }
}

/// JSON representation of a [`CoreError`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct CoreErrorDto {
    pub code: &'static str,
    pub detail: String,
    pub api_code: i32,
}

impl From<&CoreError> for CoreErrorDto {
    fn from(err: &CoreError) -> Self {
        Self {
            code: error_code_str(err.code),
            detail: err.detail.clone(),
            api_code: err.api_code,
        }
    }
}

fn error_code_str(code: ErrorCode) -> &'static str {
    match code {
        ErrorCode::Api(ErrorKind::Network) => "api_network",
        ErrorCode::Api(ErrorKind::Certificate) => "api_certificate",
        ErrorCode::Api(ErrorKind::NotTls) => "api_not_tls",
        ErrorCode::Api(ErrorKind::TlsFailed) => "api_tls_failed",
        ErrorCode::Api(ErrorKind::NeedsTls) => "api_needs_tls",
        ErrorCode::Api(ErrorKind::Http) => "api_http",
        ErrorCode::Api(ErrorKind::Auth) => "api_auth",
        ErrorCode::Api(ErrorKind::Server) => "api_server",
        ErrorCode::Api(ErrorKind::Parse) => "api_parse",
        ErrorCode::Api(ErrorKind::Storage) => "api_storage",
        ErrorCode::Api(ErrorKind::Offline) => "api_offline",
        ErrorCode::NoServer => "no_server",
        ErrorCode::Offline => "offline",
        ErrorCode::AppDatabaseOpenFailed => "app_database_open_failed",
        ErrorCode::PasswordNotSaved => "password_not_saved",
        ErrorCode::SecretReadFailed => "secret_read_failed",
        ErrorCode::SecretWriteFailed => "secret_write_failed",
        ErrorCode::ServerInputInvalid => "server_input_invalid",
        ErrorCode::PasswordMissing => "password_missing",
        ErrorCode::ProfileSaveFailed => "profile_save_failed",
        ErrorCode::FolderCreateFailed => "folder_create_failed",
        ErrorCode::LibraryOpenFailed => "library_open_failed",
        ErrorCode::TaskFailed => "task_failed",
        ErrorCode::PlaysNotSaved => "plays_not_saved",
        ErrorCode::NoCachedLibrary => "no_cached_library",
        ErrorCode::NotFound => "not_found",
    }
}

/// JSON representation of [`SessionState`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
pub struct SessionStateDto {
    pub phase: &'static str,
    pub server_url: String,
    pub profile_name: String,
    pub user_name: String,
    pub server_name: String,
    pub uses_plain_http: bool,
    pub awaiting_plain_http: bool,
    pub error: Option<CoreErrorDto>,
    pub sync_phase: &'static str,
    pub sync_done: i32,
    pub sync_total: i32,
    pub sync_error: Option<CoreErrorDto>,
    pub last_sync: Option<String>,
    pub awaiting_server: bool,
    pub syncing: bool,
    pub server_epoch: u64,
    pub pending_writes: i32,
}

impl From<&SessionState> for SessionStateDto {
    fn from(s: &SessionState) -> Self {
        Self {
            phase: match s.phase {
                SessionPhase::NoServer => "no_server",
                SessionPhase::Connecting => "connecting",
                SessionPhase::Ready => "ready",
            },
            server_url: s.server_url.clone(),
            profile_name: s.profile_name.clone(),
            user_name: s.user_name.clone(),
            server_name: s.server_name.clone(),
            uses_plain_http: s.uses_plain_http,
            awaiting_plain_http: s.awaiting_plain_http,
            error: s.error.as_ref().map(CoreErrorDto::from),
            sync_phase: match s.sync_phase {
                SyncPhase::Idle => "idle",
                SyncPhase::Checking => "checking",
                SyncPhase::Artists => "artists",
                SyncPhase::Albums => "albums",
                SyncPhase::Songs => "songs",
                SyncPhase::Genres => "genres",
                SyncPhase::Playlists => "playlists",
                SyncPhase::Starred => "starred",
            },
            sync_done: s.sync_done,
            sync_total: s.sync_total,
            sync_error: s.sync_error.as_ref().map(CoreErrorDto::from),
            last_sync: s.last_sync.clone(),
            awaiting_server: s.awaiting_server,
            syncing: s.syncing,
            server_epoch: s.server_epoch,
            pending_writes: s.pending_writes,
        }
    }
}

/// JSON representation of [`PlayerError`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PlayerErrorDto {
    pub code: &'static str,
    pub detail: String,
}

impl From<&PlayerError> for PlayerErrorDto {
    fn from(err: &PlayerError) -> Self {
        Self {
            code: match err.code {
                PlayerErrorCode::Engine => "engine",
                PlayerErrorCode::NoPlayableStream => "no_playable_stream",
            },
            detail: err.detail.clone(),
        }
    }
}

/// JSON representation of [`PlayerState`].
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PlayerStateDto {
    pub playing: bool,
    pub loading: bool,
    pub song: Option<SongDto>,
    pub current_entry_id: u64,
    pub queue_index: Option<usize>,
    pub position_ms: i64,
    pub position_clock_ns: i64,
    pub duration_ms: i64,
    pub volume: i32,
    pub muted: bool,
    pub speed: f64,
    pub pitch_correction: bool,
    pub speed_locked: bool,
    pub has_next: bool,
    pub shuffle: bool,
    pub repeat: &'static str,
    pub crossfade_seconds: i32,
    pub stop_after_current: bool,
    pub shuffle_style: &'static str,
    pub auto_continue: bool,
    pub repeat_count: i32,
    pub error: Option<PlayerErrorDto>,
}

impl From<&PlayerState> for PlayerStateDto {
    fn from(p: &PlayerState) -> Self {
        Self {
            playing: p.playing,
            loading: p.loading,
            song: p.song.as_ref().map(SongDto::from),
            current_entry_id: p.current_entry_id,
            queue_index: p.queue_index,
            position_ms: p.position_ms,
            position_clock_ns: p.position_clock_ns,
            duration_ms: p.duration_ms,
            volume: p.volume,
            muted: p.muted,
            speed: p.speed,
            pitch_correction: p.pitch_correction,
            speed_locked: p.speed_locked,
            has_next: p.has_next,
            shuffle: p.shuffle,
            repeat: repeat_mode_str(p.repeat),
            crossfade_seconds: p.crossfade_seconds,
            stop_after_current: p.stop_after_current,
            shuffle_style: shuffle_style_str(p.shuffle_style),
            auto_continue: p.auto_continue,
            repeat_count: p.repeat_count,
            error: p.error.as_ref().map(PlayerErrorDto::from),
        }
    }
}

impl Default for PlayerStateDto {
    fn default() -> Self {
        Self::from(&PlayerState::default())
    }
}

/// JSON representation of [`EqualizerState`].
#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct EqualizerStateDto {
    pub enabled: bool,
    pub auto_headroom: bool,
    pub preamp_db: f64,
    pub gains_db: [f64; 10],
    pub current_preset: Option<String>,
}

impl From<&EqualizerState> for EqualizerStateDto {
    fn from(eq: &EqualizerState) -> Self {
        Self {
            enabled: eq.settings.enabled,
            auto_headroom: eq.settings.auto_headroom,
            preamp_db: eq.settings.preamp_db,
            gains_db: eq.settings.gains_db,
            current_preset: eq.current_preset.clone(),
        }
    }
}

/// JSON representation of [`EqualizerPreset`].
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct EqualizerPresetDto {
    pub id: String,
    pub name: String,
    pub preamp_db: f64,
    pub gains_db: [f64; 10],
}

impl From<&EqualizerPreset> for EqualizerPresetDto {
    fn from(p: &EqualizerPreset) -> Self {
        Self {
            id: p.id.clone(),
            name: p.name.clone(),
            preamp_db: p.preamp_db,
            gains_db: p.gains_db,
        }
    }
}

/// JSON representation of [`ReplayGainSettings`].
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct ReplayGainSettingsDto {
    pub mode: &'static str,
    pub preamp_db: f64,
    pub fallback_db: f64,
    pub prevent_clipping: bool,
}

impl From<&ReplayGainSettings> for ReplayGainSettingsDto {
    fn from(rg: &ReplayGainSettings) -> Self {
        Self {
            mode: replay_gain_mode_str(rg.mode),
            preamp_db: rg.preamp_db,
            fallback_db: rg.fallback_db,
            prevent_clipping: rg.prevent_clipping,
        }
    }
}

impl Default for ReplayGainSettingsDto {
    fn default() -> Self {
        Self::from(&ReplayGainSettings::default())
    }
}

/// JSON representation of [`SleepTimerState`].
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct SleepTimerStateDto {
    pub mode: &'static str,
    pub remaining_seconds: i32,
    pub fading: bool,
    pub last_minutes: i32,
    pub time_available: bool,
    pub end_available: bool,
}

impl Default for SleepTimerStateDto {
    fn default() -> Self {
        Self {
            mode: "off",
            remaining_seconds: 0,
            fading: false,
            last_minutes: 0,
            time_available: false,
            end_available: false,
        }
    }
}

impl From<&SleepTimerState> for SleepTimerStateDto {
    fn from(s: &SleepTimerState) -> Self {
        Self {
            mode: sleep_timer_mode_str(s.mode),
            remaining_seconds: s.remaining_seconds,
            fading: s.fading,
            last_minutes: s.last_minutes,
            time_available: s.time_available,
            end_available: s.end_available,
        }
    }
}

/// JSON representation of [`ScrobbleAccountInfo`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ScrobbleAccountDto {
    pub id: String,
    pub base_url: String,
    pub user_name: String,
    pub enabled: bool,
}

impl From<&ScrobbleAccountInfo> for ScrobbleAccountDto {
    fn from(account: &ScrobbleAccountInfo) -> Self {
        Self {
            id: account.id.clone(),
            base_url: account.base_url.clone(),
            user_name: account.user_name.clone(),
            enabled: account.enabled,
        }
    }
}

/// JSON representation of [`ScrobbleState`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
pub struct ScrobbleStateDto {
    pub enabled: bool,
    pub private_mode: bool,
    pub pending_count: i32,
    pub error: Option<CoreErrorDto>,
    pub accounts: Vec<ScrobbleAccountDto>,
}

impl From<&ScrobbleState> for ScrobbleStateDto {
    fn from(s: &ScrobbleState) -> Self {
        Self {
            enabled: s.enabled,
            private_mode: s.private_mode,
            pending_count: s.pending_count,
            error: s.error.as_ref().map(CoreErrorDto::from),
            accounts: s.accounts.iter().map(ScrobbleAccountDto::from).collect(),
        }
    }
}

/// JSON representation of [`OfflineState`].
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, Default)]
pub struct OfflineStateDto {
    pub kind: &'static str,
    pub probing: bool,
}

impl From<&OfflineState> for OfflineStateDto {
    fn from(o: &OfflineState) -> Self {
        Self {
            kind: match o.kind {
                OfflineKind::Online => "online",
                OfflineKind::Manual => "manual",
                OfflineKind::Automatic => "automatic",
            },
            probing: o.probing,
        }
    }
}

/// JSON representation of [`Overview`].
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, Default)]
pub struct OverviewDto {
    pub queued: i32,
    pub downloading: i32,
    pub ready: i32,
    pub failed: i32,
    pub waiting_for_retry: i32,
    pub ready_bytes: i64,
    pub pending_bytes: i64,
    pub active_bytes_done: i64,
}

impl From<&Overview> for OverviewDto {
    fn from(o: &Overview) -> Self {
        Self {
            queued: o.queued,
            downloading: o.downloading,
            ready: o.ready,
            failed: o.failed,
            waiting_for_retry: o.waiting_for_retry,
            ready_bytes: o.ready_bytes,
            pending_bytes: o.pending_bytes,
            active_bytes_done: o.active_bytes_done,
        }
    }
}

/// JSON representation of [`FileProgress`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct FileProgressDto {
    pub song_id: String,
    pub state: &'static str,
    pub bytes_done: i64,
    pub bytes_total: i64,
    pub total_is_estimate: bool,
    pub attempt: i32,
    pub error: String,
    pub retry_at: i64,
}

impl From<&FileProgress> for FileProgressDto {
    fn from(f: &FileProgress) -> Self {
        Self {
            song_id: f.song_id.clone(),
            state: match f.state {
                TransferState::Starting => "starting",
                TransferState::Receiving => "receiving",
                TransferState::Finishing => "finishing",
                TransferState::WaitingForRetry => "waiting_for_retry",
            },
            bytes_done: f.bytes_done,
            bytes_total: f.bytes_total,
            total_is_estimate: f.total_is_estimate,
            attempt: f.attempt,
            error: f.error.key(),
            retry_at: f.retry_at,
        }
    }
}

/// JSON representation of [`MoveProgress`].
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, Default)]
pub struct MoveProgressDto {
    pub files_done: i32,
    pub files_total: i32,
    pub bytes_done: i64,
    pub bytes_total: i64,
}

impl From<&MoveProgress> for MoveProgressDto {
    fn from(m: &MoveProgress) -> Self {
        Self {
            files_done: m.files_done,
            files_total: m.files_total,
            bytes_done: m.bytes_done,
            bytes_total: m.bytes_total,
        }
    }
}

/// JSON representation of [`PinRequest`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PinRequestDto {
    pub kind: &'static str,
    pub item_id: String,
}

impl From<&PinRequest> for PinRequestDto {
    fn from(p: &PinRequest) -> Self {
        Self {
            kind: pin_kind_str(p.kind),
            item_id: p.item_id.clone(),
        }
    }
}

/// JSON representation of [`DownloadsState`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
pub struct DownloadsStateDto {
    pub overview: OverviewDto,
    pub active: Vec<FileProgressDto>,
    pub stop_reason: &'static str,
    pub running: bool,
    pub paused: bool,
    pub storage_chosen: bool,
    pub moving: bool,
    pub move_progress: MoveProgressDto,
    pub pending_pin: Option<PinRequestDto>,
    pub revision: u64,
    pub quality_key: String,
}

impl From<&DownloadsState> for DownloadsStateDto {
    fn from(d: &DownloadsState) -> Self {
        Self {
            overview: OverviewDto::from(&d.overview),
            active: d.active.iter().map(FileProgressDto::from).collect(),
            stop_reason: match d.stop_reason {
                StopReason::None => "none",
                StopReason::NoServer => "no_server",
                StopReason::NoStorage => "no_storage",
                StopReason::Moving => "moving",
                StopReason::NotAllowed => "not_allowed",
                StopReason::UserPaused => "user_paused",
                StopReason::DiskFull => "disk_full",
                StopReason::WriteError => "write_error",
                StopReason::Metered => "metered",
            },
            running: d.running,
            paused: d.paused,
            storage_chosen: d.storage_chosen,
            moving: d.moving,
            move_progress: MoveProgressDto::from(&d.move_progress),
            pending_pin: d.pending_pin.as_ref().map(PinRequestDto::from),
            revision: d.revision,
            quality_key: d.quality_key.clone(),
        }
    }
}

/// JSON representation of [`Notice`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct NoticeDto {
    pub code: &'static str,
    pub detail: String,
}

impl From<&Notice> for NoticeDto {
    fn from(n: &Notice) -> Self {
        Self {
            code: match n.code {
                NoticeCode::SongsSkipped => "songs_skipped",
                NoticeCode::NoSongCanPlay => "no_song_can_play",
                NoticeCode::OfflineNotPossible => "offline_not_possible",
                NoticeCode::BookmarkSaved => "bookmark_saved",
                NoticeCode::BookmarkDeleted => "bookmark_deleted",
                NoticeCode::RadioAddressInvalid => "radio_address_invalid",
                NoticeCode::RedownloadQueued => "redownload_queued",
                NoticeCode::RedownloadNothingToDo => "redownload_nothing_to_do",
                NoticeCode::RedownloadFailed => "redownload_failed",
                NoticeCode::FolderChoiceNeeded => "folder_choice_needed",
                NoticeCode::RadioInputInvalid => "radio_input_invalid",
                NoticeCode::RadioHomePageInvalid => "radio_home_page_invalid",
                NoticeCode::RadioStationCreated => "radio_station_created",
                NoticeCode::RadioStationUpdated => "radio_station_updated",
                NoticeCode::RadioStationDeleted => "radio_station_deleted",
                NoticeCode::NotAvailableInGroup => "not_available_in_group",
                NoticeCode::HostControlsGroup => "host_controls_group",
                NoticeCode::NoSimilarSongs => "no_similar_songs",
                NoticeCode::SimilarOffline => "similar_offline",
            },
            detail: n.detail.clone(),
        }
    }
}

/// JSON representation of a paginated result list.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PageDto<T> {
    pub items: Vec<T>,
    pub total_count: i32,
}

impl<T> PageDto<T> {
    /// Convert a [`Page<U>`] using `T: for<'a> From<&'a U>`.
    pub fn from_page<U>(page: &Page<U>) -> Self
    where
        T: for<'a> From<&'a U>,
    {
        Self {
            items: page.items.iter().map(T::from).collect(),
            total_count: page.total_count,
        }
    }
}

/// JSON representation of [`SearchResults`].
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SearchResultsDto {
    pub artists: Vec<ArtistDto>,
    pub albums: Vec<AlbumDto>,
    pub songs: Vec<SongDto>,
}

impl From<&SearchResults> for SearchResultsDto {
    fn from(r: &SearchResults) -> Self {
        Self {
            artists: r.artists.iter().map(ArtistDto::from).collect(),
            albums: r.albums.iter().map(AlbumDto::from).collect(),
            songs: r.songs.iter().map(SongDto::from).collect(),
        }
    }
}

/// JSON representation of [`HomeAlbums`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct HomeAlbumsDto {
    pub albums: Vec<AlbumDto>,
    pub fetched_at_ms: i64,
}

impl From<&HomeAlbums> for HomeAlbumsDto {
    fn from(h: &HomeAlbums) -> Self {
        Self {
            albums: h.albums.iter().map(AlbumDto::from).collect(),
            fetched_at_ms: h.fetched_at_ms,
        }
    }
}

/// JSON representation of [`StoredArtistInfo`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct StoredArtistInfoDto {
    pub biography: String,
    pub last_fm_url: String,
    pub musicbrainz_id: String,
    pub wikipedia_url: String,
    pub image_url: String,
    pub source: String,
    pub similar_ids: Vec<String>,
    pub fetched_at_ms: i64,
}

impl From<&StoredArtistInfo> for StoredArtistInfoDto {
    fn from(info: &StoredArtistInfo) -> Self {
        Self {
            biography: info.biography.clone(),
            last_fm_url: info.last_fm_url.clone(),
            musicbrainz_id: info.musicbrainz_id.clone(),
            wikipedia_url: info.wikipedia_url.clone(),
            image_url: info.image_url.clone(),
            source: info.source.clone(),
            similar_ids: info.similar_ids.clone(),
            fetched_at_ms: info.fetched_at_ms,
        }
    }
}

/// JSON representation of [`ArtistInfoView`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ArtistInfoViewDto {
    pub info: StoredArtistInfoDto,
    pub similar_artists: Vec<ArtistDto>,
}

impl From<&ArtistInfoView> for ArtistInfoViewDto {
    fn from(v: &ArtistInfoView) -> Self {
        Self {
            info: StoredArtistInfoDto::from(&v.stored),
            similar_artists: v.similar_artists.iter().map(ArtistDto::from).collect(),
        }
    }
}

/// JSON representation of [`PlayHistoryEntry`].
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PlayHistoryEntryDto {
    pub id: i64,
    pub played_at_ms: i64,
    pub song: SongDto,
}

impl From<&PlayHistoryEntry> for PlayHistoryEntryDto {
    fn from(e: &PlayHistoryEntry) -> Self {
        Self {
            id: e.id,
            played_at_ms: e.played_at_ms,
            song: SongDto::from(&e.song),
        }
    }
}

/// JSON representation of [`ListeningSummary`].
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct ListeningSummaryDto {
    pub total_plays: i32,
    pub total_duration_ms: i64,
    pub unique_songs: i32,
    pub unique_albums: i32,
    pub unique_artists: i32,
}

impl From<&ListeningSummary> for ListeningSummaryDto {
    fn from(s: &ListeningSummary) -> Self {
        Self {
            total_plays: s.total_plays,
            total_duration_ms: s.total_duration_ms,
            unique_songs: s.unique_songs,
            unique_albums: s.unique_albums,
            unique_artists: s.unique_artists,
        }
    }
}

/// JSON representation of [`TopArtistStat`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct TopArtistStatDto {
    pub artist_id: String,
    pub artist_name: String,
    pub play_count: i32,
    pub total_duration_ms: i64,
}

impl From<&TopArtistStat> for TopArtistStatDto {
    fn from(a: &TopArtistStat) -> Self {
        Self {
            artist_id: a.artist_id.clone(),
            artist_name: a.artist_name.clone(),
            play_count: a.play_count,
            total_duration_ms: a.total_duration_ms,
        }
    }
}

/// JSON representation of [`TopAlbumStat`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct TopAlbumStatDto {
    pub album_id: String,
    pub album_name: String,
    pub artist_id: String,
    pub artist_name: String,
    pub cover_art_id: String,
    pub play_count: i32,
    pub total_duration_ms: i64,
}

impl From<&TopAlbumStat> for TopAlbumStatDto {
    fn from(a: &TopAlbumStat) -> Self {
        Self {
            album_id: a.album_id.clone(),
            album_name: a.album_name.clone(),
            artist_id: a.artist_id.clone(),
            artist_name: a.artist_name.clone(),
            cover_art_id: a.cover_art_id.clone(),
            play_count: a.play_count,
            total_duration_ms: a.total_duration_ms,
        }
    }
}

/// JSON representation of [`TopSongStat`].
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct TopSongStatDto {
    pub song_id: String,
    pub title: String,
    pub album_id: String,
    pub album_name: String,
    pub artist_id: String,
    pub artist_name: String,
    pub cover_art_id: String,
    pub duration_ms: i64,
    pub play_count: i32,
    pub song: SongDto,
}

impl From<&TopSongStat> for TopSongStatDto {
    fn from(s: &TopSongStat) -> Self {
        Self {
            song_id: s.song_id.clone(),
            title: s.title.clone(),
            album_id: s.album_id.clone(),
            album_name: s.album_name.clone(),
            artist_id: s.artist_id.clone(),
            artist_name: s.artist_name.clone(),
            cover_art_id: s.cover_art_id.clone(),
            duration_ms: s.duration_ms,
            play_count: s.play_count,
            song: SongDto::from(&s.song),
        }
    }
}

/// JSON representation of [`DailyPlayCount`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DailyPlayCountDto {
    pub date: String,
    pub play_count: i32,
}

impl From<&DailyPlayCount> for DailyPlayCountDto {
    fn from(d: &DailyPlayCount) -> Self {
        Self {
            date: d.date.clone(),
            play_count: d.play_count,
        }
    }
}

/// JSON representation of [`ListeningStatsReport`].
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ListeningStatsReportDto {
    pub summary: ListeningSummaryDto,
    pub top_artists: Vec<TopArtistStatDto>,
    pub top_albums: Vec<TopAlbumStatDto>,
    pub top_songs: Vec<TopSongStatDto>,
    pub daily_plays: Vec<DailyPlayCountDto>,
}

impl From<&ListeningStatsReport> for ListeningStatsReportDto {
    fn from(r: &ListeningStatsReport) -> Self {
        Self {
            summary: ListeningSummaryDto::from(&r.summary),
            top_artists: r.top_artists.iter().map(TopArtistStatDto::from).collect(),
            top_albums: r.top_albums.iter().map(TopAlbumStatDto::from).collect(),
            top_songs: r.top_songs.iter().map(TopSongStatDto::from).collect(),
            daily_plays: r.daily_plays.iter().map(DailyPlayCountDto::from).collect(),
        }
    }
}

/// JSON representation of [`InternetRadioStation`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct InternetRadioStationDto {
    pub id: String,
    pub name: String,
    pub stream_url: String,
    pub home_page_url: String,
    pub cover_art_id: String,
}

impl From<&InternetRadioStation> for InternetRadioStationDto {
    fn from(s: &InternetRadioStation) -> Self {
        Self {
            id: s.id.clone(),
            name: s.name.clone(),
            stream_url: s.stream_url.clone(),
            home_page_url: s.home_page_url.clone(),
            cover_art_id: s.cover_art_id.clone(),
        }
    }
}

/// JSON representation of [`LyricCue`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct LyricCueDto {
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
}

impl From<&LyricCue> for LyricCueDto {
    fn from(c: &LyricCue) -> Self {
        Self {
            start_ms: c.start_ms,
            end_ms: c.end_ms,
            text: c.text.clone(),
        }
    }
}

/// JSON representation of [`LyricLine`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct LyricLineDto {
    pub start_ms: i64,
    pub text: String,
    pub cues: Vec<LyricCueDto>,
}

impl From<&LyricLine> for LyricLineDto {
    fn from(l: &LyricLine) -> Self {
        Self {
            start_ms: l.start_ms,
            text: l.text.clone(),
            cues: l.cues.iter().map(LyricCueDto::from).collect(),
        }
    }
}

/// JSON representation of [`Lyrics`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct LyricsDto {
    pub synced: bool,
    pub lines: Vec<LyricLineDto>,
    pub source: &'static str,
}

impl From<&Lyrics> for LyricsDto {
    fn from(l: &Lyrics) -> Self {
        Self {
            synced: l.synced,
            lines: l.lines.iter().map(LyricLineDto::from).collect(),
            source: match l.source {
                LyricsSource::Server => "server",
                LyricsSource::Lrclib => "lrclib",
            },
        }
    }
}

/// JSON representation of [`LyricsResult`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct LyricsResultDto {
    pub status: &'static str,
    pub lyrics: Option<LyricsDto>,
}

impl From<&LyricsResult> for LyricsResultDto {
    fn from(r: &LyricsResult) -> Self {
        match r {
            LyricsResult::Found(lyrics) => Self {
                status: "found",
                lyrics: Some(LyricsDto::from(lyrics)),
            },
            LyricsResult::NotFound => Self {
                status: "not_found",
                lyrics: None,
            },
            LyricsResult::Failed => Self {
                status: "failed",
                lyrics: None,
            },
        }
    }
}

/// JSON representation of [`OfflinePin`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct OfflinePinDto {
    pub kind: &'static str,
    pub item_id: String,
    pub name: String,
    pub cover_art_id: String,
    pub pinned_at: i64,
    pub song_count: i32,
    pub playable_count: i32,
    pub pending_count: i32,
    pub failed_count: i32,
    pub changed_count: i32,
    pub missing_count: i32,
    pub bytes: i64,
}

impl From<&OfflinePin> for OfflinePinDto {
    fn from(p: &OfflinePin) -> Self {
        Self {
            kind: pin_kind_str(p.kind),
            item_id: p.item_id.clone(),
            name: p.name.clone(),
            cover_art_id: p.cover_art_id.clone(),
            pinned_at: p.pinned_at,
            song_count: p.song_count,
            playable_count: p.playable_count,
            pending_count: p.pending_count,
            failed_count: p.failed_count,
            changed_count: p.changed_count,
            missing_count: p.missing_count,
            bytes: p.bytes,
        }
    }
}

/// JSON representation of [`OfflineSnapshot`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct OfflineSnapshotDto {
    pub pins: Vec<OfflinePinDto>,
    pub song_count: usize,
}

impl From<&OfflineSnapshot> for OfflineSnapshotDto {
    fn from(s: &OfflineSnapshot) -> Self {
        Self {
            pins: s.pins.iter().map(OfflinePinDto::from).collect(),
            song_count: s.songs.len(),
        }
    }
}

fn pin_kind_str(kind: PinKind) -> &'static str {
    match kind {
        PinKind::Album => "album",
        PinKind::Playlist => "playlist",
        PinKind::Song => "song",
    }
}

fn repeat_mode_str(mode: RepeatMode) -> &'static str {
    match mode {
        RepeatMode::Off => "off",
        RepeatMode::All => "all",
        RepeatMode::One => "one",
    }
}

fn shuffle_style_str(style: ShuffleStyle) -> &'static str {
    match style {
        ShuffleStyle::Random => "random",
        ShuffleStyle::ByAlbum => "by_album",
        ShuffleStyle::Weighted => "weighted",
    }
}

fn replay_gain_mode_str(mode: ReplayGainMode) -> &'static str {
    match mode {
        ReplayGainMode::Off => "off",
        ReplayGainMode::Track => "track",
        ReplayGainMode::Album => "album",
        ReplayGainMode::Auto => "auto",
    }
}

fn sleep_timer_mode_str(mode: SleepTimerMode) -> &'static str {
    match mode {
        SleepTimerMode::Off => "off",
        SleepTimerMode::Time => "time",
        SleepTimerMode::EndOfSong => "end_of_song",
        SleepTimerMode::EndOfAlbum => "end_of_album",
        SleepTimerMode::EndOfQueue => "end_of_queue",
    }
}

/// Parse a repeat mode string (`"off"`, `"all"`, `"one"`).
pub fn parse_repeat_mode(value: &str) -> Option<RepeatMode> {
    match value.trim().to_ascii_lowercase().as_str() {
        "off" => Some(RepeatMode::Off),
        "all" => Some(RepeatMode::All),
        "one" => Some(RepeatMode::One),
        _ => None,
    }
}

/// Parse a shuffle style string (`"random"`, `"by_album"`, `"weighted"`).
pub fn parse_shuffle_style(value: &str) -> Option<ShuffleStyle> {
    match value.trim().to_ascii_lowercase().as_str() {
        "random" => Some(ShuffleStyle::Random),
        "by_album" | "byalbum" => Some(ShuffleStyle::ByAlbum),
        "weighted" => Some(ShuffleStyle::Weighted),
        _ => None,
    }
}

/// Parse a ReplayGain mode string (`"off"`, `"track"`, `"album"`, `"auto"`).
pub fn parse_replay_gain_mode(value: &str) -> Option<ReplayGainMode> {
    match value.trim().to_ascii_lowercase().as_str() {
        "off" => Some(ReplayGainMode::Off),
        "track" => Some(ReplayGainMode::Track),
        "album" => Some(ReplayGainMode::Album),
        "auto" => Some(ReplayGainMode::Auto),
        _ => None,
    }
}

/// Parse a sleep timer mode string (`"off"`, `"time"`, `"end_of_song"`, `"end_of_album"`, `"end_of_queue"`).
pub fn parse_sleep_timer_mode(value: &str) -> Option<SleepTimerMode> {
    match value.trim().to_ascii_lowercase().as_str() {
        "off" => Some(SleepTimerMode::Off),
        "time" => Some(SleepTimerMode::Time),
        "end_of_song" => Some(SleepTimerMode::EndOfSong),
        "end_of_album" => Some(SleepTimerMode::EndOfAlbum),
        "end_of_queue" => Some(SleepTimerMode::EndOfQueue),
        _ => None,
    }
}

/// Parse an item kind string (`"song"`, `"album"`, `"artist"`).
pub fn parse_item_kind(value: &str) -> Option<ItemKind> {
    match value.trim().to_ascii_lowercase().as_str() {
        "song" => Some(ItemKind::Song),
        "album" => Some(ItemKind::Album),
        "artist" => Some(ItemKind::Artist),
        _ => None,
    }
}
