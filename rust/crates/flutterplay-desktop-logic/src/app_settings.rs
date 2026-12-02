// SPDX-License-Identifier: GPL-3.0-or-later
//! The stored settings of the application, the defaults, the limits, and the file rules.
//!
//! This module ports the rules of the C++ class `AppSettings` (`src/ui/glue/appsettings.cpp`) without Qt types.
//! It reads and writes an INI file through `flutterplay_settings::SettingsFile`.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use flutterplay_offline::OfflineSettings;
use flutterplay_platform::EqSettings;
use flutterplay_playback::{EqualizerPreset, ReplayGainMode, ReplayGainSettings};
use flutterplay_queue::{MAX_REPEAT_COUNT, MIN_REPEAT_COUNT, RepeatMode, ShuffleStyle};
use flutterplay_settings::SettingsFile;
use flutterplay_store::{
    SortContext, SortList, SortSpec, effective_sort, sort_list_name, sort_list_of,
};
use flutterplay_types::{MetadataConfig, MetadataProvider};

use crate::equalizer::{can_save_name, clamp as clamp_equalizer, user_preset_id};
use crate::group_playback::clamp_latency_offset;
use crate::playback::{clamp_crossfade_seconds, is_queue_write_interval, is_stream_bit_rate};
use crate::playback_controller::{clamp_speed, clamp_volume};

/// The delay in milliseconds between the last audio change and the file write.
pub const AUDIO_WRITE_DELAY_MS: u64 = 500;
/// The default queue write interval in seconds.
pub const DEFAULT_QUEUE_WRITE_INTERVAL: i32 = 15;
/// The default port of the local HTTP API server.
pub const DEFAULT_HTTP_API_PORT: i32 = 8765;
/// The minimum port accepted for the local HTTP API server.
pub const MIN_HTTP_API_PORT: i32 = 1024;
/// The maximum port accepted for the local HTTP API server.
pub const MAX_HTTP_API_PORT: i32 = 65535;

/// The INI group names and key names that `AppSettings` uses.
pub mod keys {
    pub const VISIBLE: &str = "Visible";
    pub const MODULE: &str = "Module";
    pub const COLUMN_WIDTHS_GROUP: &str = "ColumnWidths";
    pub const SIDE_PANEL_GROUP: &str = "SidePanel";
    pub const SORT_GROUP: &str = "Sort";
    pub const QUEUE_CLOCK_TIMES: &str = "QueueClockTimes";
    pub const GENERAL_GROUP: &str = "General";
    pub const CLOSE_TO_TRAY: &str = "CloseToTray";
    pub const ARTIST_IMAGES: &str = "ArtistImages";
    pub const ARTIST_INFO: &str = "ArtistInfo";
    pub const DYNAMIC_THEME: &str = "DynamicTheme";
    pub const PLAYBACK_GROUP: &str = "Playback";
    pub const VOLUME: &str = "Volume";
    pub const SPEED: &str = "Speed";
    pub const PITCH_CORRECTION: &str = "PitchCorrection";
    pub const SHUFFLE: &str = "Shuffle";
    pub const REPEAT: &str = "Repeat";
    pub const SHUFFLE_STYLE: &str = "ShuffleStyle";
    pub const AUTO_CONTINUE: &str = "AutoContinue";
    pub const REPEAT_COUNT: &str = "RepeatCount";
    pub const NOTIFY_ON_SONG_CHANGE: &str = "NotifyOnSongChange";
    pub const NOTIFY_GROUP_EVENTS: &str = "NotifyGroupEvents";
    pub const MINI_PLAYER_GROUP: &str = "MiniPlayer";
    pub const MINI_PLAYER_OPEN: &str = "Open";
    pub const MINI_PLAYER_KEEP_ON_TOP: &str = "KeepOnTop";
    pub const MINI_PLAYER_WIDTH: &str = "Width";
    pub const MINI_PLAYER_X: &str = "X";
    pub const MINI_PLAYER_Y: &str = "Y";
    pub const LYRICS_GROUP: &str = "Lyrics";
    pub const LYRICS_LOOKUP: &str = "LookupOnLrclib";
    pub const SCROBBLE_GROUP: &str = "Scrobbling";
    pub const SCROBBLE_ENABLED: &str = "Enabled";
    pub const PRIVATE_MODE: &str = "PrivateMode";
    pub const STREAMING_GROUP: &str = "Streaming";
    pub const MAX_BIT_RATE: &str = "MaxBitRate";
    pub const AUDIO_GROUP: &str = "Audio";
    pub const CROSSFADE_SECONDS: &str = "CrossfadeSeconds";
    pub const OFFLINE_GROUP: &str = "Offline";
    pub const STORAGE_DIRECTORY: &str = "StorageDirectory";
    pub const QUALITY: &str = "Quality";
    pub const STORAGE_CHOSEN: &str = "StorageChosen";
    pub const MANUAL_OFFLINE: &str = "ManualOffline";
    pub const GROUP_GROUP: &str = "Group";
    pub const LATENCY_OFFSET: &str = "LatencyOffsetMs";
    pub const QUEUE_GROUP: &str = "Queue";
    pub const RESTORE: &str = "Restore";
    pub const WRITE_INTERVAL: &str = "WriteInterval";
    pub const EQUALIZER_GROUP: &str = "Equalizer";
    pub const ENABLED: &str = "Enabled";
    pub const AUTO_HEADROOM: &str = "AutoHeadroom";
    pub const PREAMP: &str = "Preamp";
    pub const GAINS: &str = "Gains";
    pub const NAME: &str = "Name";
    pub const PRESET_GROUP_PREFIX: &str = "Preset";
    pub const REPLAY_GAIN_GROUP: &str = "ReplayGain";
    pub const MODE: &str = "Mode";
    pub const FALLBACK: &str = "Fallback";
    pub const PREVENT_CLIPPING: &str = "PreventClipping";
    pub const METADATA_GROUP: &str = "Metadata";
    pub const PROVIDER_ORDER: &str = "ProviderOrder";
    pub const ENABLED_PROVIDERS: &str = "EnabledProviders";
    pub const HTTP_API_GROUP: &str = "HttpApi";
    pub const HTTP_API_ENABLED: &str = "Enabled";
    pub const HTTP_API_LAN: &str = "Lan";
    pub const HTTP_API_PORT: &str = "Port";
    pub const HTTP_API_CORS_ENABLED: &str = "CorsEnabled";
    pub const HTTP_API_TOKEN: &str = "Token";
}

const SORT_LISTS: [SortList; 5] = [
    SortList::Albums,
    SortList::Artists,
    SortList::Songs,
    SortList::Playlists,
    SortList::History,
];

const REPLAY_GAIN_MODE_NAMES: [(ReplayGainMode, &str); 4] = [
    (ReplayGainMode::Off, "off"),
    (ReplayGainMode::Track, "track"),
    (ReplayGainMode::Album, "album"),
    (ReplayGainMode::Auto, "auto"),
];

const DEFAULT_BUILT_IN_PRESET_NAMES: [&str; 10] = [
    "Flat",
    "Bass boost",
    "Treble boost",
    "Loudness",
    "Vocal",
    "Rock",
    "Pop",
    "Jazz",
    "Classical",
    "Electronic",
];

/// A window position in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

/// The playback settings stored in the `Playback` group.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaybackSettings {
    pub volume: i32,
    pub speed: f64,
    pub pitch_correction: bool,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub shuffle_style: ShuffleStyle,
    pub auto_continue: bool,
    pub repeat_count: i32,
}

impl Default for PlaybackSettings {
    fn default() -> Self {
        Self {
            volume: 100,
            speed: 1.0,
            pitch_correction: true,
            shuffle: false,
            repeat: RepeatMode::Off,
            shuffle_style: ShuffleStyle::Random,
            auto_continue: false,
            repeat_count: MIN_REPEAT_COUNT,
        }
    }
}

/// The scrobbling settings stored in the `Scrobbling` group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrobblerSettings {
    pub enabled: bool,
    pub private_mode: bool,
}

impl Default for ScrobblerSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            private_mode: false,
        }
    }
}

/// The lyrics settings stored in the `Lyrics` group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LyricsSettings {
    pub lookup_on_lrclib: bool,
}

/// The streaming and crossfade settings stored in `Streaming` and `Audio`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StreamingSettings {
    pub max_stream_bit_rate: i32,
    pub crossfade_seconds: i32,
}

/// The queue settings stored in the `Queue` group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueueSettings {
    pub restore_queue: bool,
    pub queue_write_interval: i32,
}

impl Default for QueueSettings {
    fn default() -> Self {
        Self {
            restore_queue: true,
            queue_write_interval: DEFAULT_QUEUE_WRITE_INTERVAL,
        }
    }
}

/// The group playback device settings stored in the `Group` group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GroupSettings {
    pub latency_offset_ms: i32,
}

/// The flags that tell which values changed during a reset call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ResetChanges {
    pub restore_queue: bool,
    pub close_to_tray: bool,
    pub artist_images: bool,
    pub artist_info: bool,
    pub dynamic_theme: bool,
    pub scrobble_enabled: bool,
    pub scrobble_private_mode: bool,
    pub lookup_on_lrclib: bool,
    pub notify_on_song_change: bool,
    pub notify_group_events: bool,
    pub queue_write_interval: bool,
    pub max_stream_bit_rate: bool,
    pub crossfade_seconds: bool,
    pub replay_gain: bool,
    pub http_api_enabled: bool,
    pub http_api_lan: bool,
    pub http_api_port: bool,
    pub http_api_cors_enabled: bool,
    pub http_api_token: bool,
}

/// Return the stored name of a ReplayGain mode.
pub fn replay_gain_mode_name(mode: ReplayGainMode) -> &'static str {
    REPLAY_GAIN_MODE_NAMES
        .iter()
        .find(|(entry, _)| *entry == mode)
        .map_or("off", |(_, name)| *name)
}

/// Return the ReplayGain mode of a stored name. An unknown name returns `Off`.
pub fn replay_gain_mode_from_name(name: &str) -> ReplayGainMode {
    REPLAY_GAIN_MODE_NAMES
        .iter()
        .find(|(_, entry)| *entry == name)
        .map_or(ReplayGainMode::Off, |(mode, _)| *mode)
}

/// Format equalizer band gains as two-decimal strings for storage.
pub fn gains_to_strings(gains: &[f64; EqSettings::BANDS]) -> Vec<String> {
    gains
        .iter()
        .map(|&gain| {
            let normalized = if gain == 0.0 { 0.0 } else { gain };
            format!("{normalized:.2}")
        })
        .collect()
}

/// Parse stored equalizer band gains. A list with a wrong length returns flat gains.
pub fn gains_from_strings(strings: &[String]) -> [f64; EqSettings::BANDS] {
    let mut gains = [0.0; EqSettings::BANDS];
    if strings.len() == EqSettings::BANDS {
        for (band, text) in strings.iter().enumerate() {
            let value = text.trim().parse::<f64>().unwrap_or(0.0);
            gains[band] = clamp_finite(value, EqSettings::MIN_GAIN_DB, EqSettings::MAX_GAIN_DB);
        }
    }
    gains
}

