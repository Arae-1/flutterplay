// SPDX-License-Identifier: GPL-3.0-or-later
//! The handle of the core for Kotlin: the start, the commands that the sign-in screen needs, and the updates.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard};

use flutterplay_core::{
    Command, Core, CoreConfig, EqualizerPreset, GroupPlatform, ListDiff, Platform, SessionPhase,
    SessionState, StreamQuality, Update, system_tracker_clock,
};
use flutterplay_platform::Paths;
use flutterplay_queue::RepeatMode;
use flutterplay_store::{SortContext, SortSpec, effective_sort};
use url::Url;

use crate::equalizer::{EqSettingsView, EqualizerPresetView, EqualizerStateView};
use crate::group::{
    BrowserBridge, ForeignDiscoveryBrowser, ForeignDiscoveryPublisher, FoundGroupView,
    GroupEventView, GroupModeView, GroupSongView, GroupStateView, MonotonicRawClock,
    PublisherBridge,
};

use crate::library::{
    AlbumListKind, AlbumPage, AlbumRow, ArtistInfoResult, ArtistPage, ArtistRow, BookmarkView,
    GenrePage, LibraryError, ListFilter, ListKind, ListeningStatsView, PlayHistoryEntryView,
    PlaylistPage, PlaylistRow, RadioStationView, SearchView, SectionStart, SongDetailsView,
    SongPage, SongRow, SortOrder, artist_query, page_request,
};
use crate::lyrics::{LyricsView, request_of};
use crate::notices::notice_of_update;
use crate::offline::{
    DownloadsView, ExportTargetView, OfflineSettingsView, OfflineView, PinKindView, PinRow,
    SongStateRow, StorageMoveFinishedView,
};
use crate::playback::{
    MarkKind, PlayerView, QueueChange, RepeatView, ShuffleStyleView, SleepModeView, SleepView,
    StreamFormatView, StreamView,
};
use crate::player::{AudioBridge, ForeignAudioPlayer};
use crate::replaygain::{ReplayGainModeView, settings_of};
use crate::secrets::{ForeignSecretStore, SecretBridge};
use crate::session::{CoreUpdate, ProblemKind, ScrobbleView, SessionView};
use crate::sharing::{PlaylistExportView, ShareApplyMode, ShareLookupView, unique_non_empty_count};

/// The folders of the app. The core creates the folders that it needs below them.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AppPaths {
    pub data_dir: String,
    pub cache_dir: String,
    pub config_dir: String,
    pub download_dir: String,
}

impl Paths for AppPaths {
    fn data_dir(&self) -> String {
        self.data_dir.clone()
    }
    fn cache_dir(&self) -> String {
        self.cache_dir.clone()
    }
    fn config_dir(&self) -> String {
        self.config_dir.clone()
    }
    fn download_dir(&self) -> String {
        self.download_dir.clone()
    }
}

/// Kotlin implements this trait. The core calls it from a thread of its own. The method shall return fast and shall not throw.
#[uniffi::export(with_foreign)]
pub trait UpdateListener: Send + Sync {
    fn on_update(&self, update: CoreUpdate);
}

/// The core of the app. The `Application` class owns the only handle.
#[derive(uniffi::Object)]
pub struct CoreHandle {
    pub(crate) core: Core,
    /// The last state of the session, for the answer of `allows_request`.
    session: Arc<Mutex<SessionState>>,
    /// Known internet radio stream URLs (allowed over plain HTTP without weakening server origin checks).
    radio_urls: Arc<Mutex<HashSet<String>>>,
}

#[uniffi::export]
impl CoreHandle {
    /// Start the core. The session of a saved profile opens by itself. The listener gets the state of the session at once.
    ///
    /// The TLS verifier shall be ready (see `tls.rs`) because the core creates its HTTP client here.
    #[uniffi::constructor]
    pub fn start(
        paths: AppPaths,
        secrets: Arc<dyn ForeignSecretStore>,
        player: Arc<dyn ForeignAudioPlayer>,
        secondary_player: Arc<dyn ForeignAudioPlayer>,
        listener: Arc<dyn UpdateListener>,
        discovery_publisher: Option<Arc<dyn ForeignDiscoveryPublisher>>,
        discovery_browser: Option<Arc<dyn ForeignDiscoveryBrowser>>,
    ) -> Arc<Self> {
        let radio_urls: Arc<Mutex<HashSet<String>>> = Arc::default();
        let primary_radio_urls = Arc::clone(&radio_urls);
        let secondary_radio_urls = Arc::clone(&radio_urls);
        let platform = Platform {
            paths: Arc::new(paths),
            secrets: Arc::new(SecretBridge(secrets)),
            player: Box::new(move |events| {
                AudioBridge::attach_with_radio_urls(player, events, primary_radio_urls)
            }),
            secondary_player: Some(Box::new(move |events| {
                AudioBridge::attach_with_radio_urls(secondary_player, events, secondary_radio_urls)
            })),
            transport: None,
            group: Some(GroupPlatform {
                clock: Arc::new(MonotonicRawClock),
                publisher: discovery_publisher.map(PublisherBridge::attach),
                browser: discovery_browser.map(BrowserBridge::attach),
            }),
            tracker_clock: system_tracker_clock(),
            sleep_clock: system_tracker_clock(),
        };
        let (core, mut stream) = Core::start(CoreConfig::default(), platform);
        let session = Arc::new(Mutex::new(SessionState::default()));
        let shared = Arc::clone(&session);
        let shared_radio_urls = Arc::clone(&radio_urls);
        std::thread::Builder::new()
            .name("flutterplay-updates".to_owned())
            .spawn(move || {
                let mut sent: Option<SessionView> = None;
                let mut sent_player: Option<PlayerView> = None;
                let mut sent_downloads: Option<DownloadsView> = None;
                let mut sent_equalizer: Option<EqualizerStateView> = None;
                let mut sent_scrobble: Option<ScrobbleView> = None;
                let mut sent_group: Option<GroupStateView> = None;
                while let Some(update) = stream.blocking_recv() {
                    match update {
                        Update::Session(state) => {
                            let view = SessionView::from(&state);
                            *lock(&shared) = state;
                            // The core sends a session update for each step of the sync. The UI needs only the changes of its view.
                            if sent.as_ref() != Some(&view) {
                                sent = Some(view.clone());
                                listener.on_update(CoreUpdate::Session { session: view });
                            }
                        }
                        Update::LibraryChanged { revision } => {
                            listener.on_update(CoreUpdate::LibraryChanged {
                                revision: i64::try_from(revision).unwrap_or(i64::MAX),
                            });
                        }
                        Update::Player(state) => {
                            let view = PlayerView::from(&state);
                            if sent_player.as_ref() != Some(&view) {
                                sent_player = Some(view.clone());
                                listener.on_update(CoreUpdate::Player { player: view });
                            }
                        }
                        Update::Queue(diff) => {
                            record_queue_radio_urls(&shared_radio_urls, &diff);
                            listener.on_update(CoreUpdate::Queue {
                                change: QueueChange::from(diff),
                            });
                        }
                        Update::QueueOrder(entry_ids) => {
                            listener.on_update(CoreUpdate::UpNext { entry_ids });
                        }
                        Update::SleepTimer(state) => listener.on_update(CoreUpdate::SleepTimer {
                            sleep: SleepView::from(&state),
                        }),
                        Update::StreamInfo(info) => listener.on_update(CoreUpdate::Stream {
                            stream: StreamView::from(&info),
                        }),
                        Update::Offline(state) => listener.on_update(CoreUpdate::Offline {
                            offline: OfflineView::from(state),
                        }),
                        Update::Downloads(state) => {
                            let view = DownloadsView::from(&state);
                            if sent_downloads.as_ref() != Some(&view) {
                                sent_downloads = Some(view.clone());
                                listener.on_update(CoreUpdate::Downloads { downloads: view });
                            }
                        }
                        Update::Equalizer(state) => {
                            let view = EqualizerStateView::from(&state);
                            if sent_equalizer.as_ref() != Some(&view) {
                                sent_equalizer = Some(view.clone());
                                listener.on_update(CoreUpdate::Equalizer { state: view });
                            }
                        }
                        Update::Scrobble(state) => {
                            let view = ScrobbleView::from(&state);
                            if sent_scrobble.as_ref() != Some(&view) {
                                sent_scrobble = Some(view);
                                listener.on_update(CoreUpdate::Scrobble { scrobble: view });
                            }
                        }
                        Update::PlaylistExport(export) => {
                            listener.on_update(CoreUpdate::PlaylistExport {
                                export: PlaylistExportView::from(&export),
                            });
                        }
                        Update::BookmarksChanged => {
                            listener.on_update(CoreUpdate::BookmarksChanged);
                        }
                        Update::RadioStationsChanged => {
                            listener.on_update(CoreUpdate::RadioStationsChanged);
                        }
                        Update::Group(state) => {
                            let view = GroupStateView::from(&state);
                            if sent_group.as_ref() != Some(&view) {
                                sent_group = Some(view.clone());
                                listener.on_update(CoreUpdate::Group { group: view });
                            }
                        }
                        Update::GroupEvent(event) => {
                            listener.on_update(CoreUpdate::GroupEvent {
                                event: GroupEventView::from(&event),
                            });
                        }
                        Update::GroupsFound(groups) => {
                            listener.on_update(CoreUpdate::GroupsFound {
                                groups: groups.iter().map(FoundGroupView::from).collect(),
                            });
                        }
                        Update::OfflineSettings(settings) => {
                            listener.on_update(CoreUpdate::OfflineSettings {
                                settings: OfflineSettingsView::from(&settings),
                            });
                        }
                        Update::FolderRejected(problem) => {
                            listener.on_update(CoreUpdate::FolderRejected {
                                problem: problem.into(),
                            });
                        }
                        Update::StorageMoveFinished {
                            ok,
                            cancelled,
                            error,
                        } => {
                            listener.on_update(CoreUpdate::StorageMoveFinished {
                                result: StorageMoveFinishedView {
                                    ok,
                                    cancelled,
                                    error: error.into(),
                                },
                            });
                        }
                        other => {
                            if let Some(notice) = notice_of_update(&other) {
                                listener.on_update(CoreUpdate::Notice { notice });
                            }
                        }
                    }
                }
            })
            .expect("the operating system starts the update thread");
        Arc::new(Self {
            core,
            session,
            radio_urls,
        })
    }

