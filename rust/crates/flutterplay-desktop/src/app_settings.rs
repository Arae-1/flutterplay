//! `AppSettings`, the persistent settings of the application, as QML sees them.
//!
//! This module is the Rust port of the C++ class `AppSettings` (`src/ui/glue/appsettings.h`).
//! The rules live in `flutterplay_desktop_logic::app_settings::AppSettings` over `SettingsFile`.
//!
//! NAMES. The C++ class `AppSettings` stays in the program until the cutover ends, so this class
//! uses the namespace `Flutterplay::Rust`. QML sees it as the singleton `AppSettings`.

use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use cxx_qt::{CxxQtThread, CxxQtType, Threading};
use cxx_qt_lib::{QList, QPoint, QString};
use flutterplay_core::{
    Command, EqSettings, MetadataConfig, MetadataProvider, OfflineKind, ReplayGainSettings,
    StoredOfflineSettings, StreamQuality, Update,
};
use flutterplay_desktop_logic::app_settings::{
    AUDIO_WRITE_DELAY_MS, AppSettings as LogicAppSettings, DEFAULT_QUEUE_WRITE_INTERVAL, Point,
};
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_desktop_logic::replay_gain::mode_number;
use flutterplay_offline::OfflineSettings;
use flutterplay_platform::Paths;
use flutterplay_platform_linux::XdgPaths;
use flutterplay_queue::{RepeatMode, ShuffleStyle};
use flutterplay_store::{SortList, SortSpec as StoreSortSpec};

use crate::equalizer::Equalizer as RustEqualizer;
use crate::lyrics::LyricsController as RustLyricsController;
use crate::playback::Playback as RustPlayback;
use crate::qt_support::dispatcher::subscribe;
use crate::replay_gain::ReplayGain as RustReplayGain;
use crate::runtime;
use crate::scrobbler::Scrobbler as RustScrobbler;
use crate::sort_spec::SortSpec;