/// Format a metadata provider priority order as stable provider identifiers for storage.
pub fn metadata_provider_order_to_strings(order: &[MetadataProvider]) -> Vec<String> {
    let mut out = Vec::with_capacity(MetadataProvider::ALL.len());
    for provider in order.iter().copied().chain(MetadataProvider::ALL) {
        let id = provider.id().to_owned();
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

/// Parse a stored metadata provider priority order, ignoring unknown identifiers, deduplicating,
/// and appending any omitted providers in default order.
pub fn metadata_provider_order_from_strings(strings: &[String]) -> Vec<MetadataProvider> {
    let mut order = Vec::with_capacity(MetadataProvider::ALL.len());
    for provider in strings
        .iter()
        .filter_map(|value| MetadataProvider::parse(value))
        .chain(MetadataProvider::ALL)
    {
        if !order.contains(&provider) {
            order.push(provider);
        }
    }
    order
}

/// Format the enabled metadata providers as stable identifiers in canonical order for storage.
pub fn metadata_enabled_to_strings(enabled: &BTreeSet<MetadataProvider>) -> Vec<String> {
    MetadataProvider::ALL
        .iter()
        .copied()
        .filter(|provider| enabled.contains(provider))
        .map(|provider| provider.id().to_owned())
        .collect()
}

/// Parse stored enabled metadata providers, ignoring unknown identifiers.
pub fn metadata_enabled_from_strings(strings: &[String]) -> BTreeSet<MetadataProvider> {
    strings
        .iter()
        .filter_map(|value| MetadataProvider::parse(value))
        .collect()
}

fn clamp_finite(value: f64, low: f64, high: f64) -> f64 {
    if value.is_nan() {
        0.0
    } else {
        value.clamp(low, high)
    }
}

fn sort_list_index(list: SortList) -> usize {
    match list {
        SortList::Albums => 0,
        SortList::Artists => 1,
        SortList::Songs => 2,
        SortList::Playlists => 3,
        SortList::History => 4,
    }
}

fn default_can_save_preset(name: &str) -> bool {
    let built_in: Vec<String> = DEFAULT_BUILT_IN_PRESET_NAMES
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    can_save_name(name, &built_in)
}

fn repeat_to_stored(repeat: RepeatMode) -> i32 {
    if repeat == RepeatMode::All { 1 } else { 0 }
}

fn repeat_from_stored(value: i32) -> RepeatMode {
    if value == 1 {
        RepeatMode::All
    } else {
        RepeatMode::Off
    }
}

fn shuffle_style_to_stored(style: ShuffleStyle) -> i32 {
    match style {
        ShuffleStyle::Random => 0,
        ShuffleStyle::ByAlbum => 1,
        ShuffleStyle::Weighted => 2,
    }
}

fn shuffle_style_from_stored(value: i32) -> Option<ShuffleStyle> {
    match value {
        0 => Some(ShuffleStyle::Random),
        1 => Some(ShuffleStyle::ByAlbum),
        2 => Some(ShuffleStyle::Weighted),
        _ => None,
    }
}

/// The persistent settings of the application over `SettingsFile`.
///
/// The object loads its direct values on creation and syncs each immediate change to disk when a path exists.
/// Equalizer and ReplayGain changes set pending flags until `write_pending` or `Drop` writes them.
#[derive(Debug)]
pub struct AppSettings {
    file: SettingsFile,
    path: Option<PathBuf>,
    last_write_error: Option<String>,
    side_panel_visible: bool,
    side_panel_module: String,
    queue_clock_times: bool,
    close_to_tray: bool,
    artist_images: bool,
    artist_info: bool,
    dynamic_theme: bool,
    notify_on_song_change: bool,
    notify_group_events: bool,
    sorts: [SortSpec; 5],
    mini_player_open: bool,
    mini_player_keep_on_top: bool,
    mini_player_width: i32,
    mini_player_position: Point,
    mini_player_has_position: bool,
    playback: PlaybackSettings,
    equalizer: EqSettings,
    user_presets: Vec<EqualizerPreset>,
    replay_gain: ReplayGainSettings,
    scrobbler: ScrobblerSettings,
    lyrics: LyricsSettings,
    streaming: StreamingSettings,
    queue: QueueSettings,
    group: GroupSettings,
    metadata: MetadataConfig,
    http_api_enabled: bool,
    http_api_lan: bool,
    http_api_port: i32,
    http_api_cors_enabled: bool,
    http_api_token: String,
    equalizer_pending: bool,
    replay_gain_pending: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for AppSettings {
    fn drop(&mut self) {
        // Write any pending debounced audio settings before the object ends.
        let _ = self.write_pending();
    }
}

impl AppSettings {
    /// Create settings backed only by an empty in-memory file.
    pub fn new() -> Self {
        Self::from_file(SettingsFile::new())
    }

    /// Open a settings file on disk and load its stored values.
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let path = path.as_ref().to_path_buf();
        let file = SettingsFile::read(&path)?;
        let mut settings = Self::from_file(file);
        settings.path = Some(path);
        Ok(settings)
    }

    /// Write every later change to this file. The values in memory stay as they are. Nothing is written until the next change.
    pub fn set_path(&mut self, path: impl AsRef<Path>) {
        self.path = Some(path.as_ref().to_path_buf());
    }

    /// Build settings from an existing `SettingsFile` in memory.
    pub fn from_file(file: SettingsFile) -> Self {
        let side_panel_visible = file
            .get_bool(&[keys::SIDE_PANEL_GROUP], keys::VISIBLE)
            .unwrap_or(false);
        let side_panel_module = file
            .get_string(&[keys::SIDE_PANEL_GROUP], keys::MODULE)
            .unwrap_or_default();
        let queue_clock_times = file
            .get_bool(&[keys::SIDE_PANEL_GROUP], keys::QUEUE_CLOCK_TIMES)
            .unwrap_or(false);
        let close_to_tray = file
            .get_bool(&[keys::GENERAL_GROUP], keys::CLOSE_TO_TRAY)
            .unwrap_or(false);
        let artist_images = file
            .get_bool(&[keys::GENERAL_GROUP], keys::ARTIST_IMAGES)
            .unwrap_or(false);
        let artist_info = file
            .get_bool(&[keys::GENERAL_GROUP], keys::ARTIST_INFO)
            .unwrap_or(false);
        let dynamic_theme = file
            .get_bool(&[keys::GENERAL_GROUP], keys::DYNAMIC_THEME)
            .unwrap_or(false);
        let notify_on_song_change = file
            .get_bool(&[keys::PLAYBACK_GROUP], keys::NOTIFY_ON_SONG_CHANGE)
            .unwrap_or(true);
        let notify_group_events = file
            .get_bool(&[keys::PLAYBACK_GROUP], keys::NOTIFY_GROUP_EVENTS)
            .unwrap_or(true);
        let mini_player_open = file
            .get_bool(&[keys::MINI_PLAYER_GROUP], keys::MINI_PLAYER_OPEN)
            .unwrap_or(false);
        let mini_player_keep_on_top = file
            .get_bool(&[keys::MINI_PLAYER_GROUP], keys::MINI_PLAYER_KEEP_ON_TOP)
            .unwrap_or(false);
        let mini_player_width = file
            .get_i32(&[keys::MINI_PLAYER_GROUP], keys::MINI_PLAYER_WIDTH)
            .unwrap_or(0)
            .max(0);
        let mini_player_has_position = file
            .has_key(&[keys::MINI_PLAYER_GROUP], keys::MINI_PLAYER_X)
            && file.has_key(&[keys::MINI_PLAYER_GROUP], keys::MINI_PLAYER_Y);
        let mini_player_position = if mini_player_has_position {
            Point {
                x: file
                    .get_i32(&[keys::MINI_PLAYER_GROUP], keys::MINI_PLAYER_X)
                    .unwrap_or(0),
                y: file
                    .get_i32(&[keys::MINI_PLAYER_GROUP], keys::MINI_PLAYER_Y)
                    .unwrap_or(0),
            }
        } else {
            Point::default()
        };

        let mut sorts: [SortSpec; 5] = Default::default();
        for list in SORT_LISTS {
            let name = sort_list_name(list);
            let field = file
                .get_string(&[keys::SORT_GROUP], &format!("{name}Field"))
                .unwrap_or_default();
            let descending = file
                .get_bool(&[keys::SORT_GROUP], &format!("{name}Descending"))
                .unwrap_or(false);
            sorts[sort_list_index(list)] = SortSpec { field, descending };
        }

        let http_api_enabled = file
            .get_bool(&[keys::HTTP_API_GROUP], keys::HTTP_API_ENABLED)
            .unwrap_or(false);
        let http_api_lan = file
            .get_bool(&[keys::HTTP_API_GROUP], keys::HTTP_API_LAN)
            .unwrap_or(false);
        let http_api_port = file
            .get_i32(&[keys::HTTP_API_GROUP], keys::HTTP_API_PORT)
            .unwrap_or(DEFAULT_HTTP_API_PORT)
            .clamp(MIN_HTTP_API_PORT, MAX_HTTP_API_PORT);
        let http_api_cors_enabled = file
            .get_bool(&[keys::HTTP_API_GROUP], keys::HTTP_API_CORS_ENABLED)
            .unwrap_or(true);
        let http_api_token = file
            .get_string(&[keys::HTTP_API_GROUP], keys::HTTP_API_TOKEN)
            .unwrap_or_default();

        let mut settings = Self {
            file,
            path: None,
            last_write_error: None,
            side_panel_visible,
            side_panel_module,
            queue_clock_times,
            close_to_tray,
            artist_images,
            artist_info,
            dynamic_theme,
            notify_on_song_change,
            notify_group_events,
            sorts,
            mini_player_open,
            mini_player_keep_on_top,
            mini_player_width,
            mini_player_position,
            mini_player_has_position,
            playback: PlaybackSettings::default(),
            equalizer: EqSettings::default(),
            user_presets: Vec::new(),
            replay_gain: ReplayGainSettings::default(),
            scrobbler: ScrobblerSettings::default(),
            lyrics: LyricsSettings::default(),
            streaming: StreamingSettings::default(),
            queue: QueueSettings::default(),
            group: GroupSettings::default(),
            metadata: MetadataConfig::default(),
            http_api_enabled,
            http_api_lan,
            http_api_port,
            http_api_cors_enabled,
            http_api_token,
            equalizer_pending: false,
            replay_gain_pending: false,
        };

        settings.bind_playback();
        settings.bind_equalizer();
        settings.bind_replay_gain();
        settings.bind_scrobbler();
        settings.bind_lyrics();
        settings.bind_streaming();
        settings.bind_queue();
        settings.bind_group();
        settings.bind_metadata();
        settings
    }

    /// Return the underlying `SettingsFile`.
    pub fn file(&self) -> &SettingsFile {
        &self.file
    }

    /// Return the path on disk when opened with `open`.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Return the last file write error, if a sync failed.
    pub fn last_write_error(&self) -> Option<&str> {
        self.last_write_error.as_deref()
    }

    /// Write the file to disk when the code sets a path, preserving unmanaged sections written externally.
    pub fn sync(&mut self) -> io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let result = self.file.sync_to(path);
        match &result {
            Ok(()) => self.last_write_error = None,
            Err(error) => self.last_write_error = Some(error.to_string()),
        }
        result
    }

    fn sync_or_record(&mut self) {
        let _ = self.sync();
    }

    pub fn side_panel_visible(&self) -> bool {
        self.side_panel_visible
    }

    pub fn set_side_panel_visible(&mut self, visible: bool) -> bool {
        if self.side_panel_visible == visible {
            return false;
        }
        self.side_panel_visible = visible;
        self.file
            .set_bool(&[keys::SIDE_PANEL_GROUP], keys::VISIBLE, visible);
        self.sync_or_record();
        true
    }

    pub fn side_panel_module(&self) -> &str {
        &self.side_panel_module
    }

    pub fn set_side_panel_module(&mut self, id: &str) -> bool {
        if self.side_panel_module == id {
            return false;
        }
        self.side_panel_module = id.to_owned();
        self.file
            .set_string(&[keys::SIDE_PANEL_GROUP], keys::MODULE, id);
        self.sync_or_record();
        true
    }

    pub fn queue_clock_times(&self) -> bool {
        self.queue_clock_times
    }

    pub fn set_queue_clock_times(&mut self, enabled: bool) -> bool {
        if self.queue_clock_times == enabled {
            return false;
        }
        self.queue_clock_times = enabled;
        self.file
            .set_bool(&[keys::SIDE_PANEL_GROUP], keys::QUEUE_CLOCK_TIMES, enabled);
        self.sync_or_record();
        true
    }

    pub fn close_to_tray(&self) -> bool {
        self.close_to_tray
    }

    pub fn set_close_to_tray(&mut self, enabled: bool) -> bool {
        if self.close_to_tray == enabled {
            return false;
        }
        self.close_to_tray = enabled;
        self.file
            .set_bool(&[keys::GENERAL_GROUP], keys::CLOSE_TO_TRAY, enabled);
        self.sync_or_record();
        true
    }

    pub fn artist_images(&self) -> bool {
        self.artist_images
    }

    pub fn set_artist_images(&mut self, enabled: bool) -> bool {
        if self.artist_images == enabled {
            return false;
        }
        self.artist_images = enabled;
        self.file
            .set_bool(&[keys::GENERAL_GROUP], keys::ARTIST_IMAGES, enabled);
        self.sync_or_record();
        true
    }

    pub fn artist_info(&self) -> bool {
        self.artist_info
    }

    pub fn set_artist_info(&mut self, enabled: bool) -> bool {
        if self.artist_info == enabled {
            return false;
        }
        self.artist_info = enabled;
        self.file
            .set_bool(&[keys::GENERAL_GROUP], keys::ARTIST_INFO, enabled);
        self.sync_or_record();
        true
    }

    pub fn dynamic_theme(&self) -> bool {
        self.dynamic_theme
    }

    pub fn set_dynamic_theme(&mut self, enabled: bool) -> bool {
        if self.dynamic_theme == enabled {
            return false;
        }
        self.dynamic_theme = enabled;
        self.file
            .set_bool(&[keys::GENERAL_GROUP], keys::DYNAMIC_THEME, enabled);
        self.sync_or_record();
        true
    }

    pub fn notify_on_song_change(&self) -> bool {
        self.notify_on_song_change
    }

    pub fn set_notify_on_song_change(&mut self, enabled: bool) -> bool {
        if self.notify_on_song_change == enabled {
            return false;
        }
        self.notify_on_song_change = enabled;
        self.file.set_bool(
            &[keys::PLAYBACK_GROUP],
            keys::NOTIFY_ON_SONG_CHANGE,
            enabled,
        );
        self.sync_or_record();
        true
    }

    pub fn notify_group_events(&self) -> bool {
        self.notify_group_events
    }

    pub fn set_notify_group_events(&mut self, enabled: bool) -> bool {
        if self.notify_group_events == enabled {
            return false;
        }
        self.notify_group_events = enabled;
        self.file
            .set_bool(&[keys::PLAYBACK_GROUP], keys::NOTIFY_GROUP_EVENTS, enabled);
        self.sync_or_record();
        true
    }

    /// Return the stored sort order for a list kind.
    pub fn sort(&self, list: SortList) -> &SortSpec {
        &self.sorts[sort_list_index(list)]
    }

    /// Store the sort order for a list kind at once when it changed.
    pub fn set_sort(&mut self, list: SortList, sort: SortSpec) -> bool {
        let index = sort_list_index(list);
        if self.sorts[index] == sort {
            return false;
        }
        let name = sort_list_name(list);
        self.file
            .set_string(&[keys::SORT_GROUP], &format!("{name}Field"), &sort.field);
        self.file.set_bool(
            &[keys::SORT_GROUP],
            &format!("{name}Descending"),
            sort.descending,
        );
        self.sorts[index] = sort;
        self.sync_or_record();
        true
    }

    pub fn albums_sort(&self) -> &SortSpec {
        self.sort(SortList::Albums)
    }

    pub fn set_albums_sort(&mut self, sort: SortSpec) -> bool {
        self.set_sort(SortList::Albums, sort)
    }

    pub fn artists_sort(&self) -> &SortSpec {
        self.sort(SortList::Artists)
    }

    pub fn set_artists_sort(&mut self, sort: SortSpec) -> bool {
        self.set_sort(SortList::Artists, sort)
    }

    pub fn songs_sort(&self) -> &SortSpec {
        self.sort(SortList::Songs)
    }

    pub fn set_songs_sort(&mut self, sort: SortSpec) -> bool {
        self.set_sort(SortList::Songs, sort)
    }

    pub fn playlists_sort(&self) -> &SortSpec {
        self.sort(SortList::Playlists)
    }

    pub fn set_playlists_sort(&mut self, sort: SortSpec) -> bool {
        self.set_sort(SortList::Playlists, sort)
    }

    pub fn history_sort(&self) -> &SortSpec {
        self.sort(SortList::History)
    }

    pub fn set_history_sort(&mut self, sort: SortSpec) -> bool {
        self.set_sort(SortList::History, sort)
    }

    /// Return the validated sort order for a context, or its default order when the stored field does not fit.
    pub fn effective_sort(&self, context: SortContext) -> SortSpec {
        effective_sort(context, self.sort(sort_list_of(context)))
    }

    pub fn mini_player_open(&self) -> bool {
        self.mini_player_open
    }

    pub fn set_mini_player_open(&mut self, open: bool) -> bool {
        if self.mini_player_open == open {
            return false;
        }
        self.mini_player_open = open;
        self.file
            .set_bool(&[keys::MINI_PLAYER_GROUP], keys::MINI_PLAYER_OPEN, open);
        self.sync_or_record();
        true
    }

    pub fn mini_player_keep_on_top(&self) -> bool {
        self.mini_player_keep_on_top
    }

    pub fn set_mini_player_keep_on_top(&mut self, enabled: bool) -> bool {
        if self.mini_player_keep_on_top == enabled {
            return false;
        }
        self.mini_player_keep_on_top = enabled;
        self.file.set_bool(
            &[keys::MINI_PLAYER_GROUP],
            keys::MINI_PLAYER_KEEP_ON_TOP,
            enabled,
        );
        self.sync_or_record();
        true
    }

    pub fn mini_player_width(&self) -> i32 {
        self.mini_player_width
    }

    pub fn set_mini_player_width(&mut self, width: i32) -> bool {
        let width = width.max(0);
        if self.mini_player_width == width {
            return false;
        }
        self.mini_player_width = width;
        self.file
            .set_i32(&[keys::MINI_PLAYER_GROUP], keys::MINI_PLAYER_WIDTH, width);
        self.sync_or_record();
        true
    }

    pub fn mini_player_position(&self) -> Point {
        self.mini_player_position
    }

    pub fn mini_player_has_position(&self) -> bool {
        self.mini_player_has_position
    }

    pub fn set_mini_player_position(&mut self, position: Point) -> bool {
        if self.mini_player_has_position && self.mini_player_position == position {
            return false;
        }
        self.mini_player_has_position = true;
        self.mini_player_position = position;
        self.file
            .set_i32(&[keys::MINI_PLAYER_GROUP], keys::MINI_PLAYER_X, position.x);
        self.file
            .set_i32(&[keys::MINI_PLAYER_GROUP], keys::MINI_PLAYER_Y, position.y);
        self.sync_or_record();
        true
    }

    /// Return the saved width of a column in logical pixels, or 0 for the default width.
    pub fn column_width(&self, name: &str) -> i32 {
        self.file
            .get_i32(&[keys::COLUMN_WIDTHS_GROUP], name)
            .unwrap_or(0)
            .max(0)
    }

    /// Store the width of a column. A width of 0 or less removes the saved entry. An empty name does nothing.
    pub fn set_column_width(&mut self, name: &str, width: i32) -> bool {
        let width = width.max(0);
        if name.is_empty() || self.column_width(name) == width {
            return false;
        }
        if width > 0 {
            self.file.set_i32(&[keys::COLUMN_WIDTHS_GROUP], name, width);
        } else {
            self.file.delete_key(&[keys::COLUMN_WIDTHS_GROUP], name);
        }
        self.sync_or_record();
        true
    }

    /// Read and validate the offline cache settings from the file.
    pub fn offline_settings(&self) -> OfflineSettings {
        let dir = self
            .file
            .get_string(&[keys::OFFLINE_GROUP], keys::STORAGE_DIRECTORY)
            .unwrap_or_default();
        let quality = self
            .file
            .get_string(&[keys::OFFLINE_GROUP], keys::QUALITY)
            .unwrap_or_default();
        let chosen = self
            .file
            .get_bool(&[keys::OFFLINE_GROUP], keys::STORAGE_CHOSEN)
            .unwrap_or(false);
        OfflineSettings::from_stored(&dir, &quality, chosen)
    }

    /// Validate and store the offline cache settings. Return true when the stored values changed.
    pub fn set_offline_settings(&mut self, settings: &OfflineSettings) -> bool {
        let clean = OfflineSettings::from_stored(
            &settings.storage_directory,
            &settings.quality.key(),
            settings.storage_chosen,
        );
        let current = self.offline_settings();
        if clean == current {
            return false;
        }
        self.file.set_string(
            &[keys::OFFLINE_GROUP],
            keys::STORAGE_DIRECTORY,
            &clean.storage_directory,
        );
        self.file
            .set_string(&[keys::OFFLINE_GROUP], keys::QUALITY, &clean.quality.key());
        self.file.set_bool(
            &[keys::OFFLINE_GROUP],
            keys::STORAGE_CHOSEN,
            clean.storage_chosen,
        );
        self.sync_or_record();
        true
    }

    /// Return the manual offline choice stored in the file.
    pub fn manual_offline(&self) -> bool {
        self.file
            .get_bool(&[keys::OFFLINE_GROUP], keys::MANUAL_OFFLINE)
            .unwrap_or(false)
    }

    /// Store the manual offline choice when it changed.
    pub fn set_manual_offline(&mut self, manual: bool) -> bool {
        if manual == self.manual_offline() {
            return false;
        }
        self.file
            .set_bool(&[keys::OFFLINE_GROUP], keys::MANUAL_OFFLINE, manual);
        self.sync_or_record();
        true
    }

    /// Load the bound playback settings from the `Playback` group and return them.
    pub fn bind_playback(&mut self) -> PlaybackSettings {
        let defaults = PlaybackSettings::default();
        let volume = self
            .file
            .get_i32(&[keys::PLAYBACK_GROUP], keys::VOLUME)
            .map_or(defaults.volume, clamp_volume);
        let speed = self
            .file
            .get_f64(&[keys::PLAYBACK_GROUP], keys::SPEED)
            .filter(|value| !value.is_nan())
            .map_or(defaults.speed, clamp_speed);
        let pitch_correction = self
            .file
            .get_bool(&[keys::PLAYBACK_GROUP], keys::PITCH_CORRECTION)
            .unwrap_or(defaults.pitch_correction);
        let shuffle = self
            .file
            .get_bool(&[keys::PLAYBACK_GROUP], keys::SHUFFLE)
            .unwrap_or(defaults.shuffle);
        let repeat = self
            .file
            .get_i32(&[keys::PLAYBACK_GROUP], keys::REPEAT)
            .map_or(defaults.repeat, repeat_from_stored);
        let shuffle_style = self
            .file
            .get_i32(&[keys::PLAYBACK_GROUP], keys::SHUFFLE_STYLE)
            .and_then(shuffle_style_from_stored)
            .unwrap_or(defaults.shuffle_style);
        let auto_continue = self
            .file
            .get_bool(&[keys::PLAYBACK_GROUP], keys::AUTO_CONTINUE)
            .unwrap_or(defaults.auto_continue);
        let repeat_count = self
            .file
            .get_i32(&[keys::PLAYBACK_GROUP], keys::REPEAT_COUNT)
            .map_or(defaults.repeat_count, |count| {
                count.clamp(MIN_REPEAT_COUNT, MAX_REPEAT_COUNT)
            });

        self.playback = PlaybackSettings {
            volume,
            speed,
            pitch_correction,
            shuffle,
            repeat,
            shuffle_style,
            auto_continue,
            repeat_count,
        };
        self.playback
    }

    pub fn playback(&self) -> PlaybackSettings {
        self.playback
    }

    pub fn set_playback_volume(&mut self, percent: i32) -> bool {
        let clamped = clamp_volume(percent);
        if clamped == self.playback.volume {
            return false;
        }
        self.playback.volume = clamped;
        self.file
            .set_i32(&[keys::PLAYBACK_GROUP], keys::VOLUME, clamped);
        self.sync_or_record();
        true
    }

    pub fn set_playback_speed(&mut self, speed: f64) -> bool {
        if speed.is_nan() {
            return false;
        }
        let clamped = clamp_speed(speed);
        if clamped == self.playback.speed {
            return false;
        }
        self.playback.speed = clamped;
        self.file
            .set_f64(&[keys::PLAYBACK_GROUP], keys::SPEED, clamped);
        self.sync_or_record();
        true
    }

    pub fn set_playback_pitch_correction(&mut self, enabled: bool) -> bool {
        if enabled == self.playback.pitch_correction {
            return false;
        }
        self.playback.pitch_correction = enabled;
        self.file
            .set_bool(&[keys::PLAYBACK_GROUP], keys::PITCH_CORRECTION, enabled);
        self.sync_or_record();
        true
    }

    pub fn set_playback_shuffle(&mut self, shuffle: bool) -> bool {
        if shuffle == self.playback.shuffle {
            return false;
        }
        self.playback.shuffle = shuffle;
        self.file
            .set_bool(&[keys::PLAYBACK_GROUP], keys::SHUFFLE, shuffle);
        self.sync_or_record();
        true
    }

    /// Store the repeat mode. Repeat `One` is not stored and writes `Off` instead.
    pub fn set_playback_repeat(&mut self, repeat: RepeatMode) -> bool {
        let stored = if repeat == RepeatMode::All {
            RepeatMode::All
        } else {
            RepeatMode::Off
        };
        if stored == self.playback.repeat && repeat != RepeatMode::One {
            return false;
        }
        let changed = stored != self.playback.repeat;
        self.playback.repeat = stored;
        self.file.set_i32(
            &[keys::PLAYBACK_GROUP],
            keys::REPEAT,
            repeat_to_stored(stored),
        );
        self.sync_or_record();
        changed
    }

    pub fn set_playback_shuffle_style(&mut self, style: ShuffleStyle) -> bool {
        if style == self.playback.shuffle_style {
            return false;
        }
        self.playback.shuffle_style = style;
        self.file.set_i32(
            &[keys::PLAYBACK_GROUP],
            keys::SHUFFLE_STYLE,
            shuffle_style_to_stored(style),
        );
        self.sync_or_record();
        true
    }

    pub fn set_playback_auto_continue(&mut self, auto_continue: bool) -> bool {
        if auto_continue == self.playback.auto_continue {
            return false;
        }
        self.playback.auto_continue = auto_continue;
        self.file
            .set_bool(&[keys::PLAYBACK_GROUP], keys::AUTO_CONTINUE, auto_continue);
        self.sync_or_record();
        true
    }

    pub fn set_playback_repeat_count(&mut self, count: i32) -> bool {
        let clamped = count.clamp(MIN_REPEAT_COUNT, MAX_REPEAT_COUNT);
        if clamped == self.playback.repeat_count {
            return false;
        }
        self.playback.repeat_count = clamped;
        self.file
            .set_i32(&[keys::PLAYBACK_GROUP], keys::REPEAT_COUNT, clamped);
        self.sync_or_record();
        true
    }

    /// Load the equalizer settings and user presets with the English built-in names.
    pub fn bind_equalizer(&mut self) -> (EqSettings, Vec<EqualizerPreset>) {
        self.bind_equalizer_with(default_can_save_preset)
    }

    /// Load the equalizer settings and user presets with a custom `can_save` check for preset names.
    pub fn bind_equalizer_with(
        &mut self,
        can_save: impl Fn(&str) -> bool,
    ) -> (EqSettings, Vec<EqualizerPreset>) {
        // Sort child preset groups by their numeric suffix so presets keep their saved order.
        let mut preset_groups: Vec<String> = self
            .file
            .group_names(&[keys::EQUALIZER_GROUP])
            .into_iter()
            .filter(|name| name.starts_with(keys::PRESET_GROUP_PREFIX))
            .collect();
        preset_groups.sort_by_key(|name| {
            name[keys::PRESET_GROUP_PREFIX.len()..]
                .trim()
                .parse::<i32>()
                .unwrap_or(0)
        });

        let mut presets: Vec<EqualizerPreset> = Vec::new();
        for group_name in preset_groups {
            let path = [keys::EQUALIZER_GROUP, group_name.as_str()];
            let name = self
                .file
                .get_string(&path, keys::NAME)
                .unwrap_or_default()
                .trim()
                .to_owned();
            if name.is_empty() || !can_save(&name) {
                continue;
            }
            let id = user_preset_id(&name);
            if presets.iter().any(|other| other.id == id) {
                continue;
            }
            let preamp_db = clamp_finite(
                self.file.get_f64(&path, keys::PREAMP).unwrap_or(0.0),
                EqSettings::MIN_PREAMP_DB,
                EqSettings::MAX_PREAMP_DB,
            );
            let gains_db = gains_from_strings(
                &self
                    .file
                    .get_string_list(&path, keys::GAINS)
                    .unwrap_or_default(),
            );
            presets.push(EqualizerPreset {
                id,
                name,
                preamp_db,
                gains_db,
            });
        }

        let raw = EqSettings {
            enabled: self
                .file
                .get_bool(&[keys::EQUALIZER_GROUP], keys::ENABLED)
                .unwrap_or(false),
            auto_headroom: self
                .file
                .get_bool(&[keys::EQUALIZER_GROUP], keys::AUTO_HEADROOM)
                .unwrap_or(true),
            preamp_db: self
                .file
                .get_f64(&[keys::EQUALIZER_GROUP], keys::PREAMP)
                .unwrap_or(0.0),
            gains_db: gains_from_strings(
                &self
                    .file
                    .get_string_list(&[keys::EQUALIZER_GROUP], keys::GAINS)
                    .unwrap_or_default(),
            ),
        };
        self.user_presets = presets.clone();
        self.equalizer = clamp_equalizer(&raw);
        self.equalizer_pending = false;
        (self.equalizer, presets)
    }

    pub fn equalizer(&self) -> EqSettings {
        self.equalizer
    }

    pub fn equalizer_user_presets(&self) -> &[EqualizerPreset] {
        &self.user_presets
    }

    /// Record new equalizer settings and mark them dirty for a debounced write.
    pub fn set_equalizer(&mut self, settings: EqSettings) -> bool {
        let clamped = clamp_equalizer(&settings);
        if clamped == self.equalizer {
            return false;
        }
        self.equalizer = clamped;
        self.equalizer_pending = true;
        true
    }

    /// Record new equalizer user presets and mark them dirty for a debounced write.
    pub fn set_equalizer_user_presets(&mut self, presets: Vec<EqualizerPreset>) -> bool {
        if presets == self.user_presets {
            return false;
        }
        self.user_presets = presets;
        self.equalizer_pending = true;
        true
    }

    pub fn equalizer_pending(&self) -> bool {
        self.equalizer_pending
    }

    /// Load the ReplayGain settings from the `ReplayGain` group and return them.
    pub fn bind_replay_gain(&mut self) -> ReplayGainSettings {
        let mut settings = ReplayGainSettings::default();
        if self.file.has_key(&[keys::REPLAY_GAIN_GROUP], keys::MODE) {
            let mode_name = self
                .file
                .get_string(&[keys::REPLAY_GAIN_GROUP], keys::MODE)
                .unwrap_or_default();
            settings.mode = replay_gain_mode_from_name(&mode_name);
        }
        settings.preamp_db = self
            .file
            .get_f64(&[keys::REPLAY_GAIN_GROUP], keys::PREAMP)
            .unwrap_or(settings.preamp_db);
        settings.fallback_db = self
            .file
            .get_f64(&[keys::REPLAY_GAIN_GROUP], keys::FALLBACK)
            .unwrap_or(settings.fallback_db);
        settings.prevent_clipping = self
            .file
            .get_bool(&[keys::REPLAY_GAIN_GROUP], keys::PREVENT_CLIPPING)
            .unwrap_or(settings.prevent_clipping);
        self.replay_gain = settings.clamped();
        self.replay_gain_pending = false;
        self.replay_gain
    }

    pub fn replay_gain(&self) -> ReplayGainSettings {
        self.replay_gain
    }

    /// Record new ReplayGain settings and mark them dirty for a debounced write.
    pub fn set_replay_gain(&mut self, settings: ReplayGainSettings) -> bool {
        let clamped = settings.clamped();
        if clamped == self.replay_gain {
            return false;
        }
        self.replay_gain = clamped;
        self.replay_gain_pending = true;
        true
    }

    pub fn replay_gain_pending(&self) -> bool {
        self.replay_gain_pending
    }

    pub fn has_pending_writes(&self) -> bool {
        self.equalizer_pending || self.replay_gain_pending
    }

    /// Write any pending equalizer or ReplayGain changes to the file and sync.
    pub fn write_pending(&mut self) -> io::Result<bool> {
        let mut wrote = false;
        if self.equalizer_pending {
            self.equalizer_pending = false;
            self.write_equalizer_to_file();
            wrote = true;
        }
        if self.replay_gain_pending {
            self.replay_gain_pending = false;
            self.write_replay_gain_to_file();
            wrote = true;
        }
        if wrote {
            self.sync()?;
        }
        Ok(wrote)
    }

    fn write_equalizer_to_file(&mut self) {
        self.file.set_bool(
            &[keys::EQUALIZER_GROUP],
            keys::ENABLED,
            self.equalizer.enabled,
        );
        self.file.set_bool(
            &[keys::EQUALIZER_GROUP],
            keys::AUTO_HEADROOM,
            self.equalizer.auto_headroom,
        );
        self.file.set_f64(
            &[keys::EQUALIZER_GROUP],
            keys::PREAMP,
            self.equalizer.preamp_db,
        );
        self.file.set_string_list(
            &[keys::EQUALIZER_GROUP],
            keys::GAINS,
            &gains_to_strings(&self.equalizer.gains_db),
        );
        let existing_groups = self.file.group_names(&[keys::EQUALIZER_GROUP]);
        for name in existing_groups {
            if name.starts_with(keys::PRESET_GROUP_PREFIX) {
                self.file
                    .delete_group(&[keys::EQUALIZER_GROUP, name.as_str()]);
            }
        }
        for (index, preset) in self.user_presets.iter().enumerate() {
            let group_name = format!("{}{index}", keys::PRESET_GROUP_PREFIX);
            let path = [keys::EQUALIZER_GROUP, group_name.as_str()];
            self.file.set_string(&path, keys::NAME, &preset.name);
            self.file.set_f64(&path, keys::PREAMP, preset.preamp_db);
            self.file
                .set_string_list(&path, keys::GAINS, &gains_to_strings(&preset.gains_db));
        }
    }

    fn write_replay_gain_to_file(&mut self) {
        self.file.set_string(
            &[keys::REPLAY_GAIN_GROUP],
            keys::MODE,
            replay_gain_mode_name(self.replay_gain.mode),
        );
        self.file.set_f64(
            &[keys::REPLAY_GAIN_GROUP],
            keys::PREAMP,
            self.replay_gain.preamp_db,
        );
        self.file.set_f64(
            &[keys::REPLAY_GAIN_GROUP],
            keys::FALLBACK,
            self.replay_gain.fallback_db,
        );
        self.file.set_bool(
            &[keys::REPLAY_GAIN_GROUP],
            keys::PREVENT_CLIPPING,
            self.replay_gain.prevent_clipping,
        );
    }

    /// Load the scrobbler settings from the `Scrobbling` group and return them.
    pub fn bind_scrobbler(&mut self) -> ScrobblerSettings {
        let enabled = self
            .file
            .get_bool(&[keys::SCROBBLE_GROUP], keys::SCROBBLE_ENABLED)
            .unwrap_or(true);
        let private_mode = self
            .file
            .get_bool(&[keys::SCROBBLE_GROUP], keys::PRIVATE_MODE)
            .unwrap_or(false);
        self.scrobbler = ScrobblerSettings {
            enabled,
            private_mode,
        };
        self.scrobbler
    }

    pub fn scrobbler(&self) -> ScrobblerSettings {
        self.scrobbler
    }

    pub fn set_scrobble_enabled(&mut self, enabled: bool) -> bool {
        if enabled == self.scrobbler.enabled {
            return false;
        }
        self.scrobbler.enabled = enabled;
        self.file
            .set_bool(&[keys::SCROBBLE_GROUP], keys::SCROBBLE_ENABLED, enabled);
        self.sync_or_record();
        true
    }

    pub fn set_scrobble_private_mode(&mut self, private_mode: bool) -> bool {
        if private_mode == self.scrobbler.private_mode {
            return false;
        }
        self.scrobbler.private_mode = private_mode;
        self.file
            .set_bool(&[keys::SCROBBLE_GROUP], keys::PRIVATE_MODE, private_mode);
        self.sync_or_record();
        true
    }

    /// Load the lyrics settings from the `Lyrics` group and return them.
    pub fn bind_lyrics(&mut self) -> LyricsSettings {
        let lookup_on_lrclib = self
            .file
            .get_bool(&[keys::LYRICS_GROUP], keys::LYRICS_LOOKUP)
            .unwrap_or(false);
        self.lyrics = LyricsSettings { lookup_on_lrclib };
        self.lyrics
    }

    pub fn lyrics(&self) -> LyricsSettings {
        self.lyrics
    }

    pub fn set_lookup_on_lrclib(&mut self, enabled: bool) -> bool {
        if enabled == self.lyrics.lookup_on_lrclib {
            return false;
        }
        self.lyrics.lookup_on_lrclib = enabled;
        self.file
            .set_bool(&[keys::LYRICS_GROUP], keys::LYRICS_LOOKUP, enabled);
        self.sync_or_record();
        true
    }

    /// Load the streaming bit rate and crossfade seconds from `Streaming` and `Audio`.
    pub fn bind_streaming(&mut self) -> StreamingSettings {
        let max_stream_bit_rate = self
            .file
            .get_i32(&[keys::STREAMING_GROUP], keys::MAX_BIT_RATE)
            .filter(|&kbps| is_stream_bit_rate(kbps))
            .unwrap_or(0);
        let crossfade_seconds = self
            .file
            .get_i32(&[keys::AUDIO_GROUP], keys::CROSSFADE_SECONDS)
            .map_or(0, clamp_crossfade_seconds);
        self.streaming = StreamingSettings {
            max_stream_bit_rate,
            crossfade_seconds,
        };
        self.streaming
    }

    pub fn streaming(&self) -> StreamingSettings {
        self.streaming
    }

    pub fn set_max_stream_bit_rate(&mut self, kbps: i32) -> bool {
        if !is_stream_bit_rate(kbps) || kbps == self.streaming.max_stream_bit_rate {
            return false;
        }
        self.streaming.max_stream_bit_rate = kbps;
        self.file
            .set_i32(&[keys::STREAMING_GROUP], keys::MAX_BIT_RATE, kbps);
        self.sync_or_record();
        true
    }

    pub fn set_crossfade_seconds(&mut self, seconds: i32) -> bool {
        let clamped = clamp_crossfade_seconds(seconds);
        if clamped == self.streaming.crossfade_seconds {
            return false;
        }
        self.streaming.crossfade_seconds = clamped;
        self.file
            .set_i32(&[keys::AUDIO_GROUP], keys::CROSSFADE_SECONDS, clamped);
        self.sync_or_record();
        true
    }

    /// Load the queue restore flag and write interval from the `Queue` group.
    pub fn bind_queue(&mut self) -> QueueSettings {
        let restore_queue = self
            .file
            .get_bool(&[keys::QUEUE_GROUP], keys::RESTORE)
            .unwrap_or(true);
        let queue_write_interval = self
            .file
            .get_i32(&[keys::QUEUE_GROUP], keys::WRITE_INTERVAL)
            .filter(|&seconds| is_queue_write_interval(seconds))
            .unwrap_or(DEFAULT_QUEUE_WRITE_INTERVAL);
        self.queue = QueueSettings {
            restore_queue,
            queue_write_interval,
        };
        self.queue
    }

    pub fn queue(&self) -> QueueSettings {
        self.queue
    }

    pub fn set_restore_queue(&mut self, restore: bool) -> bool {
        if restore == self.queue.restore_queue {
            return false;
        }
        self.queue.restore_queue = restore;
        self.file
            .set_bool(&[keys::QUEUE_GROUP], keys::RESTORE, restore);
        self.sync_or_record();
        true
    }

    pub fn set_queue_write_interval(&mut self, seconds: i32) -> bool {
        if !is_queue_write_interval(seconds) || seconds == self.queue.queue_write_interval {
            return false;
        }
        self.queue.queue_write_interval = seconds;
        self.file
            .set_i32(&[keys::QUEUE_GROUP], keys::WRITE_INTERVAL, seconds);
        self.sync_or_record();
        true
    }

    /// Load the group latency offset from the `Group` group and return it.
    pub fn bind_group(&mut self) -> GroupSettings {
        let latency_offset_ms = self
            .file
            .get_i32(&[keys::GROUP_GROUP], keys::LATENCY_OFFSET)
            .map_or(0, clamp_latency_offset);
        self.group = GroupSettings { latency_offset_ms };
        self.group
    }

    pub fn group(&self) -> GroupSettings {
        self.group
    }

    pub fn set_group_latency_offset_ms(&mut self, offset_ms: i32) -> bool {
        let clamped = clamp_latency_offset(offset_ms);
        if clamped == self.group.latency_offset_ms {
            return false;
        }
        self.group.latency_offset_ms = clamped;
        self.file
            .set_i32(&[keys::GROUP_GROUP], keys::LATENCY_OFFSET, clamped);
        self.sync_or_record();
        true
    }

    /// Load the metadata provider settings from the `Metadata` group and return them.
    /// The optional TheAudioDB API key is never stored in the INI file.
    pub fn bind_metadata(&mut self) -> MetadataConfig {
        let mut config = MetadataConfig::default();
        if self
            .file
            .has_key(&[keys::METADATA_GROUP], keys::PROVIDER_ORDER)
        {
            let stored = self
                .file
                .get_string_list(&[keys::METADATA_GROUP], keys::PROVIDER_ORDER)
                .unwrap_or_default();
            config.provider_order = metadata_provider_order_from_strings(&stored);
        }
        if self
            .file
            .has_key(&[keys::METADATA_GROUP], keys::ENABLED_PROVIDERS)
        {
            let stored = self
                .file
                .get_string_list(&[keys::METADATA_GROUP], keys::ENABLED_PROVIDERS)
                .unwrap_or_default();
            config.enabled_providers = metadata_enabled_from_strings(&stored);
        }
        self.metadata = config.clone();
        config
    }

    /// Return the stored metadata provider configuration (excluding any secret API key).
    pub fn metadata(&self) -> &MetadataConfig {
        &self.metadata
    }

    /// Enable or disable a metadata provider.
    pub fn set_metadata_provider_enabled(
        &mut self,
        provider: MetadataProvider,
        enabled: bool,
    ) -> bool {
        if self.metadata.is_enabled(provider) == enabled {
            return false;
        }
        self.metadata.set_enabled(provider, enabled);
        let values = metadata_enabled_to_strings(&self.metadata.enabled_providers);
        self.file
            .set_string_list(&[keys::METADATA_GROUP], keys::ENABLED_PROVIDERS, &values);
        self.sync_or_record();
        true
    }

    /// Move a metadata provider from `from_index` to `to_index` in priority order.
    pub fn move_metadata_provider(&mut self, from_index: usize, to_index: usize) -> bool {
        let mut order = self.metadata.normalized_order();
        if from_index >= order.len() || to_index >= order.len() || from_index == to_index {
            return false;
        }
        let provider = order.remove(from_index);
        order.insert(to_index, provider);
        self.metadata.provider_order = order;
        let values = metadata_provider_order_to_strings(&self.metadata.provider_order);
        self.file
            .set_string_list(&[keys::METADATA_GROUP], keys::PROVIDER_ORDER, &values);
        self.sync_or_record();
        true
    }

    /// Reset the metadata provider order and enabled flags back to their default values.
    pub fn reset_metadata(&mut self) -> bool {
        let defaults = MetadataConfig::default();
        let current_order = self.metadata.normalized_order();
        let changed = current_order != defaults.provider_order
            || self.metadata.enabled_providers != defaults.enabled_providers;
        if !changed {
            return false;
        }
        self.metadata.provider_order = defaults.provider_order;
        self.metadata.enabled_providers = defaults.enabled_providers;
        let order_values = metadata_provider_order_to_strings(&self.metadata.provider_order);
        let enabled_values = metadata_enabled_to_strings(&self.metadata.enabled_providers);
        self.file
            .set_string_list(&[keys::METADATA_GROUP], keys::PROVIDER_ORDER, &order_values);
        self.file.set_string_list(
            &[keys::METADATA_GROUP],
            keys::ENABLED_PROVIDERS,
            &enabled_values,
        );
        self.sync_or_record();
        true
    }

    /// Reset the options of the General page back to their default values.
    pub fn reset_general(&mut self) -> ResetChanges {
        ResetChanges {
            restore_queue: self.set_restore_queue(true),
            close_to_tray: self.set_close_to_tray(false),
            artist_images: self.set_artist_images(false),
            artist_info: self.set_artist_info(false),
            dynamic_theme: self.set_dynamic_theme(false),
            ..ResetChanges::default()
        }
    }

    /// Reset the options of the Playback page back to their default values.
    pub fn reset_playback(&mut self) -> ResetChanges {
        // The Scrobbler, the LyricsController and the Playback objects change their own values.
        // This cache can be stale, so the reset sends every value, as the C++ reset does.
        self.set_scrobble_enabled(true);
        self.set_scrobble_private_mode(false);
        self.set_lookup_on_lrclib(false);
        self.set_queue_write_interval(DEFAULT_QUEUE_WRITE_INTERVAL);
        ResetChanges {
            scrobble_enabled: true,
            scrobble_private_mode: true,
            lookup_on_lrclib: true,
            notify_on_song_change: self.set_notify_on_song_change(true),
            notify_group_events: self.set_notify_group_events(true),
            queue_write_interval: true,
            ..ResetChanges::default()
        }
    }

    /// Reset the options of the Audio page back to their default values.
    pub fn reset_audio(&mut self) -> ResetChanges {
        // The Playback and ReplayGain objects change their own values.
        // This cache can be stale, so the reset sends every value, as the C++ reset does.
        self.set_max_stream_bit_rate(0);
        self.set_crossfade_seconds(0);
        self.set_replay_gain(ReplayGainSettings::default());
        ResetChanges {
            max_stream_bit_rate: true,
            crossfade_seconds: true,
            replay_gain: true,
            ..ResetChanges::default()
        }
    }

    pub fn http_api_enabled(&self) -> bool {
        self.http_api_enabled
    }

    pub fn set_http_api_enabled(&mut self, enabled: bool) -> bool {
        if self.http_api_enabled == enabled {
            return false;
        }
        self.http_api_enabled = enabled;
        self.file
            .set_bool(&[keys::HTTP_API_GROUP], keys::HTTP_API_ENABLED, enabled);
        if enabled && self.http_api_token.is_empty() {
            let _ = self.generate_http_api_token_without_sync();
        }
        self.sync_or_record();
        true
    }

    pub fn http_api_lan(&self) -> bool {
        self.http_api_lan
    }

    pub fn set_http_api_lan(&mut self, lan: bool) -> bool {
        if self.http_api_lan == lan {
            return false;
        }
        self.http_api_lan = lan;
        self.file
            .set_bool(&[keys::HTTP_API_GROUP], keys::HTTP_API_LAN, lan);
        self.sync_or_record();
        true
    }

    pub fn http_api_port(&self) -> i32 {
        self.http_api_port
    }

    pub fn set_http_api_port(&mut self, port: i32) -> bool {
        let clamped = port.clamp(MIN_HTTP_API_PORT, MAX_HTTP_API_PORT);
        if self.http_api_port == clamped {
            return false;
        }
        self.http_api_port = clamped;
        self.file
            .set_i32(&[keys::HTTP_API_GROUP], keys::HTTP_API_PORT, clamped);
        self.sync_or_record();
        true
    }

    pub fn http_api_cors_enabled(&self) -> bool {
        self.http_api_cors_enabled
    }

    pub fn set_http_api_cors_enabled(&mut self, enabled: bool) -> bool {
        if self.http_api_cors_enabled == enabled {
            return false;
        }
        self.http_api_cors_enabled = enabled;
        self.file.set_bool(
            &[keys::HTTP_API_GROUP],
            keys::HTTP_API_CORS_ENABLED,
            enabled,
        );
        self.sync_or_record();
        true
    }

    pub fn http_api_token(&self) -> &str {
        &self.http_api_token
    }

    pub fn set_http_api_token(&mut self, token: &str) -> bool {
        if self.http_api_token == token {
            return false;
        }
        self.http_api_token = token.to_owned();
        self.file
            .set_string(&[keys::HTTP_API_GROUP], keys::HTTP_API_TOKEN, token);
        self.sync_or_record();
        true
    }

    fn generate_http_api_token_without_sync(&mut self) -> bool {
        let mut bytes = [0u8; 16];
        if getrandom::fill(&mut bytes).is_err() {
            return false;
        }
        let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        self.http_api_token = token.clone();
        self.file
            .set_string(&[keys::HTTP_API_GROUP], keys::HTTP_API_TOKEN, &token);
        true
    }

    /// Generate a new 32-character lowercase hex bearer token for the HTTP API.
    pub fn generate_http_api_token(&mut self) -> bool {
        if !self.generate_http_api_token_without_sync() {
            return false;
        }
        self.sync_or_record();
        true
    }

    /// Reset the options of the HTTP API page back to their default values.
    pub fn reset_http_api(&mut self) -> ResetChanges {
        ResetChanges {
            http_api_enabled: self.set_http_api_enabled(false),
            http_api_lan: self.set_http_api_lan(false),
            http_api_port: self.set_http_api_port(DEFAULT_HTTP_API_PORT),
            http_api_cors_enabled: self.set_http_api_cors_enabled(true),
            http_api_token: self.set_http_api_token(""),
            ..ResetChanges::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flutterplay_offline::OfflineQuality;
    use flutterplay_playback::built_in_equalizer_presets;
    use tempfile::TempDir;

    use crate::equalizer::save_user_preset;

    // Helper for tests that apply a built-in preset to EqSettings.
    fn eq_with_preset(settings: &EqSettings, preset_id: &str) -> EqSettings {
        let preset = built_in_equalizer_presets()
            .iter()
            .find(|preset| preset.id == preset_id)
            .expect("built-in preset");
        crate::equalizer::with_preset(settings, preset)
    }

    #[test]
    fn the_mini_player_is_hidden_by_default_and_its_state_is_stored() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("rc");
        {
            let mut settings = AppSettings::open(&file).unwrap();
            assert!(!settings.mini_player_open());
            assert!(!settings.mini_player_keep_on_top());
            assert_eq!(settings.mini_player_width(), 0);
            assert!(!settings.mini_player_has_position());

            let mut open_changes = 0;
            if settings.set_mini_player_open(true) {
                open_changes += 1;
            }
            if settings.set_mini_player_open(true) {
                open_changes += 1;
            }
            assert_eq!(open_changes, 1);

            settings.set_mini_player_keep_on_top(true);
            settings.set_mini_player_width(480);

            let mut pos_changes = 0;
            if settings.set_mini_player_position(Point { x: 0, y: 0 }) {
                pos_changes += 1;
            }
            assert!(settings.mini_player_has_position());
            if settings.set_mini_player_position(Point { x: 40, y: 25 }) {
                pos_changes += 1;
            }
            if settings.set_mini_player_position(Point { x: 40, y: 25 }) {
                pos_changes += 1;
            }
            assert_eq!(pos_changes, 2);
        }
        {
            let mut settings = AppSettings::open(&file).unwrap();
            assert!(settings.mini_player_open());
            assert!(settings.mini_player_keep_on_top());
            assert_eq!(settings.mini_player_width(), 480);
            assert!(settings.mini_player_has_position());
            assert_eq!(settings.mini_player_position(), Point { x: 40, y: 25 });

            // A negative width becomes 0 ("no width").
            settings.set_mini_player_width(-5);
            assert_eq!(settings.mini_player_width(), 0);
            settings.set_mini_player_open(false);
        }
        {
            let settings = AppSettings::open(&file).unwrap();
            assert!(!settings.mini_player_open());
            assert_eq!(settings.mini_player_width(), 0);
        }
    }

    #[test]
    fn close_to_tray_is_off_by_default_and_is_stored() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("rc");
        {
            let mut settings = AppSettings::open(&file).unwrap();
            assert!(!settings.close_to_tray());
            settings.set_close_to_tray(true);
        }
        {
            let settings = AppSettings::open(&file).unwrap();
            assert!(settings.close_to_tray());
        }
    }

    #[test]
    fn artist_images_are_off_by_default_and_are_stored() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("rc");
        {
            let mut settings = AppSettings::open(&file).unwrap();
            assert!(!settings.artist_images());
            let mut changes = 0;
            if settings.set_artist_images(true) {
                changes += 1;
            }
            if settings.set_artist_images(true) {
                changes += 1;
            }
            assert_eq!(changes, 1);
        }
        {
            let settings = AppSettings::open(&file).unwrap();
            assert!(settings.artist_images());
        }
    }

    #[test]
    fn artist_info_is_off_by_default_and_is_stored_and_is_independent_of_the_images() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("rc");
        {
            let mut settings = AppSettings::open(&file).unwrap();
            assert!(!settings.artist_info());
            let mut changes = 0;
            if settings.set_artist_info(true) {
                changes += 1;
            }
            if settings.set_artist_info(true) {
                changes += 1;
            }
            assert_eq!(changes, 1);
            // The two options are separate: the images stay off.
            assert!(!settings.artist_images());
        }
        {
            let mut settings = AppSettings::open(&file).unwrap();
            assert!(settings.artist_info());
            assert!(!settings.artist_images());
            settings.set_artist_images(true);
            settings.set_artist_info(false);
        }
        let settings = AppSettings::open(&file).unwrap();
        assert!(!settings.artist_info());
        assert!(settings.artist_images());
    }

    #[test]
    fn dynamic_theme_is_off_by_default_and_is_stored() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("rc");
        {
            let mut settings = AppSettings::open(&file).unwrap();
            assert!(!settings.dynamic_theme());
            let mut changes = 0;
            if settings.set_dynamic_theme(true) {
                changes += 1;
            }
            if settings.set_dynamic_theme(true) {
                changes += 1;
            }
            assert_eq!(changes, 1);
        }
        {
            let settings = AppSettings::open(&file).unwrap();
            assert!(settings.dynamic_theme());
        }
    }

    #[test]
    fn playback_keeps_its_defaults_without_a_file() {
        let dir = TempDir::new().unwrap();
        let mut settings = AppSettings::open(dir.path().join("rc")).unwrap();
        let playback = settings.bind_playback();
        assert_eq!(playback.volume, 100);
        assert_eq!(playback.speed, 1.0);
        assert!(playback.pitch_correction);
        assert!(!playback.shuffle);
        assert_eq!(playback.repeat, RepeatMode::Off);
        assert_eq!(playback.shuffle_style, ShuffleStyle::Random);
        assert!(!playback.auto_continue);
        assert_eq!(playback.repeat_count, 1);
    }

    #[test]
    fn remembers_the_volume_and_the_play_modes() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("rc");
        {
            let mut settings = AppSettings::open(&file).unwrap();
            settings.bind_playback();
            settings.set_playback_volume(35);
            settings.set_playback_shuffle(true);
            settings.set_playback_repeat(RepeatMode::All);
            settings.set_playback_shuffle_style(ShuffleStyle::Weighted);
            settings.set_playback_auto_continue(true);
            settings.set_playback_repeat_count(3);
        }
        let mut settings = AppSettings::open(&file).unwrap();
        let playback = settings.bind_playback();
        assert_eq!(playback.volume, 35);
        assert!(playback.shuffle);
        assert_eq!(playback.repeat, RepeatMode::All);
        assert_eq!(playback.shuffle_style, ShuffleStyle::Weighted);
        assert!(playback.auto_continue);
        assert_eq!(playback.repeat_count, 3);
    }

    #[test]
    fn remembers_the_speed_and_the_pitch_correction() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("rc");
        {
            let mut settings = AppSettings::open(&file).unwrap();
            settings.bind_playback();
            settings.set_playback_speed(1.35);
            settings.set_playback_pitch_correction(false);
        }
        {
            let mut settings = AppSettings::open(&file).unwrap();
            let playback = settings.bind_playback();
            assert_eq!(playback.speed, 1.35);
            assert!(!playback.pitch_correction);
        }
        // A value out of range clamps to the nearest limit.
        let mut ini = SettingsFile::read(&file).unwrap();
        ini.set_f64(&[keys::PLAYBACK_GROUP], keys::SPEED, 50.0);
        ini.write(&file).unwrap();

        let mut settings = AppSettings::open(&file).unwrap();
        let playback = settings.bind_playback();
        assert_eq!(playback.speed, 4.0);
    }

    #[test]
    fn does_not_store_repeat_one_and_ignores_bad_values() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("rc");
        {
            let mut settings = AppSettings::open(&file).unwrap();
            settings.bind_playback();
            settings.set_playback_repeat(RepeatMode::One);
        }
        {
            let mut settings = AppSettings::open(&file).unwrap();
            let playback = settings.bind_playback();
            assert_eq!(playback.repeat, RepeatMode::Off);
        }
        let mut ini = SettingsFile::read(&file).unwrap();
        ini.set_i32(&[keys::PLAYBACK_GROUP], keys::SHUFFLE_STYLE, 99);
        ini.set_i32(&[keys::PLAYBACK_GROUP], keys::VOLUME, 250);
        ini.set_i32(&[keys::PLAYBACK_GROUP], keys::REPEAT_COUNT, 0);
        ini.write(&file).unwrap();

        let mut settings = AppSettings::open(&file).unwrap();
        let playback = settings.bind_playback();
        assert_eq!(playback.shuffle_style, ShuffleStyle::Random);
        assert_eq!(playback.volume, 100);
        assert_eq!(playback.repeat_count, 1);
    }

    #[test]
    fn equalizer_keeps_its_defaults_without_a_file() {
        let dir = TempDir::new().unwrap();
        let mut settings = AppSettings::open(dir.path().join("rc")).unwrap();
        let (eq, presets) = settings.bind_equalizer();
        assert!(!eq.enabled);
        assert!(eq.auto_headroom);
        assert_eq!(eq.preamp_db, 0.0);
        assert_eq!(
            crate::equalizer::current_preset(&eq, &presets).as_deref(),
            Some("flat")
        );
        assert!(presets.is_empty());
    }

    #[test]
    fn remembers_the_equalizer_and_its_presets() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("rc");
        {
            let mut settings = AppSettings::open(&file).unwrap();
            let (mut eq, mut presets) = settings.bind_equalizer();
            eq.enabled = true;
            eq.auto_headroom = false;
            eq.preamp_db = -3.5;
            eq.gains_db[0] = 6.0;
            eq.gains_db[9] = -4.25;
            presets = save_user_preset(&presets, "Warm", &eq);

            eq = eq_with_preset(&eq, "rock");
            presets = save_user_preset(&presets, "Names = with [odd] characters", &eq);
            presets = save_user_preset(&presets, "To delete", &eq);
            presets = crate::equalizer::delete_user_preset(&presets, "user:To delete").unwrap();
            eq.gains_db[4] = 1.5;

            assert!(settings.set_equalizer(eq));
            assert!(settings.set_equalizer_user_presets(presets));
            assert!(settings.equalizer_pending());
            // Dropping AppSettings flushes the pending equalizer write to disk.
        }
        let mut settings = AppSettings::open(&file).unwrap();
        let (eq, presets) = settings.bind_equalizer();
        assert!(eq.enabled);
        assert!(!eq.auto_headroom);
        assert_eq!(eq.preamp_db, 0.0);
        assert_eq!(eq.gains_db[0], 4.0);
        assert_eq!(eq.gains_db[4], 1.5);
        assert_eq!(presets.len(), 2);
        assert_eq!(presets[0].name, "Warm");
        assert_eq!(presets[0].preamp_db, -3.5);
        assert_eq!(presets[0].gains_db[0], 6.0);
        assert_eq!(presets[0].gains_db[9], -4.25);
        assert_eq!(presets[1].name, "Names = with [odd] characters");
    }

    #[test]
    fn equalizer_ignores_bad_values_and_sorts_presets_numerically() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("rc");
        let mut ini = SettingsFile::new();
        ini.set_f64(&[keys::EQUALIZER_GROUP], keys::PREAMP, 99.0);
        ini.set_string_list(
            &[keys::EQUALIZER_GROUP],
            keys::GAINS,
            &["50".to_owned(), "-50".to_owned(), "x".to_owned()],
        );
        ini.set_string(&[keys::EQUALIZER_GROUP, "Preset0"], keys::NAME, "Flat");
        ini.set_f64(&[keys::EQUALIZER_GROUP, "Preset1"], keys::PREAMP, 1.0);
        ini.set_string(&[keys::EQUALIZER_GROUP, "Preset10"], keys::NAME, "Tenth");
        ini.set_string(&[keys::EQUALIZER_GROUP, "Preset2"], keys::NAME, "Short");
        ini.set_string_list(
            &[keys::EQUALIZER_GROUP, "Preset2"],
            keys::GAINS,
            &["1".to_owned()],
        );
        ini.write(&file).unwrap();

        let mut settings = AppSettings::open(&file).unwrap();
        let (eq, presets) = settings.bind_equalizer();
        assert_eq!(eq.preamp_db, EqSettings::MAX_PREAMP_DB);
        assert_eq!(eq.gains_db[0], 0.0);
        assert_eq!(presets.len(), 2);
        assert_eq!(presets[0].name, "Short");
        assert_eq!(presets[0].gains_db[0], 0.0);
        assert_eq!(presets[1].name, "Tenth");
    }

    #[test]
    fn offline_settings_have_defaults_and_are_stored() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("rc");
        {
            let mut settings = AppSettings::open(&file).unwrap();
            assert!(settings.offline_settings().storage_directory.is_empty());
            assert!(settings.offline_settings().quality.is_original());
            assert!(!settings.offline_settings().storage_chosen);

            let value = OfflineSettings {
                storage_directory: "/data/offline/".to_owned(),
                quality: OfflineQuality::transcoded(192, "opus").unwrap(),
                storage_chosen: true,
            };
            assert!(settings.set_offline_settings(&value));
            assert!(!settings.set_offline_settings(&value));
        }
        let settings = AppSettings::open(&file).unwrap();
        let stored = settings.offline_settings();
        assert_eq!(stored.storage_directory, "/data/offline");
        assert_eq!(stored.quality.key(), "opus@192");
        assert!(stored.storage_chosen);
    }

    #[test]
    fn stored_offline_values_that_are_not_valid_give_the_defaults() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("rc");
        let mut ini = SettingsFile::new();
        ini.set_string(
            &[keys::OFFLINE_GROUP],
            keys::STORAGE_DIRECTORY,
            "relative/path",
        );
        ini.set_string(&[keys::OFFLINE_GROUP], keys::QUALITY, "mp3@7");
        ini.write(&file).unwrap();

        let settings = AppSettings::open(&file).unwrap();
        assert!(settings.offline_settings().storage_directory.is_empty());
        assert!(settings.offline_settings().quality.is_original());
    }

    #[test]
    fn manual_offline_is_off_by_default_and_is_stored() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("rc");
        {
            let mut settings = AppSettings::open(&file).unwrap();
            assert!(!settings.manual_offline());
            assert!(settings.set_manual_offline(true));
            assert!(!settings.set_manual_offline(true));
        }
        let settings = AppSettings::open(&file).unwrap();
        assert!(settings.manual_offline());
    }

    #[test]
    fn streaming_keeps_the_original_file_by_default() {
        let dir = TempDir::new().unwrap();
        let mut settings = AppSettings::open(dir.path().join("rc")).unwrap();
        let streaming = settings.bind_streaming();
        assert_eq!(streaming.max_stream_bit_rate, 0);
        assert_eq!(streaming.crossfade_seconds, 0);
    }

    #[test]
    fn remembers_crossfade_seconds_and_clamps_bad_values() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("rc");
        {
            let mut settings = AppSettings::open(&file).unwrap();
            settings.bind_streaming();
            assert!(settings.set_crossfade_seconds(7));
        }
        {
            let mut settings = AppSettings::open(&file).unwrap();
            let streaming = settings.bind_streaming();
            assert_eq!(streaming.crossfade_seconds, 7);
            assert_eq!(
                settings
                    .file()
                    .get_i32(&[keys::AUDIO_GROUP], keys::CROSSFADE_SECONDS),
                Some(7)
            );
        }
        let mut ini = SettingsFile::read(&file).unwrap();
        ini.set_i32(&[keys::AUDIO_GROUP], keys::CROSSFADE_SECONDS, 99);
        ini.write(&file).unwrap();

        let mut settings = AppSettings::open(&file).unwrap();
        let streaming = settings.bind_streaming();
        assert_eq!(
            streaming.crossfade_seconds,
            crate::playback::MAX_CROSSFADE_SECONDS
        );
    }

    #[test]
    fn remembers_the_maximum_stream_bit_rate() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("rc");
        {
            let mut settings = AppSettings::open(&file).unwrap();
            settings.bind_streaming();
            assert!(settings.set_max_stream_bit_rate(192));
        }
        let mut settings = AppSettings::open(&file).unwrap();
        assert_eq!(settings.bind_streaming().max_stream_bit_rate, 192);
    }

    #[test]
    fn a_stored_bit_rate_that_is_not_allowed_gives_the_default() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("rc");
        let mut ini = SettingsFile::new();
        ini.set_i32(&[keys::STREAMING_GROUP], keys::MAX_BIT_RATE, 100);
        ini.write(&file).unwrap();

        let mut settings = AppSettings::open(&file).unwrap();
        assert_eq!(settings.bind_streaming().max_stream_bit_rate, 0);
        assert!(!settings.set_max_stream_bit_rate(100));
        assert_eq!(settings.streaming().max_stream_bit_rate, 0);
    }

    #[test]
    fn replay_gain_keeps_its_defaults_without_a_file() {
        let dir = TempDir::new().unwrap();
        let mut settings = AppSettings::open(dir.path().join("rc")).unwrap();
        let rg = settings.bind_replay_gain();
        assert_eq!(rg, ReplayGainSettings::default());
        assert_eq!(rg.mode, ReplayGainMode::Auto);
        assert!(rg.prevent_clipping);
    }

    #[test]
    fn a_stored_replay_gain_mode_stays_as_it_is() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("rc");
        let mut ini = SettingsFile::new();
        ini.set_string(&[keys::REPLAY_GAIN_GROUP], keys::MODE, "off");
        ini.write(&file).unwrap();

        let mut settings = AppSettings::open(&file).unwrap();
        assert_eq!(settings.bind_replay_gain().mode, ReplayGainMode::Off);
    }

    #[test]
    fn queue_options_keep_their_defaults_without_a_file() {
        let dir = TempDir::new().unwrap();
        let mut settings = AppSettings::open(dir.path().join("rc")).unwrap();
        let queue = settings.bind_queue();
        assert!(queue.restore_queue);
        assert_eq!(queue.queue_write_interval, 15);
    }

    #[test]
    fn remembers_the_queue_options() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("rc");
        {
            let mut settings = AppSettings::open(&file).unwrap();
            settings.bind_queue();
            assert!(settings.set_restore_queue(false));
            assert!(settings.set_queue_write_interval(30));
        }
        let mut settings = AppSettings::open(&file).unwrap();
        let queue = settings.bind_queue();
        assert!(!queue.restore_queue);
        assert_eq!(queue.queue_write_interval, 30);
    }

    #[test]
    fn a_stored_write_interval_that_is_not_allowed_gives_the_default() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("rc");
        let mut ini = SettingsFile::new();
        ini.set_i32(&[keys::QUEUE_GROUP], keys::WRITE_INTERVAL, 7);
        ini.write(&file).unwrap();

        let mut settings = AppSettings::open(&file).unwrap();
        assert_eq!(settings.bind_queue().queue_write_interval, 15);
        assert!(!settings.set_queue_write_interval(0));
        assert_eq!(settings.queue().queue_write_interval, 15);
    }

    #[test]
    fn every_page_goes_back_to_its_defaults() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("rc");
        {
            let mut settings = AppSettings::open(&file).unwrap();
            settings.bind_queue();
            settings.bind_streaming();
            settings.bind_replay_gain();
            settings.bind_scrobbler();
            settings.bind_lyrics();
            assert!(!settings.lyrics().lookup_on_lrclib);
            assert!(settings.set_lookup_on_lrclib(true));

            settings.set_restore_queue(false);
            settings.set_close_to_tray(true);
            settings.set_artist_images(true);
            settings.set_artist_info(true);
            settings.set_dynamic_theme(true);
            settings.set_queue_write_interval(60);
            settings.set_scrobble_enabled(false);
            settings.set_scrobble_private_mode(true);
            settings.set_notify_on_song_change(false);
            settings.set_notify_group_events(false);
            settings.set_max_stream_bit_rate(128);
            settings.set_crossfade_seconds(6);
            settings.set_replay_gain(ReplayGainSettings {
                mode: ReplayGainMode::Off,
                preamp_db: 3.0,
                ..ReplayGainSettings::default()
            });

            // Each reset changes only its own page.
            let general = settings.reset_general();
            assert!(general.restore_queue);
            assert!(general.close_to_tray);
            assert!(general.artist_images);
            assert!(general.artist_info);
            assert!(general.dynamic_theme);
            assert!(settings.queue().restore_queue);
            assert!(!settings.close_to_tray());
            assert!(!settings.artist_images());
            assert!(!settings.artist_info());
            assert!(!settings.dynamic_theme());
            assert_eq!(settings.queue().queue_write_interval, 60);
            assert!(!settings.scrobbler().enabled);
            assert!(!settings.notify_on_song_change());
            assert_eq!(settings.streaming().max_stream_bit_rate, 128);
            assert_eq!(settings.streaming().crossfade_seconds, 6);

            let playback = settings.reset_playback();
            assert!(playback.notify_on_song_change);
            assert!(playback.notify_group_events);
            assert!(playback.queue_write_interval);
            assert!(playback.scrobble_enabled);
            assert!(playback.scrobble_private_mode);
            assert!(playback.lookup_on_lrclib);
            assert!(settings.notify_on_song_change());
            assert!(settings.notify_group_events());
            assert_eq!(settings.queue().queue_write_interval, 15);
            assert!(settings.scrobbler().enabled);
            assert!(!settings.scrobbler().private_mode);
            assert!(!settings.lyrics().lookup_on_lrclib);
            assert_eq!(settings.streaming().max_stream_bit_rate, 128);
            assert_eq!(settings.streaming().crossfade_seconds, 6);

            let audio = settings.reset_audio();
            assert!(audio.max_stream_bit_rate);
            assert!(audio.crossfade_seconds);
            assert!(audio.replay_gain);
            assert_eq!(settings.streaming().max_stream_bit_rate, 0);
            assert_eq!(settings.streaming().crossfade_seconds, 0);
            assert_eq!(settings.replay_gain(), ReplayGainSettings::default());
        }
        // The defaults stay in the file too.
        let mut settings = AppSettings::open(&file).unwrap();
        let queue = settings.bind_queue();
        let streaming = settings.bind_streaming();
        let rg = settings.bind_replay_gain();
        assert!(queue.restore_queue);
        assert_eq!(queue.queue_write_interval, 15);
        assert_eq!(streaming.max_stream_bit_rate, 0);
        assert_eq!(streaming.crossfade_seconds, 0);
        assert_eq!(rg, ReplayGainSettings::default());
    }

    #[test]
    fn remembers_replay_gain() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("rc");
        {
            let mut settings = AppSettings::open(&file).unwrap();
            settings.bind_replay_gain();
            settings.set_replay_gain(ReplayGainSettings {
                mode: ReplayGainMode::Auto,
                preamp_db: -2.5,
                fallback_db: -7.0,
                prevent_clipping: false,
            });
            // Drop writes the pending ReplayGain settings.
        }
        let mut settings = AppSettings::open(&file).unwrap();
        let rg = settings.bind_replay_gain();
        assert_eq!(rg.mode, ReplayGainMode::Auto);
        assert_eq!(rg.preamp_db, -2.5);
        assert_eq!(rg.fallback_db, -7.0);
        assert!(!rg.prevent_clipping);
    }

    #[test]
    fn replay_gain_is_written_when_pending_flushes() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("rc");
        let mut settings = AppSettings::open(&file).unwrap();
        settings.bind_replay_gain();
        assert!(settings.set_replay_gain(ReplayGainSettings {
            mode: ReplayGainMode::Album,
            ..ReplayGainSettings::default()
        }));
        assert!(settings.replay_gain_pending());
        assert!(settings.has_pending_writes());
        assert_eq!(
            SettingsFile::read(&file)
                .unwrap()
                .get_string(&[keys::REPLAY_GAIN_GROUP], keys::MODE),
            None
        );

        assert!(settings.write_pending().unwrap());
        assert!(!settings.replay_gain_pending());
        assert!(!settings.has_pending_writes());
        assert_eq!(
            SettingsFile::read(&file)
                .unwrap()
                .get_string(&[keys::REPLAY_GAIN_GROUP], keys::MODE)
                .as_deref(),
            Some("album")
        );
        assert!(!settings.write_pending().unwrap());
    }

    #[test]
    fn replay_gain_ignores_bad_values() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("rc");
        let mut ini = SettingsFile::new();
        ini.set_string(&[keys::REPLAY_GAIN_GROUP], keys::MODE, "loud");
        ini.set_f64(&[keys::REPLAY_GAIN_GROUP], keys::PREAMP, 99.0);
        ini.set_f64(&[keys::REPLAY_GAIN_GROUP], keys::FALLBACK, -99.0);
        ini.write(&file).unwrap();

        let mut settings = AppSettings::open(&file).unwrap();
        let rg = settings.bind_replay_gain();
        assert_eq!(rg.mode, ReplayGainMode::Off);
        assert_eq!(rg.preamp_db, ReplayGainSettings::MAX_PREAMP_DB);
        assert_eq!(rg.fallback_db, ReplayGainSettings::MIN_FALLBACK_DB);
    }

    #[test]
    fn defaults() {
        let dir = TempDir::new().unwrap();
        let settings = AppSettings::open(dir.path().join("rc")).unwrap();
        assert!(!settings.side_panel_visible());
        assert!(settings.side_panel_module().is_empty());
        assert!(!settings.queue_clock_times());
        assert!(settings.notify_on_song_change());
        assert!(settings.notify_group_events());
    }

    #[test]
    fn remembers_the_side_panel_and_column_widths() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("rc");
        {
            let mut settings = AppSettings::open(&file).unwrap();
            let mut visible_changes = 0;
            if settings.set_side_panel_visible(true) {
                visible_changes += 1;
            }
            if settings.set_side_panel_visible(true) {
                visible_changes += 1;
            }
            let mut module_changes = 0;
            if settings.set_side_panel_module("nowplaying") {
                module_changes += 1;
            }
            assert!(settings.set_queue_clock_times(true));

            assert_eq!(settings.column_width("SidePanel"), 0);
            let mut width_changes = 0;
            for (name, width) in [
                ("SidePanel", 420),
                ("SidePanel", 420),
                ("Sidebar", 300),
                ("Sidebar", -5),
                ("", 100),
            ] {
                if settings.set_column_width(name, width) {
                    width_changes += 1;
                }
            }
            assert_eq!(settings.column_width("Sidebar"), 0);
            assert_eq!(width_changes, 3);
            assert_eq!(visible_changes, 1);
            assert_eq!(module_changes, 1);
        }
        let settings = AppSettings::open(&file).unwrap();
        assert!(settings.side_panel_visible());
        assert_eq!(settings.side_panel_module(), "nowplaying");
        assert!(settings.queue_clock_times());
        assert_eq!(settings.column_width("SidePanel"), 420);
        assert_eq!(settings.column_width("Sidebar"), 0);
    }

    #[test]
    fn the_sort_order_of_each_kind_of_list_is_stored_and_is_empty_by_default() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("rc");
        {
            let mut settings = AppSettings::open(&file).unwrap();
            assert!(settings.albums_sort().is_empty());
            assert!(settings.artists_sort().is_empty());
            assert!(settings.songs_sort().is_empty());
            assert!(settings.playlists_sort().is_empty());
            assert!(settings.history_sort().is_empty());

            assert!(settings.set_albums_sort(SortSpec::new("year", true)));
            assert!(!settings.set_albums_sort(SortSpec::new("year", true)));
            assert!(settings.set_artists_sort(SortSpec::new("plays", false)));
            assert!(settings.set_songs_sort(SortSpec::new("duration", true)));
            assert!(settings.set_playlists_sort(SortSpec::new("changed", true)));
            assert!(settings.set_history_sort(SortSpec::new("time", false)));
            assert!(!settings.set_history_sort(SortSpec::new("time", false)));

            assert_eq!(settings.songs_sort(), &SortSpec::new("duration", true));
            assert_eq!(settings.albums_sort(), &SortSpec::new("year", true));
        }
        let settings = AppSettings::open(&file).unwrap();
        assert_eq!(settings.albums_sort(), &SortSpec::new("year", true));
        assert_eq!(settings.artists_sort(), &SortSpec::new("plays", false));
        assert_eq!(settings.songs_sort(), &SortSpec::new("duration", true));
        assert_eq!(settings.playlists_sort(), &SortSpec::new("changed", true));
        assert_eq!(settings.history_sort(), &SortSpec::new("time", false));
        assert_eq!(
            settings.effective_sort(SortContext::Albums),
            SortSpec::new("year", true)
        );
        // A field that does not fit the context falls back to the context default.
        assert_eq!(
            settings.effective_sort(SortContext::ArtistAlbums),
            SortSpec::new("year", true)
        );
        assert_eq!(
            settings.effective_sort(SortContext::AlbumSongs),
            SortSpec::new("duration", true)
        );
        let mut bad_sort_settings = AppSettings::new();
        bad_sort_settings.set_albums_sort(SortSpec::new("order", true));
        assert_eq!(
            bad_sort_settings.effective_sort(SortContext::Albums),
            SortSpec::new("name", false)
        );
    }

    #[test]
    fn remembers_group_latency_offset_and_clamps_bad_values() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("rc");
        {
            let mut settings = AppSettings::open(&file).unwrap();
            assert_eq!(settings.bind_group().latency_offset_ms, 0);
            assert!(settings.set_group_latency_offset_ms(45));
            assert!(!settings.set_group_latency_offset_ms(45));
        }
        {
            let mut settings = AppSettings::open(&file).unwrap();
            assert_eq!(settings.bind_group().latency_offset_ms, 45);
        }
        let mut ini = SettingsFile::read(&file).unwrap();
        ini.set_i32(&[keys::GROUP_GROUP], keys::LATENCY_OFFSET, -9999);
        ini.write(&file).unwrap();
        let mut settings = AppSettings::open(&file).unwrap();
        assert_eq!(settings.bind_group().latency_offset_ms, -2000);
    }

    #[test]
    fn metadata_settings_roundtrip_toggle_reorder_and_reset() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("rc");
        {
            let mut settings = AppSettings::open(&file).unwrap();
            assert_eq!(
                settings.metadata().normalized_order(),
                MetadataProvider::ALL.to_vec()
            );
            assert!(settings.metadata().is_enabled(MetadataProvider::Subsonic));
            assert!(!settings.metadata().is_enabled(MetadataProvider::TheAudioDb));

            // Toggling is idempotent when unchanged.
            assert!(!settings.set_metadata_provider_enabled(MetadataProvider::Subsonic, true));
            assert!(settings.set_metadata_provider_enabled(MetadataProvider::TheAudioDb, true));
            assert!(settings.set_metadata_provider_enabled(MetadataProvider::ListenBrainz, false));

            // Moving out of bounds or to the same index returns false.
            assert!(!settings.move_metadata_provider(0, 0));
            assert!(!settings.move_metadata_provider(0, 99));
            assert!(!settings.move_metadata_provider(99, 0));

            // Move Wikipedia (index 2) to the top (index 0).
            assert!(settings.move_metadata_provider(2, 0));
            assert_eq!(
                settings.metadata().normalized_order(),
                vec![
                    MetadataProvider::Wikipedia,
                    MetadataProvider::Subsonic,
                    MetadataProvider::MusicBrainz,
                    MetadataProvider::ListenBrainz,
                    MetadataProvider::CoverArtArchive,
                    MetadataProvider::TheAudioDb,
                ]
            );
        }

        // Reload from disk and verify round-trip.
        {
            let mut settings = AppSettings::open(&file).unwrap();
            assert_eq!(
                settings.metadata().normalized_order(),
                vec![
                    MetadataProvider::Wikipedia,
                    MetadataProvider::Subsonic,
                    MetadataProvider::MusicBrainz,
                    MetadataProvider::ListenBrainz,
                    MetadataProvider::CoverArtArchive,
                    MetadataProvider::TheAudioDb,
                ]
            );
            assert!(settings.metadata().is_enabled(MetadataProvider::TheAudioDb));
            assert!(
                !settings
                    .metadata()
                    .is_enabled(MetadataProvider::ListenBrainz)
            );
            assert!(settings.metadata().theaudiodb_api_key.is_empty());

            // Reset returns to defaults and is idempotent.
            assert!(settings.reset_metadata());
            assert!(!settings.reset_metadata());
            assert_eq!(
                settings.metadata().normalized_order(),
                MetadataProvider::ALL.to_vec()
            );
            assert!(!settings.metadata().is_enabled(MetadataProvider::TheAudioDb));
            assert!(
                settings
                    .metadata()
                    .is_enabled(MetadataProvider::ListenBrainz)
            );
        }

        // Unknown and duplicate entries in INI are normalized gracefully.
        let mut ini = SettingsFile::read(&file).unwrap();
        ini.set_string_list(
            &[keys::METADATA_GROUP],
            keys::PROVIDER_ORDER,
            &[
                "unknown".to_owned(),
                "wikipedia".to_owned(),
                "wikipedia".to_owned(),
            ],
        );
        ini.set_string_list(&[keys::METADATA_GROUP], keys::ENABLED_PROVIDERS, &[]);
        ini.write(&file).unwrap();

        let settings = AppSettings::open(&file).unwrap();
        assert_eq!(
            settings.metadata().normalized_order()[0],
            MetadataProvider::Wikipedia
        );
        assert_eq!(
            settings.metadata().normalized_order().len(),
            MetadataProvider::ALL.len()
        );
        assert!(settings.metadata().enabled_providers.is_empty());
    }

    #[test]
    fn sync_preserves_external_sections_written_after_open() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("flutterplayrc");

        let mut settings = AppSettings::open(&file).unwrap();
        settings.set_side_panel_visible(false);

        let mut external = SettingsFile::read(&file).unwrap();
        external.set_bool(&["Discord"], "enabled", true);
        external.set_string(&["Visualiser"], "style", "bars");
        external.set_string(&["Shortcuts"], "playPause", "Space");
        external.write(&file).unwrap();

        settings.set_dynamic_theme(true);

        let reread = SettingsFile::read(&file).unwrap();
        assert_eq!(reread.get_bool(&["Discord"], "enabled"), Some(true));
        assert_eq!(
            reread.get_string(&["Visualiser"], "style").as_deref(),
            Some("bars")
        );
        assert_eq!(
            reread.get_string(&["Shortcuts"], "playPause").as_deref(),
            Some("Space")
        );
        assert_eq!(
            reread.get_bool(&[keys::GENERAL_GROUP], keys::DYNAMIC_THEME),
            Some(true)
        );
    }

    #[test]
    fn http_api_settings_load_save_clamp_generate_and_reset() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("flutterplayrc");

        {
            let mut settings = AppSettings::open(&file).unwrap();
            assert!(!settings.http_api_enabled());
            assert!(!settings.http_api_lan());
            assert_eq!(settings.http_api_port(), DEFAULT_HTTP_API_PORT);
            assert!(settings.http_api_cors_enabled());
            assert!(settings.http_api_token().is_empty());

            // Enabling with an empty token auto-generates a 32-char lowercase hex token.
            assert!(settings.set_http_api_enabled(true));
            assert!(!settings.set_http_api_enabled(true));
            let first_token = settings.http_api_token().to_owned();
            assert_eq!(first_token.len(), 32);
            assert!(
                first_token
                    .chars()
                    .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
            );

            // Regenerating produces a valid 32-char lowercase hex token.
            assert!(settings.generate_http_api_token());
            let second_token = settings.http_api_token().to_owned();
            assert_eq!(second_token.len(), 32);
            assert_ne!(first_token, second_token);

            // Port clamping.
            assert!(settings.set_http_api_port(80));
            assert_eq!(settings.http_api_port(), MIN_HTTP_API_PORT);
            assert!(!settings.set_http_api_port(500));
            assert!(settings.set_http_api_port(99999));
            assert_eq!(settings.http_api_port(), MAX_HTTP_API_PORT);
            assert!(settings.set_http_api_port(9000));
            assert_eq!(settings.http_api_port(), 9000);

            assert!(settings.set_http_api_lan(true));
            assert!(settings.set_http_api_cors_enabled(false));
            assert!(settings.set_http_api_token("custom-token"));
        }

        // Reload from disk and verify round-trip.
        {
            let mut settings = AppSettings::open(&file).unwrap();
            assert!(settings.http_api_enabled());
            assert!(settings.http_api_lan());
            assert_eq!(settings.http_api_port(), 9000);
            assert!(!settings.http_api_cors_enabled());
            assert_eq!(settings.http_api_token(), "custom-token");

            let changes = settings.reset_http_api();
            assert!(changes.http_api_enabled);
            assert!(changes.http_api_lan);
            assert!(changes.http_api_port);
            assert!(changes.http_api_cors_enabled);
            assert!(changes.http_api_token);

            assert!(!settings.http_api_enabled());
            assert!(!settings.http_api_lan());
            assert_eq!(settings.http_api_port(), DEFAULT_HTTP_API_PORT);
            assert!(settings.http_api_cors_enabled());
            assert!(settings.http_api_token().is_empty());

            // Second reset is a no-op.
            let second = settings.reset_http_api();
            assert_eq!(second, ResetChanges::default());
        }

        // Out-of-range port in INI is clamped on load.
        let mut ini = SettingsFile::read(&file).unwrap();
        ini.set_i32(&[keys::HTTP_API_GROUP], keys::HTTP_API_PORT, 42);
        ini.write(&file).unwrap();
        let settings = AppSettings::open(&file).unwrap();
        assert_eq!(settings.http_api_port(), MIN_HTTP_API_PORT);
    }
}