    /// Test the login and save the profile and the password. With the address of a connection without TLS, the core asks
    /// for a confirmation first. `plain_http_confirmed` is the answer of the user: the core then continues at once.
    /// The core handles commands in the order of the calls. `ConfirmPlainHttp` does nothing when no connect waits.
    pub fn sign_in(
        &self,
        url: String,
        user_name: String,
        password: String,
        plain_http_confirmed: bool,
    ) {
        self.core.send(Command::Connect {
            name: String::new(),
            url,
            user_name,
            password,
        });
        if plain_http_confirmed {
            self.core.send(Command::ConfirmPlainHttp);
        }
    }

    /// Stop a connect attempt that waits for the confirmation of a connection without TLS.
    pub fn cancel_plain_http(&self) {
        self.core.send(Command::CancelPlainHttp);
    }

    /// Go back to the sign-in screen. The profile and the cache stay.
    pub fn sign_in_again(&self) {
        self.core.send(Command::SignInAgain);
    }

    /// Ask the server for the library changes since the last sync, or sync the whole library when `force` is true.
    pub fn refresh_library(&self, force: bool) {
        self.core.send(Command::Refresh { force });
    }

    /// Ask the server to scan its library for changes, wait for the scan to finish, and sync the whole library.
    pub fn rescan_library(&self) {
        self.core.send(Command::Rescan);
    }

    /// Delete the profile, the saved password, and the cache.
    pub fn forget_server(&self) {
        self.core.send(Command::ForgetServer);
    }

    /// Remove the confirmation of the plain HTTP address from the saved profile and go back to the sign-in screen.
    /// The password stays in the secret store. The next sign in to the address asks for the confirmation again.
    pub fn revoke_plain_http(&self) {
        self.core.send(Command::RevokePlainHttp);
    }

    /// Set the limit and the format of the streams together. `max_bit_rate` is in kilobits per second. 0 means no limit.
    /// The core accepts the values 0, 64, 96, 128, 192, 256, and 320. For any other value the command does nothing.
    /// `ServerDefault` adds no format to the address. The server transcodes a song above the limit or a song of another format.
    /// The next stream address of the player has both values. The core does not keep them: the app sets them at each start.
    pub fn set_stream_quality(&self, max_bit_rate: i32, format: StreamFormatView) {
        self.core.send(Command::SetStreamQuality(StreamQuality {
            max_bit_rate,
            format: format.into(),
        }));
    }

    /// Set the ReplayGain options. The core chooses the gain of each song and gives it to the player with the load of the song.
    /// The core limits `preamp_db` and `fallback_db` to -15 dB up to +15 dB. The core does not keep the options: the app sets them at each start.
    pub fn set_replay_gain(
        &self,
        mode: ReplayGainModeView,
        preamp_db: f64,
        fallback_db: f64,
        prevent_clipping: bool,
    ) {
        self.core.send(Command::SetReplayGain(settings_of(
            mode,
            preamp_db,
            fallback_db,
            prevent_clipping,
        )));
    }

    /// Allow the core to ask lrclib.net for lyrics that the server does not have. The core keeps no choice: the app sets it at each start.
    pub fn set_lookup_on_lrclib(&self, enabled: bool) {
        self.core.send(Command::SetLookupOnLrclib(enabled));
    }

    /// Allow the core to scrobble plays to the server. The core does not keep the choice: the app sets it at each start.
    pub fn set_scrobble_enabled(&self, enabled: bool) {
        self.core.send(Command::SetScrobbleEnabled(enabled));
    }

    /// Turn private mode on or off. While private mode is on, plays are not scrobbled. The core does not keep the choice: the app sets it at each start.
    pub fn set_private_mode(&self, enabled: bool) {
        self.core.send(Command::SetPrivateMode(enabled));
    }

    /// Enable or disable restoring the server-side queue at startup.
    pub fn set_restore_queue(&self, restore: bool) {
        self.core.send(Command::SetRestoreQueue(restore));
    }

    /// Set the interval in seconds for saving the queue to the server (5, 10, 15, 30, or 60).
    pub fn set_queue_write_interval(&self, seconds: i32) {
        self.core.send(Command::SetQueueWriteInterval(seconds));
    }

    /// The lyrics of a song. The core asks the files of the downloads first, then the server, then lrclib.net when the app allows it.
    /// A failed lookup is not kept: the next call asks again.
    pub async fn lyrics(&self, song: SongRow) -> LyricsView {
        match self.core.lyrics(request_of(&song)).await {
            Ok(result) => result.into(),
            Err(_) => LyricsView::Failed,
        }
    }

    /// True when the app may send a request to the address. An https address is always allowed.
    /// An http address is allowed only when it is the address of the open session: the user confirmed it at the sign in.
    /// The OkHttp client of the player and the image loader call this before each request.
    /// True when the app may send an HTTP request to `url` (HTTPS anywhere, plain HTTP only for the
    /// open Subsonic server origin or known internet radio stream URLs).
    pub fn allows_request(&self, url: String) -> bool {
        allows_request(&lock(&self.session), &lock_set(&self.radio_urls), &url)
    }

    /// Replace the queue with the songs (ids of the library cache) and play the song at `start`.
    pub fn play_songs(&self, song_ids: Vec<String>, start: u32) {
        self.core.send(Command::Play {
            song_ids,
            start: start as usize,
        });
    }

    /// Replace the queue with the songs of a list and play the song at `row` of the list. A list of more than
    /// `MAX_LIST_SONGS` songs gives the window of that size around the row. With the shuffle on, the queue plays the
    /// songs in shuffled order and starts with the song at `row`.
    pub async fn play_list(&self, filter: ListFilter, row: i32) -> Result<(), LibraryError> {
        let (song_ids, start) = self.list_song_ids(filter, row).await?;
        if !song_ids.is_empty() {
            self.core.send(Command::Play {
                song_ids,
                start: start.max(0) as usize,
            });
        }
        Ok(())
    }

    /// Turn the shuffle mode on, replace the queue with the songs of a list, and play a random song of the list.
    /// A list of more than `MAX_LIST_SONGS` songs gives its first `MAX_LIST_SONGS` songs.
    pub async fn shuffle_list(&self, filter: ListFilter) -> Result<(), LibraryError> {
        let (song_ids, _) = self.list_song_ids(filter, 0).await?;
        if !song_ids.is_empty() {
            self.core.send(Command::PlayShuffled { song_ids });
        }
        Ok(())
    }