#[cxx_qt::bridge]
pub(crate) mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qpoint.h");
        type QPoint = cxx_qt_lib::QPoint;
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/core/qlist/qlist_QString.h");
        type QList_QString = cxx_qt_lib::QList<cxx_qt_lib::QString>;
    }

    // The C++ value type sortSpec (src/ui/shim/sortspec.h).
    #[namespace = "Flutterplay"]
    unsafe extern "C++" {
        include!("ui/shim/sortspec.h");
        type SortSpec = super::SortSpec;
    }

    // The sibling Rust QObjects that AppSettings updates when settings load or reset.
    unsafe extern "C++" {
        include!("flutterplay_desktop/src/playback.cxxqt.h");
        #[namespace = "Flutterplay::Rust"]
        type Playback;
        include!("flutterplay_desktop/src/lyrics.cxxqt.h");
        #[namespace = "Flutterplay::Rust"]
        type LyricsController;
        include!("flutterplay_desktop/src/scrobbler.cxxqt.h");
        #[namespace = "Flutterplay::Rust"]
        type Scrobbler;
        include!("flutterplay_desktop/src/equalizer.cxxqt.h");
        #[namespace = "Flutterplay::Rust"]
        type Equalizer;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(bool, side_panel_visible, READ = side_panel_visible_value, WRITE = set_side_panel_visible, NOTIFY = side_panel_visible_changed)]
        #[qproperty(QString, side_panel_module, READ = side_panel_module_value, WRITE = set_side_panel_module, NOTIFY = side_panel_module_changed)]
        #[qproperty(bool, queue_clock_times, READ = queue_clock_times_value, WRITE = set_queue_clock_times, NOTIFY = queue_clock_times_changed)]
        #[qproperty(bool, close_to_tray, READ = close_to_tray_value, WRITE = set_close_to_tray, NOTIFY = close_to_tray_changed)]
        #[qproperty(bool, artist_images, READ = artist_images_value, WRITE = set_artist_images, NOTIFY = artist_images_changed)]
        #[qproperty(bool, artist_info, READ = artist_info_value, WRITE = set_artist_info, NOTIFY = artist_info_changed)]
        #[qproperty(bool, dynamic_theme, READ = dynamic_theme_value, WRITE = set_dynamic_theme, NOTIFY = dynamic_theme_changed)]
        #[qproperty(bool, notify_on_song_change, READ = notify_on_song_change_value, WRITE = set_notify_on_song_change, NOTIFY = notify_on_song_change_changed)]
        #[qproperty(bool, notify_group_events, READ = notify_group_events_value, WRITE = set_notify_group_events, NOTIFY = notify_group_events_changed)]
        #[qproperty(SortSpec, albums_sort, READ, WRITE = set_albums_sort, NOTIFY = albums_sort_changed)]
        #[qproperty(SortSpec, artists_sort, READ, WRITE = set_artists_sort, NOTIFY = artists_sort_changed)]
        #[qproperty(SortSpec, songs_sort, READ, WRITE = set_songs_sort, NOTIFY = songs_sort_changed)]
        #[qproperty(SortSpec, playlists_sort, READ, WRITE = set_playlists_sort, NOTIFY = playlists_sort_changed)]
        #[qproperty(SortSpec, history_sort, READ, WRITE = set_history_sort, NOTIFY = history_sort_changed)]
        #[qproperty(bool, mini_player_open, READ = mini_player_open_value, WRITE = set_mini_player_open, NOTIFY = mini_player_open_changed)]
        #[qproperty(bool, mini_player_keep_on_top, READ = mini_player_keep_on_top_value, WRITE = set_mini_player_keep_on_top, NOTIFY = mini_player_keep_on_top_changed)]
        #[qproperty(i32, mini_player_width, READ = mini_player_width_value, WRITE = set_mini_player_width, NOTIFY = mini_player_width_changed)]
        #[qproperty(QPoint, mini_player_position, READ = mini_player_position_value, WRITE = set_mini_player_position, NOTIFY = mini_player_position_changed)]
        #[qproperty(bool, mini_player_has_position, READ = mini_player_has_position_value, NOTIFY = mini_player_position_changed)]
        #[qproperty(QList_QString, metadata_providers, READ = metadata_providers_value, NOTIFY = metadata_settings_changed)]
        #[qproperty(bool, has_the_audio_db_api_key, READ = has_the_audio_db_api_key_value, NOTIFY = metadata_settings_changed)]
        #[qproperty(i32, metadata_cache_revision, READ = metadata_cache_revision_value, NOTIFY = metadata_cache_cleared)]
        #[qproperty(bool, http_api_enabled, READ = http_api_enabled_value, WRITE = set_http_api_enabled, NOTIFY = http_api_enabled_changed)]
        #[qproperty(bool, http_api_lan, READ = http_api_lan_value, WRITE = set_http_api_lan, NOTIFY = http_api_lan_changed)]
        #[qproperty(i32, http_api_port, READ = http_api_port_value, WRITE = set_http_api_port, NOTIFY = http_api_port_changed)]
        #[qproperty(bool, http_api_cors_enabled, READ = http_api_cors_enabled_value, WRITE = set_http_api_cors_enabled, NOTIFY = http_api_cors_enabled_changed)]
        #[qproperty(QString, http_api_token, READ = http_api_token_value, WRITE = set_http_api_token, NOTIFY = http_api_token_changed)]
        type AppSettings = super::AppSettingsRust;

        #[qsignal]
        fn side_panel_visible_changed(self: Pin<&mut AppSettings>);
        #[qsignal]
        fn side_panel_module_changed(self: Pin<&mut AppSettings>);
        #[qsignal]
        fn column_width_changed(self: Pin<&mut AppSettings>, name: &QString);
        #[qsignal]
        fn close_to_tray_changed(self: Pin<&mut AppSettings>);
        #[qsignal]
        fn artist_images_changed(self: Pin<&mut AppSettings>);
        #[qsignal]
        fn artist_info_changed(self: Pin<&mut AppSettings>);
        #[qsignal]
        fn dynamic_theme_changed(self: Pin<&mut AppSettings>);
        #[qsignal]
        fn notify_on_song_change_changed(self: Pin<&mut AppSettings>);
        #[qsignal]
        fn queue_clock_times_changed(self: Pin<&mut AppSettings>);
        #[qsignal]
        fn notify_group_events_changed(self: Pin<&mut AppSettings>);
        #[qsignal]
        fn albums_sort_changed(self: Pin<&mut AppSettings>);
        #[qsignal]
        fn artists_sort_changed(self: Pin<&mut AppSettings>);
        #[qsignal]
        fn songs_sort_changed(self: Pin<&mut AppSettings>);
        #[qsignal]
        fn playlists_sort_changed(self: Pin<&mut AppSettings>);
        #[qsignal]
        fn history_sort_changed(self: Pin<&mut AppSettings>);
        #[qsignal]
        fn mini_player_open_changed(self: Pin<&mut AppSettings>);
        #[qsignal]
        fn mini_player_keep_on_top_changed(self: Pin<&mut AppSettings>);
        #[qsignal]
        fn mini_player_width_changed(self: Pin<&mut AppSettings>);
        #[qsignal]
        fn mini_player_position_changed(self: Pin<&mut AppSettings>);
        #[qsignal]
        fn offline_settings_changed(self: Pin<&mut AppSettings>);
        #[qsignal]
        fn metadata_settings_changed(self: Pin<&mut AppSettings>);
        #[qsignal]
        fn metadata_cache_cleared(self: Pin<&mut AppSettings>);
        #[qsignal]
        fn http_api_enabled_changed(self: Pin<&mut AppSettings>);
        #[qsignal]
        fn http_api_lan_changed(self: Pin<&mut AppSettings>);
        #[qsignal]
        fn http_api_port_changed(self: Pin<&mut AppSettings>);
        #[qsignal]
        fn http_api_cors_enabled_changed(self: Pin<&mut AppSettings>);
        #[qsignal]
        fn http_api_token_changed(self: Pin<&mut AppSettings>);

        fn side_panel_visible_value(self: &AppSettings) -> bool;
        fn set_side_panel_visible(self: Pin<&mut AppSettings>, visible: bool);
        fn side_panel_module_value(self: &AppSettings) -> QString;
        fn set_side_panel_module(self: Pin<&mut AppSettings>, id: &QString);
        fn queue_clock_times_value(self: &AppSettings) -> bool;
        fn set_queue_clock_times(self: Pin<&mut AppSettings>, enabled: bool);
        fn close_to_tray_value(self: &AppSettings) -> bool;
        fn set_close_to_tray(self: Pin<&mut AppSettings>, enabled: bool);
        fn artist_images_value(self: &AppSettings) -> bool;
        fn set_artist_images(self: Pin<&mut AppSettings>, enabled: bool);
        fn artist_info_value(self: &AppSettings) -> bool;
        fn set_artist_info(self: Pin<&mut AppSettings>, enabled: bool);
        fn dynamic_theme_value(self: &AppSettings) -> bool;
        fn set_dynamic_theme(self: Pin<&mut AppSettings>, enabled: bool);
        fn notify_on_song_change_value(self: &AppSettings) -> bool;
        fn set_notify_on_song_change(self: Pin<&mut AppSettings>, enabled: bool);
        fn notify_group_events_value(self: &AppSettings) -> bool;
        fn set_notify_group_events(self: Pin<&mut AppSettings>, enabled: bool);
        fn set_albums_sort(self: Pin<&mut AppSettings>, sort: &SortSpec);
        fn set_artists_sort(self: Pin<&mut AppSettings>, sort: &SortSpec);
        fn set_songs_sort(self: Pin<&mut AppSettings>, sort: &SortSpec);
        fn set_playlists_sort(self: Pin<&mut AppSettings>, sort: &SortSpec);
        fn set_history_sort(self: Pin<&mut AppSettings>, sort: &SortSpec);
        fn mini_player_open_value(self: &AppSettings) -> bool;
        fn set_mini_player_open(self: Pin<&mut AppSettings>, open: bool);
        fn mini_player_keep_on_top_value(self: &AppSettings) -> bool;
        fn set_mini_player_keep_on_top(self: Pin<&mut AppSettings>, enabled: bool);
        fn mini_player_width_value(self: &AppSettings) -> i32;
        fn set_mini_player_width(self: Pin<&mut AppSettings>, width: i32);
        fn mini_player_position_value(self: &AppSettings) -> QPoint;
        fn set_mini_player_position(self: Pin<&mut AppSettings>, position: &QPoint);
        fn mini_player_has_position_value(self: &AppSettings) -> bool;
        fn metadata_providers_value(self: &AppSettings) -> QList_QString;
        fn has_the_audio_db_api_key_value(self: &AppSettings) -> bool;
        fn metadata_cache_revision_value(self: &AppSettings) -> i32;
        fn http_api_enabled_value(self: &AppSettings) -> bool;
        fn set_http_api_enabled(self: Pin<&mut AppSettings>, enabled: bool);
        fn http_api_lan_value(self: &AppSettings) -> bool;
        fn set_http_api_lan(self: Pin<&mut AppSettings>, lan: bool);
        fn http_api_port_value(self: &AppSettings) -> i32;
        fn set_http_api_port(self: Pin<&mut AppSettings>, port: i32);
        fn http_api_cors_enabled_value(self: &AppSettings) -> bool;
        fn set_http_api_cors_enabled(self: Pin<&mut AppSettings>, enabled: bool);
        fn http_api_token_value(self: &AppSettings) -> QString;
        fn set_http_api_token(self: Pin<&mut AppSettings>, token: &QString);

        /// Generate a new bearer token for the local HTTP API.
        #[qinvokable]
        fn regenerate_http_api_token(self: Pin<&mut AppSettings>);
        /// Set the options of the HTTP API page back to their default values.
        #[qinvokable]
        fn reset_http_api(self: Pin<&mut AppSettings>);

        /// Return the saved width of a column in logical pixels, or 0 for the default width.
        #[qinvokable]
        fn column_width(self: &AppSettings, name: &QString) -> i32;
        /// Store the width of a column. A width of 0 or less deletes the saved entry.
        #[qinvokable]
        fn set_column_width(self: Pin<&mut AppSettings>, name: &QString, width: i32);
        /// Return true when the metadata provider with `id` is enabled.
        #[qinvokable]
        fn is_metadata_provider_enabled(self: &AppSettings, id: &QString) -> bool;
        /// Enable or disable the metadata provider with `id`.
        #[qinvokable]
        fn set_metadata_provider_enabled(self: Pin<&mut AppSettings>, id: &QString, enabled: bool);
        /// Move a metadata provider from `from_index` to `to_index` in priority order.
        #[qinvokable]
        fn move_metadata_provider(self: Pin<&mut AppSettings>, from_index: i32, to_index: i32);
        /// Store or clear the optional TheAudioDB API key in the desktop secret store.
        #[qinvokable]
        fn set_the_audio_db_api_key(self: Pin<&mut AppSettings>, key: &QString);
        /// Clear cached artist metadata so open views re-fetch with current provider settings.
        #[qinvokable]
        fn clear_metadata_cache(self: Pin<&mut AppSettings>);
        /// Set the options of the General page back to their default values.
        #[qinvokable]
        fn reset_general(self: Pin<&mut AppSettings>);
        /// Set the options of the Playback page back to their default values.
        #[qinvokable]
        fn reset_playback(self: Pin<&mut AppSettings>);
        /// Set the options of the Audio page back to their default values.
        #[qinvokable]
        fn reset_audio(self: Pin<&mut AppSettings>);
        /// Set the metadata provider order and enabled flags back to their default values.
        #[qinvokable]
        fn reset_metadata(self: Pin<&mut AppSettings>);

        /// Set the settings file path before `load`.
        fn set_config_path(self: Pin<&mut AppSettings>, path: &QString);
        /// Read settings from the configured file path.
        fn load(self: Pin<&mut AppSettings>);
        /// Send stored settings to `Core` and subscribe to core updates.
        fn bind_core(self: Pin<&mut AppSettings>);
        /// Bind the `Playback` object so startup values and resets update it.
        ///
        /// # Safety
        /// `playback` must be null or point at a live `Playback` object until `unbindPlayback` runs.
        unsafe fn bind_playback(self: Pin<&mut AppSettings>, playback: *mut Playback);
        /// Clear the bound `Playback` pointer.
        fn unbind_playback(self: Pin<&mut AppSettings>);
        /// Bind the `LyricsController` object so startup values and resets update it.
        ///
        /// # Safety
        /// `lyrics` must be null or point at a live `LyricsController` object until `unbindLyrics` runs.
        unsafe fn bind_lyrics(self: Pin<&mut AppSettings>, lyrics: *mut LyricsController);
        /// Clear the bound `LyricsController` pointer.
        fn unbind_lyrics(self: Pin<&mut AppSettings>);
        /// Bind the `Scrobbler` object so resets update it at once, as the C++ reset does.
        ///
        /// # Safety
        /// `scrobbler` must be null or point at a live `Scrobbler` object until `unbindScrobbler` runs.
        unsafe fn bind_scrobbler(self: Pin<&mut AppSettings>, scrobbler: *mut Scrobbler);
        /// Clear the bound `Scrobbler` pointer.
        fn unbind_scrobbler(self: Pin<&mut AppSettings>);
        /// Read user presets from `equalizer` and schedule a debounced file write.
        ///
        /// # Safety
        /// `equalizer` must be null or point at a live `Equalizer` object.
        unsafe fn sync_equalizer_presets(self: Pin<&mut AppSettings>, equalizer: *mut Equalizer);
        /// Write pending debounced audio settings at once.
        fn flush(self: Pin<&mut AppSettings>);
        /// Stop the debounce timer and flush pending writes before quit.
        fn shutdown(self: Pin<&mut AppSettings>);
        fn has_pending_writes(self: &AppSettings) -> bool;

        fn offline_storage_directory(self: &AppSettings) -> QString;
        fn offline_quality_key(self: &AppSettings) -> QString;
        fn offline_storage_chosen(self: &AppSettings) -> bool;
        fn set_offline_settings(
            self: Pin<&mut AppSettings>,
            storage_directory: &QString,
            quality_key: &QString,
            storage_chosen: bool,
        );
        fn manual_offline(self: &AppSettings) -> bool;
        fn set_manual_offline(self: Pin<&mut AppSettings>, manual: bool);
        fn lookup_on_lrclib(self: &AppSettings) -> bool;
        fn set_lookup_on_lrclib(self: Pin<&mut AppSettings>, enabled: bool);
        fn restore_queue(self: &AppSettings) -> bool;
        fn set_restore_queue(self: Pin<&mut AppSettings>, restore: bool);
        fn queue_write_interval(self: &AppSettings) -> i32;
        fn set_queue_write_interval(self: Pin<&mut AppSettings>, seconds: i32);
        fn max_stream_bit_rate(self: &AppSettings) -> i32;
        fn set_max_stream_bit_rate(self: Pin<&mut AppSettings>, kbps: i32);
        fn crossfade_seconds(self: &AppSettings) -> i32;
        fn set_crossfade_seconds(self: Pin<&mut AppSettings>, seconds: i32);
        fn scrobble_enabled(self: &AppSettings) -> bool;
        fn scrobble_private_mode(self: &AppSettings) -> bool;
        fn group_latency_offset_ms(self: &AppSettings) -> i32;
        fn replay_gain_mode(self: &AppSettings) -> i32;
        fn replay_gain_preamp_db(self: &AppSettings) -> f64;
        fn replay_gain_fallback_db(self: &AppSettings) -> f64;
        fn replay_gain_prevent_clipping(self: &AppSettings) -> bool;
        fn equalizer_enabled(self: &AppSettings) -> bool;
        fn equalizer_auto_headroom(self: &AppSettings) -> bool;
        fn equalizer_preamp_db(self: &AppSettings) -> f64;
        fn equalizer_gain_db(self: &AppSettings, band: i32) -> f64;
        fn equalizer_user_preset_count(self: &AppSettings) -> i32;
        fn equalizer_user_preset_name(self: &AppSettings, index: i32) -> QString;
        fn equalizer_user_preset_preamp_db(self: &AppSettings, index: i32) -> f64;
        fn equalizer_user_preset_gain_db(self: &AppSettings, index: i32, band: i32) -> f64;
    }

    impl cxx_qt::Threading for AppSettings {}
}

