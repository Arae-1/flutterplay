// SPDX-License-Identifier: GPL-3.0-or-later
//! `Core` and its actor. One task owns the session, the sync, and the playback controller. It reads one channel of messages:
//! commands, events of the player, and results of background tasks. A result carries the run number of the attempt that started it.
//! The actor drops a result of an old run (`m_connectRun` and `m_run` of the C++ code).

use std::collections::{HashMap, HashSet, VecDeque};
use std::future::Future;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use flutterplay_api::{
    ApiTransport, ConfirmedOrigins, HttpTransport, NativeClient, ReqwestTransport, SubsonicClient,
};
use flutterplay_group::{
    ControllerEvent as GroupControllerEvent, GroupMode, GroupPlayback, GroupPlaybackConfig,
    GroupPlaybackEvent, Placement, PlaybackControl, RepeatMode as GroupRepeat, SongCheck, SongInfo,
};
use flutterplay_group_discovery::Availability;
use flutterplay_offline::{
    AsyncRuntime, MoveProgress, OfflineDownloaderEvent, OfflineManager, OfflineManagerEvent,
    OfflineMode, OfflineModeEvent, OfflineModeState, OfflineSettings, OfflineStorage,
    ReqwestDownloader, RootProblem, StorageMoveError, TokioRuntime, WriteQueue, WriteQueueEvent,
};
use flutterplay_platform::{
    AudioDeviceInfo, AudioOutputSettings, AudioPlayer, EngineState, EqSettings, LoadRequest,
    NextTrack, PlayerCaps, PlayerEvents, PositionSample, SecretError, SecretStore, StreamInfo,
};
use flutterplay_playback::{
    AudioPlayerDeck, ControllerEvent, ControllerTimerCommand, DeckId, EngineEvent, EqualizerPreset,
    PlaybackController, SleepTimer, SleepTimerOutput, built_in_equalizer_presets, equalizer,
};
use flutterplay_queue::{
    PlayOrderEntry, PlayQueue, PlayQueueSync, PlayQueueSyncTiming, QueueDiff, RepeatMode,
    SavePayload, SyncOutput, SyncTimer, TimerCommand,
};
use flutterplay_store::{
    LibraryEntity, LibraryItem, LibraryQuery, LibraryStore, PlayQueueCopy, PlayQueueCopyStore,
    ProfileStore, ScrobbleAccount, ScrobbleStore, SortSpec, sort_field,
};
use flutterplay_types::{
    ApiError, ApiResult, ErrorKind, ItemKind, MetadataConfig, ServerInfo, ServerPlayQueue,
    ServerProfile, Song,
};
use tokio::runtime::{Builder, Handle, Runtime};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

use crate::covers::CoverArtCache;
use crate::group_control::{GroupControl, SharedController, Wake};
use crate::library::LibraryDb;
use crate::listdiff::ListDiff;
use crate::lrclib::LrclibClient;
use crate::lyrics::{LyricsState, OfflineLyricsFetcher};
use crate::metadata::MetadataResolver;
use crate::playlist_writes::{self, PlaylistAnswer};
use crate::queries::fetch_songs;
use crate::queue_filler::{Begin, QueueFiller, bare_song_ids, filled, lookup_songs};
use crate::queue_sync::SyncTimers;
use crate::quit::{QUIT_WAIT, QuitStep, QuitWait};
#[cfg(test)]
#[cfg(test)]
use crate::scrobble::ScaledTrackerClock;
use crate::scrobble::{ScrobbleAction, ScrobbleTarget, Scrobbler, SharedTrackerClock};
use crate::similar::{SIMILAR_SONG_COUNT, similar_queue};
use crate::stream_urls::{StreamQuality, normalized_http_url, stream_bit_rate};
use crate::sync::{LibrarySync, STATE_SYNCED_AT, SyncEvent, now_iso_utc};
use crate::types::{
    Command, CommandId, CoreConfig, CoreError, DownloadsState, EqualizerState, ErrorCode,
    FoundGroup, FoundGroupStatus, GroupClock, GroupEvent, GroupMember, GroupQueueItem, GroupRole,
    GroupSong, GroupState, GroupSuggestion, Mark, MarkChange, MarkFailure, Notice, NoticeCode,
    OfflineKind, OfflineState, PinError, PinFailure, PinKind, PinRequest, Platform, PlayerError,
    PlayerErrorCode, PlayerFactory, PlayerState, ReplayGainSettings, ScrobbleAccountInfo,
    ScrobbleState, SessionPhase, SessionState,
    SleepTimerState, SongDetails, StoredOfflineSettings, SyncPhase, TrackerClockHandle, Update,
};
#[cfg(any(test, feature = "test-hooks"))]
use crate::types::WriteTimings;
use crate::types::{PlaylistEvent, PlaylistExport, PlaylistExportError};

/// The seconds between two writes of the queue to the server while a song plays, if the user sets none.
const DEFAULT_QUEUE_WRITE_INTERVAL: i32 = 15;
/// The values that the user can set for the seconds between two writes of the queue.
const QUEUE_WRITE_INTERVALS: [i32; 5] = [5, 10, 15, 30, 60];

/// The shortest time between two player updates: at most 20 a second.
const PLAYER_UPDATE_INTERVAL: Duration = Duration::from_millis(50);

/// True when the play state, the loading state, or the current entry changed since the last update the core sent.
/// Such a change goes out at once. Otherwise a play and a pause within one interval would leave no trace.
/// The view would then keep a playing state that the core does not have.
fn is_player_transition(sent: &PlayerState, state: &PlayerState) -> bool {
    sent.playing != state.playing
        || sent.loading != state.loading
        || sent.current_entry_id != state.current_entry_id
}
/// The shortest time between two notices of a change of the playable songs.
const LIBRARY_NOTIFY_DELAY: Duration = Duration::from_millis(1000);

/// The number of songs that auto-continue asks the server for (`kAutoContinueSongs` of the C++ code).
const AUTO_CONTINUE_SONGS: i32 = 50;

/// The handle of the core. It is cheap to clone, and it is `Send` and `Sync`.
#[derive(Clone)]
pub struct Core {
    inner: Arc<Inner>,
}

struct Inner {
    commands: mpsc::UnboundedSender<Msg>,
    command_gate: Mutex<u64>,
    handle: Handle,
    shared: Arc<Shared>,
    /// The clock of the sleep timer. A start command takes its time here, at the moment of the call.
    sleep_clock: TrackerClockHandle,
    /// The clock of the play tracker. A play or pause command takes its time here, at the moment of the call.
    tracker_clock: TrackerClockHandle,
    primary_player: Arc<dyn AudioPlayer>,
    runtime: Mutex<Option<Runtime>>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        // Dropping a runtime inside an async context panics. Outside an async context,
        // wait briefly so worker threads and blocking drops finish cleanly.
        let runtime = self
            .runtime
            .get_mut()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
        if let Some(runtime) = runtime {
            if Handle::try_current().is_ok() {
                runtime.shutdown_background();
            } else {
                runtime.shutdown_timeout(Duration::from_secs(2));
            }
        }
    }
}

/// The updates of the core, in the order that the core made them.
pub struct UpdateStream {
    receiver: mpsc::UnboundedReceiver<Update>,
}

impl UpdateStream {
    pub async fn recv(&mut self) -> Option<Update> {
        self.receiver.recv().await
    }

    /// Wait for the next update on a thread that is not a task of a runtime.
    pub fn blocking_recv(&mut self) -> Option<Update> {
        self.receiver.blocking_recv()
    }

    pub fn try_recv(&mut self) -> Option<Update> {
        self.receiver.try_recv().ok()
    }
}

/// What the queries need from the active server.
pub(crate) struct ServerHandles {
    /// The id of the server profile. The key of the audio cache holds it.
    pub profile_id: String,
    pub subsonic: Arc<SubsonicClient>,
    pub library: Arc<LibraryDb>,
    pub offline: Option<Arc<OfflineMode>>,
    pub downloads: Option<Arc<OfflineManager>>,
    pub lyrics: LyricsState,
    /// `None` when the transport cannot start.
    pub lrclib: Option<Arc<LrclibClient>>,
    /// `None` when the transport cannot start.
    pub metadata: Option<Arc<MetadataResolver>>,
    pub covers: Arc<CoverArtCache>,
}

#[derive(Default)]
pub(crate) struct Shared {
    server: RwLock<Option<Arc<ServerHandles>>>,
    /// The limit and the format of the streams. The providers of the controller read both values together.
    stream_quality: RwLock<StreamQuality>,
    /// Multi-provider metadata configuration (provider order, enabled flags, optional API key).
    metadata_config: RwLock<MetadataConfig>,
    /// Look up lyrics on lrclib.net when the server has none. Off by default.
    lookup_on_lrclib: AtomicBool,
    /// Private mode: suppresses remote scrobbling, local play history, and external lookups.
    private_mode: AtomicBool,
    /// The device is in a group. The stream providers of the controller read it.
    pub(crate) in_group: AtomicBool,
    /// The measurement of the levels is on. The actor sets it with the command SetAnalysisEnabled. The handle of the core reads it.
    analysis_enabled: AtomicBool,
}