    /// Put the songs of a list after the song that plays now.
    pub async fn queue_list_next(&self, filter: ListFilter) -> Result<(), LibraryError> {
        let (song_ids, _) = self.list_song_ids(filter, 0).await?;
        if !song_ids.is_empty() {
            self.core.send(Command::QueuePlayNext { song_ids });
        }
        Ok(())
    }

    /// Put the songs of a list at the end of the queue.
    pub async fn queue_list_end(&self, filter: ListFilter) -> Result<(), LibraryError> {
        let (song_ids, _) = self.list_song_ids(filter, 0).await?;
        if !song_ids.is_empty() {
            self.core.send(Command::QueueAppend { song_ids });
        }
        Ok(())
    }

    pub fn pause(&self) {
        self.core.send(Command::Pause);
    }

    pub fn resume(&self) {
        self.core.send(Command::Resume);
    }

    pub fn toggle_play_pause(&self) {
        self.core.send(Command::TogglePlayPause);
    }

    pub fn next(&self) {
        self.core.send(Command::Next);
    }

    pub fn previous(&self) {
        self.core.send(Command::Previous);
    }

    pub fn seek(&self, position_ms: i64) {
        self.core.send(Command::Seek { position_ms });
    }

    pub fn set_shuffle(&self, shuffle: bool) {
        self.core.send(Command::SetShuffle(shuffle));
    }

    pub fn set_repeat(&self, repeat: RepeatView) {
        self.core.send(Command::SetRepeat(RepeatMode::from(repeat)));
    }

    pub fn set_speed(&self, speed: f64) {
        self.core.send(Command::SetSpeed(speed));
    }

    /// Set the way that the shuffle puts the songs in order. With the shuffle on, the play order changes at once.
    /// The core does not keep the style: the app sets it at each start.
    pub fn set_shuffle_style(&self, style: ShuffleStyleView) {
        self.core.send(Command::SetShuffleStyle(style.into()));
    }

    /// Set how many times the repeat mode "One" plays the song again. The core limits the value to 1 up to 10.
    /// The core does not keep the count: the app sets it at each start.
    pub fn set_repeat_count(&self, count: i32) {
        self.core.send(Command::SetRepeatCount(count));
    }

    /// Stop the playback when the current song ends. The core clears the flag when the playback stops.
    pub fn set_stop_after_current(&self, stop: bool) {
        self.core.send(Command::SetStopAfterCurrent(stop));
    }

    /// When the queue ends, let the core add similar songs and go on. The core does not keep the flag: the app sets it at each start.
    pub fn set_auto_continue(&self, auto_continue: bool) {
        self.core.send(Command::SetAutoContinue(auto_continue));
    }

    /// Set the pitch correction. On: the pitch stays the same when the speed changes. The core does not keep it: the app sets it at each start.
    pub fn set_pitch_correction(&self, enabled: bool) {
        self.core.send(Command::SetPitchCorrection(enabled));
    }

    /// Set the crossfade duration in seconds (0 = off, up to 12).
    pub fn set_crossfade_seconds(&self, seconds: i32) {
        self.core.send(Command::SetCrossfadeSeconds(seconds));
    }

    /// Return the built-in equalizer presets.
    pub fn built_in_equalizer_presets(&self) -> Vec<EqualizerPresetView> {
        flutterplay_core::equalizer::built_in_equalizer_presets()
            .iter()
            .map(EqualizerPresetView::from)
            .collect()
    }

    pub fn set_equalizer_enabled(&self, enabled: bool) {
        self.core.send(Command::SetEqualizerEnabled(enabled));
    }

    pub fn set_equalizer_preamp(&self, preamp_db: f64) {
        self.core.send(Command::SetEqualizerPreamp(preamp_db));
    }

    pub fn set_equalizer_auto_headroom(&self, enabled: bool) {
        self.core.send(Command::SetEqualizerAutoHeadroom(enabled));
    }

    pub fn set_equalizer_band(&self, band: u32, gain_db: f64) {
        self.core.send(Command::SetEqualizerBand {
            band: band as usize,
            gain_db,
        });
    }

    pub fn set_equalizer(&self, settings: EqSettingsView) {
        self.core.send(Command::SetEqualizer(settings.into()));
    }

    pub fn apply_equalizer_preset(&self, id: String) {
        self.core.send(Command::ApplyEqualizerPreset { id });
    }

    pub fn set_equalizer_user_presets(&self, presets: Vec<EqualizerPresetView>) {
        self.core.send(Command::SetEqualizerUserPresets(
            presets.into_iter().map(EqualizerPreset::from).collect(),
        ));
    }

    /// Replace the queue with the song and the songs that the server gives as similar songs, and play the first.
    /// The song is the first song of the queue. The queue stays as it is when the server has no similar song or refuses the request:
    /// the core sends a message. In offline mode the core sends a message too.
    pub async fn play_similar(&self, song_id: String) {
        let seed = self
            .core
            .song_details(vec![song_id.clone()])
            .await
            .ok()
            .and_then(|details| details.found.into_iter().next());
        self.core.send(Command::PlaySimilar {
            id: song_id,
            seed: seed.map(Box::new),
        });
    }

    /// Start the sleep timer for a time in minutes, or for the end of the song, the album, or the queue.
    /// `Off` cancels the timer. The minutes count only for `Time`.
    pub fn start_sleep_timer(&self, mode: SleepModeView, minutes: i32) {
        self.core.send(match mode {
            SleepModeView::Off => Command::CancelSleepTimer,
            SleepModeView::Time => Command::StartSleepTimer { minutes },
            end => Command::StartSleepTimerAtEnd(end.into()),
        });
    }

    /// Play the entry at a row of the queue.
    pub fn play_index(&self, row: u32) {
        self.core.send(Command::PlayIndex(row as usize));
    }

    pub fn queue_play_next(&self, song_ids: Vec<String>) {
        self.core.send(Command::QueuePlayNext { song_ids });
    }

    pub fn queue_append(&self, song_ids: Vec<String>) {
        self.core.send(Command::QueueAppend { song_ids });
    }

    pub fn queue_remove(&self, entry_ids: Vec<u64>) {
        self.core.send(Command::QueueRemove { entry_ids });
    }

    /// Move the entry, so that it ends at row `to` of the queue.
    pub fn queue_move(&self, entry_id: u64, to: u32) {
        self.core.send(Command::QueueMove {
            entry_id,
            to: to as usize,
        });
    }

    pub fn queue_clear(&self) {
        self.core.send(Command::QueueClear);
    }

    /// Mark a song, an album, or an artist as a favourite, or take the mark away.
    pub fn set_favourite(&self, kind: MarkKind, id: String, favourite: bool) {
        let kind = kind.into();
        self.core.send(if favourite {
            Command::Star { kind, id }
        } else {
            Command::Unstar { kind, id }
        });
    }

    /// Set the rating of a song from 1 to 5. A rating of 0 takes the rating away.
    pub fn set_rating(&self, song_id: String, rating: i32) {
        self.core.send(Command::SetRating { song_id, rating });
    }

    pub fn playlist_add_songs(&self, playlist_id: String, song_ids: Vec<String>) {
        self.core.send(Command::PlaylistAddSongs {
            id: playlist_id,
            song_ids,
        });
    }

    /// Create a private playlist with the songs.
    pub fn playlist_create(&self, name: String, song_ids: Vec<String>) {
        self.core.send(Command::PlaylistCreate {
            name,
            public: false,
            song_ids,
        });
    }

    /// Create a Navidrome smart playlist with the given criteria rules JSON.
    pub fn create_smart_playlist(
        &self,
        name: String,
        comment: String,
        public: bool,
        rules_json: String,
    ) {
        self.core.send(Command::SmartPlaylistCreate {
            name,
            comment,
            public,
            rules_json,
        });
    }

    /// Update a Navidrome smart playlist's metadata and criteria rules JSON.
    pub fn update_smart_playlist(
        &self,
        id: String,
        name: String,
        comment: String,
        public: bool,
        rules_json: String,
    ) {
        self.core.send(Command::SmartPlaylistUpdate {
            id,
            name,
            comment,
            public,
            rules_json,
        });
    }