pub use ffi::AppSettings;

/// The shared state of the audio write debounce timer.
#[derive(Default)]
struct DebounceState {
    deadline: Option<Instant>,
    stop: bool,
}

/// Secret store key for the optional TheAudioDB API key.
const THEAUDIODB_SECRET_KEY: &str = "metadata/theaudiodb-api-key";

/// The state of the `AppSettings` Qt object.
pub struct AppSettingsRust {
    logic: LogicAppSettings,
    albums_sort: SortSpec,
    artists_sort: SortSpec,
    songs_sort: SortSpec,
    playlists_sort: SortSpec,
    history_sort: SortSpec,
    theaudiodb_api_key: String,
    theaudiodb_key_generation: u64,
    metadata_cache_revision: i32,
    config_path: Option<PathBuf>,
    registration: Option<Registration>,
    pending_startup: bool,
    awaiting_player: bool,
    awaiting_equalizer: bool,
    awaiting_replay_gain: bool,
    awaiting_scrobble: bool,
    awaiting_manual_offline: bool,
    awaiting_group_latency: bool,
    playback: *mut ffi::Playback,
    lyrics: *mut ffi::LyricsController,
    scrobbler: *mut ffi::Scrobbler,
    debounce: Option<Arc<(Mutex<DebounceState>, Condvar)>>,
}

impl Default for AppSettingsRust {
    fn default() -> Self {
        let config_path = XdgPaths::from_env("flutterplay")
            .ok()
            .map(|paths| PathBuf::from(paths.config_dir()).join("flutterplayrc"));
        Self {
            logic: LogicAppSettings::new(),
            albums_sort: SortSpec::default(),
            artists_sort: SortSpec::default(),
            songs_sort: SortSpec::default(),
            playlists_sort: SortSpec::default(),
            history_sort: SortSpec::default(),
            theaudiodb_api_key: String::new(),
            theaudiodb_key_generation: 0,
            metadata_cache_revision: 0,
            config_path,
            registration: None,
            pending_startup: false,
            awaiting_player: false,
            awaiting_equalizer: false,
            awaiting_replay_gain: false,
            awaiting_scrobble: false,
            awaiting_manual_offline: false,
            awaiting_group_latency: false,
            playback: std::ptr::null_mut(),
            lyrics: std::ptr::null_mut(),
            scrobbler: std::ptr::null_mut(),
            debounce: None,
        }
    }
}

impl Drop for AppSettingsRust {
    fn drop(&mut self) {
        if let Some(debounce) = &self.debounce {
            let mut guard = debounce
                .0
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.deadline = None;
            guard.stop = true;
            debounce.1.notify_one();
        }
        let _ = self.logic.write_pending();
    }
}

/// The updates of the core that `AppSettings` observes.
enum Feed {
    Session,
    Player {
        volume: i32,
        speed: f64,
        pitch_correction: bool,
        speed_locked: bool,
        shuffle: bool,
        repeat: RepeatMode,
        shuffle_style: ShuffleStyle,
        auto_continue: bool,
        repeat_count: i32,
        crossfade_seconds: i32,
    },
    Equalizer(EqSettings),
    ReplayGain(ReplayGainSettings),
    Scrobble {
        enabled: bool,
        private_mode: bool,
    },
    OfflineSettings(StoredOfflineSettings),
    Offline(bool),
    Group(i32),
}

struct Feeds(Vec<Feed>);

impl Delta for Feeds {
    fn merge(&mut self, newer: Self) {
        for feed in newer.0 {
            // Keep only the latest state of each update kind when a burst arrives.
            let replaced = self.0.iter_mut().any(|existing| match (existing, &feed) {
                (Feed::Session, Feed::Session) => true,
                (dst @ Feed::Player { .. }, Feed::Player { .. }) => {
                    *dst = Feed::Player {
                        volume: match &feed {
                            Feed::Player { volume, .. } => *volume,
                            _ => unreachable!(),
                        },
                        speed: match &feed {
                            Feed::Player { speed, .. } => *speed,
                            _ => unreachable!(),
                        },
                        pitch_correction: match &feed {
                            Feed::Player {
                                pitch_correction, ..
                            } => *pitch_correction,
                            _ => unreachable!(),
                        },
                        speed_locked: match &feed {
                            Feed::Player { speed_locked, .. } => *speed_locked,
                            _ => unreachable!(),
                        },
                        shuffle: match &feed {
                            Feed::Player { shuffle, .. } => *shuffle,
                            _ => unreachable!(),
                        },
                        repeat: match &feed {
                            Feed::Player { repeat, .. } => *repeat,
                            _ => unreachable!(),
                        },
                        shuffle_style: match &feed {
                            Feed::Player { shuffle_style, .. } => *shuffle_style,
                            _ => unreachable!(),
                        },
                        auto_continue: match &feed {
                            Feed::Player { auto_continue, .. } => *auto_continue,
                            _ => unreachable!(),
                        },
                        repeat_count: match &feed {
                            Feed::Player { repeat_count, .. } => *repeat_count,
                            _ => unreachable!(),
                        },
                        crossfade_seconds: match &feed {
                            Feed::Player {
                                crossfade_seconds, ..
                            } => *crossfade_seconds,
                            _ => unreachable!(),
                        },
                    };
                    true
                }
                (Feed::Equalizer(dst), Feed::Equalizer(src)) => {
                    *dst = *src;
                    true
                }
                (Feed::ReplayGain(dst), Feed::ReplayGain(src)) => {
                    *dst = *src;
                    true
                }
                (
                    Feed::Scrobble {
                        enabled: dst_en,
                        private_mode: dst_pm,
                    },
                    Feed::Scrobble {
                        enabled,
                        private_mode,
                    },
                ) => {
                    *dst_en = *enabled;
                    *dst_pm = *private_mode;
                    true
                }
                (Feed::OfflineSettings(dst), Feed::OfflineSettings(src)) => {
                    *dst = src.clone();
                    true
                }
                (Feed::Offline(dst), Feed::Offline(src)) => {
                    *dst = *src;
                    true
                }
                (Feed::Group(dst), Feed::Group(src)) => {
                    *dst = *src;
                    true
                }
                _ => false,
            });
            if !replaced {
                self.0.push(feed);
            }
        }
    }
}