impl Shared {
    pub(crate) fn stream_quality(&self) -> StreamQuality {
        *self
            .stream_quality
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(crate) fn metadata_config(&self) -> MetadataConfig {
        self.metadata_config
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub(crate) fn set_metadata_config(&self, config: MetadataConfig) {
        *self
            .metadata_config
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = config;
    }

    pub(crate) fn get(&self) -> Option<Arc<ServerHandles>> {
        self.server
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub(crate) fn lookup_on_lrclib(&self) -> bool {
        self.lookup_on_lrclib.load(Ordering::Relaxed)
    }

    /// Change the setting. The lyrics cache forgets its entries. A "none" entry is no longer true when lrclib.net can answer.
    fn set_lookup_on_lrclib(&self, enabled: bool) {
        if self.lookup_on_lrclib.swap(enabled, Ordering::Relaxed) != enabled
            && let Some(server) = self.get()
        {
            server.lyrics.clear();
        }
    }

    pub(crate) fn private_mode(&self) -> bool {
        self.private_mode.load(Ordering::Relaxed)
    }

    fn set_private_mode(&self, private_mode: bool) {
        if self.private_mode.swap(private_mode, Ordering::Relaxed) != private_mode
            && let Some(server) = self.get()
        {
            server.lyrics.clear();
        }
    }

    fn set(&self, server: Option<Arc<ServerHandles>>) {
        *self
            .server
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = server;
    }
}

/// True when the address (as typed) leads to a connection without TLS.
pub fn is_plain_http(url: &str) -> bool {
    profile_from_form("", url, "").uses_plain_http()
}

/// True when the address (as typed) has a scheme and a host that the clients can use. An address with no scheme is https.
pub fn is_valid_address(url: &str) -> bool {
    profile_from_form("", url, "user").is_valid()
}

impl Core {
    /// Start the runtime, the actor, and the saved session. `platform` holds the trait objects of section 4.3.
    ///
    /// # Panics
    /// Panics when the operating system cannot start the threads of the runtime.
    pub fn start(config: CoreConfig, platform: Platform) -> (Core, UpdateStream) {
        #[cfg(any(test, feature = "test-hooks"))]
        let write_timings = config.write_timings;
        #[cfg(any(test, feature = "test-hooks"))]
        let lrclib_address = config.lrclib_address.clone();
        #[cfg(any(test, feature = "test-hooks"))]
        let offline_hooks = config.offline_hooks.clone();
        let runtime = Builder::new_multi_thread()
            .worker_threads(config.worker_threads.max(1))
            .thread_name("flutterplay-core")
            .enable_all()
            .build()
            .expect("the runtime of the core starts");
        let handle = runtime.handle().clone();
        let (commands, receiver) = mpsc::unbounded_channel();
        let (updates, update_receiver) = mpsc::unbounded_channel();
        let shared = Arc::new(Shared::default());

        let primary_player = (platform.player)(Arc::new(EventSink(
            commands.clone(),
            DeckId::Primary,
        )));
        let primary = DeckRecorder::new(Arc::clone(&primary_player));
        let secondary_factory = platform.secondary_player;
        let mut controller = PlaybackController::new(primary.deck.clone(), PlayQueue::new());
        // The core fills the bare songs of its queue (see `request_bare_songs`). The controller waits for each fill.
        controller.set_fill_rule(Song::is_bare);
        let provider = Arc::clone(&shared);
        controller.set_stream_url_provider(Some(Box::new(move |song| provider.stream_url(song))));
        let provider = Arc::clone(&shared);
        controller.set_local_file_provider(Some(Box::new(move |song| provider.local_file(song))));
        let provider = Arc::clone(&shared);
        controller.set_seek_url_provider(Some(Box::new(move |song, offset_seconds| {
            provider.seek_url(song, offset_seconds)
        })));
        let provider = Arc::clone(&shared);
        controller.set_cache_key_provider(Some(Box::new(move |song| provider.cache_key(song))));
        // The queue keeps all songs. It skips the songs that cannot play now.
        let provider = Arc::clone(&shared);
        controller.mutate_queue(|queue| {
            queue.set_playable_filter(Some(Box::new(move |song| provider.is_playable(song))));
        });

        let confirmed_origins = ConfirmedOrigins::default();
        let raw_transport: Result<Arc<dyn HttpTransport>, CoreError> = match platform.transport {
            Some(transport) => Ok(transport),
            None => {
                ReqwestTransport::with_confirmed_origins(handle.clone(), confirmed_origins.clone())
                    .map(|transport| Arc::new(transport) as Arc<dyn HttpTransport>)
                    .map_err(CoreError::from)
            }
        };
        // The client of lrclib.net has its own transport wrapper. It shares nothing with the API of the server.
        let lrclib = raw_transport.as_ref().ok().map(|transport| {
            #[cfg(any(test, feature = "test-hooks"))]
            let client = LrclibClient::with_address(
                Arc::clone(transport),
                lrclib_address.as_deref(),
            );
            #[cfg(not(any(test, feature = "test-hooks")))]
            let client = LrclibClient::new(Arc::clone(transport));
            Arc::new(client)
        });
        // Multi-provider metadata resolver also uses isolated transport wrappers.
        let metadata = raw_transport.as_ref().ok().map(|transport| {
            #[cfg(test)]
            let resolver = MetadataResolver::for_test(Arc::clone(transport), false);
            #[cfg(not(test))]
            let resolver = MetadataResolver::new(Arc::clone(transport));
            Arc::new(resolver)
        });
        let transport = raw_transport.map(ApiTransport::new);
        let async_runtime: Arc<dyn AsyncRuntime> = Arc::new(TokioRuntime::new(handle.clone()));
        let offline = transport.as_ref().ok().map(|transport| {
            let offline = OfflineMode::new(Arc::clone(transport), Arc::clone(&async_runtime));
            #[cfg(any(test, feature = "test-hooks"))]
            if let Some(ms) = offline_hooks.probe_interval_ms {
                offline.set_probe_interval_ms(ms);
            }
            let sender = commands.clone();
            offline.add_listener(Arc::new(move |event| {
                let message = match event {
                    OfflineModeEvent::WentOnline => Msg::WentOnline,
                    OfflineModeEvent::StartedOffline => Msg::StartedOffline,
                    OfflineModeEvent::GoOnlineFailed(error) => Msg::GoOnlineFailed(error),
                    // The state and the probe flag go out with the next update.
                    OfflineModeEvent::StateChanged | OfflineModeEvent::ProbingChanged => {
                        Msg::OfflineChanged
                    }
                    OfflineModeEvent::ManualOfflineChanged(_) | OfflineModeEvent::WentOffline => {
                        return;
                    }
                };
                let _ = sender.send(message);
            }));
            offline
        });
        let downloads = transport.as_ref().ok().and_then(|transport| {
            let downloader =
                ReqwestDownloader::new(handle.clone(), confirmed_origins.clone()).ok()?;
            let manager = OfflineManager::with_reqwest_downloader(
                Arc::clone(transport),
                Arc::new(downloader),
                Arc::clone(&platform.paths),
                Arc::clone(&async_runtime),
            );
            #[cfg(any(test, feature = "test-hooks"))]
            if let Some(delays) = &offline_hooks.retry_delays_ms {
                manager.downloader().set_retry_delays(delays.clone());
            }
            #[cfg(any(test, feature = "test-hooks"))]
            let sync_starts = offline_hooks.sync_starts.clone();
            #[cfg(any(test, feature = "test-hooks"))]
            if let Some(free_bytes) = &offline_hooks.free_bytes {
                manager
                    .downloader()
                    .set_free_space_function(Arc::clone(free_bytes));
            }
            let sender = commands.clone();
            manager.add_listener(Arc::new(move |event| {
                // A pin, a removed pin, a lost file, and a new quality change the set of the songs that can play offline.
                if matches!(
                    event,
                    OfflineManagerEvent::PinsChanged | OfflineManagerEvent::RedownloadQueued(_)
                ) {
                    let _ = sender.send(Msg::PlayableChanged);
                }
                let message = match event {
                    OfflineManagerEvent::PinFinished {
                        kind,
                        item_id,
                        error,
                    } => Msg::PinFinished {
                        kind,
                        item_id,
                        error,
                    },
                    OfflineManagerEvent::StorageNotChosen => Msg::FolderChoiceNeeded,
                    OfflineManagerEvent::SettingsChanged(settings) => {
                        Msg::OfflineSettingsChanged(settings)
                    }
                    OfflineManagerEvent::StorageMoveProgress(progress) => {
                        Msg::StorageMoveProgress(progress)
                    }
                    OfflineManagerEvent::StorageMoveFinished {
                        ok,
                        cancelled,
                        error,
                    } => Msg::StorageMoveFinished {
                        ok,
                        cancelled,
                        error,
                    },
                    OfflineManagerEvent::RedownloadQueued(count) => Msg::RedownloadQueued(count),
                    OfflineManagerEvent::SyncStarted => {
                        #[cfg(any(test, feature = "test-hooks"))]
                        if let Some(counter) = &sync_starts {
                            counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        }
                        return;
                    }
                    OfflineManagerEvent::SyncFinished(_)
                    | OfflineManagerEvent::PinsChanged
                    | OfflineManagerEvent::UnpinFinished { .. } => Msg::DownloadsRevision,
                };
                let _ = sender.send(message);
            }));
            let sender = commands.clone();
            manager
                .local_files()
                .set_listener(Some(Arc::new(move |ids| {
                    let _ = sender.send(Msg::LocalFilesChanged(ids));
                })));
            let sender = commands.clone();
            manager.downloader().add_listener(Arc::new(move |event| {
                if matches!(event, OfflineDownloaderEvent::PlayableFilesChanged) {
                    let _ = sender.send(Msg::PlayableChanged);
                }
                if matches!(
                    event,
                    OfflineDownloaderEvent::OverviewChanged
                        | OfflineDownloaderEvent::ProgressChanged(_)
                        | OfflineDownloaderEvent::StopReasonChanged
                        | OfflineDownloaderEvent::Idle
                ) {
                    let _ = sender.send(Msg::DownloadsChanged);
                }
            }));
            manager.start();
            Some(manager)
        });
        let scrobbler = Scrobbler::new(
            SharedTrackerClock(platform.tracker_clock.clone()),
            controller.engine_speed(),
        );
        let controller = SharedController::new(controller);
        let wake_sender = commands.clone();
        let group_control = GroupControl::new(
            controller.clone(),
            Arc::new(move |wake| {
                let _ = wake_sender.send(Msg::GroupWake(wake));
            }),
        );
        let probe_pool: Arc<Mutex<Vec<SongInfo>>> = Arc::default();
        let mut group_events_task = None;
        let group = platform.group.map(|platform_group| {
            let mut config = GroupPlaybackConfig::with_clock(platform_group.clock);
            config.publisher = platform_group.publisher;
            config.browser_backend = platform_group.browser;
            let pool = Arc::clone(&probe_pool);
            config.sample_songs = Some(Arc::new(move |count| sample_probe_songs(&pool, count)));
            let (checker_shared, checker_handle) = (Arc::clone(&shared), handle.clone());
            config.check_song = Some(Arc::new(move |song_id, title, artist, done| {
                check_probe_song(
                    &checker_shared,
                    &checker_handle,
                    song_id,
                    title,
                    artist,
                    done,
                );
            }));
            let group = GroupPlayback::with_runtime(
                Arc::clone(&group_control) as Arc<dyn PlaybackControl>,
                config,
                handle.clone(),
            );
            let mut events = group.subscribe();
            let sender = commands.clone();
            group_events_task = Some(handle.spawn(async move {
                while let Some(event) = events.recv().await {
                    if sender.send(Msg::Group(event)).is_err() {
                        break;
                    }
                }
            }));
            if let Some(browser) = group.browser() {
                let sender = commands.clone();
                browser.set_change_listener(Some(Arc::new(move |_| {
                    let _ = sender.send(Msg::GroupBrowserChanged);
                })));
            }
            group
        });
        let export_downloader = ReqwestDownloader::new(handle.clone(), confirmed_origins.clone())
            .ok()
            .map(Arc::new);
        let mut actor = Actor {
            commands: commands.clone(),
            updates,
            handle: handle.clone(),
            data_dir: platform.paths.data_dir(),
            cache_dir: platform.paths.cache_dir(),
            download_dir: platform.paths.download_dir(),
            export_downloader,
            secrets: platform.secrets,
            transport,
            confirmed_origins,
            shared: Arc::clone(&shared),
            profiles: ProfileStore::new(),
            session: SessionState::default(),
            session_sent: None,
            form: ServerProfile::default(),
            pending_connect: None,
            connect_run: 0,
            server: None,
            epoch: 0,
            sync_run: 0,
            sync_running: false,
            sync_task: None,
            revision: 0,
            controller,
            group,
            group_events_task,
            group_control,
            group_dirty: false,
            probe_pool,
            queue_sync_suspended: false,
            group_sent: None,
            groups_dirty: false,
            groups_sent: None,
            primary,
            secondary_factory,
            secondary: None,
            crossfade_timer: None,
            clock_ns: 0,
            player_sent: None,
            transport_ms: None,
            player_sent_at: None,
            player_pending: false,
            offline,
            offline_sent: None,
            downloads,
            downloads_sent: None,
            downloads_revision: 0,
            pending_pin: None,
            move_progress: MoveProgress::default(),
            async_runtime,
            lrclib,
            metadata,
            scrobbler,
            scrobble_timer: None,
            scrobble_error: None,
            scrobble_sent: None,
            replay_gain_sent: None,
            equalizer: EqSettings::default(),
            user_presets: Vec::new(),
            equalizer_sent: None,
            queue_order_sent: None,
            play_order_sent: None,
            sleep: SleepTimer::new(),
            sleep_sent: None,
            sleep_clock: platform.sleep_clock.clone(),
            #[cfg(any(test, feature = "test-hooks"))]
            write_timings,
            stop_flag_seen: false,
            sleep_tick: None,
            sleep_tick_run: 0,
            sleep_restore: None,
            sleep_restore_run: 0,
            queue_sync: None,
            sync_timers: SyncTimers::default(),
            restore_queue: true,
            queue_write_interval: DEFAULT_QUEUE_WRITE_INTERVAL,
            restoring: false,
            quit: None,
            quit_run: 0,
            quit_timer: None,
            exiting: false,
            finished_waiters: Vec::new(),
            notify_timer: None,
            notify_pending: false,
            notify_run: 0,
            similar_run: 0,
            queue_filler: QueueFiller::default(),
            player_error: None,
            resolving: None,
            resolving_command: None,
            resolve_run: 0,
            deferred: VecDeque::new(),
            pending_acks: Vec::new(),
            resend_queue_after_ack: false,
        };
        let (startup_done, startup_ready) = std::sync::mpsc::sync_channel::<()>(1);
        runtime.spawn(async move {
            actor.start();
            actor.publish(false);
            let _ = startup_done.send(());
            let waiters = actor.run(receiver).await;
            drop(actor);
            for waiter in waiters {
                let _ = waiter.send(());
            }
        });
        let _ = startup_ready.recv();

        let core = Core {
            inner: Arc::new(Inner {
                commands,
                command_gate: Mutex::new(0),
                handle,
                shared,
                sleep_clock: platform.sleep_clock.clone(),
                tracker_clock: platform.tracker_clock.clone(),
                primary_player,
                runtime: Mutex::new(Some(runtime)),
            }),
        };
        (
            core,
            UpdateStream {
                receiver: update_receiver,
            },
        )
    }

    /// Like `start`, with a play tracker. The tracker counts the song time `factor` times faster than the real time.
    /// A song then counts as a play after a short real time. The function exists only in the tests.
    ///
    /// # Panics
    /// Panics when the operating system cannot start the threads of the runtime.
    #[cfg(test)]
    pub fn start_with_fast_tracker(
        config: CoreConfig,
        platform: Platform,
        factor: u32,
    ) -> (Core, UpdateStream) {
        let platform = Platform {
            tracker_clock: Arc::new(ScaledTrackerClock::new(factor)),
            ..platform
        };
        Self::start(config, platform)
    }

    /// Stop the sends of the write queue. Wait for the plays that are in flight. The wait ends after 2 seconds at most.
    /// The core keeps running. The queue of the play is not written (`Scrobbler::shutdown` of the C++ class).
    /// Wait for the answer.
    pub async fn wait_for_scrobbles(&self) {
        let (done, finished) = oneshot::channel();
        if self
            .inner
            .commands
            .send(Msg::ScrobblesShutdown(done))
            .is_ok()
        {
            // A dropped sender means that the actor has ended. Then nothing is left to wait for.
            let _ = finished.await;
        }
    }

    /// Prepare the end of the program. The core writes the play queue at once.
    /// It stops the retries of the write queue. It waits for the plays that are in flight.
    /// Each wait ends after 2 seconds. Call this before the core goes away, and wait for the answer.
    pub async fn shutdown(&self) {
        let (done, finished) = oneshot::channel();
        if self.inner.commands.send(Msg::Shutdown(done)).is_ok() {
            // A dropped sender means that the actor has ended. Then nothing is left to wait for.
            let _ = finished.await;
        }
    }

    /// Start a group. Wait for the state of the new group, at most 2 seconds.
    /// The answer is `None` when the group does not start, or when the actor does not answer in time.
    /// After a timeout, the device sends a leave. The actor handles the leave after the start. So no group stays behind.
    pub fn host_group_now(
        &self,
        group_name: &str,
        display_name: &str,
        mode: GroupMode,
        port: u16,
    ) -> Option<GroupState> {
        let (answer, received) = std::sync::mpsc::sync_channel(1);
        let message = Msg::GroupHostNow {
            group_name: group_name.to_owned(),
            display_name: display_name.to_owned(),
            mode,
            port,
            answer,
        };
        if self.inner.commands.send(message).is_err() {
            return None;
        }
        match received.recv_timeout(std::time::Duration::from_secs(2)) {
            Ok(state) => state,
            Err(_) => {
                self.send(Command::GroupLeave);
                None
            }
        }
    }

    /// One-way input. Return the command id that `Update::CommandDone` acknowledges. It never blocks and never returns state.
    pub fn send(&self, command: Command) -> CommandId {
        // Apply the lookup setting at once, as the C++ setter does. A lookup that starts after this call gets the new setting.
        // The actor can handle the command later.
        if let Command::SetLookupOnLrclib(enabled) = command {
            self.inner.shared.set_lookup_on_lrclib(enabled);
        }
        let mut seq = self
            .inner
            .command_gate
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *seq += 1;
        let id = CommandId(*seq);
        let message = match command {
            // The sleep timer starts at the time of the call, as the C++ timer does. The queue can delay the command.
            Command::StartSleepTimer { .. } | Command::ToggleSleepTimer => Msg::SleepCommand {
                id,
                command,
                requested_ms: self.inner.sleep_clock.monotonic_ms(),
            },
            // The play state changes at the time of the call, as the C++ controller does. The play tracker counts from that time.
            Command::Pause | Command::Resume | Command::TogglePlayPause => Msg::Transport {
                id,
                command,
                requested_ms: self.inner.tracker_clock.monotonic_ms(),
            },
            command => Msg::Command { id, command },
        };
        let _ = self.inner.commands.send(message);
        id
    }

    /// True while the measurement of the levels is on: the last command SetAnalysisEnabled set it. Off by default.
    pub fn analysis_enabled(&self) -> bool {
        self.inner.shared.analysis_enabled.load(Ordering::Relaxed)
    }

    /// Update the active multi-provider metadata configuration (provider order, enabled flags, optional API key).
    pub fn set_metadata_config(&self, config: MetadataConfig) {
        self.inner.shared.set_metadata_config(config);
    }

    /// Return the current multi-provider metadata configuration.
    pub fn metadata_config(&self) -> MetadataConfig {
        self.inner.shared.metadata_config()
    }

    pub(crate) fn shared_handle(&self) -> Arc<Shared> {
        Arc::clone(&self.inner.shared)
    }

    pub(crate) fn current_server(&self) -> Option<Arc<ServerHandles>> {
        self.inner.shared.get()
    }

    /// Return the handle of the tokio runtime of the core.
    pub fn runtime_handle(&self) -> &Handle {
        &self.inner.handle
    }

    /// Return the audio output devices known to the primary audio engine.
    pub fn list_audio_devices(&self) -> Vec<AudioDeviceInfo> {
        self.inner.primary_player.list_audio_devices()
    }

    /// Return the active audio output device and mode settings of the primary audio engine.
    pub fn audio_output_settings(&self) -> AudioOutputSettings {
        self.inner.primary_player.audio_output_settings()
    }

    /// Select an audio output device by engine-specific name (empty selects the default device).
    pub fn set_audio_device(&self, device: String) {
        self.inner.primary_player.set_audio_device(&device);
    }

    /// Enable or disable exclusive audio output mode on the primary audio engine.
    pub fn set_audio_exclusive(&self, enabled: bool) {
        self.inner.primary_player.set_audio_exclusive(enabled);
    }

    /// Enable or disable gapless audio playback on the primary audio engine.
    pub fn set_gapless_audio(&self, enabled: bool) {
        self.inner.primary_player.set_gapless_audio(enabled);
    }

    /// Return all saved server profiles, most recently used first.
    pub async fn profiles(&self) -> Vec<ServerProfile> {
        let (tx, rx) = oneshot::channel();
        if self.inner.commands.send(Msg::ListProfiles(tx)).is_err() {
            return Vec::new();
        }
        rx.await.unwrap_or_default()
    }

    /// Add an extra scrobble account for the currently connected server.
    pub async fn add_scrobble_account(
        &self,
        user_name: String,
        password: String,
    ) -> Result<ScrobbleAccountInfo, CoreError> {
        let (tx, rx) = oneshot::channel();
        if self
            .inner
            .commands
            .send(Msg::AddScrobbleAccount {
                user_name,
                password,
                reply: tx,
            })
            .is_err()
        {
            return Err(CoreError::new(ErrorCode::TaskFailed, "core stopped"));
        }
        rx.await
            .unwrap_or_else(|_| Err(CoreError::new(ErrorCode::TaskFailed, "core stopped")))
    }

    /// Enable or disable an extra scrobble account.
    pub async fn set_scrobble_account_enabled(
        &self,
        id: String,
        enabled: bool,
    ) -> Result<(), CoreError> {
        let (tx, rx) = oneshot::channel();
        if self
            .inner
            .commands
            .send(Msg::SetScrobbleAccountEnabled {
                id,
                enabled,
                reply: tx,
            })
            .is_err()
        {
            return Err(CoreError::new(ErrorCode::TaskFailed, "core stopped"));
        }
        rx.await
            .unwrap_or_else(|_| Err(CoreError::new(ErrorCode::TaskFailed, "core stopped")))
    }

    /// Remove an extra scrobble account and its saved password.
    pub async fn remove_scrobble_account(&self, id: String) -> Result<(), CoreError> {
        let (tx, rx) = oneshot::channel();
        if self
            .inner
            .commands
            .send(Msg::RemoveScrobbleAccount { id, reply: tx })
            .is_err()
        {
            return Err(CoreError::new(ErrorCode::TaskFailed, "core stopped"));
        }
        rx.await
            .unwrap_or_else(|_| Err(CoreError::new(ErrorCode::TaskFailed, "core stopped")))
    }
}

/// The server clients and the library of one set-up server. They live and end together.
struct Server {
    profile: ServerProfile,
    subsonic: Arc<SubsonicClient>,
    native: Arc<NativeClient>,
    transport: Arc<ApiTransport>,
    library: Option<Arc<LibraryDb>>,
    /// The write queue and the plays of the server. They exist after `install`.
    scrobble: Option<Arc<ScrobbleTarget>>,
    /// The user just set up the server (a connect). The saved server at the start is not fresh.
    fresh: bool,
}

enum Msg {
    Command {
        id: CommandId,
        command: Command,
    },
    /// A sleep timer start or toggle, with the sleep clock time of its call.
    SleepCommand {
        id: CommandId,
        command: Command,
        requested_ms: i64,
    },
    /// A play or pause command, with the play tracker clock time of its call. The play state changes at that time.
    Transport {
        id: CommandId,
        command: Command,
        requested_ms: i64,
    },
    /// The program ends. The sender gets a value when the core is ready for it.
    Shutdown(oneshot::Sender<()>),
    /// The end of the scrobbles only (`Core::wait_for_scrobbles`).
    ScrobblesShutdown(oneshot::Sender<()>),
    /// Return all saved server profiles.
    ListProfiles(oneshot::Sender<Vec<ServerProfile>>),
    AddScrobbleAccount {
        user_name: String,
        password: String,
        reply: oneshot::Sender<Result<ScrobbleAccountInfo, CoreError>>,
    },
    ScrobbleAccountPinged {
        epoch: u64,
        base_url: String,
        user_name: String,
        password: String,
        client: Arc<SubsonicClient>,
        ping_result: ApiResult<()>,
        reply: oneshot::Sender<Result<ScrobbleAccountInfo, CoreError>>,
    },
    ScrobbleAccountSecretSaved {
        epoch: u64,
        account: ScrobbleAccount,
        client: Arc<SubsonicClient>,
        result: Result<(), SecretError>,
        reply: oneshot::Sender<Result<ScrobbleAccountInfo, CoreError>>,
    },
    SetScrobbleAccountEnabled {
        id: String,
        enabled: bool,
        reply: oneshot::Sender<Result<(), CoreError>>,
    },
    RemoveScrobbleAccount {
        id: String,
        reply: oneshot::Sender<Result<(), CoreError>>,
    },
    /// Start a group and send the state of the new group back. The desktop object waits for it, as the C++ `host` returns the start.
    GroupHostNow {
        group_name: String,
        display_name: String,
        mode: GroupMode,
        port: u16,
        answer: std::sync::mpsc::SyncSender<Option<GroupState>>,
    },
    /// The time limit of a wait of the end of the program has passed. The number tells which wait.
    QuitTimeout(u64),
    Engine(DeckId, EngineEvent),
    /// The group changed the controller, or the user called a transport function that the group takes.
    GroupWake(Wake),
    /// An event of the group.
    Group(GroupPlaybackEvent),
    /// The list of the groups on the network changed.
    GroupBrowserChanged,
    PasswordRead {
        run: u64,
        profile: ServerProfile,
        result: Result<Option<String>, SecretError>,
    },
    Pinged {
        run: u64,
        server: Server,
        password: String,
        result: ApiResult<ServerInfo>,
    },
    SecretWritten(Result<(), SecretError>),
    LibraryOpened {
        run: u64,
        server: Server,
        library: Result<LibraryDb, CoreError>,
    },
    LastSync {
        epoch: u64,
        synced_at: String,
    },
    Sync {
        run: u64,
        event: SyncEvent,
    },
    /// The check timer of the play tracker ticks.
    ScrobbleTick,
    /// A step of the crossfade ramp.
    CrossfadeTick,
    /// The server answered a bookmark call.
    BookmarkDone {
        epoch: u64,
        song_id: String,
        saved: bool,
        result: ApiResult<()>,
    },
    /// The server answered the request for songs of auto-continue. The list can be empty.
    MoreSongs {
        epoch: u64,
        songs: Vec<Song>,
    },
    /// The server answered a request for similar songs. `run` tells which request.
    SimilarDone {
        epoch: u64,
        run: u64,
        seed: Option<Box<Song>>,
        result: ApiResult<Vec<Song>>,
    },
    /// The lookup of the bare songs of the queue ended. `requested` are the ids that the lookup asked for.
    BareSongsLooked {
        epoch: u64,
        requested: Vec<String>,
        details: SongDetails,
    },
    /// The lookup of the songs of a command ended. `found` has the cache answers in the order of `ids`. `answers` has the server answers.
    SongsFetched {
        epoch: u64,
        run: u64,
        action: SongsAction,
        ids: Vec<String>,
        found: Vec<Option<Song>>,
        answers: Vec<(String, Option<Song>)>,
    },
    /// The step timer of the sleep timer ticks.
    SleepTick(u64),
    /// The volume of the sleep timer comes back after the pause.
    SleepRestore(u64),
    /// The offline mode found the server again.
    WentOnline,
    /// The first check of the server found no server. The library cache is all that the core has.
    StartedOffline,
    /// A probe that the user started got no answer.
    GoOnlineFailed(ApiError),
    /// The state of the offline mode or its probe flag changed.
    OfflineChanged,
    /// The pins or the downloads changed.
    DownloadsChanged,
    /// A pin, a removed pin, or a sync ended: the pin list may have changed.
    DownloadsRevision,
    /// The set of the songs that can play offline changed. In offline mode the lists of the library read again (throttled).
    PlayableChanged,
    /// The index of the local files changed for these song ids.
    LocalFilesChanged(Vec<String>),
    /// The wait after a notice of the library ends.
    LibraryNotifyTimer(u64),
    PinFinished {
        kind: PinKind,
        item_id: String,
        error: PinError,
    },
    FolderChoiceNeeded,
    /// The settings of the offline files changed in the manager (the move of the folder ended).
    OfflineSettingsChanged(OfflineSettings),
    StorageMoveProgress(MoveProgress),
    StorageMoveFinished {
        ok: bool,
        cancelled: bool,
        error: StorageMoveError,
    },
    /// The count of songs that the manager queued for a new download. A negative count means that the library cache failed.
    RedownloadQueued(i32),
    /// The time of the last sync of the library cache, read after the first check failed.
    CachedLibrary {
        epoch: u64,
        synced_at: String,
    },
    Write {
        epoch: u64,
        event: WriteQueueEvent,
    },
    /// The library cache changed in a background task.
    LibraryTouched {
        epoch: u64,
    },
    /// The write queue stored plays that an older version kept in `app.sqlite`. The rows can go.
    OldPlaysStored {
        epoch: u64,
        ids: Vec<i64>,
    },
    PlaysNotSaved {
        epoch: u64,
        detail: String,
    },
    /// The server answered a call that creates, changes, or deletes a radio station.
    RadioDone {
        epoch: u64,
        change: RadioChange,
        result: ApiResult<()>,
    },
    SyncTimer {
        epoch: u64,
        timer: SyncTimer,
        generation: u64,
    },
    QueueRead {
        epoch: u64,
        result: ApiResult<ServerPlayQueue>,
    },
    LocalQueueRead {
        epoch: u64,
        queue: ServerPlayQueue,
    },
    QueueSaved {
        epoch: u64,
        result: ApiResult<()>,
    },
    /// The answer of a playlist write (see `playlist_writes`).
    PlaylistDone {
        epoch: u64,
        answer: PlaylistAnswer,
    },
    /// The answer of `Command::PlaylistExport`.
    PlaylistExported {
        epoch: u64,
        export: PlaylistExport,
    },
    /// The result of `Command::ExportToDownloads`.
    ExportDone {
        epoch: u64,
        outcome: crate::export::ExportOutcome,
    },
    /// The server refused a mark. The failure holds the value from before.
    MarkFailed {
        epoch: u64,
        failure: MarkFailure,
    },
}

/// What a call to the server did to a radio station. The id is empty after a create.
enum RadioChange {
    Created,
    Updated(String),
    Deleted(String),
}

/// Gives the events of one deck of the player to the actor.
struct EventSink(mpsc::UnboundedSender<Msg>, DeckId);

impl PlayerEvents for EventSink {
    fn position(&self, sample: PositionSample) {
        let _ = self
            .0
            .send(Msg::Engine(self.1, EngineEvent::Position(sample)));
    }

    fn state(&self, state: EngineState) {
        let _ = self.0.send(Msg::Engine(self.1, EngineEvent::State(state)));
    }

    fn track_changed(&self, token: u64) {
        let _ = self
            .0
            .send(Msg::Engine(self.1, EngineEvent::TrackChanged(token)));
    }

    fn levels(&self, frame: flutterplay_platform::AnalysisFrame) {
        let _ = self.0.send(Msg::Engine(self.1, EngineEvent::Levels(frame)));
    }

    fn duration(&self, duration_ms: Option<i64>) {
        let _ = self
            .0
            .send(Msg::Engine(self.1, EngineEvent::Duration(duration_ms)));
    }

    fn stream_info(&self, info: StreamInfo) {
        let _ = self
            .0
            .send(Msg::Engine(self.1, EngineEvent::StreamInfo(info)));
    }
}

/// A deck of the controller and the last pause request of its player. The deck adapter needs the request to read the engine state.
struct DeckRecorder {
    deck: Arc<AudioPlayerDeck<SharedPlayer>>,
    player: Arc<dyn AudioPlayer>,
    paused: Arc<AtomicBool>,
}

impl DeckRecorder {
    fn new(player: Arc<dyn AudioPlayer>) -> Self {
        let paused = Arc::new(AtomicBool::new(false));
        Self {
            deck: Arc::new(AudioPlayerDeck::new(SharedPlayer {
                inner: Arc::clone(&player),
                paused: Arc::clone(&paused),
            })),
            player,
            paused,
        }
    }

    /// Record the state and the position that the deck adapter reports to the controller.
    fn record(&self, event: &EngineEvent) {
        match event {
            EngineEvent::State(state) => self
                .deck
                .record_engine_state(state, self.paused.load(Ordering::Relaxed)),
            EngineEvent::Position(sample) => self.deck.record_position(*sample),
            EngineEvent::Duration(duration_ms) => self.deck.record_duration(*duration_ms),
            EngineEvent::StreamInfo(info) => self.deck.record_stream_info(info),
            _ => {}
        }
    }
}

/// The player of the platform. It also records the last pause request: the deck adapter needs it to read the engine state.
struct SharedPlayer {
    inner: Arc<dyn AudioPlayer>,
    paused: Arc<AtomicBool>,
}

impl AudioPlayer for SharedPlayer {
    fn capabilities(&self) -> PlayerCaps {
        self.inner.capabilities()
    }

    fn load(&self, req: LoadRequest) {
        self.paused.store(req.start_paused, Ordering::Relaxed);
        self.inner.load(req);
    }

    fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
        self.inner.set_paused(paused);
    }

    fn seek(&self, position_ms: u64) {
        self.inner.seek(position_ms);
    }

    fn set_speed(&self, speed: f64) {
        self.inner.set_speed(speed);
    }

    fn set_volume(&self, volume: f32) {
        self.inner.set_volume(volume);
    }

    fn set_equalizer(&self, eq: Option<EqSettings>) {
        self.inner.set_equalizer(eq);
    }

    fn set_gain(&self, gain_db: f64) {
        self.inner.set_gain(gain_db);
    }

    fn set_pitch_correction(&self, enabled: bool) {
        self.inner.set_pitch_correction(enabled);
    }

    fn can_seek_to(&self, position_ms: u64) -> bool {
        self.inner.can_seek_to(position_ms)
    }

    fn stop(&self) {
        self.inner.stop();
    }

    fn set_next(&self, next: Option<NextTrack>) {
        self.inner.set_next(next);
    }

    fn set_analysis_enabled(&self, enabled: bool) {
        self.inner.set_analysis_enabled(enabled);
    }

    fn request_analysis(&self) {
        self.inner.request_analysis();
    }

    fn list_audio_devices(&self) -> Vec<AudioDeviceInfo> {
        self.inner.list_audio_devices()
    }

    fn audio_output_settings(&self) -> AudioOutputSettings {
        self.inner.audio_output_settings()
    }

    fn set_audio_device(&self, device: &str) {
        self.inner.set_audio_device(device);
    }

    fn set_audio_exclusive(&self, enabled: bool) {
        self.inner.set_audio_exclusive(enabled);
    }

    fn set_gapless_audio(&self, enabled: bool) {
        self.inner.set_gapless_audio(enabled);
    }
}

/// The number of songs of the library that a host keeps for the probe.
const PROBE_SAMPLE_POOL: i32 = 20;

/// Up to `count` songs of the pool, in a random order.
fn sample_probe_songs(pool: &Mutex<Vec<SongInfo>>, count: usize) -> Vec<SongInfo> {
    use std::hash::BuildHasher;
    let mut samples = pool
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    // A Fisher-Yates shuffle. The keys of `RandomState` differ for each instance.
    let state = std::collections::hash_map::RandomState::new();
    for index in (1..samples.len()).rev() {
        let pick = usize::try_from(state.hash_one(index) % (index as u64 + 1)).unwrap_or(0);
        samples.swap(index, pick);
    }
    samples.truncate(count);
    samples
}

/// Look up a probe song on the own server. Only an answer that the song is not there shows that the group has another server.
/// A network error or a refused login says nothing about the songs.
fn check_probe_song(
    shared: &Shared,
    handle: &Handle,
    song_id: &str,
    title: &str,
    artist: &str,
    done: Box<dyn FnOnce(SongCheck) + Send>,
) {
    let Some(server) = shared.get() else {
        done(SongCheck::Unknown);
        return;
    };
    let (call, title, artist) = (
        server.subsonic.get_song(song_id),
        title.to_owned(),
        artist.to_owned(),
    );
    handle.spawn(async move {
        let same =
            |first: &str, second: &str| first.trim().to_lowercase() == second.trim().to_lowercase();
        done(match call.await {
            Ok(song) if same(&song.title, &title) && same(&song.artist_name, &artist) => {
                SongCheck::Match
            }
            Ok(_) => SongCheck::NoMatch,
            Err(error) if error.kind == ErrorKind::Server => SongCheck::NoMatch,
            Err(_) => SongCheck::Unknown,
        });
    });
}

fn group_song(info: &flutterplay_group::SongInfo) -> GroupSong {
    GroupSong {
        song_id: info.song_id.to_string_lossy(),
        title: info.title.to_string_lossy(),
        artist: info.artist.to_string_lossy(),
        album: info.album.to_string_lossy(),
        duration_ms: info.duration_ms,
    }
}

fn group_suggestion(suggestion: &flutterplay_group::Suggestion) -> GroupSuggestion {
    GroupSuggestion {
        suggestion_id: suggestion.suggestion_id,
        member_id: suggestion.member_id,
        member_name: suggestion.member_name.to_string_lossy(),
        song: group_song(&suggestion.song),
    }
}

fn profile_from_form(name: &str, url: &str, user_name: &str) -> ServerProfile {
    let mut text = url.trim().to_owned();
    // An address without a scheme is a secure address.
    if !text.is_empty() && !text.contains("://") {
        text.insert_str(0, "https://");
    }
    ServerProfile {
        base_url: text,
        user_name: user_name.trim().to_owned(),
        name: name.trim().to_owned(),
        ..ServerProfile::default()
    }
}

struct Actor {
    commands: mpsc::UnboundedSender<Msg>,
    updates: mpsc::UnboundedSender<Update>,
    handle: Handle,
    data_dir: String,
    cache_dir: String,
    download_dir: String,
    export_downloader: Option<Arc<ReqwestDownloader>>,
    secrets: Arc<dyn SecretStore>,
    transport: Result<Arc<ApiTransport>, CoreError>,
    /// The http origins that a redirect may reach. It follows the profile of the open session.
    confirmed_origins: ConfirmedOrigins,
    shared: Arc<Shared>,
    profiles: ProfileStore,

    session: SessionState,
    session_sent: Option<SessionState>,
    /// The profile of the setup form.
    form: ServerProfile,
    /// A connect attempt that waits for the confirmation of the user.
    pending_connect: Option<(ServerProfile, String)>,
    /// Changes when a connect attempt starts or ends. A result of an old attempt does nothing.
    connect_run: u64,
    server: Option<Server>,
    /// The number changes each time the user sets up or discards a server.
    epoch: u64,
    sync_run: u64,
    sync_running: bool,
    sync_task: Option<JoinHandle<()>>,
    revision: u64,

    /// The group shares the controller (see `group_control`). Lock it for one statement at a time.
    controller: SharedController,
    /// `None` when the platform gives no group.
    group: Option<GroupPlayback<GroupClock>>,
    group_events_task: Option<JoinHandle<()>>,
    group_control: Arc<GroupControl>,
    /// The state of the group changed since the last update.
    group_dirty: bool,
    /// Songs of the library for the probe of a host. A member checks them on its own server.
    probe_pool: Arc<Mutex<Vec<SongInfo>>>,
    /// The sync of the play queue waits while the device is in a group. A new sync starts with this value.
    queue_sync_suspended: bool,
    group_sent: Option<GroupState>,
    groups_dirty: bool,
    groups_sent: Option<Vec<FoundGroup>>,
    primary: DeckRecorder,
    /// The second deck for the crossfade. Created lazily when crossfade is enabled.
    secondary_factory: Option<PlayerFactory>,
    secondary: Option<DeckRecorder>,
    crossfade_timer: Option<JoinHandle<()>>,
    clock_ns: i64,
    player_sent: Option<PlayerState>,
    /// The play tracker time of the play or pause command that is handled now. None for other events.
    transport_ms: Option<i64>,
    player_sent_at: Option<Instant>,
    player_pending: bool,

    /// `None` when the transport cannot start. Then the core cannot set up a server.
    offline: Option<Arc<OfflineMode>>,
    offline_sent: Option<OfflineState>,
    /// The manager of the offline files and its downloader. It lives as long as the core, and it serves the set-up server.
    downloads: Option<Arc<OfflineManager>>,
    downloads_sent: Option<DownloadsState>,
    downloads_revision: u64,
    /// The last pin that the user asked for while no folder was chosen. The core keeps only the last request.
    pending_pin: Option<PinRequest>,
    move_progress: MoveProgress,
    async_runtime: Arc<dyn AsyncRuntime>,
    lrclib: Option<Arc<LrclibClient>>,
    metadata: Option<Arc<MetadataResolver>>,
    scrobbler: Scrobbler<SharedTrackerClock>,
    scrobble_timer: Option<JoinHandle<()>>,
    scrobble_error: Option<CoreError>,
    scrobble_sent: Option<ScrobbleState>,
    replay_gain_sent: Option<ReplayGainSettings>,
    equalizer: EqSettings,
    user_presets: Vec<EqualizerPreset>,
    equalizer_sent: Option<EqualizerState>,
    /// The last play order that the core sent (`Update::QueueOrder`).
    queue_order_sent: Option<Vec<u64>>,
    /// The last full play order that the core sent (`Update::PlayOrder`).
    play_order_sent: Option<Vec<PlayOrderEntry>>,
    sleep: SleepTimer,
    sleep_sent: Option<SleepTimerState>,
    /// The clock of the sleep timer. The platform gives it (`Platform::sleep_clock`).
    sleep_clock: TrackerClockHandle,
    /// The timings of each write queue of a server (`CoreConfig::write_timings`).
    #[cfg(any(test, feature = "test-hooks"))]
    write_timings: WriteTimings,
    /// The value of the flag "stop after the current song" that the actor knows. A change that it did not make came from outside.
    stop_flag_seen: bool,
    /// The step timer of the sleep timer, and the timer that restores the volume after the pause. Each has a number of the run:
    /// a message of an older run does nothing.
    sleep_tick: Option<JoinHandle<()>>,
    sleep_tick_run: u64,
    sleep_restore: Option<JoinHandle<()>>,
    sleep_restore_run: u64,

    /// The sync of the play queue with the server. It exists while the core has a set-up server.
    queue_sync: Option<PlayQueueSync>,
    sync_timers: SyncTimers,
    restore_queue: bool,
    /// The seconds between two writes of the queue while a song plays.
    queue_write_interval: i32,
    /// True while the restored queue goes into the controller. Its changes are no edits of the user.
    restoring: bool,
    /// The waits of the end of the program. `None` when the program does not end.
    quit: Option<QuitWait>,
    quit_run: u64,
    quit_timer: Option<JoinHandle<()>>,
    exiting: bool,
    finished_waiters: Vec<oneshot::Sender<()>>,
    /// The wait after a notice that the playable songs changed. A change in the wait sets `notify_pending`.
    notify_timer: Option<JoinHandle<()>>,
    notify_pending: bool,
    notify_run: u64,
    /// Changes with each request of similar songs. The core drops the answer of an older request.
    similar_run: u64,
    /// The lookups of the songs that the queue lacks the data of (see `queue_filler`).
    queue_filler: QueueFiller,
    /// The last error of the player. It goes when the current song changes or the user dismisses it.
    player_error: Option<PlayerError>,
    /// The lookup of the songs that a command gives by id, for the ids that the cache lacks. The commands wait while it runs.
    resolving: Option<u64>,
    /// The command id waiting for `resolving` to finish.
    resolving_command: Option<CommandId>,
    resolve_run: u64,
    /// The commands that came in during a lookup, in their order.
    deferred: VecDeque<Msg>,
    /// Command ids completed in the current turn, acknowledged after `publish`.
    pending_acks: Vec<CommandId>,
    /// True when a `QueueClear` was locally refused in group mode and needs a queue reset after ack.
    resend_queue_after_ack: bool,
}

/// The server answers fill the ids that the cache lacks. The result keeps the order of `ids`.
fn fill_found(
    ids: &[String],
    found: Vec<Option<Song>>,
    answers: Vec<(String, Option<Song>)>,
) -> Vec<Option<Song>> {
    let answered: HashMap<String, Song> = answers
        .into_iter()
        .filter_map(|(id, song)| song.map(|song| (id, song)))
        .collect();
    ids.iter()
        .zip(found)
        .map(|(id, song)| song.or_else(|| answered.get(id).cloned()))
        .collect()
}

/// What a command does with the songs that it gives by id (see `start_songs`).
#[derive(Clone, Copy)]
enum SongsAction {
    Play { start: usize },
    PlayShuffled,
    Append,
    PlayNext,
}

impl Drop for Actor {
    fn drop(&mut self) {
        self.abort_tasks();
        self.shared.set(None);
    }
}

impl Actor {
    async fn run(
        &mut self,
        mut receiver: mpsc::UnboundedReceiver<Msg>,
    ) -> Vec<oneshot::Sender<()>> {
        loop {
            let deadline = self
                .player_sent_at
                .map(|sent| tokio::time::Instant::from_std(sent + PLAYER_UPDATE_INTERVAL));
            tokio::select! {
                message = receiver.recv() => match message {
                    Some(message) => self.handle(message),
                    None => return std::mem::take(&mut self.finished_waiters),
                },
                () = tokio::time::sleep_until(deadline.unwrap_or_else(tokio::time::Instant::now)),
                    if self.player_pending => {}
            }
            if self.exiting {
                return std::mem::take(&mut self.finished_waiters);
            }
            self.finish_turn();
        }
    }

    fn drain_transport_calls(&mut self) {
        for call in self.group_control.take_transport_calls() {
            self.group_control.run_transport(call);
        }
    }

    fn finish_turn(&mut self) {
        self.drain_transport_calls();
        let flush_player = !self.pending_acks.is_empty();
        self.publish(flush_player);
        for id in std::mem::take(&mut self.pending_acks) {
            self.send(Update::CommandDone(id));
        }
        if std::mem::take(&mut self.resend_queue_after_ack) {
            let entries = self.controller.lock().queue().entries().to_vec();
            self.send(Update::Queue(ListDiff::Reset(entries)));
        }
    }

    fn send(&self, update: Update) {
        let _ = self.updates.send(update);
    }

    /// Send the state values that have changed. A player update waits when the last one is younger than the interval,
    /// unless `flush_player` is true (command completion).
    fn publish(&mut self, flush_player: bool) {
        self.drain_controller_events();
        // The core drains the events of a play or pause command now. Later events have no request time.
        self.transport_ms = None;
        self.run_sync_outputs();
        self.run_scrobble_actions();
        self.session.syncing =
            self.server.is_some() && (self.session.awaiting_server || self.sync_running);
        self.session.server_epoch = self.epoch;
        self.session.pending_writes = self
            .scrobble_target()
            .map_or(0, |target| target.writes.pending_count());
        if self.session_sent.as_ref() != Some(&self.session) {
            self.session_sent = Some(self.session.clone());
            self.send(Update::Session(self.session.clone()));
        }
        let state = self.player_state();
        if self.player_sent.as_ref() == Some(&state) {
            self.player_pending = false;
        } else if flush_player
            || self
                .player_sent_at
                .is_none_or(|sent| sent.elapsed() >= PLAYER_UPDATE_INTERVAL)
            || self
                .player_sent
                .as_ref()
                .is_some_and(|sent| is_player_transition(sent, &state))
        {
            self.player_sent = Some(state.clone());
            self.player_sent_at = Some(Instant::now());
            self.player_pending = false;
            self.send(Update::Player(state));
        } else {
            self.player_pending = true;
        }
        self.publish_scrobble_state();
        self.publish_replay_gain();
        self.publish_equalizer();
        self.publish_queue_order();
        self.publish_sleep_timer();
        self.publish_offline_state();
        self.publish_downloads_state();
        self.publish_group_state();
        self.publish_groups_found();
    }

    /// Send the list of the groups on the network when it changed.
    fn publish_groups_found(&mut self) {
        if !self.groups_dirty {
            return;
        }
        self.groups_dirty = false;
        let found: Vec<FoundGroup> = self
            .group
            .as_ref()
            .and_then(GroupPlayback::browser)
            .map(|browser| {
                browser
                    .entries()
                    .iter()
                    .map(|entry| FoundGroup {
                        key: entry.service.key.clone(),
                        name: entry.display_name().to_owned(),
                        addresses: entry.service.addresses.clone(),
                        port: entry.service.port,
                        member_count: entry.record.member_count,
                        host_name: entry.service.host_name.clone(),
                        protocol_version: entry.record.version,
                        status: match entry.availability() {
                            Availability::Joinable => FoundGroupStatus::Joinable,
                            Availability::VersionMismatch => FoundGroupStatus::VersionMismatch,
                            Availability::Locked => FoundGroupStatus::Locked,
                        },
                    })
                    .collect()
            })
            .unwrap_or_default();
        if self.groups_sent.as_ref() != Some(&found) {
            self.groups_sent = Some(found.clone());
            self.send(Update::GroupsFound(found));
        }
    }

    /// Send the state of the group when an event of the group, or a change of the queue in a group, made it dirty.
    fn publish_group_state(&mut self) {
        if !self.group_dirty {
            return;
        }
        self.group_dirty = false;
        let state = self.group_state();
        if self.group_sent.as_ref() != Some(&state) {
            self.group_sent = Some(state.clone());
            self.send(Update::Group(state));
        }
    }

    fn group_state(&self) -> GroupState {
        let Some(group) = &self.group else {
            return GroupState {
                available: false,
                ..GroupState::default()
            };
        };
        let session = group.state();
        GroupState {
            role: group.role(),
            in_group: group.in_group(),
            joining: group.is_joining(),
            reconnecting: group.is_reconnecting(),
            available: group.is_available(),
            mode: session.mode,
            can_control: group.can_control(),
            group_name: session.group_name.to_string_lossy(),
            join_key: group.join_key(),
            port: group.port(),
            host_address: group.host_address(),
            self_id: group.self_id(),
            shuffle: session.shuffle,
            repeat: match session.repeat {
                GroupRepeat::Off => RepeatMode::Off,
                GroupRepeat::All => RepeatMode::All,
                GroupRepeat::One => RepeatMode::One,
            },
            muted: group.is_muted(),
            latency_offset_ms: group.latency_offset_ms(),
            other_server_suspected: group.other_server_suspected(),
            current_item_id: session.current_item_id,
            upcoming_item_id: session.upcoming_item_id,
            playing: session.playing,
            members: session
                .members
                .iter()
                .map(|member| GroupMember {
                    member_id: member.member_id,
                    name: member.name.to_string_lossy(),
                })
                .collect(),
            queue: session
                .queue
                .iter()
                .map(|item| GroupQueueItem {
                    item_id: item.item_id,
                    song: group_song(&item.song),
                    added_by: item.added_by.to_string_lossy(),
                })
                .collect(),
            suggestions: session.suggestions.iter().map(group_suggestion).collect(),
        }
    }

    /// Read random songs of the library for the probe. The probe needs them when the queue of the host has too few songs.
    fn refresh_probe_samples(&self) {
        let Some(library) = self
            .server
            .as_ref()
            .and_then(|server| server.library.clone())
        else {
            self.probe_pool
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clear();
            return;
        };
        let pool = Arc::clone(&self.probe_pool);
        self.handle.spawn(async move {
            let query = LibraryQuery {
                entity: LibraryEntity::Song,
                sort: SortSpec::new(sort_field::RANDOM, false),
                ..LibraryQuery::default()
            };
            let rows = library
                .run(move |store| store.fetch(&query, 0, PROBE_SAMPLE_POOL))
                .await
                .unwrap_or_default();
            let samples = rows
                .into_iter()
                .filter_map(|item| match item {
                    LibraryItem::Song(song) => Some(SongInfo {
                        song_id: song.id.as_str().into(),
                        title: song.title.as_str().into(),
                        artist: song.artist_name.as_str().into(),
                        album: song.album_name.as_str().into(),
                        duration_ms: 0,
                    }),
                    _ => None,
                })
                .collect();
            *pool.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = samples;
        });
    }

    /// While the device is in a group, or joins one, the offline mode counts no failure and never switches by itself.
    /// It refuses the manual offline mode.
    fn follow_group_in_offline_mode(&self) {
        if let (Some(group), Some(offline)) = (&self.group, &self.offline) {
            offline.set_group_active(group.in_group() || group.is_joining());
        }
    }

    /// The timer for the end of a song needs the queue of the device. So the timer ends when a group starts.
    /// A device that cannot control the group cannot pause it. So it cannot start a timer for a time.
    fn follow_group_in_sleep_timer(&mut self) {
        if let Some(group) = &self.group {
            self.sleep
                .on_group_changed(group.in_group(), group.can_control());
        }
    }

    /// What a change of the group does to the rest of the core.
    fn apply_group_effects(&mut self, event: &GroupPlaybackEvent) {
        match event {
            GroupPlaybackEvent::InGroupChanged(in_group) => {
                // The queue of the player is the queue of the group, so the server must not store it.
                self.queue_sync_suspended = *in_group;
                self.shared.in_group.store(*in_group, Ordering::Relaxed);
                if let Some(sync) = &mut self.queue_sync {
                    sync.set_suspended(*in_group);
                }
                self.follow_group_in_offline_mode();
                self.follow_group_in_sleep_timer();
            }
            GroupPlaybackEvent::CanControlChanged(_) => self.follow_group_in_sleep_timer(),
            GroupPlaybackEvent::JoiningChanged(_) => self.follow_group_in_offline_mode(),
            GroupPlaybackEvent::RoleChanged(GroupRole::Host) => self.refresh_probe_samples(),
            _ => {}
        }
    }

    /// An event of the group. Each event can change the state, so the next publish sends it.
    fn on_group_event(&mut self, event: GroupPlaybackEvent) {
        self.group_dirty = true;
        self.apply_group_effects(&event);
        let event = match event {
            GroupPlaybackEvent::Unavailable => GroupEvent::Unavailable,
            GroupPlaybackEvent::Reconnected => GroupEvent::Reconnected,
            GroupPlaybackEvent::Notice(notice) => GroupEvent::MemberAction {
                member_name: notice.member_name.to_string_lossy(),
                action: notice.action,
            },
            GroupPlaybackEvent::MemberJoined(name) => {
                GroupEvent::MemberJoined(name.to_string_lossy())
            }
            GroupPlaybackEvent::MemberLeft(name) => GroupEvent::MemberLeft(name.to_string_lossy()),
            GroupPlaybackEvent::SuggestionAdded(suggestion) => {
                GroupEvent::SuggestionAdded(group_suggestion(&suggestion))
            }
            GroupPlaybackEvent::Suggested(count) => GroupEvent::Suggested(count),
            GroupPlaybackEvent::SuggestionResolved { suggestion, end } => {
                GroupEvent::SuggestionResolved {
                    suggestion: group_suggestion(&suggestion),
                    end,
                }
            }
            GroupPlaybackEvent::CommandRefused {
                reason,
                winner_name,
            } => GroupEvent::CommandRefused {
                reason,
                winner_name: winner_name.to_string_lossy(),
            },
            GroupPlaybackEvent::SongSkippedLocally {
                song_id,
                title,
                reason,
            } => GroupEvent::SongSkippedLocally {
                song_id,
                title,
                reason,
            },
            GroupPlaybackEvent::SessionEnded(reason) => GroupEvent::SessionEnded(reason),
            GroupPlaybackEvent::JoinFailed(reason) => GroupEvent::JoinFailed(reason),
            GroupPlaybackEvent::JoinKeyRotated(key) => GroupEvent::JoinKeyRotated(key),
            GroupPlaybackEvent::ServerProbeFinished { matched, checked } => {
                GroupEvent::ServerProbeFinished { matched, checked }
            }
            // The state carries the other values.
            _ => return,
        };
        self.send(Update::GroupEvent(event));
    }

    /// A pin needs the server, and a folder for the files.
    fn pin(&mut self, kind: PinKind, item_id: &str) {
        let Some(downloads) = self.downloads.clone() else {
            return;
        };
        if self
            .offline
            .as_ref()
            .is_none_or(|offline| offline.is_offline())
        {
            self.notice(NoticeCode::OfflineNotPossible, String::new());
        } else if !downloads.storage_chosen() {
            // The UI asks the user for a folder. The pin starts at `Command::ConfirmFolder`.
            self.pending_pin = Some(PinRequest {
                kind,
                item_id: item_id.to_owned(),
            });
            self.notice(NoticeCode::FolderChoiceNeeded, String::new());
        } else {
            self.pending_pin = None;
            downloads.pin(kind, item_id);
        }
    }

    /// Remove a pin. The core drops a pin that waits for the choice of the folder.
    fn unpin(&mut self, kind: PinKind, item_id: &str) {
        let Some(downloads) = &self.downloads else {
            return;
        };
        if self
            .pending_pin
            .as_ref()
            .is_some_and(|request| request.kind == kind && request.item_id == item_id)
        {
            self.pending_pin = None;
        }
        downloads.unpin(kind, item_id);
    }

    /// The settings as the UI stores them. The UI stores the default folder as an empty text.
    fn stored_settings(settings: &OfflineSettings) -> StoredOfflineSettings {
        StoredOfflineSettings {
            storage_directory: settings.storage_directory.clone(),
            quality_key: settings.quality.key(),
            storage_chosen: settings.storage_chosen,
        }
    }

    /// The user chose a folder. Before the first choice, the core checks the folder, stores it, and starts the sync.
    /// Then the pin that waited starts.
    fn confirm_folder(&mut self, directory: &str) {
        let Some(downloads) = self.downloads.clone() else {
            return;
        };
        if !downloads.storage_chosen() {
            let clean = OfflineSettings::clean_directory(directory);
            let problem = if clean.is_empty() {
                RootProblem::NotAbsolute
            } else {
                OfflineStorage::check_root(&clean, true)
            };
            if problem != RootProblem::None {
                self.send(Update::FolderRejected(problem));
                return;
            }
            let mut settings = downloads.settings();
            settings.storage_directory =
                if clean == OfflineSettings::default_directory(&self.data_dir) {
                    String::new()
                } else {
                    clean
                };
            settings.storage_chosen = true;
            downloads.set_settings(settings.clone());
            self.send(Update::OfflineSettings(Self::stored_settings(&settings)));
            if self
                .offline
                .as_ref()
                .is_some_and(|offline| !offline.is_offline())
            {
                downloads.sync();
            }
        }
        if let Some(request) = self.pending_pin.take() {
            downloads.pin(request.kind, &request.item_id);
        }
    }

    fn change_storage_directory(&mut self, directory: &str) {
        let Some(downloads) = self.downloads.clone() else {
            return;
        };
        if !downloads.storage_chosen() {
            self.confirm_folder(directory);
            return;
        }
        if downloads.is_moving_storage() {
            return;
        }
        self.move_progress = MoveProgress::default();
        downloads.change_storage_directory(directory);
    }

    fn publish_downloads_state(&mut self) {
        let Some(downloads) = &self.downloads else {
            return;
        };
        let downloader = downloads.downloader();
        let state = DownloadsState {
            overview: downloader.overview(),
            active: downloader.active_files(),
            stop_reason: downloader.stop_reason(),
            running: downloader.is_running(),
            paused: downloader.is_paused(),
            storage_chosen: downloads.storage_chosen(),
            moving: downloads.is_moving_storage(),
            move_progress: self.move_progress,
            pending_pin: self.pending_pin.clone(),
            revision: self.downloads_revision,
            quality_key: downloader.quality().key(),
        };
        if self.downloads_sent.as_ref() != Some(&state) {
            self.downloads_sent = Some(state.clone());
            self.send(Update::Downloads(state));
        }
    }

    /// Apply a change of the offline state to the downloads, the group and the songs that can play.
    fn offline_changed(&mut self) {
        // No downloads in offline mode.
        if let (Some(downloads), Some(offline)) = (&self.downloads, &self.offline) {
            downloads.set_allowed(!offline.is_offline());
        }
        // A group needs the server for the songs, so it is not available in offline mode.
        if let (Some(group), Some(offline)) = (&self.group, &self.offline) {
            group.set_available(offline.group_available());
        }
        // The songs that can play depend on the offline state.
        self.controller
            .lock()
            .mutate_queue(PlayQueue::refresh_playable);
    }

    fn publish_offline_state(&mut self) {
        let Some(offline) = &self.offline else {
            return;
        };
        let state = OfflineState {
            kind: match offline.state() {
                OfflineModeState::Online => OfflineKind::Online,
                OfflineModeState::OfflineManual => OfflineKind::Manual,
                OfflineModeState::OfflineAutomatic => OfflineKind::Automatic,
            },
            probing: offline.is_probing(),
        };
        if self.offline_sent != Some(state) {
            self.offline_sent = Some(state);
            self.send(Update::Offline(state));
        }
    }

    /// Handle the events of the controller until it has no more. The handling can make new events.
    /// The sleep timer is part of the loop: its outputs can change the controller.
    fn drain_controller_events(&mut self) {
        loop {
            let events = self.controller.lock().take_events();
            if events.is_empty() {
                self.check_stop_flag();
                if !self.run_sleep_outputs() {
                    return;
                }
                continue;
            }
            for event in events {
                // The controller can clear the flag "stop after the current song", and then change the queue (the index).
                // Both changes can come in one batch. The timer must see the flag first, as it does when it is told at once.
                // Otherwise a queue change of the batch disarms the timer before the flag ends it.
                self.check_stop_flag();
                self.on_controller_event(event);
            }
        }
    }

    /// The flag "stop after the current song" can end outside of the sleep timer: the controller clears it when it stops.
    fn check_stop_flag(&mut self) {
        let flag = self.controller.lock().queue().modes().stop_after_current();
        if flag != self.stop_flag_seen {
            self.stop_flag_seen = flag;
            self.sleep
                .on_stop_after_current_changed(flag, self.controller.lock().is_playing());
        }
    }

    /// Do what the sleep timer asks. The result is true when it asked for something.
    fn run_sleep_outputs(&mut self) -> bool {
        let outputs = self.sleep.take_outputs();
        let any = !outputs.is_empty();
        for output in outputs {
            match output {
                SleepTimerOutput::SetVolumeScale(scale) => {
                    self.controller.lock().set_volume_scale(scale)
                }
                SleepTimerOutput::PausePlayback => self.controller.lock().pause(),
                SleepTimerOutput::SetStopAfterCurrent(stop) => {
                    self.stop_flag_seen = stop;
                    self.controller
                        .lock()
                        .mutate_queue(|queue| queue.set_stop_after_current(stop));
                }
                SleepTimerOutput::StartTickTimer(delay_ms) => {
                    self.sleep_tick_run += 1;
                    let run = self.sleep_tick_run;
                    let task = self.sleep_timer_task(delay_ms, Msg::SleepTick(run));
                    if let Some(old) = self.sleep_tick.replace(task) {
                        old.abort();
                    }
                }
                SleepTimerOutput::StopTickTimer => {
                    self.sleep_tick_run += 1;
                    if let Some(task) = self.sleep_tick.take() {
                        task.abort();
                    }
                }
                SleepTimerOutput::StartRestoreTimer(delay_ms) => {
                    self.sleep_restore_run += 1;
                    let run = self.sleep_restore_run;
                    let task = self.sleep_timer_task(delay_ms, Msg::SleepRestore(run));
                    if let Some(old) = self.sleep_restore.replace(task) {
                        old.abort();
                    }
                }
                SleepTimerOutput::StopRestoreTimer => {
                    self.sleep_restore_run += 1;
                    if let Some(task) = self.sleep_restore.take() {
                        task.abort();
                    }
                }
                // The state update carries these values.
                SleepTimerOutput::ModeChanged(_)
                | SleepTimerOutput::RemainingChanged(_)
                | SleepTimerOutput::FadingChanged(_)
                | SleepTimerOutput::AvailabilityChanged
                | SleepTimerOutput::LastMinutesChanged(_) => {}
                SleepTimerOutput::Finished => self.send(Update::SleepTimerFinished),
            }
        }
        any
    }

    /// A task that sends a message once, after the delay.
    fn sleep_timer_task(&self, delay_ms: u64, message: Msg) -> JoinHandle<()> {
        let commands = self.commands.clone();
        self.handle.spawn(async move {
            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
            let _ = commands.send(message);
        })
    }

    fn publish_sleep_timer(&mut self) {
        let state = SleepTimerState {
            mode: self.sleep.mode(),
            remaining_seconds: self.sleep.remaining_seconds(),
            fading: self.sleep.is_fading(),
            last_minutes: self.sleep.last_minutes(),
            time_available: self.sleep.time_available(),
            end_available: self.sleep.end_available(),
        };
        if self.sleep_sent != Some(state) {
            self.sleep_sent = Some(state);
            self.send(Update::SleepTimer(state));
        }
    }

    /// Give the group the events of the controller that it follows.
    fn forward_to_group(&self, event: &ControllerEvent) {
        if self.group.is_none() {
            return;
        }
        let mapped = match event {
            ControllerEvent::FileLoaded => GroupControllerEvent::FileLoaded,
            ControllerEvent::PlaybackRestarted => GroupControllerEvent::PlaybackRestarted,
            ControllerEvent::PositionChanged(position_ms) => {
                GroupControllerEvent::PositionChanged(*position_ms)
            }
            ControllerEvent::SongFinished {
                song,
                player_continues,
            } => GroupControllerEvent::SongFinished {
                song: song.clone(),
                player_continues: *player_continues,
            },
            ControllerEvent::SongFailed {
                song,
                reason,
                player_continues,
            } => GroupControllerEvent::SongFailed {
                song: song.clone(),
                reason: reason.clone(),
                player_continues: *player_continues,
            },
            // New data of an entry can change the upcoming song of the group.
            ControllerEvent::QueueDiff(QueueDiff::EntryChanged { .. }) => {
                GroupControllerEvent::QueueDataChanged
            }
            _ => return,
        };
        self.group_control.emit(&mapped);
    }

    fn on_controller_event(&mut self, event: ControllerEvent) {
        self.forward_to_group(&event);
        if matches!(
            event,
            ControllerEvent::QueueDiff(_)
                | ControllerEvent::CurrentSongChanged
                | ControllerEvent::PlayingChanged(_)
        ) && self.group.as_ref().is_some_and(GroupPlayback::in_group)
        {
            self.group_dirty = true;
        }
        match event {
            ControllerEvent::QueueDiff(diff) => {
                // A change of the rows is an edit of the queue. A flag or a changed entry is not.
                let edit = !matches!(
                    diff,
                    QueueDiff::EntryChanged { .. } | QueueDiff::CurrentFlagChanged { .. }
                );
                if edit
                    && !self.restoring
                    && let Some(sync) = &mut self.queue_sync
                {
                    sync.on_content_changed();
                }
                if edit {
                    self.request_bare_songs();
                }
                self.sleep.on_queue_changed(self.controller.lock().queue());
                if let Some(diff) = ListDiff::from_queue(diff) {
                    self.send(Update::Queue(diff));
                }
            }
            ControllerEvent::CurrentSongChanged => {
                self.player_error = None;
                self.sleep.on_queue_changed(self.controller.lock().queue());
                if !self.restoring
                    && let Some(sync) = &mut self.queue_sync
                {
                    sync.on_current_song_changed();
                }
            }
            ControllerEvent::PositionChanged(position_ms) => {
                if let Some(sync) = &mut self.queue_sync {
                    sync.set_position_ms(position_ms);
                }
            }
            ControllerEvent::ErrorOccurred(detail) => {
                self.player_error = Some(PlayerError {
                    code: PlayerErrorCode::Engine,
                    detail,
                });
            }
            ControllerEvent::NoPlayableStream => {
                self.player_error = Some(PlayerError {
                    code: PlayerErrorCode::NoPlayableStream,
                    detail: String::new(),
                });
            }
            ControllerEvent::SongsSkipped(count) => {
                self.notice(NoticeCode::SongsSkipped, count.to_string());
            }
            ControllerEvent::NoSongCanPlay => {
                self.notice(NoticeCode::NoSongCanPlay, String::new());
            }
            ControllerEvent::PlayBegan(song) => {
                self.scrobbler.begin(song.clone());
                self.send(Update::PlayBegan(song));
            }
            ControllerEvent::PlayEnded => {
                self.scrobbler.end();
                self.send(Update::PlayEnded);
            }
            ControllerEvent::Seeked(position_ms) => self.send(Update::Seeked(position_ms)),
            ControllerEvent::PlayingChanged(playing) => {
                self.sleep.on_playing_changed(playing);
                self.scrobbler.set_playing(playing, self.transport_ms);
                if let Some(sync) = &mut self.queue_sync {
                    sync.set_playing(playing, self.controller.lock().queue());
                }
            }
            ControllerEvent::LoadingChanged(loading) => self.scrobbler.set_loading(loading),
            ControllerEvent::StreamInfoChanged(info) => {
                let info = self.with_known_bit_rate(info);
                self.send(Update::StreamInfo(info));
            }
            ControllerEvent::AnalysisLevels(frame) => self.send(Update::Levels(frame)),
            ControllerEvent::EngineSpeedChanged(speed) => {
                self.scrobbler.set_speed(speed);
                self.send(Update::EngineSpeedChanged(speed));
            }
            ControllerEvent::CrossfadeTimer(command) => self.crossfade_timer_command(command),
            ControllerEvent::MoreSongsNeeded(last) => self.find_more_songs(last),
            _ => {}
        }
    }

    /// Fill the bit rate of a stream that the player did not report. A player cannot read it from a transcoded stream that has no
    /// header with it. The song, the limit, and the format give it (`stream_bit_rate`). An empty report or a radio station stays as it is.
    fn with_known_bit_rate(&self, mut info: StreamInfo) -> StreamInfo {
        if info.bit_rate > 0 || info.codec.is_empty() {
            return info;
        }
        let song = self.controller.lock().current_song().cloned();
        if let Some(song) = song.filter(|song| !song.is_radio()) {
            let quality = self.shared.stream_quality();
            info.bit_rate = stream_bit_rate(
                0,
                song.bit_rate,
                &song.suffix,
                quality.max_bit_rate,
                quality.format,
            );
        }
        info
    }

    /// Ask for the songs that auto-continue adds after `last`. Similar songs of the artist come first, then random songs.
    /// Without a server, a radio station, or in offline mode, the queue gets no songs.
    fn find_more_songs(&self, last: Song) {
        let server = match &self.server {
            Some(server)
                if !last.is_radio() && !self.offline.as_ref().is_some_and(|o| o.is_offline()) =>
            {
                Arc::clone(&server.subsonic)
            }
            _ => {
                self.controller.lock().continue_with(Vec::new());
                return;
            }
        };
        let (commands, epoch) = (self.commands.clone(), self.epoch);
        self.handle.spawn(async move {
            let mut songs = Vec::new();
            if !last.artist_id.is_empty() {
                songs = server
                    .get_similar_songs(&last.artist_id, AUTO_CONTINUE_SONGS)
                    .await
                    .unwrap_or_default();
            }
            // Navidrome has no similar songs without an external source. Then the random songs are the answer.
            if songs.is_empty() {
                songs = server
                    .get_random_songs(AUTO_CONTINUE_SONGS)
                    .await
                    .unwrap_or_default();
            }
            let _ = commands.send(Msg::MoreSongs { epoch, songs });
        });
    }

    /// Add the songs of auto-continue that are not in the queue yet.
    fn continue_queue(&self, songs: Vec<Song>) {
        let mut controller = self.controller.lock();
        let queued: HashSet<String> = controller
            .queue()
            .entries()
            .iter()
            .map(|entry| entry.song.id.clone())
            .collect();
        let fresh = songs
            .into_iter()
            .filter(|song| !queued.contains(&song.id))
            .collect();
        controller.continue_with(fresh);
    }

    fn ensure_secondary(&mut self) {
        if self.secondary.is_some() {
            return;
        }
        if let Some(factory) = self.secondary_factory.take() {
            let player = factory(Arc::new(EventSink(self.commands.clone(), DeckId::Secondary)));
            let audio = self.primary.player.audio_output_settings();
            if !audio.device.is_empty() {
                player.set_audio_device(&audio.device);
            }
            if audio.exclusive {
                player.set_audio_exclusive(true);
            }
            if !audio.gapless {
                player.set_gapless_audio(false);
            }
            let secondary = DeckRecorder::new(player);
            self.controller
                .lock()
                .set_secondary_player(Some(secondary.deck.clone()));
            self.secondary = Some(secondary);
        }
    }

    fn crossfade_timer_command(&mut self, command: ControllerTimerCommand) {
        if let Some(old) = self.crossfade_timer.take() {
            old.abort();
        }
        if let ControllerTimerCommand::Start {
            interval_ms,
            single_shot,
        } = command
        {
            let commands = self.commands.clone();
            let interval = Duration::from_millis(interval_ms);
            self.crossfade_timer = Some(self.handle.spawn(async move {
                if single_shot {
                    tokio::time::sleep(interval).await;
                    let _ = commands.send(Msg::CrossfadeTick);
                    return;
                }
                let mut ticks = tokio::time::interval(interval);
                ticks.tick().await;
                loop {
                    ticks.tick().await;
                    if commands.send(Msg::CrossfadeTick).is_err() {
                        return;
                    }
                }
            }));
        }
    }

    fn scrobble_target(&self) -> Option<Arc<ScrobbleTarget>> {
        self.server
            .as_ref()
            .and_then(|server| server.scrobble.clone())
    }

    fn run_scrobble_actions(&mut self) {
        for action in self.scrobbler.take_actions() {
            match action {
                ScrobbleAction::NowPlaying {
                    song,
                    started_at_ms,
                } => {
                    if let Some(target) = self.scrobble_target() {
                        target.now_playing(&song, started_at_ms);
                    }
                }
                ScrobbleAction::Record {
                    song,
                    started_at_ms,
                    scrobble,
                } => {
                    if let Some(target) = self.scrobble_target() {
                        target.record(&song, started_at_ms, scrobble);
                    }
                }
                ScrobbleAction::StartTimer { interval_ms } => {
                    let commands = self.commands.clone();
                    let interval = Duration::from_millis(interval_ms);
                    if let Some(old) = self.scrobble_timer.replace(self.handle.spawn(async move {
                        let mut ticks = tokio::time::interval(interval);
                        ticks.tick().await;
                        loop {
                            ticks.tick().await;
                            let _ = commands.send(Msg::ScrobbleTick);
                        }
                    })) {
                        old.abort();
                    }
                }
                ScrobbleAction::StopTimer => {
                    if let Some(timer) = self.scrobble_timer.take() {
                        timer.abort();
                    }
                }
            }
        }
    }

    fn publish_equalizer(&mut self) {
        let matches = |preset: &EqualizerPreset| {
            preset.gains_db == self.equalizer.gains_db
                && preset.preamp_db == self.equalizer.preamp_db
        };
        let current_preset = built_in_equalizer_presets()
            .iter()
            .chain(&self.user_presets)
            .find(|preset| matches(preset))
            .map(|preset| preset.id.clone());
        let state = EqualizerState {
            settings: self.equalizer,
            current_preset,
        };
        if self.equalizer_sent.as_ref() != Some(&state) {
            self.equalizer_sent = Some(state.clone());
            self.send(Update::Equalizer(state));
        }
    }

    /// Take new equalizer settings, limited to their ranges. The player gets them when they changed.
    fn update_equalizer(&mut self, settings: EqSettings) {
        let settings = equalizer::clamped(&settings);
        if settings != self.equalizer {
            self.equalizer = settings;
            // The player always gets the settings. A missing value would reset the gains.
            self.controller.lock().set_equalizer(Some(settings));
        }
    }

    fn apply_equalizer_preset(&mut self, id: &str) {
        let found = built_in_equalizer_presets()
            .iter()
            .chain(&self.user_presets)
            .find(|preset| preset.id == id);
        if let Some(preset) = found {
            self.update_equalizer(EqSettings {
                gains_db: preset.gains_db,
                preamp_db: preset.preamp_db,
                ..self.equalizer
            });
        }
    }

    fn publish_replay_gain(&mut self) {
        let settings = *self.controller.lock().replay_gain();
        if self.replay_gain_sent != Some(settings) {
            self.replay_gain_sent = Some(settings);
            self.send(Update::ReplayGain(settings));
        }
    }

    /// Send the play order of the queue when it changed. The view of the queue shows the time of each song from it.
    fn publish_queue_order(&mut self) {
        let (order, play_order) = {
            let controller = self.controller.lock();
            let queue = controller.queue();
            (queue.upcoming_entry_ids(), queue.play_order())
        };
        if self.queue_order_sent.as_ref() != Some(&order) {
            self.queue_order_sent = Some(order.clone());
            self.send(Update::QueueOrder(order));
        }
        if self.play_order_sent.as_ref() != Some(&play_order) {
            self.play_order_sent = Some(play_order.clone());
            self.send(Update::PlayOrder(play_order));
        }
    }

    fn publish_scrobble_state(&mut self) {
        let accounts = self
            .server
            .as_ref()
            .and_then(|server| {
                self.profiles
                    .scrobble_accounts_for_url(&server.profile.base_url)
                    .ok()
            })
            .unwrap_or_default()
            .into_iter()
            .map(|account| ScrobbleAccountInfo {
                id: account.id,
                base_url: account.base_url,
                user_name: account.user_name,
                enabled: account.enabled,
            })
            .collect();
        let state = ScrobbleState {
            enabled: self.scrobbler.enabled(),
            private_mode: self.scrobbler.private_mode(),
            pending_count: self
                .scrobble_target()
                .map_or(0, |target| target.writes.pending_scrobble_count()),
            error: self.scrobble_error.clone(),
            accounts,
        };
        if self.scrobble_sent.as_ref() != Some(&state) {
            self.scrobble_sent = Some(state.clone());
            self.send(Update::Scrobble(state));
        }
    }

    fn notice(&self, code: NoticeCode, detail: String) {
        self.send(Update::Notice(Notice { code, detail }));
    }

    fn player_state(&self) -> PlayerState {
        let controller = self.controller.lock();
        let queue = controller.queue();
        PlayerState {
            playing: controller.is_playing(),
            loading: controller.is_loading(),
            song: controller.current_song().cloned(),
            current_entry_id: queue.current_entry_id(),
            queue_index: queue.current_index(),
            position_ms: controller.position_ms(),
            position_clock_ns: self.clock_ns,
            duration_ms: controller.duration_ms(),
            volume: controller.volume(),
            muted: controller.is_muted(),
            speed: controller.speed(),
            pitch_correction: controller.pitch_correction(),
            speed_locked: controller.speed_locked(),
            has_next: controller.has_next(),
            shuffle: queue.shuffle(),
            repeat: queue.repeat(),
            crossfade_seconds: controller.crossfade_seconds(),
            stop_after_current: queue.modes().stop_after_current(),
            shuffle_style: queue.modes().shuffle_style(),
            auto_continue: queue.modes().auto_continue(),
            repeat_count: queue.modes().repeat_count(),
            error: self.player_error.clone(),
        }
    }

    fn handle(&mut self, message: Msg) {
        match message {
            Msg::Shutdown(done) => self.begin_quit(done),
            Msg::ScrobblesShutdown(done) => self.begin_scrobbles_quit(done),
            Msg::QuitTimeout(run) if run == self.quit_run => self.advance_quit(true),
            message => {
                self.handle_message(message);
                // Each answer can end the wait of the end of the program.
                if self.quit.is_some() {
                    self.advance_quit(false);
                }
            }
        }
    }

    /// Write the queue now, then wait for the write (`Playback::shutdown`). `advance_quit` does the rest.
    fn begin_quit(&mut self, done: oneshot::Sender<()>) {
        if let Some(wait) = &mut self.quit {
            wait.mark_exit();
            wait.add_waiter(done);
            return;
        }
        if let Some(sync) = &mut self.queue_sync {
            sync.set_playing(false, self.controller.lock().queue());
            sync.flush(self.controller.lock().queue());
        }
        self.run_sync_outputs();
        self.quit = Some(QuitWait::new(done));
        self.advance_quit(false);
    }

    /// Stop the sends of the write queue and wait for the plays in flight. The play queue is not written.
    fn begin_scrobbles_quit(&mut self, done: oneshot::Sender<()>) {
        if let Some(wait) = &mut self.quit {
            wait.add_waiter(done);
            return;
        }
        if let Some(target) = self.scrobble_target() {
            target.writes.close_for_quit();
        }
        self.quit = Some(QuitWait::for_scrobbles(done));
        self.advance_quit(false);
    }

    /// Do the next step of the end of the program (`Scrobbler::shutdown` is the second step).
    fn advance_quit(&mut self, mut timed_out: bool) {
        loop {
            let saving = self
                .queue_sync
                .as_ref()
                .is_some_and(PlayQueueSync::is_saving);
            let in_flight = self
                .scrobble_target()
                .map_or(0, |target| target.writes.scrobbles_in_flight());
            let Some(wait) = self.quit.as_mut() else {
                return;
            };
            match wait.step(saving, in_flight, timed_out) {
                QuitStep::Wait { start_timer } => {
                    if start_timer {
                        self.start_quit_timer();
                    }
                    return;
                }
                QuitStep::CloseWrites => {
                    self.stop_quit_timer();
                    if let Some(target) = self.scrobble_target() {
                        target.writes.close_for_quit();
                    }
                    timed_out = false;
                }
                QuitStep::Done => {
                    self.stop_quit_timer();
                    if let Some(wait) = self.quit.take() {
                        if wait.exit_on_done() {
                            self.shutdown_cleanup();
                            self.finished_waiters.extend(wait.into_waiters());
                            self.exiting = true;
                        } else {
                            wait.finish();
                        }
                    }
                    return;
                }
            }
        }
    }

    fn abort_tasks(&mut self) {
        for task in [
            self.sync_task.take(),
            self.crossfade_timer.take(),
            self.scrobble_timer.take(),
            self.sleep_tick.take(),
            self.sleep_restore.take(),
            self.quit_timer.take(),
            self.notify_timer.take(),
            self.group_events_task.take(),
        ]
        .into_iter()
        .flatten()
        {
            task.abort();
        }
        self.sync_timers.stop_all();
    }

    fn shutdown_cleanup(&mut self) {
        self.abort_tasks();
        self.shared.set(None);
        self.server = None;
        self.queue_sync = None;
        self.group = None;
        self.downloads = None;
        self.offline = None;
        self.lrclib = None;
        self.metadata = None;
    }

    fn start_quit_timer(&mut self) {
        self.stop_quit_timer();
        let (run, commands) = (self.quit_run, self.commands.clone());
        self.quit_timer = Some(self.handle.spawn(async move {
            tokio::time::sleep(QUIT_WAIT).await;
            let _ = commands.send(Msg::QuitTimeout(run));
        }));
    }

    /// Stop the time limit. The number of the run changes, so a message of the old timer does nothing.
    fn stop_quit_timer(&mut self) {
        self.quit_run += 1;
        if let Some(timer) = self.quit_timer.take() {
            timer.abort();
        }
    }

    fn handle_message(&mut self, message: Msg) {
        match message {
            // A lookup of songs holds the later commands, so that they keep their order.
            Msg::Command { id, command } if self.resolving.is_some() => {
                self.deferred.push_back(Msg::Command { id, command });
            }
            Msg::Transport {
                id,
                command,
                requested_ms,
            } if self.resolving.is_some() => {
                self.deferred.push_back(Msg::Transport {
                    id,
                    command,
                    requested_ms,
                });
            }
            Msg::Transport {
                id,
                command,
                requested_ms,
            } => {
                self.transport_ms = Some(requested_ms);
                self.command(id, command);
            }
            Msg::GroupHostNow {
                group_name,
                display_name,
                mode,
                port,
                answer,
            } => {
                let state = if self.group_host(&group_name, &display_name, mode, port) {
                    Some(self.group_state())
                } else {
                    None
                };
                let _ = answer.send(state);
            }
            Msg::ListProfiles(reply) => {
                let _ = reply.send(self.profiles.profiles().unwrap_or_default());
            }
            Msg::AddScrobbleAccount {
                user_name,
                password,
                reply,
            } => self.add_scrobble_account(user_name, password, reply),
            Msg::ScrobbleAccountPinged {
                epoch,
                base_url,
                user_name,
                password,
                client,
                ping_result,
                reply,
            } => self.finish_add_scrobble_account(
                epoch,
                base_url,
                user_name,
                password,
                client,
                ping_result,
                reply,
            ),
            Msg::ScrobbleAccountSecretSaved {
                epoch,
                account,
                client,
                result,
                reply,
            } => self.finish_scrobble_account_secret(epoch, account, client, result, reply),
            Msg::SetScrobbleAccountEnabled { id, enabled, reply } => {
                self.set_scrobble_account_enabled(id, enabled, reply);
            }
            Msg::RemoveScrobbleAccount { id, reply } => {
                self.remove_scrobble_account(id, reply);
            }
            Msg::Command { id, command } => self.command(id, command),
            Msg::SleepCommand {
                id,
                command,
                requested_ms,
            } if self.resolving.is_some() => {
                self.deferred.push_back(Msg::SleepCommand {
                    id,
                    command,
                    requested_ms,
                });
            }
            Msg::SleepCommand {
                id,
                command,
                requested_ms,
            } => {
                self.sleep_command(command, requested_ms);
                self.pending_acks.push(id);
            }
            Msg::SongsFetched {
                epoch,
                run,
                action,
                ids,
                found,
                answers,
            } if self.resolving == Some(run) => {
                self.resolving = None;
                // The actor drops an answer of another server.
                if epoch == self.epoch {
                    let found = fill_found(&ids, found, answers);
                    self.apply_songs(action, found);
                }
                if let Some(id) = self.resolving_command.take() {
                    self.pending_acks.push(id);
                }
                self.finish_turn();
                self.run_deferred();
            }
            Msg::GroupWake(Wake::Touched) => {}
            Msg::Group(event) => self.on_group_event(event),
            Msg::GroupBrowserChanged => self.groups_dirty = true,
            Msg::Engine(deck, event) => {
                let recorder = match deck {
                    DeckId::Primary => Some(&self.primary),
                    DeckId::Secondary => self.secondary.as_ref(),
                };
                if let Some(recorder) = recorder {
                    recorder.record(&event);
                }
                if let EngineEvent::Position(sample) = &event
                    && deck == self.controller.lock().active_deck_id()
                {
                    self.clock_ns = sample.clock_ns;
                }
                self.controller.lock().on_engine_event(deck, event);
            }
            Msg::PasswordRead {
                run,
                profile,
                result,
            } if run == self.connect_run => match result {
                Ok(Some(password)) => self.open_session(profile, &password),
                Ok(None) => self.fail_connect(ErrorCode::PasswordNotSaved, ""),
                Err(error) => self.fail_connect(ErrorCode::SecretReadFailed, &error.message),
            },
            Msg::Pinged {
                run,
                server,
                password,
                result,
            } if run == self.connect_run => match result {
                Ok(_) => self.finish_connect(server, &password),
                Err(error) => {
                    self.session.phase = SessionPhase::NoServer;
                    self.session.error = Some(error.into());
                }
            },
            Msg::SecretWritten(Err(error)) => {
                // The session works without the saved password. The next start asks for it again.
                self.session.error =
                    Some(CoreError::new(ErrorCode::SecretWriteFailed, error.message));
            }
            Msg::LibraryOpened {
                run,
                server,
                library,
            } if run == self.connect_run => match library {
                Ok(library) => self.install(server, library),
                Err(error) => {
                    self.session.phase = SessionPhase::NoServer;
                    self.session.error = Some(error);
                }
            },
            Msg::LastSync { epoch, synced_at } if epoch == self.epoch => {
                self.session.last_sync = Some(synced_at).filter(|text| !text.is_empty());
            }
            Msg::Sync { run, event } if run == self.sync_run => self.sync_event(event),
            Msg::ScrobbleTick => self.scrobbler.check(),
            Msg::MoreSongs { epoch, songs } if epoch == self.epoch => self.continue_queue(songs),
            Msg::BookmarkDone {
                epoch,
                song_id,
                saved,
                result,
            } if epoch == self.epoch => match result {
                Ok(()) => {
                    let code = if saved {
                        NoticeCode::BookmarkSaved
                    } else {
                        NoticeCode::BookmarkDeleted
                    };
                    self.notice(code, song_id);
                    self.send(Update::BookmarksChanged);
                }
                Err(error) => self.send(Update::BookmarkFailed(error.into())),
            },
            Msg::RadioDone {
                epoch,
                change,
                result,
            } if epoch == self.epoch => match result {
                Ok(()) => {
                    let (code, detail) = match change {
                        RadioChange::Created => (NoticeCode::RadioStationCreated, String::new()),
                        RadioChange::Updated(id) => (NoticeCode::RadioStationUpdated, id),
                        RadioChange::Deleted(id) => (NoticeCode::RadioStationDeleted, id),
                    };
                    self.notice(code, detail);
                    self.send(Update::RadioStationsChanged);
                }
                Err(error) => self.send(Update::RadioStationFailed(error.into())),
            },
            Msg::PlaylistExported { epoch, export } if epoch == self.epoch => {
                self.send(Update::PlaylistExport(export));
            }
            Msg::ExportDone { epoch, outcome } if epoch == self.epoch => {
                self.send(Update::ExportDone(outcome));
            }
            Msg::PlaylistDone { epoch, answer } if epoch == self.epoch => {
                if answer.touched {
                    self.library_changed();
                }
                for event in answer.events {
                    match event {
                        // The server gave no id. So the core reads the playlists again, as the C++ class does.
                        Ok(PlaylistEvent::Created { id, name }) if id.is_empty() => {
                            self.refresh(false);
                            self.send(Update::PlaylistDone(PlaylistEvent::Created { id, name }));
                        }
                        Ok(event) => self.send(Update::PlaylistDone(event)),
                        Err(error) => self.send(Update::PlaylistFailed(error)),
                    }
                }
            }
            Msg::BareSongsLooked {
                epoch,
                requested,
                details,
            } if epoch == self.epoch => self.apply_bare_songs(&requested, details),
            Msg::SimilarDone {
                epoch,
                run,
                seed,
                result,
            } if epoch == self.epoch && run == self.similar_run => match result {
                Ok(answer) => match similar_queue(seed, answer) {
                    Some(songs) => self.controller.lock().play_songs(songs, 0),
                    None => self.notice(NoticeCode::NoSimilarSongs, String::new()),
                },
                Err(error) => self.send(Update::SimilarSongsFailed(error.into())),
            },
            Msg::CrossfadeTick => self.controller.lock().on_crossfade_tick(),
            Msg::SleepTick(run) if run == self.sleep_tick_run => {
                self.sleep.tick(
                    self.sleep_clock.monotonic_ms(),
                    self.controller.lock().is_playing(),
                );
            }
            Msg::SleepRestore(run) if run == self.sleep_restore_run => {
                self.sleep.on_restore_timeout();
            }
            Msg::WentOnline => {
                // The core could not read the stored queue at the start. The queue that the user made in the meantime wins.
                if self.restore_queue
                    && let Some(sync) = self.queue_sync.as_mut().filter(|sync| !sync.is_enabled())
                {
                    sync.restore();
                }
                self.server_reachable();
            }
            Msg::StartedOffline => self.check_cached_library(),
            Msg::GoOnlineFailed(error) => {
                self.session.awaiting_server = false;
                self.send(Update::GoOnlineFailed(error));
            }
            Msg::OfflineChanged => self.offline_changed(),
            Msg::LocalFilesChanged(ids) => self.local_files_changed(&ids),
            Msg::DownloadsChanged => {}
            Msg::DownloadsRevision => self.downloads_revision += 1,
            Msg::PlayableChanged => self.request_library_notify(),
            Msg::LibraryNotifyTimer(run) if run == self.notify_run => {
                self.notify_timer = None;
                if std::mem::take(&mut self.notify_pending) {
                    self.request_library_notify();
                }
            }
            Msg::PinFinished {
                kind,
                item_id,
                error,
            } => {
                // A repeat (Busy) has the answer of the first request later.
                if error != PinError::None && error != PinError::Busy {
                    self.send(Update::PinFailed(PinFailure {
                        kind,
                        item_id,
                        error,
                    }));
                }
            }
            Msg::FolderChoiceNeeded => {
                // A pin that the core holds has the dialog already.
                if self.pending_pin.is_none() {
                    self.notice(NoticeCode::FolderChoiceNeeded, String::new());
                }
            }
            Msg::OfflineSettingsChanged(settings) => {
                self.send(Update::OfflineSettings(Self::stored_settings(&settings)));
            }
            Msg::StorageMoveProgress(progress) => self.move_progress = progress,
            Msg::StorageMoveFinished {
                ok,
                cancelled,
                error,
            } => {
                self.move_progress = MoveProgress::default();
                self.send(Update::StorageMoveFinished {
                    ok,
                    cancelled,
                    error,
                });
            }
            Msg::RedownloadQueued(count) => match count {
                1.. => self.notice(NoticeCode::RedownloadQueued, count.to_string()),
                0 => self.notice(NoticeCode::RedownloadNothingToDo, String::new()),
                _ => self.notice(NoticeCode::RedownloadFailed, String::new()),
            },
            Msg::CachedLibrary { epoch, synced_at } if epoch == self.epoch => {
                // A library that synced once is the cache that the core shows.
                if synced_at.is_empty() {
                    self.discard_server();
                    self.session.phase = SessionPhase::NoServer;
                    self.session.error = Some(CoreError::new(ErrorCode::NoCachedLibrary, ""));
                }
            }
            Msg::Write { epoch, event } if epoch == self.epoch => self.write_event(event),
            Msg::LibraryTouched { epoch } if epoch == self.epoch => self.library_changed(),
            Msg::OldPlaysStored { epoch, ids } if epoch == self.epoch => self.remove_old_plays(ids),
            Msg::SyncTimer {
                epoch,
                timer,
                generation,
            } if epoch == self.epoch && self.sync_timers.is_current(timer, generation) => {
                if let Some(sync) = &mut self.queue_sync {
                    sync.on_timer(timer, self.controller.lock().queue());
                }
            }
            Msg::QueueRead { epoch, result } if epoch == self.epoch => {
                if let Some(sync) = &mut self.queue_sync {
                    sync.on_restore_result(result);
                }
            }
            Msg::LocalQueueRead { epoch, queue } if epoch == self.epoch => {
                if let Some(sync) = &mut self.queue_sync {
                    sync.use_local_copy(queue);
                }
            }
            Msg::MarkFailed { epoch, failure } if epoch == self.epoch => self.undo_mark(failure),
            Msg::QueueSaved { epoch, result } if epoch == self.epoch => {
                if let Some(sync) = &mut self.queue_sync {
                    sync.on_save_finished(result, self.controller.lock().queue());
                }
            }
            Msg::PlaysNotSaved { epoch, detail } if epoch == self.epoch => {
                self.scrobble_error = Some(CoreError::new(ErrorCode::PlaysNotSaved, detail));
            }
            // A result of an old run, or a result without an effect.
            _ => {}
        }
    }

    fn command(&mut self, id: CommandId, command: Command) {
        match command {
            Command::Play { song_ids, start } => {
                self.start_songs(id, SongsAction::Play { start }, song_ids);
                return;
            }
            Command::PlayShuffled { song_ids } => {
                self.start_songs(id, SongsAction::PlayShuffled, song_ids);
                return;
            }
            Command::QueueAppend { song_ids } => {
                self.start_songs(id, SongsAction::Append, song_ids);
                return;
            }
            Command::QueuePlayNext { song_ids } => {
                self.start_songs(id, SongsAction::PlayNext, song_ids);
                return;
            }
            command => self.run_sync_command(command),
        }
        self.pending_acks.push(id);
    }

    fn run_sync_command(&mut self, command: Command) {
        match command {
            Command::Connect {
                name,
                url,
                user_name,
                password,
            } => self.connect(&name, &url, &user_name, password),
            Command::ConfirmPlainHttp => {
                if let Some((mut profile, password)) = self.pending_connect.take() {
                    self.session.awaiting_plain_http = false;
                    profile.confirm_plain_http();
                    self.start_connect(profile, password);
                }
            }
            Command::CancelPlainHttp => self.cancel_plain_http(),
            Command::Refresh { force } => self.refresh(force),
            Command::Rescan => self.rescan(),
            Command::SetOfflineSettings {
                storage_directory,
                quality_key,
                storage_chosen,
            } => {
                if let Some(downloads) = &self.downloads {
                    downloads.set_settings(OfflineSettings::from_stored(
                        &storage_directory,
                        &quality_key,
                        storage_chosen,
                    ));
                }
            }
            Command::Pin { kind, item_id } => self.pin(kind, &item_id),
            Command::Unpin { kind, item_id } => self.unpin(kind, &item_id),
            Command::ConfirmFolder { directory } => self.confirm_folder(&directory),
            Command::CancelFolderChoice => self.pending_pin = None,
            Command::ChangeStorageDirectory { directory } => {
                self.change_storage_directory(&directory);
            }
            Command::CancelStorageMove => {
                if let Some(downloads) = &self.downloads {
                    downloads.cancel_storage_move();
                }
            }
            Command::RedownloadAll => {
                if let Some(downloads) = &self.downloads {
                    downloads.redownload_all();
                }
            }
            Command::PauseDownloads => {
                if let Some(downloads) = &self.downloads {
                    downloads.downloader().pause();
                }
            }
            Command::ResumeDownloads => {
                if let Some(downloads) = &self.downloads {
                    downloads.downloader().resume();
                }
            }
            Command::RetryFailedDownloads => {
                if let Some(downloads) = &self.downloads {
                    downloads.downloader().retry_failed();
                }
            }
            Command::SetDownloadNetworkAllowed(allowed) => {
                if let Some(downloads) = &self.downloads {
                    downloads.downloader().set_network_allowed(allowed);
                }
            }
            Command::SetDownloadLimit(bytes) => {
                if let Some(downloads) = &self.downloads {
                    downloads.set_limit_bytes(bytes);
                }
            }
            Command::SetOfflineMode(manual) => {
                if let Some(offline) = &self.offline {
                    // The offline mode refuses the manual mode while the device is in a group: the state stays as it is.
                    offline.set_manual_offline(manual);
                }
                // The answer of the offline mode comes later, as a message. The next command can come first.
                // So the change applies here at once, as the C++ class does.
                self.offline_changed();
            }
            Command::SignInAgain => {
                self.discard_server();
                self.session.error = None;
                self.session.phase = SessionPhase::NoServer;
            }
            Command::ForgetServer => self.forget_server(),
            Command::RevokePlainHttp => self.revoke_plain_http(),
            Command::ClearPlays => self.clear_plays(),
            Command::SetOfflineProbeInterval(ms) => {
                if let Some(offline) = &self.offline {
                    offline.set_probe_interval_ms(ms);
                }
            }
            Command::ReportNetworkLost => {
                if let Some(offline) = &self.offline {
                    offline.on_network_lost();
                }
            }
            Command::NotifyLibraryChanged => self.touch_library(async {}),
            Command::Play { .. }
            | Command::PlayShuffled { .. }
            | Command::QueueAppend { .. }
            | Command::QueuePlayNext { .. } => {}
            Command::PlaySongs { songs, start } => {
                if !songs.is_empty() {
                    self.controller.lock().play_songs(songs, start);
                }
            }
            Command::PlayIndex(row) => self.controller.lock().play_index(row),
            Command::DismissPlayerError => self.player_error = None,
            Command::Pause => self.controller.lock().pause(),
            Command::Resume => self.controller.lock().play(),
            Command::TogglePlayPause if self.in_group() => {
                let playing = self
                    .group
                    .as_ref()
                    .is_some_and(|group| group.state().playing);
                if playing {
                    self.controller.lock().pause();
                } else {
                    self.controller.lock().play();
                }
            }
            Command::TogglePlayPause => self.controller.lock().toggle_play_pause(),
            Command::Stop => self.controller.lock().stop(),
            Command::Next => self.controller.lock().next(),
            Command::Previous => self.controller.lock().previous(),
            Command::Seek { position_ms } => self.controller.lock().seek(position_ms),
            Command::SetVolume(percent) => self.controller.lock().set_volume(percent),
            Command::SetSpeed(speed) => self.controller.lock().set_speed(speed),
            Command::SetPitchCorrection(enabled) => {
                self.controller.lock().set_pitch_correction(enabled);
            }
            Command::SetAudioDevice(device) => {
                self.primary.player.set_audio_device(&device);
            }
            Command::SetAudioExclusive(enabled) => {
                self.primary.player.set_audio_exclusive(enabled);
            }
            Command::SetGaplessAudio(enabled) => {
                self.primary.player.set_gapless_audio(enabled);
            }
            Command::SetShuffle(shuffle) => {
                self.controller.lock().set_shuffle(shuffle);
                // The song after the current one can change.
                self.sleep.on_queue_changed(self.controller.lock().queue());
            }
            Command::SetRepeat(repeat) => {
                self.controller.lock().set_repeat(repeat);
                self.sleep.on_queue_changed(self.controller.lock().queue());
            }
            // A new style rebuilds the play order when the shuffle is on, so the next song can change.
            Command::SetShuffleStyle(style) => {
                self.controller
                    .lock()
                    .mutate_queue(|queue| queue.set_shuffle_style(style));
                self.sleep.on_queue_changed(self.controller.lock().queue());
            }
            Command::SetAutoContinue(auto_continue) => self
                .controller
                .lock()
                .mutate_queue(|queue| queue.set_auto_continue(auto_continue)),
            Command::SetRepeatCount(count) => {
                self.controller
                    .lock()
                    .mutate_queue(|queue| queue.set_repeat_count(count));
                self.sleep.on_queue_changed(self.controller.lock().queue());
            }
            // The actor does not set `stop_flag_seen` here: `check_stop_flag` tells the sleep timer about the change.
            Command::SetStopAfterCurrent(stop) => self
                .controller
                .lock()
                .mutate_queue(|queue| queue.set_stop_after_current(stop)),
            Command::SetAnalysisEnabled(enabled) => {
                self.shared
                    .analysis_enabled
                    .store(enabled, Ordering::Relaxed);
                self.controller.lock().set_analysis_enabled(enabled);
            }
            Command::RequestAnalysis => self.controller.lock().request_analysis(),
            Command::QueueAppendSongs { songs } => self.add_songs(false, songs),
            Command::QueuePlayNextSongs { songs } => self.add_songs(true, songs),
            // In a group the queue of the player mirrors the queue of the group: an edit goes to the group, and the mirror follows.
            Command::QueueRemove { entry_ids } if self.in_group() => {
                let items: Vec<u64> = entry_ids
                    .iter()
                    .filter_map(|entry_id| self.group_item_of_entry(*entry_id))
                    .collect();
                for item_id in items {
                    self.with_group(|group| group.remove(item_id));
                }
            }
            Command::QueueMove { entry_id, to } if self.in_group() => {
                if let Some(item_id) = self.group_item_of_entry(entry_id)
                    && let Some(group) = &self.group
                {
                    let others: Vec<u64> = group
                        .state()
                        .queue
                        .iter()
                        .map(|item| item.item_id)
                        .filter(|id| *id != item_id)
                        .collect();
                    let after = to.checked_sub(1).map_or(0, |row| {
                        others
                            .get(row.min(others.len().saturating_sub(1)))
                            .copied()
                            .unwrap_or(0)
                    });
                    group.move_item(item_id, after);
                }
            }
            Command::QueueClear if self.in_group() => {
                self.with_group(GroupPlayback::clear);
                if !self.controller.lock().queue().entries().is_empty() {
                    self.resend_queue_after_ack = true;
                }
            }
            Command::QueueRemove { entry_ids } => self.controller.lock().mutate_queue(|queue| {
                let mut rows: Vec<usize> = queue
                    .entries()
                    .iter()
                    .enumerate()
                    .filter(|(_, entry)| entry_ids.contains(&entry.id))
                    .map(|(row, _)| row)
                    .collect();
                // Remove the last row first, so the other rows keep their place.
                rows.reverse();
                for row in rows {
                    queue.remove_at(row);
                }
            }),
            Command::QueueMove { entry_id, to } => self.controller.lock().mutate_queue(|queue| {
                if let Some(from) = queue
                    .entries()
                    .iter()
                    .position(|entry| entry.id == entry_id)
                {
                    queue.move_entry(from, to);
                }
            }),
            Command::QueueClear => self.controller.lock().mutate_queue(PlayQueue::clear),
            Command::SetScrobbleEnabled(enabled) => self.scrobbler.set_enabled(enabled),
            Command::SetPrivateMode(private_mode) => {
                self.scrobbler.set_private_mode(private_mode);
                self.shared.set_private_mode(private_mode);
            }
            Command::Star { kind, id } => self.set_starred(kind, id, true),
            Command::Unstar { kind, id } => self.set_starred(kind, id, false),
            Command::SetRating { song_id, rating } => self.set_rating(song_id, rating),
            Command::GroupHost {
                group_name,
                display_name,
                mode,
                port,
            } => {
                self.group_host(&group_name, &display_name, mode, port);
            }
            Command::GroupJoin {
                address,
                port,
                key,
                name,
            } => self.group_join(&address, port, &key, &name),
            Command::GroupLeave => {
                if let Some(group) = &self.group {
                    group.leave();
                    self.group_dirty = true;
                }
            }
            Command::GroupSetMode(mode) => {
                self.with_group(|group| group.set_mode(mode));
                self.group_dirty = true;
            }
            Command::GroupKick { member_id } => self.with_group(|group| group.kick(member_id)),
            Command::GroupSetMute(muted) => {
                self.with_group(|group| group.set_mute(muted));
                self.group_dirty = true;
            }
            Command::GroupSetLatencyOffset(offset_ms) => {
                self.with_group(|group| group.set_latency_offset_ms(offset_ms));
                self.group_dirty = true;
            }
            Command::GroupResend => {
                // A new object of the device asks for the state again, so it shows the group at once.
                self.group_sent = None;
                self.group_dirty = true;
                self.publish_group_state();
            }
            Command::GroupSuggest { song } => {
                self.with_group(|group| group.suggest(&song));
            }
            Command::GroupAccept {
                suggestion_id,
                at_end,
            } => self.with_group(|group| group.accept(suggestion_id, at_end)),
            Command::GroupReject { suggestion_id } => {
                self.with_group(|group| group.reject(suggestion_id));
            }
            Command::GroupWithdraw { suggestion_id } => {
                self.with_group(|group| group.withdraw(suggestion_id));
            }
            Command::GroupRemove { item_id } => self.with_group(|group| group.remove(item_id)),
            Command::GroupMove {
                item_id,
                after_item_id,
            } => self.with_group(|group| group.move_item(item_id, after_item_id)),
            Command::GroupPlayItem { item_id } => {
                self.with_group(|group| group.play_item(item_id));
            }
            Command::GroupClear => self.with_group(GroupPlayback::clear),
            Command::GroupStartBrowsing => {
                if !self
                    .group
                    .as_ref()
                    .is_some_and(GroupPlayback::start_browsing)
                {
                    self.send(Update::GroupEvent(GroupEvent::BrowsingUnavailable));
                }
                self.groups_dirty = true;
            }
            Command::GroupStopBrowsing => self.with_group(GroupPlayback::stop_browsing),
            Command::SetRestoreQueue(restore) => self.restore_queue = restore,
            Command::SetQueueWriteInterval(seconds) => self.set_queue_write_interval(seconds),
            Command::SetStreamQuality(quality) => self.set_stream_quality(quality),
            Command::SetLookupOnLrclib(enabled) => self.shared.set_lookup_on_lrclib(enabled),
            Command::CreateBookmark {
                song_id,
                position_ms,
                comment,
            } => self.create_bookmark(song_id, position_ms, &comment),
            Command::BookmarkCurrent { comment } => {
                let (song, position_ms) = {
                    let controller = self.controller.lock();
                    let song = controller
                        .has_song()
                        .then(|| controller.queue().current_song().cloned())
                        .flatten();
                    (song, controller.position_ms())
                };
                if let Some(song) = song.filter(|song| !song.id.is_empty() && !song.is_radio()) {
                    self.create_bookmark(song.id, position_ms, &comment);
                }
            }
            Command::PlayRadio {
                station_id,
                name,
                stream_url,
                cover_art_id,
            } => self.play_radio(station_id, name, &stream_url, cover_art_id),
            Command::DeleteBookmark { song_id } => self.delete_bookmark(song_id),
            Command::CreateRadioStation {
                name,
                stream_url,
                home_page_url,
            } => self.create_radio_station(&name, &stream_url, &home_page_url),
            Command::UpdateRadioStation {
                id,
                name,
                stream_url,
                home_page_url,
            } => self.update_radio_station(id, &name, &stream_url, &home_page_url),
            Command::PlaylistCreate {
                name,
                public,
                song_ids,
            } => self.playlist_create(&name, public, song_ids),
            Command::PlaylistRename { id, name } => self.playlist_rename(id, &name),
            Command::PlaylistSetPublic { id, public } => self.playlist_set_public(id, public),
            Command::PlaylistAddSongs { id, song_ids } => self.playlist_add_songs(id, song_ids),
            Command::PlaylistRemoveAt { id, row } => self.playlist_remove_at(id, row),
            Command::PlaylistMove { id, from, to } => self.playlist_move(id, from, to),
            Command::PlaylistDelete { id } => self.playlist_delete(id),
            Command::SmartPlaylistCreate {
                name,
                comment,
                public,
                rules_json,
            } => self.playlist_smart_create(&name, comment, public, rules_json),
            Command::SmartPlaylistUpdate {
                id,
                name,
                comment,
                public,
                rules_json,
            } => self.playlist_smart_update(id, &name, comment, public, rules_json),
            Command::PlaylistCreateFromQueue { name, public } => {
                let song_ids = self
                    .controller
                    .lock()
                    .queue()
                    .songs()
                    .into_iter()
                    .filter(|song| !song.is_radio() && !song.id.is_empty())
                    .map(|song| song.id)
                    .collect();
                self.playlist_create(&name, public, song_ids);
            }
            Command::PlaylistExport { id, file } => self.playlist_export(id, file),
            Command::ExportToDownloads { kind, item_id } => self.export_to_downloads(kind, item_id),
            Command::DeleteRadioStation { id } => self.delete_radio_station(id),
            Command::PlayBookmark { song, position_ms } => self.play_bookmark(*song, position_ms),
            Command::PlaySimilar { id, seed } => self.play_similar(id, seed),
            // The view shows a sleep timer command at once. So each command gets an answer with the state, even when the state
            // did not change (a refused command). The core clears `sleep_sent` to send it.
            Command::StartSleepTimer { .. } | Command::ToggleSleepTimer => {
                self.sleep_command(command, self.sleep_clock.monotonic_ms());
            }
            Command::StartSleepTimerAtEnd(mode) => {
                self.sleep
                    .start_at_end(mode, self.controller.lock().queue());
                self.sleep_sent = None;
            }
            Command::CancelSleepTimer => {
                self.sleep.cancel();
                self.sleep_sent = None;
            }
            Command::SetCrossfadeSeconds(seconds) => {
                if seconds > 0 {
                    self.ensure_secondary();
                }
                self.controller.lock().set_crossfade_seconds(seconds);
            }
            Command::SetReplayGain(settings) => self.controller.lock().set_replay_gain(settings),
            Command::SetEqualizerEnabled(enabled) => self.update_equalizer(EqSettings {
                enabled,
                ..self.equalizer
            }),
            Command::SetEqualizerPreamp(preamp_db) => self.update_equalizer(EqSettings {
                preamp_db,
                ..self.equalizer
            }),
            Command::SetEqualizerAutoHeadroom(auto_headroom) => {
                self.update_equalizer(EqSettings {
                    auto_headroom,
                    ..self.equalizer
                });
            }
            Command::SetEqualizerBand { band, gain_db } => {
                if band < EqSettings::BANDS {
                    let mut settings = self.equalizer;
                    settings.gains_db[band] = gain_db;
                    self.update_equalizer(settings);
                }
            }
            Command::SetEqualizer(settings) => self.update_equalizer(settings),
            Command::ApplyEqualizerPreset { id } => self.apply_equalizer_preset(&id),
            Command::SetEqualizerUserPresets(presets) => {
                self.user_presets = presets
                    .into_iter()
                    .filter(|preset| !preset.is_built_in())
                    .collect();
            }
        }
    }

    fn with_group(&self, action: impl FnOnce(&GroupPlayback<GroupClock>)) {
        if let Some(group) = &self.group {
            action(group);
        }
    }

    fn in_group(&self) -> bool {
        self.group.as_ref().is_some_and(GroupPlayback::in_group)
    }

    /// The id of the group item for an entry of the queue of the player. The rows of the queue of the player are the rows of the
    /// queue of the group.
    fn group_item_of_entry(&self, entry_id: u64) -> Option<u64> {
        let row = self
            .controller
            .lock()
            .queue()
            .entries()
            .iter()
            .position(|entry| entry.id == entry_id)?;
        self.group
            .as_ref()?
            .state()
            .queue
            .get(row)
            .map(|item| item.item_id)
    }

    /// Start a group. The group does nothing when it is not available: it sends `GroupEvent::Unavailable`.
    fn group_host(
        &mut self,
        group_name: &str,
        display_name: &str,
        mode: GroupMode,
        port: u16,
    ) -> bool {
        let Some(group) = &self.group else {
            self.send(Update::GroupEvent(GroupEvent::Unavailable));
            return false;
        };
        let started = group.host(group_name, display_name, mode, port);
        if started {
            // The offline rule reads the group at once, so a start refuses the offline mode before the next event of the core.
            self.follow_group_in_offline_mode();
        }
        // A group that is not available sends its own event.
        if !started && group.is_available() {
            self.send(Update::GroupEvent(GroupEvent::HostFailed));
        }
        started
    }

    fn group_join(&mut self, address: &str, port: u16, key: &str, name: &str) {
        match &self.group {
            Some(group) => group.join(address, port, key, name),
            None => self.send(Update::GroupEvent(GroupEvent::Unavailable)),
        }
    }

    /// The songs of the library cache for the ids. The result has one entry for each id, in the order of the ids. A cache that
    /// cannot be read gives no songs. The read is one indexed query. It runs here.
    fn cached_songs(&self, ids: &[String]) -> Vec<Option<Song>> {
        let requested = ids.to_vec();
        let found: HashMap<String, Song> = self
            .server
            .as_ref()
            .and_then(|server| server.library.clone())
            .and_then(|library| {
                library
                    .run_now(move |store| store.songs_by_ids(&requested))
                    .ok()
            })
            .unwrap_or_default()
            .into_iter()
            .map(|song| (song.id.clone(), song))
            .collect();
        ids.iter().map(|id| found.get(id).cloned()).collect()
    }

    /// Start a command that gives its songs by id. The cache answers first.
    /// The ids that the cache lacks go to the server, with at most 4 calls at the same time.
    /// Offline, or without a server, the core drops the ids that the cache lacks.
    /// A lookup holds the later commands until it ends (see `handle_message`).
    fn start_songs(&mut self, id: CommandId, action: SongsAction, ids: Vec<String>) {
        let found = self.cached_songs(&ids);
        let mut seen = HashSet::new();
        let missing: Vec<String> = ids
            .iter()
            .zip(&found)
            .filter(|(_, song)| song.is_none())
            .map(|(id, _)| id.clone())
            .filter(|id| seen.insert(id.clone()))
            .collect();
        let offline = self
            .offline
            .as_ref()
            .is_some_and(|offline| offline.is_offline());
        let subsonic = match &self.server {
            Some(server) if !missing.is_empty() && !offline => Arc::clone(&server.subsonic),
            _ => {
                self.apply_songs(action, found);
                self.pending_acks.push(id);
                return;
            }
        };
        self.resolve_run += 1;
        self.resolving = Some(self.resolve_run);
        self.resolving_command = Some(id);
        let (commands, epoch, run) = (self.commands.clone(), self.epoch, self.resolve_run);
        self.handle.spawn(async move {
            let answers = fetch_songs(&subsonic, missing).await;
            let _ = commands.send(Msg::SongsFetched {
                epoch,
                run,
                action,
                ids,
                found,
                answers,
            });
        });
    }

    /// Start or toggle the sleep timer at `requested_ms`, the sleep clock time of the call. The other commands do nothing here.
    fn sleep_command(&mut self, command: Command, requested_ms: i64) {
        let is_playing = self.controller.lock().is_playing();
        match command {
            Command::StartSleepTimer { minutes } => {
                self.sleep.start_minutes(minutes, requested_ms, is_playing);
            }
            Command::ToggleSleepTimer => self.sleep.toggle(requested_ms, is_playing),
            _ => return,
        }
        self.sleep_sent = None;
    }

    /// Run the commands that waited for a lookup, in their order. A command that starts a lookup ends the run.
    fn run_deferred(&mut self) {
        while self.resolving.is_none() {
            let Some(message) = self.deferred.pop_front() else {
                break;
            };
            self.handle_message(message);
            if self.exiting {
                break;
            }
            self.finish_turn();
        }
    }

    /// Apply a command to its songs. An id without a song is left out.
    /// The start row moves back by the songs that are left out before it. The row counts the ids. The play counts the songs.
    fn apply_songs(&mut self, action: SongsAction, found: Vec<Option<Song>>) {
        let mut songs = Vec::new();
        let mut new_start = 0;
        for (row, song) in found.into_iter().enumerate() {
            if let Some(song) = song {
                if let SongsAction::Play { start } = action
                    && row < start
                {
                    new_start += 1;
                }
                songs.push(song);
            }
        }
        match action {
            SongsAction::Play { .. } => {
                if !songs.is_empty() {
                    self.controller.lock().play_songs(songs, new_start);
                }
            }
            SongsAction::PlayShuffled => {
                if !songs.is_empty() {
                    self.controller.lock().play_songs_shuffled(songs);
                }
            }
            SongsAction::Append => self.add_songs(false, songs),
            SongsAction::PlayNext => self.add_songs(true, songs),
        }
    }

    /// Add songs to the queue: after the current song when `after_current` is true, else at the end. In a group the songs go to the
    /// group, and the queue of the player follows it.
    fn add_songs(&mut self, after_current: bool, songs: Vec<Song>) {
        if self.in_group() {
            let placement = if after_current {
                Placement::AfterCurrent
            } else {
                Placement::End
            };
            self.with_group(|group| group.enqueue(&songs, placement));
        } else if after_current {
            self.controller
                .lock()
                .mutate_queue(|queue| queue.play_next(songs));
        } else {
            self.controller
                .lock()
                .mutate_queue(|queue| queue.append(songs));
        }
    }

    fn set_form(&mut self, profile: ServerProfile) {
        self.session.server_url = profile.base_url.clone();
        self.session.profile_name = profile.name.clone();
        self.session.user_name = profile.user_name.clone();
        self.session.server_name = profile.display_name();
        self.session.uses_plain_http = profile.uses_plain_http();
        self.form = profile;
    }

    /// Load the saved profile and read its password.
    fn start(&mut self) {
        let opened = std::fs::create_dir_all(&self.data_dir)
            .map_err(|error| error.to_string())
            .and_then(|()| {
                self.profiles
                    .open(Path::new(&self.data_dir).join("app.sqlite"))
                    .map_err(|error| error.to_string())
            });
        if let Err(detail) = opened {
            self.session.error = Some(CoreError::new(ErrorCode::AppDatabaseOpenFailed, detail));
            return;
        }
        // The interface supports one profile for now.
        let Some(profile) = self
            .profiles
            .profiles()
            .unwrap_or_default()
            .into_iter()
            .next()
        else {
            return;
        };
        self.set_form(profile.clone());
        self.session.phase = SessionPhase::Connecting;
        self.connect_run += 1;
        let (run, secrets, commands) = (
            self.connect_run,
            self.secrets.clone(),
            self.commands.clone(),
        );
        self.handle.spawn(async move {
            let result = secrets.get(&profile.id).await;
            let _ = commands.send(Msg::PasswordRead {
                run,
                profile,
                result,
            });
        });
    }

    fn fail_connect(&mut self, code: ErrorCode, detail: &str) {
        self.session.phase = SessionPhase::NoServer;
        self.session.error = Some(CoreError::new(code, detail));
    }

    fn make_server(&self, profile: &ServerProfile, password: &str) -> Result<Server, CoreError> {
        let transport = self.transport.clone()?;
        self.confirmed_origins.set_profile(profile);
        Ok(Server {
            profile: profile.clone(),
            subsonic: Arc::new(SubsonicClient::new(
                profile.clone(),
                password,
                Arc::clone(&transport),
            )),
            native: Arc::new(NativeClient::new(
                profile.clone(),
                password,
                Arc::clone(&transport),
            )),
            transport,
            library: None,
            scrobble: None,
            fresh: false,
        })
    }

    /// Set up the saved server after the start: the password is known, so no ping is needed.
    fn open_session(&mut self, profile: ServerProfile, password: &str) {
        match self.make_server(&profile, password) {
            Ok(server) => self.open_library(server),
            Err(error) => {
                self.session.phase = SessionPhase::NoServer;
                self.session.error = Some(error);
            }
        }
    }

    fn connect(&mut self, name: &str, url: &str, user_name: &str, password: String) {
        self.cancel_plain_http();
        let mut profile = profile_from_form(name, url, user_name);
        self.set_form(profile.clone());
        self.session.error = None;
        if !profile.is_valid() {
            self.session.error = Some(CoreError::new(ErrorCode::ServerInputInvalid, ""));
            return;
        }
        if password.is_empty() {
            self.session.error = Some(CoreError::new(ErrorCode::PasswordMissing, ""));
            return;
        }
        // The same address and user name give the same profile, so the cache and the confirmation stay.
        for known in self.profiles.profiles().unwrap_or_default() {
            if known.base_url == profile.base_url && known.user_name == profile.user_name {
                let form_name = std::mem::take(&mut profile.name);
                profile = known;
                profile.name = form_name;
            }
        }
        if profile.needs_plain_http_confirmation() {
            self.pending_connect = Some((profile, password));
            self.session.awaiting_plain_http = true;
            return;
        }
        self.start_connect(profile, password);
    }

    fn cancel_plain_http(&mut self) {
        self.pending_connect = None;
        self.session.awaiting_plain_http = false;
    }

    fn start_connect(&mut self, profile: ServerProfile, password: String) {
        self.discard_server();
        self.session.phase = SessionPhase::Connecting;
        self.connect_run += 1;
        let server = match self.make_server(&profile, &password) {
            Ok(server) => server,
            Err(error) => {
                self.session.phase = SessionPhase::NoServer;
                self.session.error = Some(error);
                return;
            }
        };
        let (run, commands) = (self.connect_run, self.commands.clone());
        let ping = server.subsonic.ping(None);
        self.handle.spawn(async move {
            let result = ping.await;
            let _ = commands.send(Msg::Pinged {
                run,
                server,
                password,
                result,
            });
        });
    }

    fn finish_connect(&mut self, mut server: Server, password: &str) {
        let mut profile = server.profile.clone();
        if let Err(error) = self.profiles.save(&mut profile) {
            self.fail_connect(ErrorCode::ProfileSaveFailed, &error.to_string());
            return;
        }
        server.profile = profile.clone();
        server.fresh = true;
        self.set_form(profile.clone());

        // The secret store may ask the user for a password. The library does not wait for it.
        let (secrets, commands, password) = (
            self.secrets.clone(),
            self.commands.clone(),
            password.to_owned(),
        );
        self.handle.spawn(async move {
            let result = secrets.put(&profile.id, &password).await;
            let _ = commands.send(Msg::SecretWritten(result));
        });
        self.open_library(server);
    }

    /// Open the library cache of the server on a blocking thread, then `install` shows it.
    fn open_library(&mut self, server: Server) {
        let directory = Path::new(&self.data_dir).join(&server.profile.id);
        if let Err(error) = std::fs::create_dir_all(&directory) {
            self.fail_connect(
                ErrorCode::FolderCreateFailed,
                &format!("{}: {error}", directory.display()),
            );
            return;
        }
        self.connect_run += 1;
        let (run, commands) = (self.connect_run, self.commands.clone());
        self.handle.spawn(async move {
            let opened = tokio::task::spawn_blocking(move || {
                let mut store = LibraryStore::new();
                match store.open(directory.join("library.sqlite")) {
                    Ok(()) => Ok(LibraryDb::new(store)),
                    Err(error) => Err(CoreError::new(
                        ErrorCode::LibraryOpenFailed,
                        if store.last_error().is_empty() {
                            error.to_string()
                        } else {
                            store.last_error().to_owned()
                        },
                    )),
                }
            })
            .await;
            let library = opened.unwrap_or_else(|error| {
                Err(CoreError::new(ErrorCode::TaskFailed, error.to_string()))
            });
            let _ = commands.send(Msg::LibraryOpened {
                run,
                server,
                library,
            });
        });
    }

    fn install(&mut self, mut server: Server, library: LibraryDb) {
        let fresh = server.fresh;
        self.discard_server();
        self.confirmed_origins.set_profile(&server.profile);
        let library = Arc::new(library);
        server.library = Some(Arc::clone(&library));
        self.epoch += 1;
        self.queue_filler.reset();
        self.bind_writes(&mut server, &library);
        self.shared.set(Some(Arc::new(ServerHandles {
            profile_id: server.profile.id.clone(),
            subsonic: Arc::clone(&server.subsonic),
            library: Arc::clone(&library),
            offline: self.offline.clone(),
            downloads: self.downloads.clone(),
            lyrics: LyricsState::new(),
            lrclib: self.lrclib.clone(),
            metadata: self.metadata.clone(),
            covers: Arc::new(CoverArtCache::new(
                Arc::clone(&server.subsonic),
                Arc::clone(&server.transport),
                Path::new(&self.cache_dir)
                    .join(&server.profile.id)
                    .join("covers"),
                self.downloads
                    .as_ref()
                    .map(|downloads| Arc::clone(downloads.local_files())),
            )),
        })));
        if let Some(downloads) = &self.downloads {
            // The offline files of the new server. The downloader stores the lyrics that the lookup of the core finds.
            downloads.set_server(
                Some(library.handle()),
                Some(Arc::clone(&server.subsonic)),
                Some(Arc::new(OfflineLyricsFetcher::new(Arc::downgrade(
                    &self.shared,
                )))),
                &server.profile.id,
            );
        }
        self.set_form(server.profile.clone());
        self.server = Some(server);
        self.refresh_extra_scrobble_clients(None);
        let (epoch, commands) = (self.epoch, self.commands.clone());
        self.handle.spawn(async move {
            if let Ok(synced_at) = library.run(|store| store.sync_state(STATE_SYNCED_AT)).await {
                let _ = commands.send(Msg::LastSync { epoch, synced_at });
            }
        });
        self.start_queue_sync();
        self.library_changed();
        self.session.phase = SessionPhase::Ready;
        self.check_server(fresh);
    }

    /// The offline mode checks the server first. The sync starts when the server answers (`server_reachable`).
    fn check_server(&mut self, fresh: bool) {
        let Some(offline) = self.offline.clone() else {
            return;
        };
        if offline.is_manual_offline() && !fresh {
            self.check_cached_library();
            return;
        }
        self.session.awaiting_server = true;
        // A connect of the user ends the manual offline mode.
        if offline.is_manual_offline() {
            offline.go_online();
        } else {
            offline.start();
        }
    }

    /// No server answers. A library that never synced has nothing to show, and `Msg::CachedLibrary` ends the session then.
    fn check_cached_library(&mut self) {
        self.session.awaiting_server = false;
        let Some(library) = self
            .server
            .as_ref()
            .and_then(|server| server.library.clone())
        else {
            return;
        };
        let (epoch, commands) = (self.epoch, self.commands.clone());
        self.handle.spawn(async move {
            if let Ok(synced_at) = library.run(|store| store.sync_state(STATE_SYNCED_AT)).await {
                let _ = commands.send(Msg::CachedLibrary { epoch, synced_at });
            }
        });
    }

    /// The server answers: sync the library, and send the writes that wait for it.
    fn server_reachable(&mut self) {
        self.refresh(false);
        self.session.awaiting_server = false;
        if let Some(target) = self.scrobble_target() {
            target.writes.flush();
        }
    }

    /// Set up the offline mode and the write queue of the server. The write queue shares the connection of the library.
    fn bind_writes(&mut self, server: &mut Server, library: &Arc<LibraryDb>) {
        self.scrobble_error = None;
        let Some(offline) = self.offline.clone() else {
            return;
        };
        offline.set_client(Some(Arc::clone(&server.subsonic)));
        let writes = WriteQueue::new(
            library.handle(),
            Arc::clone(&server.subsonic),
            Arc::clone(&offline),
            Arc::clone(&self.async_runtime),
        );
        #[cfg(any(test, feature = "test-hooks"))]
        writes.set_timings(self.write_timings.retry_delay_ms, self.write_timings.gap_ms);
        let (epoch, commands) = (self.epoch, self.commands.clone());
        let sender = commands.clone();
        writes.add_listener(Arc::new(move |event| {
            let _ = sender.send(Msg::Write { epoch, event });
        }));
        // The write queue changes the cache for a mark. The lists that read the cache show the mark when the cache has changed.
        let sender = commands.clone();
        library.handle().set_change_listener(Some(Arc::new(move || {
            let _ = sender.send(Msg::LibraryTouched { epoch });
        })));
        let sender = commands.clone();
        server.scrobble = Some(Arc::new(ScrobbleTarget {
            subsonic: Arc::clone(&server.subsonic),
            extra_clients: Arc::new(RwLock::new(Vec::new())),
            offline,
            writes: Arc::clone(&writes),
            library: Arc::clone(library),
            handle: self.handle.clone(),
            touched: Arc::new(move || {
                let _ = sender.send(Msg::LibraryTouched { epoch });
            }),
        }));
        self.import_old_plays(writes, server.profile.id.clone());
    }

    fn refresh_extra_scrobble_clients(
        &self,
        on_done: Option<oneshot::Sender<Result<(), CoreError>>>,
    ) {
        let Some(server) = self.server.as_ref() else {
            if let Some(reply) = on_done {
                let _ = reply.send(Ok(()));
            }
            return;
        };
        let Some(target) = server.scrobble.as_ref() else {
            if let Some(reply) = on_done {
                let _ = reply.send(Ok(()));
            }
            return;
        };
        let accounts: Vec<ScrobbleAccount> = self
            .profiles
            .scrobble_accounts_for_url(&server.profile.base_url)
            .unwrap_or_default()
            .into_iter()
            .filter(|account| account.enabled)
            .collect();
        let extra_clients = Arc::clone(&target.extra_clients);
        let transport = Arc::clone(&server.transport);
        let base_profile = server.profile.clone();
        let secrets = self.secrets.clone();
        self.handle.spawn(async move {
            let mut clients = Vec::with_capacity(accounts.len());
            for account in accounts {
                let secret_key = format!("scrobble:{}", account.id);
                if let Ok(Some(password)) = secrets.get(&secret_key).await
                    && !password.is_empty()
                {
                    let profile = ServerProfile {
                        id: account.id,
                        base_url: base_profile.base_url.clone(),
                        user_name: account.user_name,
                        plain_http_confirmed_url: base_profile.plain_http_confirmed_url.clone(),
                        name: String::new(),
                    };
                    clients.push(Arc::new(SubsonicClient::new(
                        profile,
                        &password,
                        Arc::clone(&transport),
                    )));
                }
            }
            *extra_clients
                .write()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = clients;
            if let Some(reply) = on_done {
                let _ = reply.send(Ok(()));
            }
        });
    }

    fn add_scrobble_account(
        &self,
        user_name: String,
        password: String,
        reply: oneshot::Sender<Result<ScrobbleAccountInfo, CoreError>>,
    ) {
        let Some(server) = self.server.as_ref() else {
            let _ = reply.send(Err(CoreError::new(ErrorCode::NoServer, "")));
            return;
        };
        let user_name = user_name.trim().to_owned();
        if user_name.is_empty() {
            let _ = reply.send(Err(CoreError::new(
                ErrorCode::ServerInputInvalid,
                "user name is empty",
            )));
            return;
        }
        if password.is_empty() {
            let _ = reply.send(Err(CoreError::new(ErrorCode::PasswordMissing, "")));
            return;
        }
        if user_name == server.profile.user_name {
            let _ = reply.send(Err(CoreError::new(
                ErrorCode::ServerInputInvalid,
                "user name matches active account",
            )));
            return;
        }
        if self
            .profiles
            .scrobble_accounts_for_url(&server.profile.base_url)
            .unwrap_or_default()
            .iter()
            .any(|account| account.user_name == user_name)
        {
            let _ = reply.send(Err(CoreError::new(
                ErrorCode::ServerInputInvalid,
                "scrobble account already exists",
            )));
            return;
        }
        let verify_profile = ServerProfile {
            id: String::new(),
            base_url: server.profile.base_url.clone(),
            user_name: user_name.clone(),
            plain_http_confirmed_url: server.profile.plain_http_confirmed_url.clone(),
            name: String::new(),
        };
        let client = Arc::new(SubsonicClient::new(
            verify_profile,
            &password,
            Arc::clone(&server.transport),
        ));
        let commands = self.commands.clone();
        let base_url = server.profile.base_url.clone();
        let epoch = self.epoch;
        let ping_client = Arc::clone(&client);
        self.handle.spawn(async move {
            let ping_result = ping_client.ping(None).await.map(|_| ());
            let _ = commands.send(Msg::ScrobbleAccountPinged {
                epoch,
                base_url,
                user_name,
                password,
                client,
                ping_result,
                reply,
            });
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn finish_add_scrobble_account(
        &mut self,
        epoch: u64,
        base_url: String,
        user_name: String,
        password: String,
        client: Arc<SubsonicClient>,
        ping_result: ApiResult<()>,
        reply: oneshot::Sender<Result<ScrobbleAccountInfo, CoreError>>,
    ) {
        if let Err(error) = ping_result {
            let _ = reply.send(Err(CoreError::from(error)));
            return;
        }
        if self.epoch != epoch
            || !self
                .server
                .as_ref()
                .is_some_and(|server| server.profile.base_url == base_url)
        {
            let _ = reply.send(Err(CoreError::new(ErrorCode::NoServer, "")));
            return;
        }
        if self
            .profiles
            .scrobble_accounts_for_url(&base_url)
            .unwrap_or_default()
            .iter()
            .any(|account| account.user_name == user_name)
        {
            let _ = reply.send(Err(CoreError::new(
                ErrorCode::ServerInputInvalid,
                "scrobble account already exists",
            )));
            return;
        }
        let mut account = ScrobbleAccount {
            id: String::new(),
            base_url,
            user_name,
            enabled: true,
        };
        if let Err(error) = self.profiles.save_scrobble_account(&mut account) {
            let _ = reply.send(Err(CoreError::new(
                ErrorCode::ProfileSaveFailed,
                error.to_string(),
            )));
            return;
        }
        let secret_key = format!("scrobble:{}", account.id);
        let secrets = self.secrets.clone();
        let commands = self.commands.clone();
        self.handle.spawn(async move {
            let result = secrets.put(&secret_key, &password).await;
            let _ = commands.send(Msg::ScrobbleAccountSecretSaved {
                epoch,
                account,
                client,
                result,
                reply,
            });
        });
    }

    fn finish_scrobble_account_secret(
        &mut self,
        epoch: u64,
        account: ScrobbleAccount,
        client: Arc<SubsonicClient>,
        result: Result<(), SecretError>,
        reply: oneshot::Sender<Result<ScrobbleAccountInfo, CoreError>>,
    ) {
        if let Err(error) = result {
            let _ = self.profiles.remove_scrobble_account(&account.id);
            let _ = reply.send(Err(CoreError::new(
                ErrorCode::SecretWriteFailed,
                error.to_string(),
            )));
            return;
        }
        if self.epoch == epoch
            && let Some(target) = self.scrobble_target()
        {
            target
                .extra_clients
                .write()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .push(client);
        }
        let info = ScrobbleAccountInfo {
            id: account.id,
            base_url: account.base_url,
            user_name: account.user_name,
            enabled: account.enabled,
        };
        let _ = reply.send(Ok(info));
    }

    fn set_scrobble_account_enabled(
        &mut self,
        id: String,
        enabled: bool,
        reply: oneshot::Sender<Result<(), CoreError>>,
    ) {
        let exists = self
            .profiles
            .scrobble_accounts()
            .unwrap_or_default()
            .iter()
            .any(|account| account.id == id);
        if !exists {
            let _ = reply.send(Err(CoreError::not_found(format!(
                "scrobble account {id} not found"
            ))));
            return;
        }
        if let Err(error) = self.profiles.set_scrobble_account_enabled(&id, enabled) {
            let _ = reply.send(Err(CoreError::new(
                ErrorCode::ProfileSaveFailed,
                error.to_string(),
            )));
            return;
        }
        self.refresh_extra_scrobble_clients(Some(reply));
    }

    fn remove_scrobble_account(
        &mut self,
        id: String,
        reply: oneshot::Sender<Result<(), CoreError>>,
    ) {
        if let Err(error) = self.profiles.remove_scrobble_account(&id) {
            let _ = reply.send(Err(CoreError::new(
                ErrorCode::ProfileSaveFailed,
                error.to_string(),
            )));
            return;
        }
        let secrets = self.secrets.clone();
        let secret_key = format!("scrobble:{id}");
        let (tx, rx) = oneshot::channel();
        self.refresh_extra_scrobble_clients(Some(tx));
        self.handle.spawn(async move {
            let _ = secrets.delete(&secret_key).await;
            let _ = rx.await;
            let _ = reply.send(Ok(()));
        });
    }

    /// A mark takes effect at once. The copies in the play queue change.
    /// The write queue changes the library cache. It sends the call, or it keeps the call for the server (offline, or no connection).
    /// When the server refuses the call, the earlier value comes back.
    fn set_starred(&mut self, kind: ItemKind, id: String, starred: bool) {
        let Some(target) = self.scrobble_target().filter(|_| !id.is_empty()) else {
            return;
        };
        // The text is a time stamp like the one of the server. The cache only needs it to be not empty.
        let starred_at = if starred {
            now_iso_utc()
        } else {
            String::new()
        };
        self.apply_star(kind, &id, &starred_at);
        let (commands, epoch) = (self.commands.clone(), self.epoch);
        let change = if starred {
            MarkChange::Star
        } else {
            MarkChange::Unstar
        };
        let item_id = id.clone();
        target
            .writes
            .set_starred(kind, id, starred, starred_at, move |previous, result| {
                if let Err(error) = result {
                    let _ = commands.send(Msg::MarkFailed {
                        epoch,
                        failure: MarkFailure {
                            change,
                            kind,
                            item_id,
                            error: error.into(),
                            previous: Mark::Star(previous),
                        },
                    });
                }
            });
    }

    fn set_rating(&mut self, song_id: String, rating: i32) {
        let Some(target) = self.scrobble_target().filter(|_| !song_id.is_empty()) else {
            return;
        };
        let rating = rating.clamp(0, 5);
        self.apply_rating(&song_id, rating);
        let (commands, epoch) = (self.commands.clone(), self.epoch);
        let item_id = song_id.clone();
        target
            .writes
            .set_rating(song_id, rating, move |previous, result| {
                if let Err(error) = result {
                    let _ = commands.send(Msg::MarkFailed {
                        epoch,
                        failure: MarkFailure {
                            change: MarkChange::Rating,
                            kind: ItemKind::Song,
                            item_id,
                            error: error.into(),
                            previous: Mark::Rating(previous),
                        },
                    });
                }
            });
    }

    /// Change the copies of an item in the play queue. The library cache is not part of this.
    fn apply_star(&mut self, kind: ItemKind, id: &str, starred_at: &str) {
        if kind == ItemKind::Song {
            self.controller.lock().mutate_queue(|queue| {
                queue.update_song(id, |song| song.starred_at = starred_at.to_owned());
            });
        }
    }

    fn apply_rating(&mut self, id: &str, rating: i32) {
        self.controller
            .lock()
            .mutate_queue(|queue| queue.update_song(id, |song| song.rating = rating));
    }

    /// Put the earlier value back into the copies in the queue and into the library cache, and tell the UI.
    fn undo_mark(&mut self, failure: MarkFailure) {
        let Some(library) = self
            .server
            .as_ref()
            .and_then(|server| server.library.clone())
        else {
            return;
        };
        let (kind, id) = (failure.kind, failure.item_id.clone());
        match failure.previous.clone() {
            Mark::Star(starred_at) => {
                self.apply_star(kind, &id, &starred_at);
                self.touch_library(async move {
                    let _ = library
                        .run(move |store| store.set_starred_at(kind, &id, &starred_at))
                        .await;
                });
            }
            Mark::Rating(rating) => {
                self.apply_rating(&id, rating);
                self.touch_library(async move {
                    let _ = library
                        .run(move |store| store.set_song_rating(&id, rating))
                        .await;
                });
            }
        }
        self.send(Update::MarkFailed(failure));
    }

    /// Delete the plays of the history. The page of the history reads the cache again, also when the delete fails.
    fn clear_plays(&self) {
        let Some(library) = self
            .server
            .as_ref()
            .and_then(|server| server.library.clone())
        else {
            return;
        };
        self.touch_library(async move {
            let _ = library
                .run(|store| flutterplay_store::PlayHistoryStore::new(store).clear())
                .await;
        });
    }

    /// Run a write to the library cache in the background, and then tell the UI to read its pages again.
    fn touch_library(&self, write: impl Future<Output = ()> + Send + 'static) {
        let (commands, epoch) = (self.commands.clone(), self.epoch);
        self.handle.spawn(async move {
            write.await;
            let _ = commands.send(Msg::LibraryTouched { epoch });
        });
    }

    /// The client of the server for a call that changes data on the server. In offline mode the core sends a notice.
    fn client_for_write(&self) -> Option<Arc<SubsonicClient>> {
        self.client_for_write_with(NoticeCode::OfflineNotPossible)
    }

    /// The same check as `client_for_write`. The caller picks the notice for the offline case.
    fn client_for_write_with(&self, offline_notice: NoticeCode) -> Option<Arc<SubsonicClient>> {
        let server = self.server.as_ref()?;
        if self
            .offline
            .as_ref()
            .is_none_or(|offline| offline.is_offline())
        {
            self.notice(offline_notice, String::new());
            return None;
        }
        Some(Arc::clone(&server.subsonic))
    }

    fn create_bookmark(&self, song_id: String, position_ms: i64, comment: &str) {
        if song_id.is_empty() {
            return;
        }
        let Some(client) = self.client_for_write() else {
            return;
        };
        let call = client.create_bookmark(&song_id, position_ms.max(0), comment.trim());
        self.bookmark_call(song_id, true, call);
    }

    fn delete_bookmark(&self, song_id: String) {
        if song_id.is_empty() {
            return;
        }
        let Some(client) = self.client_for_write() else {
            return;
        };
        let call = client.delete_bookmark(&song_id);
        self.bookmark_call(song_id, false, call);
    }

    fn bookmark_call(
        &self,
        song_id: String,
        saved: bool,
        call: impl Future<Output = ApiResult<()>> + Send + 'static,
    ) {
        let (commands, epoch) = (self.commands.clone(), self.epoch);
        self.handle.spawn(async move {
            let result = call.await;
            let _ = commands.send(Msg::BookmarkDone {
                epoch,
                song_id,
                saved,
                result,
            });
        });
    }

    /// Check a radio station that the user made. The name and the stream address are needed.
    /// A home page address must be valid when it is not empty. The result holds the values that go to the server.
    /// A failed check sends a notice.
    fn checked_station(
        &self,
        name: &str,
        stream_url: &str,
        home_page_url: &str,
    ) -> Option<(String, String, String)> {
        let name = name.trim().to_owned();
        let stream_url = normalized_http_url(stream_url);
        if name.is_empty() || stream_url.is_empty() {
            self.notice(NoticeCode::RadioInputInvalid, String::new());
            return None;
        }
        let home_page_url = if home_page_url.trim().is_empty() {
            String::new()
        } else {
            let normalized = normalized_http_url(home_page_url);
            if normalized.is_empty() {
                self.notice(NoticeCode::RadioHomePageInvalid, String::new());
                return None;
            }
            normalized
        };
        Some((name, stream_url, home_page_url))
    }

    /// The writer of a playlist call. None without a server, without a cache, or offline (the core sends the notice of the offline mode).
    fn playlist_writer(&self) -> Option<playlist_writes::Writer> {
        let library = self.server.as_ref()?.library.clone()?;
        let client = self.client_for_write()?;
        Some(playlist_writes::Writer {
            client,
            library: Some(library),
        })
    }

    /// Run a playlist write on the runtime. Its answer comes back to the actor as `Msg::PlaylistDone`.
    fn playlist_spawn(
        &self,
        call: impl Future<Output = playlist_writes::PlaylistAnswer> + Send + 'static,
    ) {
        let (commands, epoch) = (self.commands.clone(), self.epoch);
        self.handle.spawn(async move {
            let answer = call.await;
            let _ = commands.send(Msg::PlaylistDone { epoch, answer });
        });
    }

    fn playlist_user_name(&self) -> String {
        self.server
            .as_ref()
            .map(|server| server.profile.user_name.clone())
            .unwrap_or_default()
    }

    fn playlist_create(&self, name: &str, public: bool, song_ids: Vec<String>) {
        let name = name.trim().to_owned();
        if name.is_empty() {
            return;
        }
        let Some(writer) = self.playlist_writer() else {
            return;
        };
        let user_name = self.playlist_user_name();
        self.playlist_spawn(playlist_writes::create(
            writer, user_name, name, public, song_ids,
        ));
    }

    fn playlist_rename(&self, id: String, name: &str) {
        let name = name.trim().to_owned();
        if id.is_empty() || name.is_empty() {
            return;
        }
        let Some(writer) = self.playlist_writer() else {
            return;
        };
        self.playlist_spawn(playlist_writes::rename(writer, id, name));
    }

    fn playlist_set_public(&self, id: String, public: bool) {
        if id.is_empty() {
            return;
        }
        let Some(writer) = self.playlist_writer() else {
            return;
        };
        self.playlist_spawn(playlist_writes::set_public(writer, id, public));
    }

    fn playlist_add_songs(&self, id: String, song_ids: Vec<String>) {
        if id.is_empty() || song_ids.is_empty() {
            return;
        }
        let Some(writer) = self.playlist_writer() else {
            return;
        };
        self.playlist_spawn(playlist_writes::add_songs(writer, id, song_ids));
    }

    fn playlist_remove_at(&self, id: String, row: usize) {
        if id.is_empty() {
            return;
        }
        let Some(writer) = self.playlist_writer() else {
            return;
        };
        self.playlist_spawn(playlist_writes::remove_at(writer, id, row));
    }

    fn playlist_move(&self, id: String, from: usize, to: usize) {
        if id.is_empty() || from == to {
            return;
        }
        let Some(writer) = self.playlist_writer() else {
            return;
        };
        self.playlist_spawn(playlist_writes::move_song(writer, id, from, to));
    }

    /// Encode the playlist in the cache. The code goes to the file, or to the UI for the clipboard.
    fn playlist_export(&self, id: String, file: Option<String>) {
        if id.is_empty() {
            return;
        }
        let Some(library) = self
            .server
            .as_ref()
            .and_then(|server| server.library.clone())
        else {
            return;
        };
        let (commands, epoch) = (self.commands.clone(), self.epoch);
        self.handle.spawn(async move {
            let stored = library
                .run(move |store| {
                    let name = store
                        .playlist_by_id(&id)?
                        .map(|row| row.name)
                        .unwrap_or_default();
                    Ok((name, store.playlist_song_ids(&id)?))
                })
                .await;
            let Ok((name, ids)) = stored else {
                return;
            };
            let export = match flutterplay_queue::QueueCode::encode_playlist(&name, &ids) {
                Err(error) => PlaylistExport::Failed(PlaylistExportError::Code(error)),
                Ok(code) => match file {
                    None => PlaylistExport::Copied { name, code },
                    Some(path) => {
                        match flutterplay_queue::QueueCode::write_file(
                            std::path::Path::new(&path),
                            &code,
                        ) {
                            Ok(()) => PlaylistExport::Saved { path },
                            Err(_) => PlaylistExport::Failed(PlaylistExportError::FileWrite),
                        }
                    }
                },
            };
            let _ = commands.send(Msg::PlaylistExported { epoch, export });
        });
    }

    fn export_to_downloads(&self, kind: PinKind, item_id: String) {
        let (commands, epoch) = (self.commands.clone(), self.epoch);
        let download_dir = self.download_dir.clone();
        if item_id.is_empty() {
            let _ = commands.send(Msg::ExportDone {
                epoch,
                outcome: crate::export::ExportOutcome {
                    saved: 0,
                    failed: 1,
                    destination: download_dir,
                    first_error: "item id is empty".to_owned(),
                },
            });
            return;
        }
        let Some(server) = self.server.as_ref() else {
            let _ = commands.send(Msg::ExportDone {
                epoch,
                outcome: crate::export::ExportOutcome {
                    saved: 0,
                    failed: 1,
                    destination: download_dir,
                    first_error: "not connected to a server".to_owned(),
                },
            });
            return;
        };
        let Some(library) = server.library.clone() else {
            let _ = commands.send(Msg::ExportDone {
                epoch,
                outcome: crate::export::ExportOutcome {
                    saved: 0,
                    failed: 1,
                    destination: download_dir,
                    first_error: "library is not open".to_owned(),
                },
            });
            return;
        };
        let Some(downloader) = self.export_downloader.clone() else {
            let _ = commands.send(Msg::ExportDone {
                epoch,
                outcome: crate::export::ExportOutcome {
                    saved: 0,
                    failed: 1,
                    destination: download_dir,
                    first_error: "downloader is unavailable".to_owned(),
                },
            });
            return;
        };
        let api = Arc::clone(&server.subsonic);
        let handle = self.handle.clone();
        self.handle.spawn(async move {
            let targets = library
                .run(move |store| {
                    Ok(crate::export::build_export_targets(
                        store, &api, kind, &item_id,
                    ))
                })
                .await
                .and_then(|res| res);
            let outcome = match targets {
                Err(err) => crate::export::ExportOutcome {
                    saved: 0,
                    failed: 1,
                    destination: download_dir,
                    first_error: err.detail,
                },
                Ok(targets) => {
                    let dl: Arc<dyn flutterplay_platform::Downloader> = downloader;
                    let dir = std::path::PathBuf::from(download_dir.clone());
                    handle
                        .spawn_blocking(move || crate::export::run_export(targets, &dir, dl.as_ref()))
                        .await
                        .unwrap_or_else(|err| crate::export::ExportOutcome {
                            saved: 0,
                            failed: 1,
                            destination: download_dir,
                            first_error: err.to_string(),
                        })
                }
            };
            let _ = commands.send(Msg::ExportDone { epoch, outcome });
        });
    }

    fn playlist_delete(&self, id: String) {
        if id.is_empty() {
            return;
        }
        let Some(writer) = self.playlist_writer() else {
            return;
        };
        self.playlist_spawn(playlist_writes::delete(writer, id));
    }

    fn playlist_smart_create(
        &self,
        name: &str,
        comment: String,
        public: bool,
        rules_json: String,
    ) {
        let name = name.trim().to_owned();
        if name.is_empty() {
            return;
        }
        let Some(writer) = self.playlist_writer() else {
            return;
        };
        let Some(native) = self.server.as_ref().map(|server| Arc::clone(&server.native)) else {
            return;
        };
        let user_name = self.playlist_user_name();
        self.playlist_spawn(playlist_writes::create_smart_playlist(
            writer, native, user_name, name, comment, public, rules_json,
        ));
    }

    fn playlist_smart_update(
        &self,
        id: String,
        name: &str,
        comment: String,
        public: bool,
        rules_json: String,
    ) {
        let name = name.trim().to_owned();
        if id.is_empty() || name.is_empty() {
            return;
        }
        let Some(writer) = self.playlist_writer() else {
            return;
        };
        let Some(native) = self.server.as_ref().map(|server| Arc::clone(&server.native)) else {
            return;
        };
        self.playlist_spawn(playlist_writes::update_smart_playlist(
            writer, native, id, name, comment, public, rules_json,
        ));
    }

    fn create_radio_station(&self, name: &str, stream_url: &str, home_page_url: &str) {
        if self.server.is_none() {
            return;
        }
        let Some(client) = self.client_for_write() else {
            return;
        };
        let Some((name, stream_url, home_page_url)) =
            self.checked_station(name, stream_url, home_page_url)
        else {
            return;
        };
        let call = client.create_internet_radio_station(&name, &stream_url, &home_page_url);
        self.radio_call(RadioChange::Created, call);
    }

    fn update_radio_station(&self, id: String, name: &str, stream_url: &str, home_page_url: &str) {
        if id.is_empty() || self.server.is_none() {
            return;
        }
        let Some(client) = self.client_for_write() else {
            return;
        };
        let Some((name, stream_url, home_page_url)) =
            self.checked_station(name, stream_url, home_page_url)
        else {
            return;
        };
        let call = client.update_internet_radio_station(&id, &name, &stream_url, &home_page_url);
        self.radio_call(RadioChange::Updated(id), call);
    }

    fn delete_radio_station(&self, id: String) {
        if id.is_empty() || self.server.is_none() {
            return;
        }
        let Some(client) = self.client_for_write() else {
            return;
        };
        let call = client.delete_internet_radio_station(&id);
        self.radio_call(RadioChange::Deleted(id), call);
    }

    fn radio_call(
        &self,
        change: RadioChange,
        call: impl Future<Output = ApiResult<()>> + Send + 'static,
    ) {
        let (commands, epoch) = (self.commands.clone(), self.epoch);
        self.handle.spawn(async move {
            let result = call.await;
            let _ = commands.send(Msg::RadioDone {
                epoch,
                change,
                result,
            });
        });
    }

    fn play_radio(
        &mut self,
        station_id: String,
        name: String,
        stream_url: &str,
        cover_art_id: String,
    ) {
        if self.client_for_write().is_none() {
            return;
        }
        if self.in_group() {
            self.notice(NoticeCode::NotAvailableInGroup, String::new());
            return;
        }
        let address = normalized_http_url(stream_url);
        if address.is_empty() {
            self.notice(NoticeCode::RadioAddressInvalid, String::new());
            return;
        }
        let song = Song {
            id: if station_id.is_empty() {
                address.clone()
            } else {
                station_id
            },
            title: name,
            stream_url: address,
            cover_art_id,
            ..Song::default()
        };
        self.controller.lock().play_songs(vec![song], 0);
    }

    /// The bare songs of the queue get their data (`queue_filler`). Call this after each change of the rows, as the queue does for its `contentChanged`.
    /// Without a server, every song is missing.
    fn request_bare_songs(&mut self) {
        let ids = bare_song_ids(self.controller.lock().queue());
        let Begin { requested, missing } = self.queue_filler.begin(ids);
        // Settle the ids that nobody gives now. A queue replace clears the settled ids, so these ids must settle again.
        if !missing.is_empty() {
            self.controller.lock().settle_bare_songs(&missing);
        }
        if requested.is_empty() {
            return;
        }
        let Some(server) = &self.server else {
            self.queue_filler.end(
                &requested,
                &SongDetails {
                    found: Vec::new(),
                    missing: requested.clone(),
                },
            );
            self.controller.lock().settle_bare_songs(&requested);
            return;
        };
        let (library, subsonic) = (server.library.clone(), Arc::clone(&server.subsonic));
        let (commands, epoch) = (self.commands.clone(), self.epoch);
        self.handle.spawn(async move {
            let details = lookup_songs(library, subsonic, requested.clone()).await;
            let _ = commands.send(Msg::BareSongsLooked {
                epoch,
                requested,
                details,
            });
        });
    }

    /// Write the data of the found songs into the bare entries of the queue. An entry that has its data already stays as it is.
    fn apply_bare_songs(&mut self, requested: &[String], details: SongDetails) {
        self.queue_filler.end(requested, &details);
        for known in &details.found {
            self.controller.lock().mutate_queue(|queue| {
                queue.update_song(&known.id, |song| {
                    if song.is_bare() {
                        *song = filled(&song.clone(), known);
                    }
                });
            });
        }
        // The fill ended. A song that the library does not know stays bare. The core arms the next song now.
        self.controller.lock().settle_bare_songs(requested);
    }

    /// "Play similar": ask the server for the songs that are like `id`. The answer replaces the queue (see `similar_queue`).
    /// The check of the client and of the offline mode comes first. The other requests that write to the server do the same.
    /// Offline, the notice is `SimilarOffline`.
    fn play_similar(&mut self, id: String, seed: Option<Box<Song>>) {
        if id.is_empty() {
            return;
        }
        let Some(client) = self.client_for_write_with(NoticeCode::SimilarOffline) else {
            return;
        };
        self.similar_run += 1;
        let (commands, epoch, run) = (self.commands.clone(), self.epoch, self.similar_run);
        let call = client.get_similar_songs(&id, SIMILAR_SONG_COUNT);
        self.handle.spawn(async move {
            let result = call.await;
            let _ = commands.send(Msg::SimilarDone {
                epoch,
                run,
                seed,
                result,
            });
        });
    }

    fn play_bookmark(&mut self, song: Song, position_ms: i64) {
        if self
            .group
            .as_ref()
            .is_some_and(|group| group.in_group() && !group.can_control())
        {
            self.notice(NoticeCode::HostControlsGroup, String::new());
            return;
        }
        if song.id.is_empty() {
            return;
        }
        let mut controller = self.controller.lock();
        let is_current = controller.has_song()
            && controller
                .queue()
                .current_song()
                .is_some_and(|current| current.id == song.id);
        if is_current {
            controller.seek(position_ms);
            if !controller.is_playing() {
                controller.play();
            }
            return;
        }
        controller.play_songs(vec![song], 0);
        if position_ms > 0 {
            controller.seek(position_ms);
        }
    }

    /// The index of the local files changed. The song after the current song and the current song can change their address.
    fn local_files_changed(&mut self, ids: &[String]) {
        let mut controller = self.controller.lock();
        controller.mutate_queue(PlayQueue::refresh_playable);
        if !controller.is_active() {
            return;
        }
        let queue = controller.queue();
        let next_id = queue
            .next_index()
            .and_then(|row| queue.song_at(row))
            .map(|song| song.id.clone());
        let current_id = queue.current_song().map(|song| song.id.clone());
        if [next_id, current_id]
            .into_iter()
            .flatten()
            .any(|id| ids.contains(&id))
        {
            controller.refresh_next();
        }
    }

    fn set_stream_quality(&mut self, quality: StreamQuality) {
        if !quality.is_valid() || quality == self.shared.stream_quality() {
            return;
        }
        *self
            .shared
            .stream_quality
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = quality;
        // The address of the next song holds the limit and the format.
        self.controller.lock().refresh_next();
    }

    fn set_queue_write_interval(&mut self, seconds: i32) {
        if seconds == self.queue_write_interval || !QUEUE_WRITE_INTERVALS.contains(&seconds) {
            return;
        }
        self.queue_write_interval = seconds;
        if let Some(sync) = &mut self.queue_sync {
            sync.set_position_interval_ms(seconds * 1000);
        }
    }

    /// Start the sync of the play queue for the set-up server. The queue comes back from the server, or from the local copy.
    fn start_queue_sync(&mut self) {
        let mut sync = PlayQueueSync::new(PlayQueueSyncTiming {
            position_interval_ms: self.queue_write_interval * 1000,
            ..PlayQueueSyncTiming::default()
        });
        if self.restore_queue {
            sync.restore();
        } else {
            sync.skip_restore();
        }
        sync.set_suspended(self.queue_sync_suspended);
        self.queue_sync = Some(sync);
    }

    /// Do what the sync of the play queue asks: timers, reads, and writes.
    fn run_sync_outputs(&mut self) {
        let Some(outputs) = self.queue_sync.as_mut().map(PlayQueueSync::take_output) else {
            return;
        };
        for output in outputs {
            match output {
                SyncOutput::Timer(TimerCommand::Start {
                    timer,
                    interval_ms,
                    single_shot,
                }) => {
                    let (commands, epoch) = (self.commands.clone(), self.epoch);
                    self.sync_timers.start(
                        &self.handle,
                        timer,
                        Duration::from_millis(interval_ms),
                        single_shot,
                        move |generation| {
                            let _ = commands.send(Msg::SyncTimer {
                                epoch,
                                timer,
                                generation,
                            });
                        },
                    );
                }
                SyncOutput::Timer(TimerCommand::Stop(timer)) => self.sync_timers.stop(timer),
                SyncOutput::RestoreQueue => self.read_server_queue(),
                SyncOutput::Restored(stored) => self.apply_restored_queue(stored),
                SyncOutput::RestoreFailed(_) => self.read_local_queue(),
                SyncOutput::SaveLocal(payload) => self.save_local_queue(payload),
                SyncOutput::SaveRemote(payload) => self.save_server_queue(payload),
                // The user sees no sign of a failed write: the write queue keeps the last queue for the server.
                SyncOutput::SaveFailed(_) | SyncOutput::SaveFinished => {}
            }
        }
    }

    fn read_server_queue(&self) {
        let Some(server) = &self.server else {
            return;
        };
        let (subsonic, commands, epoch) = (
            Arc::clone(&server.subsonic),
            self.commands.clone(),
            self.epoch,
        );
        self.handle.spawn(async move {
            subsonic.detect_capabilities().await;
            let result = subsonic.get_play_queue().await;
            let _ = commands.send(Msg::QueueRead { epoch, result });
        });
    }

    /// The server wins when it answers. When the read fails, the queue comes from the local copy.
    fn read_local_queue(&self) {
        let Some(library) = self
            .server
            .as_ref()
            .and_then(|server| server.library.clone())
        else {
            return;
        };
        let (commands, epoch) = (self.commands.clone(), self.epoch);
        self.handle.spawn(async move {
            let read = library
                .run(|store| {
                    let copy = PlayQueueCopyStore::new(store).load()?;
                    let songs = store.songs_by_ids(&copy.song_ids)?;
                    Ok(PlayQueueCopyStore::to_queue(&copy, &songs))
                })
                .await;
            if let Ok(queue) = read {
                let _ = commands.send(Msg::LocalQueueRead { epoch, queue });
            }
        });
    }

    /// Put the restored queue into the controller. It does not start the playback. Its changes are no edits of the user.
    fn apply_restored_queue(&mut self, stored: ServerPlayQueue) {
        self.restoring = true;
        let row = usize::try_from(stored.current_index).unwrap_or(0);
        self.controller
            .lock()
            .restore(stored.songs, row, stored.position_ms);
        self.drain_controller_events();
        self.restoring = false;
    }

    /// The local copy of the queue goes to the library cache of the profile.
    fn save_local_queue(&self, payload: SavePayload) {
        let Some(library) = self
            .server
            .as_ref()
            .and_then(|server| server.library.clone())
        else {
            return;
        };
        let copy = PlayQueueCopy {
            song_ids: payload.song_ids,
            current_index: payload.current_index,
            position_ms: payload.position_ms,
            saved_at_ms: flutterplay_offline::system_now_ms(),
        };
        self.handle.spawn(async move {
            let _ = library
                .run(move |store| PlayQueueCopyStore::new(store).save(&copy))
                .await;
        });
    }

    /// The write queue sends the queue at once when online, and keeps the last queue for the server in offline mode.
    fn save_server_queue(&self, payload: SavePayload) {
        let (commands, epoch) = (self.commands.clone(), self.epoch);
        let Some(target) = self.scrobble_target() else {
            let _ = commands.send(Msg::QueueSaved {
                epoch,
                result: Err(ApiError::new(ErrorKind::Storage, "There is no server.", 0)),
            });
            return;
        };
        target.writes.save_play_queue(
            payload.song_ids,
            payload.current_index,
            payload.position_ms,
            move |result| {
                let _ = commands.send(Msg::QueueSaved { epoch, result });
            },
        );
    }

    fn app_database(&self) -> std::path::PathBuf {
        Path::new(&self.data_dir).join("app.sqlite")
    }

    /// Move the plays that an older version stored in `app.sqlite` into the write queue. A play stays in the old store until the queue has it.
    /// A stop between the two steps gives the play twice to the queue at the next start. The queue then keeps one play for a song and a time.
    fn import_old_plays(&self, writes: Arc<WriteQueue>, profile_id: String) {
        let (path, commands, epoch) = (self.app_database(), self.commands.clone(), self.epoch);
        self.handle.spawn_blocking(move || {
            let mut store = ScrobbleStore::new();
            if let Err(error) = store.open(&path) {
                let _ = commands.send(Msg::PlaysNotSaved {
                    epoch,
                    detail: error.to_string(),
                });
                return;
            }
            let old = store.pending(&profile_id, 100_000).unwrap_or_default();
            if old.is_empty() {
                return;
            }
            let ids = old.iter().map(|play| play.id).collect();
            let plays = old
                .into_iter()
                .map(|play| flutterplay_offline::Play {
                    song_id: play.song_id,
                    played_at_ms: play.played_at_ms,
                })
                .collect();
            writes.adopt_scrobbles(plays, move |stored| {
                if stored {
                    let _ = commands.send(Msg::OldPlaysStored { epoch, ids });
                }
            });
        });
    }

    fn remove_old_plays(&self, ids: Vec<i64>) {
        let path = self.app_database();
        self.handle.spawn_blocking(move || {
            let mut store = ScrobbleStore::new();
            if store.open(&path).is_ok() {
                for id in ids {
                    let _ = store.remove(id);
                }
            }
        });
    }

    fn write_event(&mut self, event: WriteQueueEvent) {
        match event {
            WriteQueueEvent::ScrobbleSubmitted { song_id, .. } => {
                if let Some(target) = self.scrobble_target() {
                    target.count_in_cache(song_id);
                }
            }
            WriteQueueEvent::StorageFailed(detail) => {
                self.scrobble_error = Some(CoreError::new(ErrorCode::PlaysNotSaved, detail));
            }
            _ => {}
        }
    }

    fn prepare_sync(&mut self) -> Option<LibrarySync> {
        // Offline mode: the sync needs the server, and it would only fail.
        if self
            .offline
            .as_ref()
            .is_none_or(|offline| offline.is_offline())
        {
            return None;
        }
        let server = self.server.as_ref()?;
        let library = server.library.clone()?;
        self.session.sync_error = None;
        if self.sync_running {
            return None;
        }
        self.sync_run += 1;
        self.sync_running = true;
        let (run, commands) = (self.sync_run, self.commands.clone());
        Some(LibrarySync {
            subsonic: Arc::clone(&server.subsonic),
            native: Arc::clone(&server.native),
            library,
            emit: Box::new(move |event| {
                let _ = commands.send(Msg::Sync { run, event });
            }),
        })
    }

    fn refresh(&mut self, force: bool) {
        let Some(sync) = self.prepare_sync() else {
            return;
        };
        self.sync_task = Some(self.handle.spawn(sync.run(force)));
    }

    fn rescan(&mut self) {
        let Some(sync) = self.prepare_sync() else {
            return;
        };
        self.sync_task = Some(self.handle.spawn(sync.run_rescan()));
    }

    fn sync_event(&mut self, event: SyncEvent) {
        match event {
            SyncEvent::Phase(phase) => self.session.sync_phase = phase,
            SyncEvent::Progress { done, total } => {
                self.session.sync_done = done;
                self.session.sync_total = total;
            }
            SyncEvent::LibraryChanged => self.library_changed(),
            SyncEvent::Finished { synced_at } => {
                self.end_sync();
                self.session.last_sync = Some(synced_at);
                self.session.sync_error = None;
                self.library_changed();
                // The pins follow the library: new songs of a pinned album come, and removed songs go.
                if let Some(downloads) = self.downloads.as_ref().filter(|d| d.storage_chosen()) {
                    downloads.sync();
                }
            }
            SyncEvent::Failed(error) => {
                self.end_sync();
                self.session.sync_error = Some(error);
            }
        }
    }

    fn end_sync(&mut self) {
        self.sync_run += 1;
        self.sync_running = false;
        self.sync_task = None;
        self.session.sync_phase = SyncPhase::Idle;
        self.session.sync_done = 0;
        self.session.sync_total = -1;
    }

    /// The lists of the offline mode show only the songs that are ready. They read again when the set changes.
    /// They read at most once in `LIBRARY_NOTIFY_DELAY`, and only in offline mode.
    fn request_library_notify(&mut self) {
        if self
            .offline
            .as_ref()
            .is_none_or(|offline| !offline.is_offline())
        {
            return;
        }
        if self.notify_timer.is_some() {
            self.notify_pending = true;
            return;
        }
        if self.server.is_some() {
            self.library_changed();
        }
        self.notify_run += 1;
        let (run, commands) = (self.notify_run, self.commands.clone());
        self.notify_timer = Some(self.handle.spawn(async move {
            tokio::time::sleep(LIBRARY_NOTIFY_DELAY).await;
            let _ = commands.send(Msg::LibraryNotifyTimer(run));
        }));
    }

    fn library_changed(&mut self) {
        self.revision += 1;
        self.send(Update::LibraryChanged {
            revision: self.revision,
        });
    }

    fn discard_server(&mut self) {
        self.confirmed_origins.clear();
        if self.server.is_none() {
            return;
        }
        if let Some(task) = self.sync_task.take() {
            task.abort();
        }
        self.end_sync();
        self.shared.set(None);
        self.server = None;
        // The group belongs to one server: the stream addresses and the song ids are the ones of this server.
        if let Some(group) = &self.group
            && (group.in_group() || group.is_joining())
        {
            group.leave();
        }
        // The songs of the old server mean nothing to the new server.
        self.queue_sync = None;
        self.sync_timers.stop_all();
        self.controller.lock().stop();
        self.controller.lock().mutate_queue(PlayQueue::clear);
        if let Some(offline) = &self.offline {
            offline.set_client(None);
        }
        if let Some(downloads) = &self.downloads {
            downloads.set_server(None, None, None, "");
        }
        self.pending_pin = None;
        self.session.awaiting_server = false;
        self.epoch += 1;
        self.queue_filler.reset();
        self.session.last_sync = None;
        self.session.sync_error = None;
        self.library_changed();
    }

    /// Remove the confirmation of a connection without TLS from the saved profile. The session ends, because its
    /// address is not confirmed any more. The form keeps the address and the user name.
    fn revoke_plain_http(&mut self) {
        let id = self.form.id.clone();
        if !id.is_empty() {
            for mut profile in self.profiles.profiles().unwrap_or_default() {
                if profile.id == id {
                    profile.plain_http_confirmed_url.clear();
                    let _ = self.profiles.save(&mut profile);
                }
            }
        }
        self.discard_server();
        self.session.error = None;
        let mut form = self.form.clone();
        form.plain_http_confirmed_url.clear();
        self.set_form(form);
        self.session.phase = SessionPhase::NoServer;
    }

    fn forget_server(&mut self) {
        let id = self.form.id.clone();
        self.discard_server();
        self.session.error = None;
        if !id.is_empty() {
            let _ = self.profiles.remove(&id);
            let secrets = self.secrets.clone();
            let secret_id = id.clone();
            self.handle.spawn(async move {
                let _ = secrets.delete(&secret_id).await;
            });
            let _ = std::fs::remove_dir_all(Path::new(&self.data_dir).join(&id));
            let _ = std::fs::remove_dir_all(Path::new(&self.cache_dir).join(&id));
            // The downloaded files of the profile are in the folder of the offline settings, not in the folder of the profile.
            if let Some(downloads) = &self.downloads {
                let files = OfflineStorage::new(&downloads.storage_root(), &id).profile_directory();
                if !files.is_empty() {
                    let _ = std::fs::remove_dir_all(files);
                }
            }
        }
        self.set_form(ServerProfile::default());
        self.session.phase = SessionPhase::NoServer;
    }
}