    /// Rename a playlist of the user. The core trims the name. An empty name does nothing.
    pub fn playlist_rename(&self, playlist_id: String, name: String) {
        self.core.send(Command::PlaylistRename {
            id: playlist_id,
            name,
        });
    }

    /// Delete a playlist of the user on the server and in the cache.
    pub fn playlist_delete(&self, playlist_id: String) {
        self.core.send(Command::PlaylistDelete { id: playlist_id });
    }

    /// Remove the song at a row of a playlist of the user. A row that does not exist does nothing.
    pub fn playlist_remove_at(&self, playlist_id: String, row: u32) {
        self.core.send(Command::PlaylistRemoveAt {
            id: playlist_id,
            row: row as usize,
        });
    }

    /// Move the song at row `from` of a playlist of the user, so that it ends at row `to`.
    /// The cache changes first. The server gets the whole new order.
    pub fn playlist_move(&self, playlist_id: String, from: u32, to: u32) {
        self.core.send(Command::PlaylistMove {
            id: playlist_id,
            from: from as usize,
            to: to as usize,
        });
    }

    /// Make a playlist of the user public or private.
    pub fn playlist_set_public(&self, playlist_id: String, public: bool) {
        self.core.send(Command::PlaylistSetPublic {
            id: playlist_id,
            public,
        });
    }

    /// Create a private playlist with the songs of the queue.
    pub fn playlist_create_from_queue(&self, name: String) {
        self.core.send(Command::PlaylistCreateFromQueue {
            name,
            public: false,
        });
    }

    /// Export a playlist as a shareable code (`Update::PlaylistExport`).
    pub fn export_playlist_code(&self, id: String) {
        self.core.send(Command::PlaylistExport { id, file: None });
    }

    /// Resolve shared song IDs against the local cache and server.
    pub async fn share_lookup(&self, ids: Vec<String>) -> Result<ShareLookupView, LibraryError> {
        let total = unique_non_empty_count(&ids);
        let lookup = self.core.share_lookup(ids).await?;
        let found: Vec<SongRow> = lookup.found.iter().map(SongRow::from).collect();
        let missing_count = u32::try_from(total.saturating_sub(found.len())).unwrap_or(u32::MAX);
        let resolved_count = u32::try_from(lookup.resolved).unwrap_or(u32::MAX);
        Ok(ShareLookupView {
            found,
            missing_count,
            resolved_count,
        })
    }

    /// Resolve shared song IDs and apply them to the queue or a new playlist.
    /// Returns the number of resolved songs applied.
    pub async fn apply_shared_songs(
        &self,
        ids: Vec<String>,
        mode: ShareApplyMode,
    ) -> Result<u32, LibraryError> {
        let lookup = self.core.share_lookup(ids).await?;
        if lookup.found.is_empty() {
            return Ok(0);
        }
        let count = u32::try_from(lookup.found.len()).unwrap_or(u32::MAX);
        match mode {
            ShareApplyMode::ReplaceAndPlay => {
                self.core.send(Command::PlaySongs {
                    songs: lookup.found,
                    start: 0,
                });
            }
            ShareApplyMode::PlayNext => {
                self.core.send(Command::QueuePlayNextSongs {
                    songs: lookup.found,
                });
            }
            ShareApplyMode::Append => {
                self.core.send(Command::QueueAppendSongs {
                    songs: lookup.found,
                });
            }
            ShareApplyMode::CreatePlaylist { name } => {
                let song_ids = lookup.found.into_iter().map(|song| song.id).collect();
                self.core.send(Command::PlaylistCreate {
                    name,
                    public: false,
                    song_ids,
                });
            }
        }
        Ok(count)
    }

    /// Make an album, a playlist, or a song available offline. The files download in the folder of the app.
    /// In offline mode this does nothing but send the notice `OfflineNotPossible`. A pin that fails sends the notice `PinFailed`.
    /// The app sets the folder (`set_offline_settings`) before the first pin, so the core never asks for a folder.
    pub fn pin(&self, kind: PinKindView, item_id: String) {
        self.core.send(Command::Pin {
            kind: kind.into(),
            item_id,
        });
    }

    /// Resolve a song, an album, or a playlist into signed download targets for `MediaStore.Downloads`.
    pub async fn export_targets(
        &self,
        kind: PinKindView,
        item_id: String,
    ) -> Result<Vec<ExportTargetView>, LibraryError> {
        let targets = self.core.export_targets(kind.into(), item_id).await?;
        Ok(targets.into_iter().map(ExportTargetView::from).collect())
    }

    /// Take the pin away. The core deletes the files that no other pin needs. This needs no server.
    pub fn unpin(&self, kind: PinKindView, item_id: String) {
        self.core.send(Command::Unpin {
            kind: kind.into(),
            item_id,
        });
    }

    /// Set the folder and the quality of the offline files. The app sends the stored values at each start.
    /// `storage_directory` is empty for the default folder (`data_dir/offline`). `quality_key` is `original`, or a format and a bit rate
    /// such as `mp3@192`. An invalid value gives the default. `storage_chosen` shall be true, or a pin asks for a folder.
    pub fn set_offline_settings(
        &self,
        storage_directory: String,
        quality_key: String,
        storage_chosen: bool,
    ) {
        self.core.send(Command::SetOfflineSettings {
            storage_directory,
            quality_key,
            storage_chosen,
        });
    }

    /// Choose manual offline mode (`true`), or leave offline mode (`false`). The core does not store the choice:
    /// the app stores it and sends it at each start. Leaving probes the server at once, and it also ends the automatic offline mode.
    pub fn set_offline_mode(&self, manual: bool) {
        self.core.send(Command::SetOfflineMode(manual));
    }

    /// Set the interval between automatic server probes in offline mode, in milliseconds.
    pub fn set_offline_probe_interval(&self, ms: u64) {
        self.core.send(Command::SetOfflineProbeInterval(ms));
    }

    /// Report that the system lost network connectivity so the core switches immediately to automatic offline mode.
    pub fn report_network_lost(&self) {
        self.core.send(Command::ReportNetworkLost);
    }

    /// Confirm the offline storage folder when the core requested a folder choice.
    pub fn confirm_folder(&self, directory: String) {
        self.core.send(Command::ConfirmFolder { directory });
    }

    /// Cancel a pending folder choice.
    pub fn cancel_folder_choice(&self) {
        self.core.send(Command::CancelFolderChoice);
    }

    /// Move the offline files to another storage folder.
    pub fn change_storage_directory(&self, directory: String) {
        self.core
            .send(Command::ChangeStorageDirectory { directory });
    }

    /// Cancel an in-progress offline storage move.
    pub fn cancel_storage_move(&self) {
        self.core.send(Command::CancelStorageMove);
    }

    pub fn pause_downloads(&self) {
        self.core.send(Command::PauseDownloads);
    }

    pub fn resume_downloads(&self) {
        self.core.send(Command::ResumeDownloads);
    }

    /// Allow the downloads to use the network, or hold them (the stop reason `Metered`). The app sends the result of its rule
    /// "Download only on Wi-Fi" at each start and at each change of the network or of the setting. It is separate from the offline mode.
    /// A file in transfer stops, keeps its partial file, and goes on with a range request when the downloads run again.
    pub fn set_download_network_allowed(&self, allowed: bool) {
        self.core.send(Command::SetDownloadNetworkAllowed(allowed));
    }

    /// Set the most bytes that the downloaded files of all pins can hold. 0 means no limit. A pin that would go over the limit
    /// sends the notice `PinFailed` with the reason `OverLimit`. The limit never deletes files. The app sends it at each start.
    pub fn set_download_limit(&self, bytes: i64) {
        self.core.send(Command::SetDownloadLimit(bytes));
    }

    /// Try the files again that failed.
    pub fn retry_failed_downloads(&self) {
        self.core.send(Command::RetryFailedDownloads);
    }

    /// Download the files again that do not have the quality of the settings. The answer is a notice.
    pub fn redownload_all(&self) {
        self.core.send(Command::RedownloadAll);
    }

    /// The address of a cover for a size in pixels, or `None` without a server. Each call gives a new address
    /// (a new login salt), so the caller makes the cache key of the image from the id and the size. The address
    /// holds the login token: give it to the image loader and to nothing else. Do not log it.
    pub fn cover_url(&self, cover_art_id: String, size: i32) -> Option<String> {
        self.core.cover_url(&cover_art_id, size)
    }