fn feed_of(update: &Update) -> Option<Feeds> {
    let feed = match update {
        Update::Session(_) => Feed::Session,
        Update::Player(state) => Feed::Player {
            volume: state.volume,
            speed: state.speed,
            pitch_correction: state.pitch_correction,
            speed_locked: state.speed_locked,
            shuffle: state.shuffle,
            repeat: state.repeat,
            shuffle_style: state.shuffle_style,
            auto_continue: state.auto_continue,
            repeat_count: state.repeat_count,
            crossfade_seconds: state.crossfade_seconds,
        },
        Update::Equalizer(state) => Feed::Equalizer(state.settings),
        Update::ReplayGain(settings) => Feed::ReplayGain(*settings),
        Update::Scrobble(state) => Feed::Scrobble {
            enabled: state.enabled,
            private_mode: state.private_mode,
        },
        Update::OfflineSettings(settings) => Feed::OfflineSettings(settings.clone()),
        Update::Offline(state) => Feed::Offline(state.kind == OfflineKind::Manual),
        Update::Group(state) => Feed::Group(state.latency_offset_ms),
        _ => return None,
    };
    Some(Feeds(vec![feed]))
}

fn to_qt_sort(spec: &StoreSortSpec) -> SortSpec {
    SortSpec {
        field: QString::from(spec.field.as_str()),
        descending: spec.descending,
    }
}

fn send(command: Command) {
    if let Some(core) = runtime::core() {
        core.send(command);
    }
}

fn spawn_debounce_worker(thread: CxxQtThread<AppSettings>) -> Arc<(Mutex<DebounceState>, Condvar)> {
    let shared = Arc::new((Mutex::new(DebounceState::default()), Condvar::new()));
    let worker_shared = Arc::clone(&shared);
    std::thread::spawn(move || {
        loop {
            let mut guard = worker_shared
                .0
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if guard.stop {
                break;
            }
            match guard.deadline {
                None => {
                    guard = worker_shared
                        .1
                        .wait(guard)
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                }
                Some(deadline) => {
                    let now = Instant::now();
                    if now >= deadline {
                        guard.deadline = None;
                        drop(guard);
                        if thread.queue(|object| object.flush()).is_err() {
                            break;
                        }
                    } else {
                        let (next_guard, _) = worker_shared
                            .1
                            .wait_timeout(guard, deadline - now)
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        guard = next_guard;
                    }
                }
            }
        }
    });
    shared
}

impl AppSettings {
    fn side_panel_visible_value(&self) -> bool {
        self.rust().logic.side_panel_visible()
    }

    fn set_side_panel_visible(mut self: Pin<&mut Self>, visible: bool) {
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_side_panel_visible(visible)
        {
            self.side_panel_visible_changed();
        }
    }

    fn side_panel_module_value(&self) -> QString {
        QString::from(self.rust().logic.side_panel_module())
    }

    fn set_side_panel_module(mut self: Pin<&mut Self>, id: &QString) {
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_side_panel_module(&id.to_string())
        {
            self.side_panel_module_changed();
        }
    }

    fn queue_clock_times_value(&self) -> bool {
        self.rust().logic.queue_clock_times()
    }

    fn set_queue_clock_times(mut self: Pin<&mut Self>, enabled: bool) {
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_queue_clock_times(enabled)
        {
            self.queue_clock_times_changed();
        }
    }

    fn close_to_tray_value(&self) -> bool {
        self.rust().logic.close_to_tray()
    }

    fn set_close_to_tray(mut self: Pin<&mut Self>, enabled: bool) {
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_close_to_tray(enabled)
        {
            self.close_to_tray_changed();
        }
    }

    fn artist_images_value(&self) -> bool {
        self.rust().logic.artist_images()
    }

    fn set_artist_images(mut self: Pin<&mut Self>, enabled: bool) {
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_artist_images(enabled)
        {
            self.artist_images_changed();
        }
    }

    fn artist_info_value(&self) -> bool {
        self.rust().logic.artist_info()
    }

    fn set_artist_info(mut self: Pin<&mut Self>, enabled: bool) {
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_artist_info(enabled)
        {
            self.artist_info_changed();
        }
    }

    fn dynamic_theme_value(&self) -> bool {
        self.rust().logic.dynamic_theme()
    }

    fn set_dynamic_theme(mut self: Pin<&mut Self>, enabled: bool) {
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_dynamic_theme(enabled)
        {
            self.dynamic_theme_changed();
        }
    }

    fn notify_on_song_change_value(&self) -> bool {
        self.rust().logic.notify_on_song_change()
    }

    fn set_notify_on_song_change(mut self: Pin<&mut Self>, enabled: bool) {
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_notify_on_song_change(enabled)
        {
            self.notify_on_song_change_changed();
        }
    }

    fn notify_group_events_value(&self) -> bool {
        self.rust().logic.notify_group_events()
    }

    fn set_notify_group_events(mut self: Pin<&mut Self>, enabled: bool) {
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_notify_group_events(enabled)
        {
            self.notify_group_events_changed();
        }
    }

    fn set_albums_sort(mut self: Pin<&mut Self>, sort: &SortSpec) {
        let changed = {
            let state = self.as_mut().rust_mut().get_mut();
            let changed = state.logic.set_albums_sort(sort.to_store());
            if changed {
                state.albums_sort = to_qt_sort(state.logic.albums_sort());
            }
            changed
        };
        if changed {
            self.albums_sort_changed();
        }
    }

    fn set_artists_sort(mut self: Pin<&mut Self>, sort: &SortSpec) {
        let changed = {
            let state = self.as_mut().rust_mut().get_mut();
            let changed = state.logic.set_artists_sort(sort.to_store());
            if changed {
                state.artists_sort = to_qt_sort(state.logic.artists_sort());
            }
            changed
        };
        if changed {
            self.artists_sort_changed();
        }
    }

    fn set_songs_sort(mut self: Pin<&mut Self>, sort: &SortSpec) {
        let changed = {
            let state = self.as_mut().rust_mut().get_mut();
            let changed = state.logic.set_songs_sort(sort.to_store());
            if changed {
                state.songs_sort = to_qt_sort(state.logic.songs_sort());
            }
            changed
        };
        if changed {
            self.songs_sort_changed();
        }
    }

    fn set_playlists_sort(mut self: Pin<&mut Self>, sort: &SortSpec) {
        let changed = {
            let state = self.as_mut().rust_mut().get_mut();
            let changed = state.logic.set_playlists_sort(sort.to_store());
            if changed {
                state.playlists_sort = to_qt_sort(state.logic.playlists_sort());
            }
            changed
        };
        if changed {
            self.playlists_sort_changed();
        }
    }

    fn set_history_sort(mut self: Pin<&mut Self>, sort: &SortSpec) {
        let changed = {
            let state = self.as_mut().rust_mut().get_mut();
            let changed = state.logic.set_history_sort(sort.to_store());
            if changed {
                state.history_sort = to_qt_sort(state.logic.history_sort());
            }
            changed
        };
        if changed {
            self.history_sort_changed();
        }
    }

    fn mini_player_open_value(&self) -> bool {
        self.rust().logic.mini_player_open()
    }

    fn set_mini_player_open(mut self: Pin<&mut Self>, open: bool) {
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_mini_player_open(open)
        {
            self.mini_player_open_changed();
        }
    }

    fn mini_player_keep_on_top_value(&self) -> bool {
        self.rust().logic.mini_player_keep_on_top()
    }

    fn set_mini_player_keep_on_top(mut self: Pin<&mut Self>, enabled: bool) {
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_mini_player_keep_on_top(enabled)
        {
            self.mini_player_keep_on_top_changed();
        }
    }

    fn mini_player_width_value(&self) -> i32 {
        self.rust().logic.mini_player_width()
    }

    fn set_mini_player_width(mut self: Pin<&mut Self>, width: i32) {
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_mini_player_width(width)
        {
            self.mini_player_width_changed();
        }
    }

    fn mini_player_position_value(&self) -> QPoint {
        let point = self.rust().logic.mini_player_position();
        QPoint::new(point.x, point.y)
    }

    fn set_mini_player_position(mut self: Pin<&mut Self>, position: &QPoint) {
        let point = Point {
            x: position.x(),
            y: position.y(),
        };
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_mini_player_position(point)
        {
            self.mini_player_position_changed();
        }
    }

    fn mini_player_has_position_value(&self) -> bool {
        self.rust().logic.mini_player_has_position()
    }

    fn effective_metadata_config(&self) -> MetadataConfig {
        let mut config = self.rust().logic.metadata().clone();
        config.theaudiodb_api_key = self.rust().theaudiodb_api_key.clone();
        config
    }

    fn push_metadata_config(&self) {
        if let Some(core) = runtime::core() {
            core.set_metadata_config(self.effective_metadata_config());
        }
    }

    fn metadata_providers_value(&self) -> QList<QString> {
        let mut list = QList::<QString>::default();
        for provider in self.rust().logic.metadata().normalized_order() {
            list.append(QString::from(provider.id()));
        }
        list
    }

    fn has_the_audio_db_api_key_value(&self) -> bool {
        !self.rust().theaudiodb_api_key.is_empty()
    }

    fn metadata_cache_revision_value(&self) -> i32 {
        self.rust().metadata_cache_revision
    }

    fn is_metadata_provider_enabled(&self, id: &QString) -> bool {
        MetadataProvider::parse(&id.to_string())
            .is_some_and(|provider| self.rust().logic.metadata().is_enabled(provider))
    }

    fn set_metadata_provider_enabled(mut self: Pin<&mut Self>, id: &QString, enabled: bool) {
        let Some(provider) = MetadataProvider::parse(&id.to_string()) else {
            return;
        };
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_metadata_provider_enabled(provider, enabled)
        {
            self.push_metadata_config();
            self.metadata_settings_changed();
        }
    }

    fn move_metadata_provider(mut self: Pin<&mut Self>, from_index: i32, to_index: i32) {
        let (Ok(from), Ok(to)) = (usize::try_from(from_index), usize::try_from(to_index)) else {
            return;
        };
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .move_metadata_provider(from, to)
        {
            self.push_metadata_config();
            self.metadata_settings_changed();
        }
    }

    fn set_the_audio_db_api_key(mut self: Pin<&mut Self>, key: &QString) {
        let trimmed = key.to_string().trim().to_owned();
        let changed = {
            let state = self.as_mut().rust_mut().get_mut();
            state.theaudiodb_key_generation += 1;
            if state.theaudiodb_api_key == trimmed {
                false
            } else {
                state.theaudiodb_api_key = trimmed.clone();
                true
            }
        };
        if changed {
            self.push_metadata_config();
            self.as_mut().metadata_settings_changed();
        }
        if let Some(secrets) = runtime::secrets() {
            let fut = async move {
                let result = if trimmed.is_empty() {
                    secrets.delete(THEAUDIODB_SECRET_KEY).await
                } else {
                    secrets.put(THEAUDIODB_SECRET_KEY, &trimmed).await
                };
                if let Err(error) = result {
                    eprintln!(
                        "flutterplay_desktop: the TheAudioDB API key cannot be stored: {error}"
                    );
                }
            };
            if let Some(handle) = runtime::core_handle() {
                handle.spawn(fut);
            } else {
                std::thread::spawn(move || {
                    if let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                    {
                        rt.block_on(fut);
                    }
                });
            }
        }
    }