    /// A range of the albums of the library cache. `total` is the number of all rows that match the filter.
    pub async fn albums(
        &self,
        filter: ListFilter,
        offset: i32,
        limit: i32,
    ) -> Result<AlbumPage, LibraryError> {
        let page = self
            .core
            .albums(filter.into(), page_request(offset, limit))
            .await?;
        Ok(page.into())
    }

    pub async fn artists(
        &self,
        filter: ListFilter,
        offset: i32,
        limit: i32,
    ) -> Result<ArtistPage, LibraryError> {
        let page = self
            .core
            .artists(filter.into(), page_request(offset, limit))
            .await?;
        Ok(page.into())
    }

    pub async fn songs(
        &self,
        filter: ListFilter,
        offset: i32,
        limit: i32,
    ) -> Result<SongPage, LibraryError> {
        let page = self
            .core
            .songs(filter.into(), page_request(offset, limit))
            .await?;
        Ok(page.into())
    }

    pub async fn genres(
        &self,
        filter: ListFilter,
        offset: i32,
        limit: i32,
    ) -> Result<GenrePage, LibraryError> {
        let page = self
            .core
            .genres(filter.into(), page_request(offset, limit))
            .await?;
        Ok(page.into())
    }

    pub async fn playlists(
        &self,
        filter: ListFilter,
        offset: i32,
        limit: i32,
    ) -> Result<PlaylistPage, LibraryError> {
        let user_name = self.user_name();
        let page = self
            .core
            .playlists(filter.into_query(&user_name), page_request(offset, limit))
            .await?;
        Ok(PlaylistPage::new(page, &user_name))
    }

    /// The pins, sorted by name without regard to case.
    pub async fn pins(&self) -> Vec<PinRow> {
        self.core.pins().await.iter().map(PinRow::from).collect()
    }

    /// The state of the songs that a pin needs. A song that no pin needs has no row in the answer.
    pub async fn song_states(&self, song_ids: Vec<String>) -> Vec<SongStateRow> {
        let snapshot = self.core.offline_snapshot().await;
        song_ids
            .into_iter()
            .filter_map(|song_id| {
                let state = snapshot.songs.get(&song_id)?.into();
                Some(SongStateRow { song_id, state })
            })
            .collect()
    }

    /// The state of every song that a pin needs. The lists use it for the state icons of their rows.
    pub async fn all_song_states(&self) -> Vec<SongStateRow> {
        let snapshot = self.core.offline_snapshot().await;
        snapshot
            .songs
            .iter()
            .map(|(song_id, song)| SongStateRow {
                song_id: song_id.clone(),
                state: song.into(),
            })
            .collect()
    }

    /// The free bytes of the disk that holds the offline files, or -1 when the core cannot read them.
    pub async fn offline_free_bytes(&self) -> i64 {
        self.core.offline_free_bytes().await
    }

    /// The path of the offline file of a cover, or `None` when the downloads hold no file for it.
    pub async fn cover_offline_file(&self, cover_art_id: String) -> Option<String> {
        self.core.cover_art_offline_file(cover_art_id).await
    }

    /// The sections of a list: the letter and the offset of the first row of each, in the order of the list.
    /// The answer is empty when the list is not sorted by name. The rows of the same list have the same letters in `section`.
    pub async fn sections(
        &self,
        kind: ListKind,
        filter: ListFilter,
    ) -> Result<Vec<SectionStart>, LibraryError> {
        let query = filter.into_query(&self.user_name());
        let sections = self.core.sections(kind.into(), query).await?;
        Ok(sections.into_iter().map(SectionStart::from).collect())
    }

    /// One album of the library cache, or `None` when the cache has no album with the id.
    pub async fn album(&self, id: String) -> Result<Option<AlbumRow>, LibraryError> {
        Ok(self.core.album(id).await?.as_ref().map(AlbumRow::from))
    }

    /// One artist of the library cache, or `None` when the cache has no artist with the id.
    pub async fn artist(&self, id: String) -> Result<Option<ArtistRow>, LibraryError> {
        let page = self
            .core
            .artists(artist_query(&id), page_request(0, 1))
            .await?;
        Ok(page.items.first().map(ArtistRow::from))
    }

    /// Cached information about an artist (biography, links, similar artists).
    pub async fn artist_info(&self, artist_id: String) -> Result<ArtistInfoResult, LibraryError> {
        let view = self.core.artist_info(artist_id).await?;
        Ok(ArtistInfoResult::from(&view))
    }

    /// Ask the server for information about an artist and store it in the cache.
    /// Returns the cached view if offline or if the cached entry is still fresh.
    pub async fn refresh_artist_info(
        &self,
        artist_id: String,
        count: u32,
    ) -> Result<ArtistInfoResult, LibraryError> {
        let view = match self.core.refresh_artist_info(artist_id.clone()).await? {
            Some(view) => view,
            None => self.core.artist_info(artist_id).await?,
        };
        let mut result = ArtistInfoResult::from(&view);
        if count > 0 && result.similar_artists.len() > count as usize {
            result.similar_artists.truncate(count as usize);
        }
        Ok(result)
    }

    /// One playlist of the library cache, or `None` when the cache has no playlist with the id.
    pub async fn playlist(&self, id: String) -> Result<Option<PlaylistRow>, LibraryError> {
        let user_name = self.user_name();
        Ok(self
            .core
            .playlist(id)
            .await?
            .as_ref()
            .map(|playlist| PlaylistRow::new(playlist, &user_name)))
    }

    /// All song IDs of a list (up to `MAX_LIST_SONGS`).
    pub async fn song_ids(&self, filter: ListFilter) -> Result<Vec<String>, LibraryError> {
        let (ids, _) = self.list_song_ids(filter, 0).await?;
        Ok(ids)
    }

    /// Full metadata details for a song from the cache or server.
    pub async fn song_details(&self, song_id: String) -> Result<Option<SongDetailsView>, LibraryError> {
        let details = self.core.song_details(vec![song_id]).await?;
        Ok(details.found.first().map(SongDetailsView::from))
    }

    /// The album list of a kind as the cache holds it. It is empty before the first refresh.
    pub async fn home_albums(&self, kind: AlbumListKind) -> Result<Vec<AlbumRow>, LibraryError> {
        let list = self.core.home_albums(kind.api_name().to_owned()).await?;
        Ok(list.albums.iter().map(AlbumRow::from).collect())
    }

    /// Ask the server for the album list of a kind. The answer is `None` when no request was needed:
    /// the cached list is young enough and `force` is false.
    pub async fn refresh_home_albums(
        &self,
        kind: AlbumListKind,
        force: bool,
    ) -> Result<Option<Vec<AlbumRow>>, LibraryError> {
        let list = self
            .core
            .refresh_home_albums(kind.api_name().to_owned(), force)
            .await?;
        Ok(list.map(|list| list.albums.iter().map(AlbumRow::from).collect()))
    }

    /// Ask the server for a page of albums of a kind without updating the home list cache.
    pub async fn home_albums_page(
        &self,
        kind: AlbumListKind,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<AlbumRow>, LibraryError> {
        let list = self
            .core
            .home_albums_page(kind.api_name().to_owned(), limit, offset)
            .await?;
        Ok(list.albums.iter().map(AlbumRow::from).collect())
    }

    /// Ask the server to search. An empty text gives an empty result.
    pub async fn search(
        &self,
        text: String,
        sort: Option<SortOrder>,
    ) -> Result<SearchView, LibraryError> {
        let spec = sort.map(SortSpec::from).unwrap_or_default();
        let mut results = self.core.search(text, spec.clone()).await?;
        flutterplay_store::sort_songs(&mut results.songs, &spec);
        Ok(results.into())
    }

    /// Read the bookmarks of the user from the server. Fails in offline mode.
    pub async fn bookmarks(&self) -> Result<Vec<BookmarkView>, LibraryError> {
        let list = self.core.bookmarks().await?;
        Ok(list.iter().map(BookmarkView::from).collect())
    }

    /// Save a bookmark for the current song at its current playback position.
    pub fn bookmark_current(&self, comment: String) {
        self.core.send(Command::BookmarkCurrent { comment });
    }

    /// Create or update a bookmark for `song_id` at `position_ms`.
    pub fn create_bookmark(&self, song_id: String, position_ms: i64, comment: String) {
        self.core.send(Command::CreateBookmark {
            song_id,
            position_ms,
            comment,
        });
    }

    /// Delete the bookmark for `song_id`.
    pub fn delete_bookmark(&self, song_id: String) {
        self.core.send(Command::DeleteBookmark { song_id });
    }

    /// Read the internet radio stations from the server. Fails in offline mode.
    pub async fn radio_stations(&self) -> Result<Vec<RadioStationView>, LibraryError> {
        let list = self.core.radio_stations().await?;
        {
            let mut urls = lock_set(&self.radio_urls);
            for station in &list {
                if !station.stream_url.is_empty() {
                    urls.insert(station.stream_url.clone());
                }
            }
        }
        Ok(list.iter().map(RadioStationView::from).collect())
    }

    /// Play an internet radio station.
    pub fn play_radio(
        &self,
        station_id: String,
        name: String,
        stream_url: String,
        cover_art_id: String,
    ) {
        if !stream_url.is_empty() {
            lock_set(&self.radio_urls).insert(stream_url.clone());
        }
        self.core.send(Command::PlayRadio {
            station_id,
            name,
            stream_url,
            cover_art_id,
        });
    }

    /// Create an internet radio station on the server.
    pub fn create_radio_station(&self, name: String, stream_url: String, home_page_url: String) {
        self.core.send(Command::CreateRadioStation {
            name,
            stream_url,
            home_page_url,
        });
    }

    /// Update an internet radio station on the server.
    pub fn update_radio_station(
        &self,
        id: String,
        name: String,
        stream_url: String,
        home_page_url: String,
    ) {
        self.core.send(Command::UpdateRadioStation {
            id,
            name,
            stream_url,
            home_page_url,
        });
    }

    /// Delete an internet radio station on the server.
    pub fn delete_radio_station(&self, id: String) {
        self.core.send(Command::DeleteRadioStation { id });
    }

    /// Play and resume a bookmarked song at `position_ms`.
    pub async fn play_bookmark(
        &self,
        song_id: String,
        position_ms: i64,
    ) -> Result<(), LibraryError> {
        let details = self.core.song_details(vec![song_id.clone()]).await?;
        let song = details
            .found
            .into_iter()
            .next()
            .ok_or_else(|| LibraryError::Failed {
                kind: ProblemKind::Internal,
                detail: format!("Song not found: {song_id}"),
            })?;
        self.core.send(Command::PlayBookmark {
            song: Box::new(song),
            position_ms,
        });
        Ok(())
    }

    /// Return all plays of the history in the order of `sort`.
    pub async fn play_history(
        &self,
        sort: SortOrder,
    ) -> Result<Vec<PlayHistoryEntryView>, LibraryError> {
        let spec = effective_sort(SortContext::History, &sort.into());
        let entries = self.core.play_history(spec).await?;
        Ok(entries.iter().map(PlayHistoryEntryView::from).collect())
    }

    /// Remove all plays from the play history.
    pub fn clear_plays(&self) {
        self.core.send(Command::ClearPlays);
    }

    /// Return listening statistics for plays between `since_ms` and `until_ms` (0 or less disables a bound).
    pub async fn listening_stats(
        &self,
        since_ms: i64,
        until_ms: i64,
        limit: i32,
    ) -> Result<ListeningStatsView, LibraryError> {
        let report = self.core.listening_stats(since_ms, until_ms, limit).await?;
        Ok(ListeningStatsView::from(&report))
    }

    pub fn group_host(
        &self,
        group_name: String,
        display_name: String,
        mode: GroupModeView,
        port: u16,
    ) {
        self.core.send(Command::GroupHost {
            group_name,
            display_name,
            mode: mode.into(),
            port,
        });
    }

    pub fn group_join(&self, address: String, port: u16, key: String, name: String) {
        self.core.send(Command::GroupJoin {
            address,
            port,
            key,
            name,
        });
    }

    pub fn group_leave(&self) {
        self.core.send(Command::GroupLeave);
    }

    pub fn group_set_mode(&self, mode: GroupModeView) {
        self.core.send(Command::GroupSetMode(mode.into()));
    }

    pub fn group_kick(&self, member_id: u32) {
        self.core.send(Command::GroupKick { member_id });
    }

    pub fn group_set_mute(&self, muted: bool) {
        self.core.send(Command::GroupSetMute(muted));
    }

    pub fn group_set_latency_offset(&self, offset_ms: i32) {
        self.core.send(Command::GroupSetLatencyOffset(offset_ms));
    }

    pub fn group_resend(&self) {
        self.core.send(Command::GroupResend);
    }

    pub fn group_suggest(&self, song: GroupSongView) {
        self.core.send(Command::GroupSuggest {
            song: Box::new(song.into()),
        });
    }

    pub fn group_accept(&self, suggestion_id: u64, at_end: bool) {
        self.core.send(Command::GroupAccept {
            suggestion_id,
            at_end,
        });
    }

    pub fn group_reject(&self, suggestion_id: u64) {
        self.core.send(Command::GroupReject { suggestion_id });
    }

    pub fn group_withdraw(&self, suggestion_id: u64) {
        self.core.send(Command::GroupWithdraw { suggestion_id });
    }

    pub fn group_remove(&self, item_id: u64) {
        self.core.send(Command::GroupRemove { item_id });
    }

    pub fn group_move(&self, item_id: u64, after_item_id: u64) {
        self.core.send(Command::GroupMove {
            item_id,
            after_item_id,
        });
    }

    pub fn group_play_item(&self, item_id: u64) {
        self.core.send(Command::GroupPlayItem { item_id });
    }

    pub fn group_clear(&self) {
        self.core.send(Command::GroupClear);
    }

    pub fn group_start_browsing(&self) {
        self.core.send(Command::GroupStartBrowsing);
    }

    pub fn group_stop_browsing(&self) {
        self.core.send(Command::GroupStopBrowsing);
    }
}

impl CoreHandle {
    /// The user name of the open session. It is empty without a session.
    fn user_name(&self) -> String {
        lock(&self.session).user_name.clone()
    }