    fn load_theaudiodb_secret(self: Pin<&mut Self>) {
        let Some(secrets) = runtime::secrets() else {
            return;
        };
        let generation = self.rust().theaudiodb_key_generation;
        let thread = self.qt_thread();
        let fut = async move {
            let loaded = secrets.get(THEAUDIODB_SECRET_KEY).await.ok().flatten();
            let key = loaded.unwrap_or_default().trim().to_owned();
            let _ =
                thread.queue(move |object| object.finish_theaudiodb_secret_load(generation, key));
        };
        if let Some(handle) = runtime::core_handle() {
            handle.spawn(fut);
        } else {
            std::thread::spawn(move || {
                if let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    rt.block_on(fut);
                }
            });
        }
    }

    fn finish_theaudiodb_secret_load(mut self: Pin<&mut Self>, generation: u64, key: String) {
        if self.rust().theaudiodb_key_generation != generation {
            return;
        }
        let changed = {
            let state = self.as_mut().rust_mut().get_mut();
            if state.theaudiodb_api_key == key {
                false
            } else {
                state.theaudiodb_api_key = key;
                true
            }
        };
        if changed {
            self.push_metadata_config();
            self.metadata_settings_changed();
        }
    }

    fn clear_metadata_cache(self: Pin<&mut Self>) {
        let Some(core) = runtime::core() else {
            return;
        };
        let thread = self.qt_thread();
        let handle = core.runtime_handle().clone();
        handle.spawn(async move {
            match core.clear_artist_info_cache().await {
                Ok(()) => {
                    let _ = thread.queue(|object| object.finish_clear_metadata_cache());
                }
                Err(error) => {
                    eprintln!("flutterplay_desktop: the metadata cache cannot be cleared: {error}");
                }
            }
        });
    }

    fn finish_clear_metadata_cache(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().get_mut().metadata_cache_revision += 1;
        self.metadata_cache_cleared();
    }

    fn reset_metadata(mut self: Pin<&mut Self>) {
        if self.as_mut().rust_mut().get_mut().logic.reset_metadata() {
            self.push_metadata_config();
            self.metadata_settings_changed();
        }
    }

    fn http_api_enabled_value(&self) -> bool {
        self.rust().logic.http_api_enabled()
    }

    fn set_http_api_enabled(mut self: Pin<&mut Self>, enabled: bool) {
        let token_was_empty = self.rust().logic.http_api_token().is_empty();
        let changed = self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_http_api_enabled(enabled);
        if changed {
            if token_was_empty && !self.rust().logic.http_api_token().is_empty() {
                self.as_mut().http_api_token_changed();
            }
            self.http_api_enabled_changed();
        }
    }

    fn http_api_lan_value(&self) -> bool {
        self.rust().logic.http_api_lan()
    }

    fn set_http_api_lan(mut self: Pin<&mut Self>, lan: bool) {
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_http_api_lan(lan)
        {
            self.http_api_lan_changed();
        }
    }

    fn http_api_port_value(&self) -> i32 {
        self.rust().logic.http_api_port()
    }

    fn set_http_api_port(mut self: Pin<&mut Self>, port: i32) {
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_http_api_port(port)
        {
            self.http_api_port_changed();
        }
    }

    fn http_api_cors_enabled_value(&self) -> bool {
        self.rust().logic.http_api_cors_enabled()
    }

    fn set_http_api_cors_enabled(mut self: Pin<&mut Self>, enabled: bool) {
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_http_api_cors_enabled(enabled)
        {
            self.http_api_cors_enabled_changed();
        }
    }

    fn http_api_token_value(&self) -> QString {
        QString::from(self.rust().logic.http_api_token())
    }

    fn set_http_api_token(mut self: Pin<&mut Self>, token: &QString) {
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_http_api_token(&token.to_string())
        {
            self.http_api_token_changed();
        }
    }

    fn regenerate_http_api_token(mut self: Pin<&mut Self>) {
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .generate_http_api_token()
        {
            self.http_api_token_changed();
        }
    }

    fn reset_http_api(mut self: Pin<&mut Self>) {
        let changes = self.as_mut().rust_mut().get_mut().logic.reset_http_api();
        if changes.http_api_enabled {
            self.as_mut().http_api_enabled_changed();
        }
        if changes.http_api_lan {
            self.as_mut().http_api_lan_changed();
        }
        if changes.http_api_port {
            self.as_mut().http_api_port_changed();
        }
        if changes.http_api_cors_enabled {
            self.as_mut().http_api_cors_enabled_changed();
        }
        if changes.http_api_token {
            self.as_mut().http_api_token_changed();
        }
    }

    fn column_width(&self, name: &QString) -> i32 {
        self.rust().logic.column_width(&name.to_string())
    }

    fn set_column_width(mut self: Pin<&mut Self>, name: &QString, width: i32) {
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_column_width(&name.to_string(), width)
        {
            self.column_width_changed(name);
        }
    }

    fn reset_general(mut self: Pin<&mut Self>) {
        let (changes, playback_ptr) = {
            let state = self.as_mut().rust_mut().get_mut();
            (state.logic.reset_general(), state.playback)
        };
        if changes.restore_queue {
            send(Command::SetRestoreQueue(true));
            if !playback_ptr.is_null() {
                // SAFETY: caller keeps bound Playback alive until unbindPlayback runs.
                let playback =
                    unsafe { Pin::new_unchecked(&mut *(playback_ptr as *mut RustPlayback)) };
                playback.set_restore_queue(true);
            }
        }
        if changes.close_to_tray {
            self.as_mut().close_to_tray_changed();
        }
        if changes.artist_images {
            self.as_mut().artist_images_changed();
        }
        if changes.artist_info {
            self.as_mut().artist_info_changed();
        }
        if changes.dynamic_theme {
            self.as_mut().dynamic_theme_changed();
        }
    }

    fn reset_playback(mut self: Pin<&mut Self>) {
        let (changes, playback_ptr, lyrics_ptr, scrobbler_ptr) = {
            let state = self.as_mut().rust_mut().get_mut();
            (
                state.logic.reset_playback(),
                state.playback,
                state.lyrics,
                state.scrobbler,
            )
        };
        if !scrobbler_ptr.is_null() {
            // SAFETY: caller keeps bound Scrobbler alive until unbindScrobbler runs.
            let mut scrobbler =
                unsafe { Pin::new_unchecked(&mut *(scrobbler_ptr as *mut RustScrobbler)) };
            // The object shows the values at once and sends them to the core.
            if changes.scrobble_enabled {
                scrobbler.as_mut().set_enabled(true);
            }
            if changes.scrobble_private_mode {
                scrobbler.as_mut().set_private_mode(false);
            }
        } else {
            if changes.scrobble_enabled {
                send(Command::SetScrobbleEnabled(true));
            }
            if changes.scrobble_private_mode {
                send(Command::SetPrivateMode(false));
            }
        }
        if changes.lookup_on_lrclib {
            send(Command::SetLookupOnLrclib(false));
            if !lyrics_ptr.is_null() {
                // SAFETY: caller keeps bound LyricsController alive until unbindLyrics runs.
                let lyrics =
                    unsafe { Pin::new_unchecked(&mut *(lyrics_ptr as *mut RustLyricsController)) };
                lyrics.set_lookup_on_lrclib(false);
            }
        }
        if changes.notify_on_song_change {
            self.as_mut().notify_on_song_change_changed();
        }
        if changes.notify_group_events {
            self.as_mut().notify_group_events_changed();
        }
        if changes.queue_write_interval {
            send(Command::SetQueueWriteInterval(DEFAULT_QUEUE_WRITE_INTERVAL));
            if !playback_ptr.is_null() {
                // SAFETY: caller keeps bound Playback alive until unbindPlayback runs.
                let playback =
                    unsafe { Pin::new_unchecked(&mut *(playback_ptr as *mut RustPlayback)) };
                playback.set_queue_write_interval(DEFAULT_QUEUE_WRITE_INTERVAL);
            }
        }
    }

    fn reset_audio(mut self: Pin<&mut Self>) {
        let (changes, playback_ptr) = {
            let state = self.as_mut().rust_mut().get_mut();
            (state.logic.reset_audio(), state.playback)
        };
        if changes.max_stream_bit_rate {
            send(Command::SetStreamQuality(StreamQuality::with_limit(0)));
            if !playback_ptr.is_null() {
                // SAFETY: caller keeps bound Playback alive until unbindPlayback runs.
                let playback =
                    unsafe { Pin::new_unchecked(&mut *(playback_ptr as *mut RustPlayback)) };
                playback.set_max_stream_bit_rate(0);
            }
        }
        if changes.crossfade_seconds {
            send(Command::SetCrossfadeSeconds(0));
            if !playback_ptr.is_null() {
                // SAFETY: caller keeps bound Playback alive until unbindPlayback runs.
                let playback =
                    unsafe { Pin::new_unchecked(&mut *(playback_ptr as *mut RustPlayback)) };
                playback.set_crossfade_seconds(0);
            }
        }
        if changes.replay_gain {
            let defaults = ReplayGainSettings::default();
            send(Command::SetReplayGain(defaults));
            if !playback_ptr.is_null() {
                // SAFETY: caller keeps bound Playback alive until unbindPlayback runs.
                let playback = unsafe { &*(playback_ptr as *const RustPlayback) };
                let rg_ptr = playback.replay_gain_ptr();
                if !rg_ptr.is_null() {
                    // SAFETY: ReplayGain is a child of Playback.
                    let rg = unsafe { Pin::new_unchecked(&mut *(rg_ptr as *mut RustReplayGain)) };
                    rg.apply_stored(defaults);
                }
            }
            self.as_mut().schedule_audio_write();
        }
    }

    fn set_config_path(mut self: Pin<&mut Self>, path: &QString) {
        let text = path.to_string();
        let state = self.as_mut().rust_mut().get_mut();
        if !text.is_empty() {
            // A change made before `load` goes to the file at once, as the C++ settings do.
            state.logic.set_path(&text);
        }
        state.config_path = (!text.is_empty()).then(|| PathBuf::from(text));
    }

    fn load(mut self: Pin<&mut Self>) {
        let (
            prev_side_panel_visible,
            prev_side_panel_module,
            prev_queue_clock_times,
            prev_close_to_tray,
            prev_artist_images,
            prev_artist_info,
            prev_dynamic_theme,
            prev_notify_song,
            prev_notify_group,
            prev_albums,
            prev_artists,
            prev_songs,
            prev_playlists,
            prev_history,
            prev_mini_open,
            prev_mini_top,
            prev_mini_width,
            prev_mini_pos,
            prev_mini_has_pos,
            prev_offline,
            prev_metadata,
            prev_http_api_enabled,
            prev_http_api_lan,
            prev_http_api_port,
            prev_http_api_cors_enabled,
            prev_http_api_token,
        ) = {
            let logic = &self.rust().logic;
            (
                logic.side_panel_visible(),
                logic.side_panel_module().to_owned(),
                logic.queue_clock_times(),
                logic.close_to_tray(),
                logic.artist_images(),
                logic.artist_info(),
                logic.dynamic_theme(),
                logic.notify_on_song_change(),
                logic.notify_group_events(),
                logic.sort(SortList::Albums).clone(),
                logic.sort(SortList::Artists).clone(),
                logic.sort(SortList::Songs).clone(),
                logic.sort(SortList::Playlists).clone(),
                logic.sort(SortList::History).clone(),
                logic.mini_player_open(),
                logic.mini_player_keep_on_top(),
                logic.mini_player_width(),
                logic.mini_player_position(),
                logic.mini_player_has_position(),
                logic.offline_settings(),
                logic.metadata().clone(),
                logic.http_api_enabled(),
                logic.http_api_lan(),
                logic.http_api_port(),
                logic.http_api_cors_enabled(),
                logic.http_api_token().to_owned(),
            )
        };

        let loaded = match &self.rust().config_path {
            Some(path) => LogicAppSettings::open(path).unwrap_or_default(),
            None => LogicAppSettings::new(),
        };
        self.as_mut().cancel_audio_timer();
        {
            let state = self.as_mut().rust_mut().get_mut();
            state.logic = loaded;
            state.albums_sort = to_qt_sort(state.logic.sort(SortList::Albums));
            state.artists_sort = to_qt_sort(state.logic.sort(SortList::Artists));
            state.songs_sort = to_qt_sort(state.logic.sort(SortList::Songs));
            state.playlists_sort = to_qt_sort(state.logic.sort(SortList::Playlists));
            state.history_sort = to_qt_sort(state.logic.sort(SortList::History));
        }

        let logic = &self.rust().logic;
        let side_panel_visible_changed = logic.side_panel_visible() != prev_side_panel_visible;
        let side_panel_module_changed = logic.side_panel_module() != prev_side_panel_module;
        let queue_clock_times_changed = logic.queue_clock_times() != prev_queue_clock_times;
        let close_to_tray_changed = logic.close_to_tray() != prev_close_to_tray;
        let artist_images_changed = logic.artist_images() != prev_artist_images;
        let artist_info_changed = logic.artist_info() != prev_artist_info;
        let dynamic_theme_changed = logic.dynamic_theme() != prev_dynamic_theme;
        let notify_song_changed = logic.notify_on_song_change() != prev_notify_song;
        let notify_group_changed = logic.notify_group_events() != prev_notify_group;
        let albums_changed = *logic.sort(SortList::Albums) != prev_albums;
        let artists_changed = *logic.sort(SortList::Artists) != prev_artists;
        let songs_changed = *logic.sort(SortList::Songs) != prev_songs;
        let playlists_changed = *logic.sort(SortList::Playlists) != prev_playlists;
        let history_changed = *logic.sort(SortList::History) != prev_history;
        let mini_open_changed = logic.mini_player_open() != prev_mini_open;
        let mini_top_changed = logic.mini_player_keep_on_top() != prev_mini_top;
        let mini_width_changed = logic.mini_player_width() != prev_mini_width;
        let mini_pos_changed = logic.mini_player_position() != prev_mini_pos
            || logic.mini_player_has_position() != prev_mini_has_pos;
        let offline_changed = logic.offline_settings() != prev_offline;
        let metadata_changed = *logic.metadata() != prev_metadata;
        let http_api_enabled_changed = logic.http_api_enabled() != prev_http_api_enabled;
        let http_api_lan_changed = logic.http_api_lan() != prev_http_api_lan;
        let http_api_port_changed = logic.http_api_port() != prev_http_api_port;
        let http_api_cors_enabled_changed =
            logic.http_api_cors_enabled() != prev_http_api_cors_enabled;
        let http_api_token_changed = logic.http_api_token() != prev_http_api_token;

        if side_panel_visible_changed {
            self.as_mut().side_panel_visible_changed();
        }
        if side_panel_module_changed {
            self.as_mut().side_panel_module_changed();
        }
        if queue_clock_times_changed {
            self.as_mut().queue_clock_times_changed();
        }
        if close_to_tray_changed {
            self.as_mut().close_to_tray_changed();
        }
        if artist_images_changed {
            self.as_mut().artist_images_changed();
        }
        if artist_info_changed {
            self.as_mut().artist_info_changed();
        }
        if dynamic_theme_changed {
            self.as_mut().dynamic_theme_changed();
        }
        if notify_song_changed {
            self.as_mut().notify_on_song_change_changed();
        }
        if notify_group_changed {
            self.as_mut().notify_group_events_changed();
        }
        if albums_changed {
            self.as_mut().albums_sort_changed();
        }
        if artists_changed {
            self.as_mut().artists_sort_changed();
        }
        if songs_changed {
            self.as_mut().songs_sort_changed();
        }
        if playlists_changed {
            self.as_mut().playlists_sort_changed();
        }
        if history_changed {
            self.as_mut().history_sort_changed();
        }
        if mini_open_changed {
            self.as_mut().mini_player_open_changed();
        }
        if mini_top_changed {
            self.as_mut().mini_player_keep_on_top_changed();
        }
        if mini_width_changed {
            self.as_mut().mini_player_width_changed();
        }
        if mini_pos_changed {
            self.as_mut().mini_player_position_changed();
        }
        if offline_changed {
            self.as_mut().offline_settings_changed();
        }
        if metadata_changed {
            self.push_metadata_config();
            self.as_mut().metadata_settings_changed();
        }
        if http_api_enabled_changed {
            self.as_mut().http_api_enabled_changed();
        }
        if http_api_lan_changed {
            self.as_mut().http_api_lan_changed();
        }
        if http_api_port_changed {
            self.as_mut().http_api_port_changed();
        }
        if http_api_cors_enabled_changed {
            self.as_mut().http_api_cors_enabled_changed();
        }
        if http_api_token_changed {
            self.as_mut().http_api_token_changed();
        }
    }

    fn bind_core(mut self: Pin<&mut Self>) {
        if self.rust().registration.is_none() {
            let registration = subscribe(self.qt_thread(), feed_of, Self::apply_feeds);
            self.as_mut().rust_mut().get_mut().registration = Some(registration);
        }
        if runtime::core().is_some() {
            self.as_mut().send_startup_settings();
        } else {
            self.as_mut().rust_mut().get_mut().pending_startup = true;
        }
    }

    fn send_startup_settings(mut self: Pin<&mut Self>) {
        let (
            playback,
            equalizer,
            user_presets,
            replay_gain,
            scrobbler,
            lyrics,
            streaming,
            queue,
            group,
            offline,
            manual_offline,
        ) = {
            let logic = &self.rust().logic;
            (
                logic.playback(),
                logic.equalizer(),
                logic.equalizer_user_presets().to_vec(),
                logic.replay_gain(),
                logic.scrobbler(),
                logic.lyrics(),
                logic.streaming(),
                logic.queue(),
                logic.group(),
                logic.offline_settings(),
                logic.manual_offline(),
            )
        };

        // Ignore the initial core publish only when stored values differ from core defaults.
        {
            let state = self.as_mut().rust_mut().get_mut();
            state.pending_startup = false;
            state.awaiting_player = playback.volume != 100
                || playback.speed != 1.0
                || !playback.pitch_correction
                || playback.shuffle
                || playback.repeat != RepeatMode::Off
                || playback.shuffle_style != ShuffleStyle::Random
                || playback.auto_continue
                || playback.repeat_count != 1
                || streaming.crossfade_seconds != 0;
            state.awaiting_equalizer = equalizer != EqSettings::default();
            state.awaiting_replay_gain = replay_gain != ReplayGainSettings::default();
            state.awaiting_scrobble = !scrobbler.enabled || scrobbler.private_mode;
            state.awaiting_manual_offline = manual_offline;
            state.awaiting_group_latency = group.latency_offset_ms != 0;
        }

        send(Command::SetVolume(playback.volume));
        send(Command::SetSpeed(playback.speed));
        send(Command::SetPitchCorrection(playback.pitch_correction));
        send(Command::SetShuffle(playback.shuffle));
        send(Command::SetRepeat(playback.repeat));
        send(Command::SetShuffleStyle(playback.shuffle_style));
        send(Command::SetAutoContinue(playback.auto_continue));
        send(Command::SetRepeatCount(playback.repeat_count));
        send(Command::SetEqualizer(equalizer));
        send(Command::SetEqualizerUserPresets(user_presets));
        send(Command::SetReplayGain(replay_gain));
        send(Command::SetScrobbleEnabled(scrobbler.enabled));
        send(Command::SetPrivateMode(scrobbler.private_mode));
        send(Command::SetLookupOnLrclib(lyrics.lookup_on_lrclib));
        send(Command::SetStreamQuality(StreamQuality::with_limit(
            streaming.max_stream_bit_rate,
        )));
        send(Command::SetCrossfadeSeconds(streaming.crossfade_seconds));
        send(Command::SetRestoreQueue(queue.restore_queue));
        send(Command::SetQueueWriteInterval(queue.queue_write_interval));
        send(Command::GroupSetLatencyOffset(group.latency_offset_ms));
        send(Command::SetOfflineSettings {
            storage_directory: offline.storage_directory,
            quality_key: offline.quality.key(),
            storage_chosen: offline.storage_chosen,
        });
        if manual_offline {
            send(Command::SetOfflineMode(true));
        }
        self.push_metadata_config();
        self.load_theaudiodb_secret();
    }

    unsafe fn bind_playback(mut self: Pin<&mut Self>, playback: *mut ffi::Playback) {
        self.as_mut().rust_mut().get_mut().playback = playback;
        if playback.is_null() {
            return;
        }
        let (queue, streaming, eq, presets, rg) = {
            let logic = &self.rust().logic;
            (
                logic.queue(),
                logic.streaming(),
                logic.equalizer(),
                logic.equalizer_user_presets().to_vec(),
                logic.replay_gain(),
            )
        };
        // SAFETY: caller guarantees `playback` points at a live `Flutterplay::Rust::Playback`.
        let playback_mut = unsafe { &mut *(playback as *mut RustPlayback) };
        let eq_ptr = playback_mut.equalizer_ptr();
        let rg_ptr = playback_mut.replay_gain_ptr();
        // SAFETY: `playback_mut` is pinned on the heap or stack of the caller for its life.
        let mut playback_pin = unsafe { Pin::new_unchecked(playback_mut) };
        playback_pin.as_mut().set_restore_queue(queue.restore_queue);
        playback_pin
            .as_mut()
            .set_queue_write_interval(queue.queue_write_interval);
        playback_pin
            .as_mut()
            .set_max_stream_bit_rate(streaming.max_stream_bit_rate);
        playback_pin
            .as_mut()
            .set_crossfade_seconds(streaming.crossfade_seconds);

        if !eq_ptr.is_null() {
            // SAFETY: Equalizer is a child of Playback.
            unsafe { Pin::new_unchecked(&mut *(eq_ptr as *mut RustEqualizer)) }
                .apply_stored(eq, presets);
        }
        if !rg_ptr.is_null() {
            // SAFETY: ReplayGain is a child of Playback.
            unsafe { Pin::new_unchecked(&mut *(rg_ptr as *mut RustReplayGain)) }.apply_stored(rg);
        }
    }

    fn unbind_playback(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().get_mut().playback = std::ptr::null_mut();
    }

    unsafe fn bind_lyrics(mut self: Pin<&mut Self>, lyrics: *mut ffi::LyricsController) {
        self.as_mut().rust_mut().get_mut().lyrics = lyrics;
        if lyrics.is_null() {
            return;
        }
        let lookup = self.rust().logic.lyrics().lookup_on_lrclib;
        // SAFETY: caller guarantees `lyrics` points at a live `Flutterplay::Rust::LyricsController`.
        let lyrics_pin = unsafe { Pin::new_unchecked(&mut *(lyrics as *mut RustLyricsController)) };
        lyrics_pin.set_lookup_on_lrclib(lookup);
    }

    fn unbind_lyrics(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().get_mut().lyrics = std::ptr::null_mut();
    }

    unsafe fn bind_scrobbler(mut self: Pin<&mut Self>, scrobbler: *mut ffi::Scrobbler) {
        self.as_mut().rust_mut().get_mut().scrobbler = scrobbler;
    }

    fn unbind_scrobbler(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().get_mut().scrobbler = std::ptr::null_mut();
    }

    unsafe fn sync_equalizer_presets(mut self: Pin<&mut Self>, equalizer: *mut ffi::Equalizer) {
        if equalizer.is_null() {
            return;
        }
        // SAFETY: caller guarantees `equalizer` points at a live `Flutterplay::Rust::Equalizer`.
        let presets = unsafe { &*(equalizer as *const RustEqualizer) }.current_user_presets();
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_equalizer_user_presets(presets)
        {
            self.as_mut().schedule_audio_write();
        }
    }

    fn apply_feeds(mut self: Pin<&mut Self>, feeds: Feeds) {
        if self.rust().pending_startup && runtime::core().is_some() {
            self.as_mut().send_startup_settings();
        }
        for feed in feeds.0 {
            match feed {
                Feed::Session => {}
                Feed::Player {
                    volume,
                    speed,
                    pitch_correction,
                    speed_locked,
                    shuffle,
                    repeat,
                    shuffle_style,
                    auto_continue,
                    repeat_count,
                    crossfade_seconds,
                } => {
                    let is_core_default = volume == 100
                        && speed == 1.0
                        && pitch_correction
                        && !shuffle
                        && repeat == RepeatMode::Off
                        && shuffle_style == ShuffleStyle::Random
                        && !auto_continue
                        && repeat_count == 1
                        && crossfade_seconds == 0;
                    if self.rust().awaiting_player {
                        if is_core_default {
                            continue;
                        }
                        self.as_mut().rust_mut().get_mut().awaiting_player = false;
                    }
                    let logic = &mut self.as_mut().rust_mut().get_mut().logic;
                    logic.set_playback_volume(volume);
                    if !speed_locked {
                        logic.set_playback_speed(speed);
                        logic.set_playback_pitch_correction(pitch_correction);
                    }
                    logic.set_playback_shuffle(shuffle);
                    logic.set_playback_repeat(repeat);
                    logic.set_playback_shuffle_style(shuffle_style);
                    logic.set_playback_auto_continue(auto_continue);
                    logic.set_playback_repeat_count(repeat_count);
                    logic.set_crossfade_seconds(crossfade_seconds);
                }
                Feed::Equalizer(settings) => {
                    if self.rust().awaiting_equalizer {
                        if settings == EqSettings::default() {
                            continue;
                        }
                        self.as_mut().rust_mut().get_mut().awaiting_equalizer = false;
                    }
                    if self
                        .as_mut()
                        .rust_mut()
                        .get_mut()
                        .logic
                        .set_equalizer(settings)
                    {
                        self.as_mut().schedule_audio_write();
                    }
                }
                Feed::ReplayGain(settings) => {
                    if self.rust().awaiting_replay_gain {
                        if settings == ReplayGainSettings::default() {
                            continue;
                        }
                        self.as_mut().rust_mut().get_mut().awaiting_replay_gain = false;
                    }
                    if self
                        .as_mut()
                        .rust_mut()
                        .get_mut()
                        .logic
                        .set_replay_gain(settings)
                    {
                        self.as_mut().schedule_audio_write();
                    }
                }
                Feed::Scrobble {
                    enabled,
                    private_mode,
                } => {
                    if self.rust().awaiting_scrobble {
                        if enabled && !private_mode {
                            continue;
                        }
                        self.as_mut().rust_mut().get_mut().awaiting_scrobble = false;
                    }
                    let logic = &mut self.as_mut().rust_mut().get_mut().logic;
                    logic.set_scrobble_enabled(enabled);
                    logic.set_scrobble_private_mode(private_mode);
                }
                Feed::OfflineSettings(settings) => {
                    let clean = OfflineSettings::from_stored(
                        &settings.storage_directory,
                        &settings.quality_key,
                        settings.storage_chosen,
                    );
                    if self
                        .as_mut()
                        .rust_mut()
                        .get_mut()
                        .logic
                        .set_offline_settings(&clean)
                    {
                        self.as_mut().offline_settings_changed();
                    }
                }
                Feed::Offline(manual) => {
                    if self.rust().awaiting_manual_offline {
                        if !manual {
                            continue;
                        }
                        self.as_mut().rust_mut().get_mut().awaiting_manual_offline = false;
                    }
                    self.as_mut()
                        .rust_mut()
                        .get_mut()
                        .logic
                        .set_manual_offline(manual);
                }
                Feed::Group(offset_ms) => {
                    if self.rust().awaiting_group_latency {
                        if offset_ms == 0 {
                            continue;
                        }
                        self.as_mut().rust_mut().get_mut().awaiting_group_latency = false;
                    }
                    self.as_mut()
                        .rust_mut()
                        .get_mut()
                        .logic
                        .set_group_latency_offset_ms(offset_ms);
                }
            }
        }
    }

    fn schedule_audio_write(mut self: Pin<&mut Self>) {
        let thread = self.qt_thread();
        let state = self.as_mut().rust_mut().get_mut();
        let debounce = state
            .debounce
            .get_or_insert_with(|| spawn_debounce_worker(thread));
        let mut guard = debounce
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.deadline = Some(Instant::now() + Duration::from_millis(AUDIO_WRITE_DELAY_MS));
        debounce.1.notify_one();
    }

    fn cancel_audio_timer(mut self: Pin<&mut Self>) {
        if let Some(debounce) = &self.as_mut().rust_mut().get_mut().debounce {
            let mut guard = debounce
                .0
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.deadline = None;
        }
    }

    fn flush(mut self: Pin<&mut Self>) {
        self.as_mut().cancel_audio_timer();
        let _ = self.as_mut().rust_mut().get_mut().logic.write_pending();
    }

    fn shutdown(mut self: Pin<&mut Self>) {
        self.as_mut().flush();
    }

    fn has_pending_writes(&self) -> bool {
        self.rust().logic.has_pending_writes()
    }

    fn offline_storage_directory(&self) -> QString {
        QString::from(
            self.rust()
                .logic
                .offline_settings()
                .storage_directory
                .as_str(),
        )
    }

    fn offline_quality_key(&self) -> QString {
        QString::from(self.rust().logic.offline_settings().quality.key().as_str())
    }

    fn offline_storage_chosen(&self) -> bool {
        self.rust().logic.offline_settings().storage_chosen
    }

    fn set_offline_settings(
        mut self: Pin<&mut Self>,
        storage_directory: &QString,
        quality_key: &QString,
        storage_chosen: bool,
    ) {
        let clean = OfflineSettings::from_stored(
            &storage_directory.to_string(),
            &quality_key.to_string(),
            storage_chosen,
        );
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_offline_settings(&clean)
        {
            self.offline_settings_changed();
        }
    }

    fn manual_offline(&self) -> bool {
        self.rust().logic.manual_offline()
    }

    fn set_manual_offline(mut self: Pin<&mut Self>, manual: bool) {
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_manual_offline(manual)
        {
            send(Command::SetOfflineMode(manual));
        }
    }

    fn lookup_on_lrclib(&self) -> bool {
        self.rust().logic.lyrics().lookup_on_lrclib
    }

    fn set_lookup_on_lrclib(mut self: Pin<&mut Self>, enabled: bool) {
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_lookup_on_lrclib(enabled)
        {
            send(Command::SetLookupOnLrclib(enabled));
        }
    }

    fn restore_queue(&self) -> bool {
        self.rust().logic.queue().restore_queue
    }

    fn set_restore_queue(mut self: Pin<&mut Self>, restore: bool) {
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_restore_queue(restore)
        {
            send(Command::SetRestoreQueue(restore));
        }
    }

    fn queue_write_interval(&self) -> i32 {
        self.rust().logic.queue().queue_write_interval
    }

    fn set_queue_write_interval(mut self: Pin<&mut Self>, seconds: i32) {
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_queue_write_interval(seconds)
        {
            send(Command::SetQueueWriteInterval(seconds));
        }
    }

    fn max_stream_bit_rate(&self) -> i32 {
        self.rust().logic.streaming().max_stream_bit_rate
    }

    fn set_max_stream_bit_rate(mut self: Pin<&mut Self>, kbps: i32) {
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_max_stream_bit_rate(kbps)
        {
            send(Command::SetStreamQuality(StreamQuality::with_limit(kbps)));
        }
    }

    fn crossfade_seconds(&self) -> i32 {
        self.rust().logic.streaming().crossfade_seconds
    }

    fn set_crossfade_seconds(mut self: Pin<&mut Self>, seconds: i32) {
        if self
            .as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_crossfade_seconds(seconds)
        {
            send(Command::SetCrossfadeSeconds(seconds));
        }
    }

    fn scrobble_enabled(&self) -> bool {
        self.rust().logic.scrobbler().enabled
    }

    fn scrobble_private_mode(&self) -> bool {
        self.rust().logic.scrobbler().private_mode
    }

    fn group_latency_offset_ms(&self) -> i32 {
        self.rust().logic.group().latency_offset_ms
    }

    fn replay_gain_mode(&self) -> i32 {
        mode_number(self.rust().logic.replay_gain().mode)
    }

    fn replay_gain_preamp_db(&self) -> f64 {
        self.rust().logic.replay_gain().preamp_db
    }

    fn replay_gain_fallback_db(&self) -> f64 {
        self.rust().logic.replay_gain().fallback_db
    }

    fn replay_gain_prevent_clipping(&self) -> bool {
        self.rust().logic.replay_gain().prevent_clipping
    }

    fn equalizer_enabled(&self) -> bool {
        self.rust().logic.equalizer().enabled
    }

    fn equalizer_auto_headroom(&self) -> bool {
        self.rust().logic.equalizer().auto_headroom
    }

    fn equalizer_preamp_db(&self) -> f64 {
        self.rust().logic.equalizer().preamp_db
    }

    fn equalizer_gain_db(&self, band: i32) -> f64 {
        usize::try_from(band)
            .ok()
            .and_then(|idx| self.rust().logic.equalizer().gains_db.get(idx).copied())
            .unwrap_or(0.0)
    }

    fn equalizer_user_preset_count(&self) -> i32 {
        self.rust().logic.equalizer_user_presets().len() as i32
    }

    fn equalizer_user_preset_name(&self, index: i32) -> QString {
        usize::try_from(index)
            .ok()
            .and_then(|idx| self.rust().logic.equalizer_user_presets().get(idx))
            .map_or_else(QString::default, |preset| {
                QString::from(preset.name.as_str())
            })
    }

    fn equalizer_user_preset_preamp_db(&self, index: i32) -> f64 {
        usize::try_from(index)
            .ok()
            .and_then(|idx| self.rust().logic.equalizer_user_presets().get(idx))
            .map_or(0.0, |preset| preset.preamp_db)
    }

    fn equalizer_user_preset_gain_db(&self, index: i32, band: i32) -> f64 {
        usize::try_from(index)
            .ok()
            .and_then(|idx| self.rust().logic.equalizer_user_presets().get(idx))
            .and_then(|preset| {
                usize::try_from(band)
                    .ok()
                    .and_then(|b| preset.gains_db.get(b).copied())
            })
            .unwrap_or(0.0)
    }
}