    /// The ids of the songs of a list, paginated across the full list, and the clamped start row.
    pub(crate) async fn list_song_ids(
        &self,
        filter: ListFilter,
        row: i32,
    ) -> Result<(Vec<String>, i32), LibraryError> {
        const PAGE_SIZE: i32 = 2000;
        let query: flutterplay_store::LibraryQuery = filter.into();
        let first_page = self
            .core
            .songs(query.clone(), page_request(0, PAGE_SIZE))
            .await?;
        let total = first_page.total_count.max(0);
        let mut ids = Vec::with_capacity(usize::try_from(total).unwrap_or(0));
        ids.extend(first_page.items.into_iter().map(|song| song.id));
        let mut offset = i32::try_from(ids.len()).unwrap_or(total);
        while offset < total {
            let page = self
                .core
                .songs(query.clone(), page_request(offset, PAGE_SIZE))
                .await?;
            if page.items.is_empty() {
                break;
            }
            offset += i32::try_from(page.items.len()).unwrap_or(0);
            ids.extend(page.items.into_iter().map(|song| song.id));
        }
        let start = clamp_start_row(ids.len(), row);
        Ok((ids, start))
    }
}

/// Clamps `row` to `[0, len - 1]`, or `0` when the list is empty.
fn clamp_start_row(len: usize, row: i32) -> i32 {
    let max_index = i32::try_from(len.saturating_sub(1)).unwrap_or(i32::MAX);
    row.clamp(0, max_index)
}

/// True when the address of the application text uses a connection without TLS (the core rule: no scheme means https).
#[uniffi::export]
pub fn address_uses_plain_http(url: String) -> bool {
    flutterplay_core::is_plain_http(&url)
}

/// True when the core accepts the address (as typed) as the address of a server.
#[uniffi::export]
pub fn address_is_valid(url: String) -> bool {
    flutterplay_core::is_valid_address(&url)
}

fn lock(session: &Mutex<SessionState>) -> MutexGuard<'_, SessionState> {
    session
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn lock_set(set: &Mutex<HashSet<String>>) -> MutexGuard<'_, HashSet<String>> {
    set.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn record_queue_radio_urls(
    radio_urls: &Mutex<HashSet<String>>,
    diff: &ListDiff<flutterplay_queue::QueueEntry>,
) {
    let entries = match diff {
        ListDiff::Reset(items) => items.as_slice(),
        ListDiff::Insert { items, .. } => items.as_slice(),
        ListDiff::Change { item, .. } => std::slice::from_ref(item),
        ListDiff::Remove { .. } | ListDiff::Move { .. } => return,
    };
    let mut urls = lock_set(radio_urls);
    for entry in entries {
        if entry.song.is_radio() {
            urls.insert(entry.song.stream_url.clone());
        }
    }
}

fn allows_request(session: &SessionState, radio_urls: &HashSet<String>, url: &str) -> bool {
    let Ok(parsed) = Url::parse(url) else {
        return false;
    };
    match parsed.scheme() {
        "https" => true,
        "http" => {
            (session.phase == SessionPhase::Ready
                && Url::parse(&session.server_url)
                    .is_ok_and(|server| same_origin(&server, &parsed)))
                || radio_urls.contains(url)
        }
        _ => false,
    }
}

/// The scheme, the host, and the port (the default port of the scheme when the address has none).
fn same_origin(a: &Url, b: &Url) -> bool {
    a.scheme() == b.scheme()
        && a.host_str() == b.host_str()
        && a.port_or_known_default() == b.port_or_known_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{
        Collector, NoSecrets, SilentPlayer, plain_filter, until_async, wait_for,
    };

    fn ready(server_url: &str) -> SessionState {
        SessionState {
            phase: SessionPhase::Ready,
            server_url: server_url.to_owned(),
            ..SessionState::default()
        }
    }

    #[test]
    fn start_row_is_clamped_within_list_bounds() {
        assert_eq!(clamp_start_row(10, 4), 4);
        assert_eq!(clamp_start_row(10, 40), 9);
        assert_eq!(clamp_start_row(0, 3), 0);
        assert_eq!(clamp_start_row(9000, -1), 0);
        assert_eq!(clamp_start_row(9000, 8999), 8999);
    }

    #[test]
    fn https_is_always_allowed_and_other_schemes_never() {
        let session = SessionState::default();
        let radio = HashSet::new();
        assert!(allows_request(&session, &radio, "https://music.example/rest/ping"));
        assert!(!allows_request(&session, &radio, "ftp://music.example/file"));
        assert!(!allows_request(&session, &radio, "not a url"));
    }

    #[test]
    fn http_is_allowed_only_for_the_origin_of_the_open_session_or_known_radio() {
        let session = ready("http://192.0.2.10:4533");
        let mut radio = HashSet::new();
        radio.insert("http://radio.example/live".to_owned());
        assert!(allows_request(
            &session,
            &radio,
            "http://192.0.2.10:4533/rest/stream?id=1"
        ));
        assert!(!allows_request(
            &session,
            &radio,
            "http://192.0.2.10:4534/rest/stream"
        ));
        assert!(!allows_request(
            &session,
            &radio,
            "http://192.0.2.11:4533/rest/stream"
        ));
        assert!(allows_request(
            &session,
            &radio,
            "https://192.0.2.10:4533/rest/stream"
        ));
        assert!(allows_request(&session, &radio, "http://radio.example/live"));
        assert!(!allows_request(
            &session,
            &radio,
            "http://other.example/stream"
        ));
    }

    #[test]
    fn http_is_refused_without_an_open_session() {
        let mut session = ready("http://192.0.2.10:4533");
        let radio = HashSet::new();
        session.phase = SessionPhase::Connecting;
        assert!(!allows_request(
            &session,
            &radio,
            "http://192.0.2.10:4533/rest/ping"
        ));
        assert!(!allows_request(
            &SessionState::default(),
            &radio,
            "http://192.0.2.10:4533/rest/ping"
        ));
    }

    #[test]
    fn the_default_port_of_the_scheme_counts() {
        let session = ready("http://music.example");
        let radio = HashSet::new();
        assert!(allows_request(
            &session,
            &radio,
            "http://music.example:80/rest/ping"
        ));
        assert!(allows_request(&session, &radio, "http://MUSIC.example/rest/ping"));
        assert!(!allows_request(
            &session,
            &radio,
            "http://music.example:8080/rest/ping"
        ));
    }

    #[test]
    fn an_address_with_no_scheme_uses_https() {
        assert!(!address_uses_plain_http("music.example".to_owned()));
        assert!(address_uses_plain_http("http://music.example".to_owned()));
        assert!(address_uses_plain_http("HTTP://music.example".to_owned()));
    }

    #[test]
    fn an_address_needs_a_host() {
        assert!(address_is_valid("music.example:4533".to_owned()));
        assert!(address_is_valid("http://192.0.2.10:4533".to_owned()));
        assert!(!address_is_valid(String::new()));
        assert!(!address_is_valid("http://".to_owned()));
        assert!(!address_is_valid("ftp://music.example".to_owned()));
    }

    #[test]
    fn the_shuffle_command_changes_the_player_state_and_the_up_next_order() {
        let directory =
            std::env::temp_dir().join(format!("flutterplay-shuffle-{}", std::process::id()));
        let folder = |name: &str| directory.join(name).display().to_string();
        let paths = AppPaths {
            data_dir: folder("data"),
            cache_dir: folder("cache"),
            config_dir: folder("config"),
            download_dir: folder("downloads"),
        };
        let collector = Arc::new(Collector::default());
        let handle = CoreHandle::start(
            paths,
            Arc::new(NoSecrets),
            Arc::new(SilentPlayer),
            Arc::new(SilentPlayer),
            collector.clone(),
            None,
            None,
        );
        let songs: Vec<flutterplay_types::Song> = (0..20)
            .map(|number| flutterplay_types::Song {
                id: format!("song-{number}"),
                title: format!("Song {number}"),
                ..flutterplay_types::Song::default()
            })
            .collect();
        handle.core.send(Command::PlaySongs { songs, start: 0 });
        wait_for("the order of the rows", || {
            collector
                .last_up_next()
                .is_some_and(|order| order.len() == 19)
        });
        let rows = collector.last_up_next().expect("an order");
        assert!(rows.windows(2).all(|pair| pair[0] < pair[1]));

        handle.set_shuffle(true);
        wait_for("the shuffle", || {
            collector.last_player().is_some_and(|player| player.shuffle)
                && collector.last_up_next().is_some_and(|order| order != rows)
        });
        let mut sorted = collector.last_up_next().expect("an order");
        sorted.sort_unstable();
        assert_eq!(sorted, rows);

        handle.set_shuffle(false);
        wait_for("the shuffle off", || {
            collector
                .last_player()
                .is_some_and(|player| !player.shuffle)
                && collector.last_up_next().is_some_and(|order| order == rows)
        });
        let _ = std::fs::remove_dir_all(&directory);
    }

    /// The playlist calls change the server and the cache. A refused write gives a message. A playlist of another user is read only.
    #[test]
    fn the_playlist_calls_change_the_playlists_and_a_refused_write_gives_a_message() {
        use flutterplay_testserver::{FakeServer, PlaylistInput, StateUpdate};

        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        let server = runtime
            .block_on(FakeServer::start_default())
            .expect("the fake server (set FLUTTERPLAY_FAKESERVER)");
        runtime
            .block_on(server.set_playlist(&PlaylistInput {
                id: "pb".to_owned(),
                name: "Bob mix".to_owned(),
                owner: Some("bob".to_owned()),
                is_public: true,
                song_ids: vec!["s0-0-0".to_owned()],
            }))
            .expect("the playlist of another user");
        let directory = tempfile::tempdir().expect("a folder");
        let folder = |name: &str| directory.path().join(name).display().to_string();
        let collector = Arc::new(Collector::default());
        let handle = CoreHandle::start(
            AppPaths {
                data_dir: folder("data"),
                cache_dir: folder("cache"),
                config_dir: folder("config"),
                download_dir: folder("downloads"),
            },
            Arc::new(NoSecrets),
            Arc::new(SilentPlayer),
            Arc::new(SilentPlayer),
            collector.clone(),
            None,
            None,
        );
        handle.sign_in(
            server.base_url().to_owned(),
            server.user().to_owned(),
            server.password().to_owned(),
            true,
        );
        wait_for("the session", || collector.session_ready());
        let playlists = |own: bool| {
            let handle = &handle;
            async move {
                handle
                    .playlists(plain_filter(own), 0, 50)
                    .await
                    .map(|page| page.rows)
                    .unwrap_or_default()
            }
        };
        until_async(&runtime, "the synced playlists", || async {
            playlists(false).await.len() == 3
        });

        // The playlist of bob is in the list, and it is not owned. The filter of the own playlists leaves it out.
        let all = runtime.block_on(playlists(false));
        let bob = all.iter().find(|row| row.id == "pb").expect("bob mix");
        assert!(!bob.owned && bob.is_public);
        let own = runtime.block_on(playlists(true));
        assert_eq!(own.len(), 2);
        assert!(own.iter().all(|row| row.owned));

        // Create, rename, make public.
        let songs: Vec<String> = runtime
            .block_on(handle.songs(plain_filter(false), 0, 3))
            .expect("songs")
            .rows
            .into_iter()
            .map(|row| row.id)
            .collect();
        handle.playlist_create("Road".to_owned(), songs.clone());
        until_async(&runtime, "the new playlist", || async {
            playlists(true).await.iter().any(|row| row.name == "Road")
        });
        let road = runtime
            .block_on(playlists(true))
            .into_iter()
            .find(|row| row.name == "Road")
            .expect("Road");
        assert!(!road.is_public && road.song_count == 3);
        handle.playlist_rename(road.id.clone(), "  Trip ".to_owned());
        handle.playlist_set_public(road.id.clone(), true);
        until_async(&runtime, "the rename and the public state", || async {
            handle
                .playlist(road.id.clone())
                .await
                .ok()
                .flatten()
                .is_some_and(|row| row.name == "Trip" && row.is_public)
        });

        // Remove a song and move a song. The songs of the playlist keep the order that the calls give.
        let ids_of = |id: String| {
            let handle = &handle;
            async move {
                let mut filter = plain_filter(false);
                filter.playlist_id = id;
                handle
                    .songs(filter, 0, 10)
                    .await
                    .map(|page| page.rows.into_iter().map(|row| row.id).collect::<Vec<_>>())
                    .unwrap_or_default()
            }
        };
        handle.playlist_remove_at(road.id.clone(), 0);
        until_async(&runtime, "the removed song", || async {
            ids_of(road.id.clone()).await == songs[1..]
        });
        handle.playlist_move(road.id.clone(), 0, 1);
        until_async(&runtime, "the moved song", || async {
            ids_of(road.id.clone()).await == [songs[2].clone(), songs[1].clone()]
        });
        let server_ids = runtime
            .block_on(server.state())
            .expect("the state")
            .playlists
            .into_iter()
            .find(|playlist| playlist.id == road.id)
            .expect("Road on the server")
            .song_ids;
        assert_eq!(server_ids, [songs[2].clone(), songs[1].clone()]);

        // Add songs: the core says so.
        handle.playlist_add_songs(road.id.clone(), vec![songs[0].clone()]);
        wait_for("the message for the added song", || {
            collector.notices().iter().any(|notice| {
                matches!(
                    notice,
                    crate::notices::NoticeView::SongsAdded { count: 1, .. }
                )
            })
        });

        // A refused write gives a message, and the playlist stays as it was.
        runtime
            .block_on(server.set_state(&StateUpdate {
                failing_endpoint: Some("updatePlaylist".to_owned()),
                ..StateUpdate::default()
            }))
            .expect("the failing endpoint");
        handle.playlist_rename(road.id.clone(), "Never".to_owned());
        wait_for("the message for the refused write", || {
            collector.notices().iter().any(|notice| {
                matches!(
                    notice,
                    crate::notices::NoticeView::PlaylistFailed {
                        reason: crate::notices::FailureReason::Refused
                    }
                )
            })
        });
        let name = runtime
            .block_on(handle.playlist(road.id.clone()))
            .expect("the playlist")
            .map(|row| row.name);
        assert_eq!(name.as_deref(), Some("Trip"));
        runtime
            .block_on(server.set_state(&StateUpdate {
                failing_endpoint: Some(String::new()),
                ..StateUpdate::default()
            }))
            .expect("the endpoint works again");

        // Delete.
        handle.playlist_delete(road.id.clone());
        until_async(&runtime, "the deleted playlist", || async {
            !playlists(true).await.iter().any(|row| row.id == road.id)
        });
    }

    #[test]
    fn search_sorts_songs_and_refresh_library_updates_last_sync() {
        use flutterplay_testserver::FakeServer;

        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        let server = runtime
            .block_on(FakeServer::start_default())
            .expect("the fake server (set FLUTTERPLAY_FAKESERVER)");
        let directory = tempfile::tempdir().expect("a folder");
        let folder = |name: &str| directory.path().join(name).display().to_string();
        let collector = Arc::new(Collector::default());
        let handle = CoreHandle::start(
            AppPaths {
                data_dir: folder("data"),
                cache_dir: folder("cache"),
                config_dir: folder("config"),
                download_dir: folder("downloads"),
            },
            Arc::new(NoSecrets),
            Arc::new(SilentPlayer),
            Arc::new(SilentPlayer),
            collector.clone(),
            None,
            None,
        );
        handle.sign_in(
            server.base_url().to_owned(),
            server.user().to_owned(),
            server.password().to_owned(),
            true,
        );
        wait_for("the session and initial sync", || {
            collector.last_session().is_some_and(|session| {
                session.phase == crate::session::PhaseView::Ready
                    && !session.syncing
                    && session.last_sync.is_some()
            })
        });
        let initial_sync = collector
            .last_session()
            .and_then(|s| s.last_sync)
            .expect("last_sync");
        assert!(!initial_sync.is_empty());

        // Search with ascending and descending title sort.
        let asc = runtime
            .block_on(handle.search(
                "Song".to_owned(),
                Some(SortOrder {
                    field: "title".to_owned(),
                    descending: false,
                }),
            ))
            .expect("ascending search");
        assert!(asc.songs.len() >= 2);
        assert!(
            asc.songs
                .windows(2)
                .all(|pair| pair[0].title.to_lowercase() <= pair[1].title.to_lowercase())
        );

        let desc = runtime
            .block_on(handle.search(
                "Song".to_owned(),
                Some(SortOrder {
                    field: "title".to_owned(),
                    descending: true,
                }),
            ))
            .expect("descending search");
        assert_eq!(desc.songs.len(), asc.songs.len());
        assert_ne!(desc.songs[0].id, asc.songs[0].id);

        // Force a library refresh and verify it completes with last_sync set.
        handle.refresh_library(true);
        wait_for("refresh_library syncs", || {
            collector
                .last_session()
                .is_some_and(|session| !session.syncing && session.last_sync.is_some())
        });
    }

    #[test]
    fn artist_info_loads_from_cache_and_refreshes_from_server() {
        let fixture = crate::test_support::Fixture::start(
            flutterplay_testserver::FakeServerOptions::default(),
        );
        crate::test_support::until_plain("the synced artists", || async {
            fixture
                .handle
                .artists(crate::test_support::plain_filter(false), 0, 10)
                .await
                .is_ok_and(|page| !page.rows.is_empty())
        });
        let artists = crate::test_support::block_on(fixture.handle.artists(
            crate::test_support::plain_filter(false),
            0,
            10,
        ))
        .expect("artists");
        let artist_id = artists
            .rows
            .first()
            .expect("at least one artist")
            .id
            .clone();

        // Cache is empty before refresh.
        let cached = crate::test_support::block_on(fixture.handle.artist_info(artist_id.clone()))
            .expect("artist_info");
        assert_eq!(cached.fetched_at_ms, 0);
        assert!(cached.biography.is_empty());

        // Refresh fetches from the server and caches it.
        let refreshed = crate::test_support::block_on(
            fixture.handle.refresh_artist_info(artist_id.clone(), 20),
        )
        .expect("refresh_artist_info");
        assert!(refreshed.fetched_at_ms > 0);
        assert!(
            !refreshed.biography.is_empty()
                || !refreshed.last_fm_url.is_empty()
                || !refreshed.musicbrainz_id.is_empty()
                || !refreshed.similar_artists.is_empty()
        );

        // Subsequent artist_info returns the cached data.
        let after = crate::test_support::block_on(fixture.handle.artist_info(artist_id.clone()))
            .expect("artist_info after refresh");
        assert_eq!(after, refreshed);

        // A second refresh within the lifetime returns the cached entry cleanly.
        let limited =
            crate::test_support::block_on(fixture.handle.refresh_artist_info(artist_id, 1))
                .expect("refresh_artist_info with limit");
        assert!(limited.similar_artists.len() <= 1);
    }
}
