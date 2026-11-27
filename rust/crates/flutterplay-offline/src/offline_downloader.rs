// SPDX-License-Identifier: GPL-3.0-or-later
//! Offline download scheduler for audio files, covers, and lyrics.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use flutterplay_api::{ApiTransport, Gate, HttpRequest, SubsonicClient};
use flutterplay_platform::{DownloadEvent, DownloadOutcome, DownloadRequest, Downloader};
use flutterplay_types::{Song, StructuredLyrics};

use crate::offline_error::{OfflineError, OfflineErrorCode};
use crate::offline_settings::OfflineQuality;
use crate::offline_storage::OfflineStorage;
use crate::offline_store::{FinishedFile, OfflineFile, OfflineFileCounts, OfflineStore};
use crate::runtime::{AsyncRuntime, BoxFuture, Clock, LibraryHandle, system_clock};

const COVER_SIZE: i32 = 512;
const MAX_COVER_BYTES: usize = 16 * 1024 * 1024;
const PROGRESS_SIGNAL_MS: i64 = 250;
const PROGRESS_SAVE_MS: i64 = 2000;
const LYRICS_BATCH: usize = 20;

/// Request passed to [`LyricsFetcher`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LyricsRequest {
    pub song_id: String,
    pub artist: String,
    pub title: String,
    pub album: String,
    pub duration_ms: i64,
}

/// Outcome of fetching lyrics for one song.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LyricsFetchOutcome {
    Found {
        lyrics: StructuredLyrics,
        source: String,
    },
    NotFound,
    Failed,
}

/// Asynchronous lyrics source used by [`OfflineDownloader`] for offline caching.
pub trait LyricsFetcher: Send + Sync {
    fn fetch(&self, request: LyricsRequest) -> BoxFuture<LyricsFetchOutcome>;
}

/// Optional HTTP response header metadata reported by a [`Downloader`] implementation.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TransferMetadata {
    pub status: u16,
    pub content_type: String,
    pub last_modified: String,
    pub expected_bytes: Option<u64>,
    pub keep_bytes: u64,
}

/// Listener notified when HTTP headers arrive for an active transfer.
pub type TransferMetadataListener = Arc<dyn Fn(u64, TransferMetadata) + Send + Sync>;

/// Function that returns the available bytes for a root path. It returns `-1` when the value is unknown.
pub type FreeSpaceFn = Arc<dyn Fn(&str) -> i64 + Send + Sync>;

/// Reason why downloads are currently paused or stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum StopReason {
    #[default]
    None,
    NoServer,
    NoStorage,
    Moving,
    NotAllowed,
    UserPaused,
    DiskFull,
    WriteError,
    /// The network is not allowed for the downloads (the Wi-Fi only rule of the Android app). The desktop app never sets it.
    Metered,
}

/// Transfer phase of an active or waiting file download.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TransferState {
    #[default]
    Starting,
    Receiving,
    Finishing,
    WaitingForRetry,
}

/// Progress snapshot for one active or retry-waiting download.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FileProgress {
    pub song_id: String,
    pub state: TransferState,
    pub bytes_done: i64,
    pub bytes_total: i64,
    pub total_is_estimate: bool,
    pub attempt: i32,
    pub error: OfflineError,
    pub retry_at: i64,
}

/// Summary counts and byte totals reported by [`OfflineDownloader::overview`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Overview {
    pub queued: i32,
    pub downloading: i32,
    pub ready: i32,
    pub failed: i32,
    pub waiting_for_retry: i32,
    pub ready_bytes: i64,
    pub pending_bytes: i64,
    pub active_bytes_done: i64,
}

/// Events emitted by [`OfflineDownloader`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OfflineDownloaderEvent {
    ProgressChanged(String),
    FileStateChanged(String),
    OverviewChanged,
    PlayableFilesChanged,
    StopReasonChanged,
    StorageProblem { reason: StopReason, message: String },
    Idle,
    AuxiliaryFilesChanged,
}

type Listener = Arc<dyn Fn(OfflineDownloaderEvent) + Send + Sync>;

#[derive(Debug, Clone)]
struct Waiting {
    attempt: i32,
    retry_at: i64,
    error: OfflineError,
}

struct Job {
    id: u64,
    song_id: String,
    song: Song,
    quality: OfflineQuality,
    attempt: i32,
    validator: String,
    final_file: String,
    final_relative: String,
    part_file: String,
    state: TransferState,
    resuming: bool,
    received: i64,
    total: i64,
    total_is_estimate: bool,
    content_type: String,
    last_signal: i64,
    last_saved: i64,
    last_error: OfflineError,
}

struct Inner {
    library: Option<Arc<LibraryHandle>>,
    library_generation: u64,
    client: Option<Arc<SubsonicClient>>,
    lyrics: Option<Arc<dyn LyricsFetcher>>,
    storage: OfflineStorage,
    quality: OfflineQuality,
    parallel: i32,
    clock: Clock,
    free_bytes: FreeSpaceFn,
    retry_delays: Vec<i32>,

    started: bool,
    user_paused: bool,
    allowed: bool,
    network_allowed: bool,
    moving: bool,
    problem: StopReason,
    last_reported: StopReason,

    next_job: u64,
    jobs: HashMap<u64, Job>,
    job_by_song: HashMap<String, u64>,
    waiting: HashMap<String, Waiting>,
    attempts: HashMap<String, i32>,
    cancelling: HashSet<String>,
    retry_timer_generation: u64,
    retry_timer_active: bool,

    pump_queued: bool,
    loading: bool,
    queue_empty: bool,
    sweep_wanted: bool,
    sweeping: bool,
    overview_queued: bool,
    overview_dirty: bool,
    garbage_busy: bool,
    idle_reported: bool,
    counts: OfflineFileCounts,

    covers_checked: bool,
    cover_busy: bool,
    cover_queue: Vec<String>,
    cover_generation: u64,

    lyrics_checked: bool,
    lyrics_busy: bool,
    lyrics_queue: Vec<Song>,
    lyrics_skipped: HashSet<String>,

    next_listener_id: u64,
    listeners: Vec<(u64, Listener)>,
}

fn estimated_bytes(song: &Song, quality: &OfflineQuality) -> i64 {
    if quality.is_original() {
        song.size
    } else {
        ((song.duration_ms as f64) / 1000.0 * (quality.bit_rate_kbps() as f64) * 125.0) as i64
    }
}

/// Schedules offline file, cover, and lyrics downloads using [`Downloader`] and [`ApiTransport`].
pub struct OfflineDownloader {
    transport: Arc<ApiTransport>,
    downloader: Arc<dyn Downloader>,
    runtime: Arc<dyn AsyncRuntime>,
    inner: Mutex<Inner>,
}

impl OfflineDownloader {
    pub const DEFAULT_PARALLEL_DOWNLOADS: i32 = 2;
    pub const MAX_PARALLEL_DOWNLOADS: i32 = 3;
    pub const COVER_SIZE: i32 = COVER_SIZE;
    pub const MINIMUM_FILE_BYTES: i64 = 1024;
    pub const FREE_SPACE_MARGIN: i64 = 100 * 1024 * 1024;
    pub const MAX_ATTEMPTS: i32 = 4;

    /// Create a downloader backed by `transport`, `downloader`, and `runtime`.
    pub fn new(
        transport: Arc<ApiTransport>,
        downloader: Arc<dyn Downloader>,
        runtime: Arc<dyn AsyncRuntime>,
    ) -> Arc<Self> {
        let dl = Arc::new(Self {
            transport,
            downloader: Arc::clone(&downloader),
            runtime,
            inner: Mutex::new(Inner {
                library: None,
                library_generation: 0,
                client: None,
                lyrics: None,
                storage: OfflineStorage::new("", ""),
                quality: OfflineQuality::original(),
                parallel: Self::DEFAULT_PARALLEL_DOWNLOADS,
                clock: system_clock(),
                free_bytes: Arc::new(OfflineStorage::free_bytes),
                retry_delays: vec![5000, 15000, 60000],
                started: false,
                user_paused: false,
                allowed: true,
                network_allowed: true,
                moving: false,
                problem: StopReason::None,
                last_reported: StopReason::None,
                next_job: 0,
                jobs: HashMap::new(),
                job_by_song: HashMap::new(),
                waiting: HashMap::new(),
                attempts: HashMap::new(),
                cancelling: HashSet::new(),
                retry_timer_generation: 0,
                retry_timer_active: false,
                pump_queued: false,
                loading: false,
                queue_empty: false,
                sweep_wanted: false,
                sweeping: false,
                overview_queued: false,
                overview_dirty: false,
                garbage_busy: false,
                idle_reported: false,
                counts: OfflineFileCounts::default(),
                covers_checked: false,
                cover_busy: false,
                cover_queue: Vec::new(),
                cover_generation: 0,
                lyrics_checked: false,
                lyrics_busy: false,
                lyrics_queue: Vec::new(),
                lyrics_skipped: HashSet::new(),
                next_listener_id: 0,
                listeners: Vec::new(),
            }),
        });
        let weak: Weak<Self> = Arc::downgrade(&dl);
        downloader.set_listener(Some(Arc::new(move |event| {
            if let Some(instance) = weak.upgrade() {
                instance.on_download_event(event);
            }
        })));
        dl
    }

    /// Receive HTTP response header metadata from a compatible [`Downloader`] (such as `ReqwestDownloader`).
    pub fn on_transfer_metadata(self: &Arc<Self>, id: u64, meta: TransferMetadata) {
        let disk_full_abort = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(job) = inner.jobs.get_mut(&id) else {
                return;
            };
            job.content_type = meta.content_type.clone();
            if meta.status == 200 || meta.status == 206 {
                if meta.status == 200 {
                    job.resuming = false;
                }
                if let Some(exp) = meta.expected_bytes {
                    job.total = exp as i64;
                    job.total_is_estimate = false;
                    let needed = (exp as i64 - meta.keep_bytes as i64).max(0);
                    let free = (inner.free_bytes)(inner.storage.root());
                    free >= 0 && free < needed + Self::FREE_SPACE_MARGIN
                } else {
                    false
                }
            } else {
                false
            }
        };
        if disk_full_abort {
            self.storage_failure(
                StopReason::DiskFull,
                "The disk has not enough free space for the next file.",
            );
            return;
        }
        let update = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(job) = inner.jobs.get_mut(&id) else {
                return;
            };
            if meta.status != 200 && meta.status != 206 {
                return;
            }
            let validator = if job.quality.is_original() {
                job.validator = meta.last_modified.clone();
                Some((job.song_id.clone(), meta.last_modified))
            } else {
                None
            };
            job.received = meta.keep_bytes as i64;
            job.state = TransferState::Receiving;
            (job.song_id.clone(), validator)
        };
        if let Some((song_id, validator)) = Some(update) {
            if let Some((sid, val)) = validator {
                self.database(move |store, _| {
                    let _ = store.set_part_validator(&sid, &val);
                });
            }
            self.emit(OfflineDownloaderEvent::FileStateChanged(song_id));
        }
    }

    /// Register an event listener and return its subscription id.
    pub fn add_listener(&self, listener: Listener) -> u64 {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.next_listener_id += 1;
        let id = inner.next_listener_id;
        inner.listeners.push((id, listener));
        id
    }

    /// Remove a previously registered listener.
    pub fn remove_listener(&self, id: u64) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.listeners.retain(|(entry_id, _)| *entry_id != id);
    }

    fn emit(&self, event: OfflineDownloaderEvent) {
        let listeners: Vec<Listener> = {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner
                .listeners
                .iter()
                .map(|(_, cb)| Arc::clone(cb))
                .collect()
        };
        for cb in listeners {
            cb(event.clone());
        }
    }

    /// Set the active library cache handle, cancelling any active transfers on the previous library.
    pub fn set_library(self: &Arc<Self>, library: Option<Arc<LibraryHandle>>) {
        let same = {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            match (&inner.library, &library) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
        };
        if same {
            return;
        }
        self.abort_all();
        let should_startup = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.library = library;
            inner.library_generation += 1;
            inner.waiting.clear();
            inner.attempts.clear();
            inner.cancelling.clear();
            inner.retry_timer_generation += 1;
            inner.retry_timer_active = false;
            inner.counts = OfflineFileCounts::default();
            inner.loading = false;
            inner.queue_empty = false;
            inner.sweep_wanted = false;
            inner.sweeping = false;
            inner.overview_queued = false;
            inner.overview_dirty = false;
            inner.garbage_busy = false;
            inner.idle_reported = false;
            inner.covers_checked = false;
            inner.cover_generation += 1;
            inner.cover_busy = false;
            inner.cover_queue.clear();
            inner.lyrics_checked = false;
            inner.lyrics_busy = false;
            inner.lyrics_queue.clear();
            inner.lyrics_skipped.clear();
            inner.started && inner.library.is_some()
        };
        if should_startup {
            self.run_startup();
        }
        self.update_running();
    }

    /// Set the active Subsonic client.
    pub fn set_client(self: &Arc<Self>, client: Option<Arc<SubsonicClient>>) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.client = client;
            inner.covers_checked = false;
        }
        self.update_running();
    }

    /// Set the optional lyrics fetcher.
    pub fn set_lyrics_fetcher(self: &Arc<Self>, lyrics: Option<Arc<dyn LyricsFetcher>>) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.lyrics = lyrics;
            inner.lyrics_checked = false;
        }
        self.schedule_pump();
    }

    /// Set the storage root and profile id.
    pub fn set_storage(self: &Arc<Self>, root: &str, profile_id: &str) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.storage = OfflineStorage::new(root, profile_id);
            inner.covers_checked = false;
        }
        self.update_running();
    }

    /// Return the configured [`OfflineStorage`].
    pub fn storage(&self) -> OfflineStorage {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .storage
            .clone()
    }

    /// Set the quality for future downloads.
    pub fn set_quality(&self, quality: OfflineQuality) {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).quality = quality;
    }

    /// Return the configured download quality.
    pub fn quality(&self) -> OfflineQuality {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .quality
            .clone()
    }

    /// Set parallel download limit, clamped between `1` and [`Self::MAX_PARALLEL_DOWNLOADS`].
    pub fn set_parallel_downloads(self: &Arc<Self>, count: i32) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.parallel = count.clamp(1, Self::MAX_PARALLEL_DOWNLOADS);
        }
        self.schedule_pump();
    }

    /// Return the parallel download limit.
    pub fn parallel_downloads(&self) -> i32 {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .parallel
    }

    /// Override the clock used for retry timing and progress throttling.
    pub fn set_clock(&self, clock: Clock) {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).clock = clock;
    }

    /// Override the free-space check function for tests.
    pub fn set_free_space_function(&self, free_bytes: FreeSpaceFn) {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .free_bytes = free_bytes;
    }

    /// Override retry backoff delays in milliseconds.
    pub fn set_retry_delays(&self, delays_ms: Vec<i32>) {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retry_delays = delays_ms;
    }

    /// Reset interrupted downloads from a prior run. Then start the queue.
    pub fn start(self: &Arc<Self>) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.started {
                return;
            }
            inner.started = true;
        }
        self.run_startup();
    }

    fn run_startup(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        self.database_then(
            |store, _| store.reset_interrupted().is_ok(),
            move |_| {
                if let Some(dl) = weak.upgrade() {
                    dl.collect_garbage();
                    dl.update_running();
                }
            },
        );
    }

    fn stop_reason_locked(inner: &Inner) -> StopReason {
        if inner.client.is_none() || inner.library.is_none() {
            return StopReason::NoServer;
        }
        if !inner.storage.is_valid() || inner.storage.root().is_empty() {
            return StopReason::NoStorage;
        }
        if inner.moving {
            return StopReason::Moving;
        }
        if !inner.allowed {
            return StopReason::NotAllowed;
        }
        if inner.user_paused {
            return StopReason::UserPaused;
        }
        if !inner.network_allowed {
            return StopReason::Metered;
        }
        inner.problem
    }

    /// Return the current stop reason, or [`StopReason::None`] when running.
    pub fn stop_reason(&self) -> StopReason {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Self::stop_reason_locked(&inner)
    }

    /// Return `true` when started and not stopped for any reason.
    pub fn is_running(&self) -> bool {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.started && Self::stop_reason_locked(&inner) == StopReason::None
    }

    /// Pause downloads at user request, keeping `.part` files.
    pub fn pause(self: &Arc<Self>) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.user_paused = true;
        }
        self.update_running();
    }

    /// Resume downloads and clear any previous storage problem.
    pub fn resume(self: &Arc<Self>) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.user_paused = false;
            inner.problem = StopReason::None;
            inner.queue_empty = false;
        }
        self.update_running();
    }

    /// Return `true` when paused by the user.
    pub fn is_paused(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .user_paused
    }

    /// Allow or disallow network transfers (controlled by offline mode).
    pub fn set_allowed(self: &Arc<Self>, allowed: bool) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.allowed = allowed;
        }
        self.update_running();
    }

    /// Allow or disallow network transfers for the network rule of the app (the Wi-Fi only rule). The gate of the offline mode
    /// (`set_allowed`) is separate: transfers run only when both gates are open. The offline mode and a pause of the user win over
    /// this gate in `stop_reason`. A file in transfer stops, as for any other reason, and keeps its `.part` file.
    pub fn set_network_allowed(self: &Arc<Self>, allowed: bool) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.network_allowed = allowed;
        }
        self.update_running();
    }

    /// Return `true` when the network rule of the app allows transfers.
    pub fn is_network_allowed(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .network_allowed
    }

    /// Return `true` when network transfers are allowed.
    pub fn is_allowed(&self) -> bool {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).allowed
    }

    /// Mark whether the storage folder is currently being moved.
    pub fn set_moving(self: &Arc<Self>, moving: bool) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.moving = moving;
        }
        self.update_running();
    }

    fn update_running(self: &Arc<Self>) {
        let (reason, changed) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let reason = Self::stop_reason_locked(&inner);
            let changed = reason != inner.last_reported;
            if changed {
                inner.last_reported = reason;
            }
            (reason, changed)
        };
        if changed {
            self.emit(OfflineDownloaderEvent::StopReasonChanged);
        }
        if reason != StopReason::None {
            self.abort_all();
            return;
        }
        self.schedule_pump();
    }

    /// Cancel an active or retry-waiting download and mark it `Failed` with [`OfflineErrorCode::Cancelled`].
    pub fn cancel(self: &Arc<Self>, song_id: &str) -> bool {
        let (job_id, had_waiting) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let job_id = inner.job_by_song.get(song_id).copied();
            let had_waiting = inner.waiting.remove(song_id).is_some();
            if job_id.is_none() && !had_waiting {
                return false;
            }
            inner.attempts.remove(song_id);
            inner.cancelling.insert(song_id.to_owned());
            (job_id, had_waiting)
        };
        let _ = had_waiting;
        if let Some(id) = job_id {
            self.abort_job(id, true);
        }
        let sid = song_id.to_owned();
        let sid_done = sid.clone();
        let weak = Arc::downgrade(self);
        self.database_then(
            move |store, _| {
                store
                    .mark_failed(&sid, OfflineError::with_code(OfflineErrorCode::Cancelled))
                    .is_ok()
            },
            move |_| {
                if let Some(dl) = weak.upgrade() {
                    {
                        let mut inner = dl.inner.lock().unwrap_or_else(|e| e.into_inner());
                        inner.cancelling.remove(&sid_done);
                    }
                    dl.emit(OfflineDownloaderEvent::FileStateChanged(sid_done));
                    dl.schedule_overview();
                    dl.schedule_pump();
                }
            },
        );
        true
    }

    /// Requeue all `Failed` records and reset attempt counts.
    pub fn retry_failed(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        self.database_then(
            |store, _| store.retry_failed().is_ok(),
            move |_| {
                if let Some(dl) = weak.upgrade() {
                    {
                        let mut inner = dl.inner.lock().unwrap_or_else(|e| e.into_inner());
                        inner.attempts.clear();
                    }
                    dl.kick();
                }
            },
        );
    }

    /// Trigger a new pass over the queue, covers, and lyrics.
    pub fn kick(self: &Arc<Self>) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.queue_empty = false;
            inner.covers_checked = false;
            inner.lyrics_checked = false;
            inner.lyrics_skipped.clear();
        }
        self.schedule_overview();
        self.schedule_pump();
    }

    /// Return progress snapshots for all active and retry-waiting songs sorted by `song_id`.
    pub fn active_files(&self) -> Vec<FileProgress> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut list = Vec::new();
        for job in inner.jobs.values() {
            list.push(FileProgress {
                song_id: job.song_id.clone(),
                state: job.state,
                bytes_done: job.received,
                bytes_total: job.total,
                total_is_estimate: job.total_is_estimate,
                attempt: job.attempt,
                error: job.last_error,
                retry_at: 0,
            });
        }
        for (song_id, waiting) in &inner.waiting {
            list.push(FileProgress {
                song_id: song_id.clone(),
                state: TransferState::WaitingForRetry,
                bytes_done: 0,
                bytes_total: 0,
                total_is_estimate: false,
                attempt: waiting.attempt + 1,
                error: waiting.error,
                retry_at: waiting.retry_at,
            });
        }
        list.sort_by(|a, b| a.song_id.cmp(&b.song_id));
        list
    }

    /// Return the active or retry-waiting progress of `song_id`.
    pub fn progress_of(&self, song_id: &str) -> Option<FileProgress> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(job_id) = inner.job_by_song.get(song_id)
            && let Some(job) = inner.jobs.get(job_id)
        {
            return Some(FileProgress {
                song_id: job.song_id.clone(),
                state: job.state,
                bytes_done: job.received,
                bytes_total: job.total,
                total_is_estimate: job.total_is_estimate,
                attempt: job.attempt,
                error: job.last_error,
                retry_at: 0,
            });
        }
        inner.waiting.get(song_id).map(|w| FileProgress {
            song_id: song_id.to_owned(),
            state: TransferState::WaitingForRetry,
            bytes_done: 0,
            bytes_total: 0,
            total_is_estimate: false,
            attempt: w.attempt + 1,
            error: w.error,
            retry_at: w.retry_at,
        })
    }

    /// Return current summary counts and active byte totals.
    pub fn overview(&self) -> Overview {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let active_bytes_done = inner.jobs.values().map(|j| j.received).sum();
        Overview {
            queued: inner.counts.queued,
            downloading: inner.counts.downloading,
            ready: inner.counts.ready,
            failed: inner.counts.failed,
            waiting_for_retry: inner.waiting.len() as i32,
            ready_bytes: inner.counts.ready_bytes,
            pending_bytes: inner.counts.pending_bytes,
            active_bytes_done,
        }
    }

    /// Return `true` when running and no files, covers, lyrics, or DB tasks remain.
    pub fn is_idle(&self) -> bool {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.started
            && Self::stop_reason_locked(&inner) == StopReason::None
            && inner.jobs.is_empty()
            && inner.waiting.is_empty()
            && !inner.loading
            && inner.queue_empty
            && !inner.sweeping
            && !inner.sweep_wanted
            && !inner.garbage_busy
            && !inner.overview_queued
            && !inner.pump_queued
            && !inner.cover_busy
            && inner.cover_queue.is_empty()
            && (inner.covers_checked || inner.client.is_none())
            && !inner.lyrics_busy
            && inner.lyrics_queue.is_empty()
            && (inner.lyrics_checked || inner.lyrics.is_none())
    }

    fn database(
        self: &Arc<Self>,
        work: impl FnOnce(&OfflineStore<'_>, &flutterplay_store::LibraryStore) + Send + 'static,
    ) {
        let library = self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .library
            .clone();
        if let Some(library) = library {
            drop(library.run(move |lib| {
                let store = OfflineStore::new(lib);
                work(&store, lib);
            }));
        }
    }

    fn database_then<R: Send + 'static>(
        self: &Arc<Self>,
        work: impl FnOnce(&OfflineStore<'_>, &flutterplay_store::LibraryStore) -> R + Send + 'static,
        done: impl FnOnce(R) + Send + 'static,
    ) {
        let (library, generation) = {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            (inner.library.clone(), inner.library_generation)
        };
        let Some(library) = library else {
            return;
        };
        let rx = library.run(move |lib| {
            let store = OfflineStore::new(lib);
            work(&store, lib)
        });
        let weak = Arc::downgrade(self);
        self.runtime.spawn(Box::pin(async move {
            let Some(result) = rx.await else {
                return;
            };
            let Some(dl) = weak.upgrade() else {
                return;
            };
            let current_gen = dl
                .inner
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .library_generation;
            if current_gen == generation {
                done(result);
            }
        }));
    }

    fn schedule_pump(self: &Arc<Self>) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.pump_queued {
                return;
            }
            inner.pump_queued = true;
        }
        let weak = Arc::downgrade(self);
        self.runtime.spawn(Box::pin(async move {
            if let Some(dl) = weak.upgrade() {
                {
                    let mut inner = dl.inner.lock().unwrap_or_else(|e| e.into_inner());
                    inner.pump_queued = false;
                }
                dl.pump();
            }
        }));
    }

    fn pump(self: &Arc<Self>) {
        let (should_sweep, should_load_queue) = {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if !inner.started {
                return;
            }
            let should_sweep = inner.sweep_wanted
                && inner.storage.is_valid()
                && !inner.storage.root().is_empty()
                && !inner.moving;
            let running = Self::stop_reason_locked(&inner) == StopReason::None;
            let should_load = running
                && !inner.sweeping
                && !should_sweep
                && !inner.queue_empty
                && !inner.loading
                && (inner.jobs.len() as i32) < inner.parallel;
            (should_sweep, should_load)
        };
        if should_sweep {
            self.sweep();
        }
        let running = self.is_running();
        let sweeping = self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .sweeping;
        if running && !sweeping {
            if should_load_queue {
                self.load_queue();
            }
            self.pump_covers();
            self.pump_lyrics();
        }
        self.check_idle();
    }

    fn check_idle(&self) {
        let idle_now = self.is_idle();
        let emit_idle = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if !idle_now {
                inner.idle_reported = false;
                false
            } else if !inner.idle_reported {
                inner.idle_reported = true;
                true
            } else {
                false
            }
        };
        if emit_idle {
            self.emit(OfflineDownloaderEvent::Idle);
        }
    }

    fn load_queue(self: &Arc<Self>) {
        let limit = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.loading {
                return;
            }
            inner.loading = true;
            let room = inner.parallel - (inner.jobs.len() as i32);
            (inner.jobs.len() as i32) + (inner.waiting.len() as i32) + room
        };
        let weak = Arc::downgrade(self);
        self.database_then(
            move |store, _| store.files_to_download(limit).unwrap_or_default(),
            move |files| {
                let Some(dl) = weak.upgrade() else {
                    return;
                };
                let to_start: Vec<OfflineFile> = {
                    let mut inner = dl.inner.lock().unwrap_or_else(|e| e.into_inner());
                    inner.loading = false;
                    if !dl.is_running_locked(&inner) || inner.sweeping {
                        return;
                    }
                    let mut chosen = Vec::new();
                    let active = inner.jobs.len() as i32;
                    for file in files {
                        if active + (chosen.len() as i32) >= inner.parallel {
                            break;
                        }
                        if inner.job_by_song.contains_key(&file.song_id)
                            || inner.waiting.contains_key(&file.song_id)
                            || inner.cancelling.contains(&file.song_id)
                        {
                            continue;
                        }
                        chosen.push(file);
                    }
                    if chosen.is_empty() {
                        inner.queue_empty = active < inner.parallel;
                    }
                    chosen
                };
                for file in to_start {
                    dl.start_job(file);
                }
                dl.schedule_pump();
            },
        );
    }

    fn is_running_locked(&self, inner: &Inner) -> bool {
        inner.started && Self::stop_reason_locked(inner) == StopReason::None
    }

    fn start_job(self: &Arc<Self>, file: OfflineFile) {
        let (job_id, song_id) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.job_by_song.contains_key(&file.song_id) {
                return;
            }
            inner.next_job += 1;
            let id = inner.next_job;
            let attempt = inner.attempts.get(&file.song_id).copied().unwrap_or(0) + 1;
            let job = Job {
                id,
                song_id: file.song_id.clone(),
                song: Song::default(),
                quality: inner.quality.clone(),
                attempt,
                validator: file.part_validator,
                final_file: String::new(),
                final_relative: String::new(),
                part_file: String::new(),
                state: TransferState::Starting,
                resuming: false,
                received: 0,
                total: 0,
                total_is_estimate: false,
                content_type: String::new(),
                last_signal: 0,
                last_saved: 0,
                last_error: OfflineError::none(),
            };
            inner.jobs.insert(id, job);
            inner.job_by_song.insert(file.song_id.clone(), id);
            (id, file.song_id)
        };
        self.emit(OfflineDownloaderEvent::FileStateChanged(song_id.clone()));

        let sid = song_id.clone();
        let weak = Arc::downgrade(self);
        self.database_then(
            move |store, library| {
                let songs = library
                    .songs_by_ids(std::slice::from_ref(&sid))
                    .unwrap_or_default();
                let Some(song) = songs.into_iter().next() else {
                    let err = OfflineError::with_code(OfflineErrorCode::NotInLibrary);
                    let _ = store.mark_failed(&sid, err);
                    return Err(err);
                };
                if store.mark_downloading(&sid).is_err() {
                    return Err(OfflineError::with_code(OfflineErrorCode::Database));
                }
                Ok(song)
            },
            move |prepared| {
                if let Some(dl) = weak.upgrade() {
                    dl.on_prepared(job_id, prepared);
                }
            },
        );
    }

    fn on_prepared(self: &Arc<Self>, job_id: u64, prepared: Result<Song, OfflineError>) {
        let prep = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if !inner.jobs.contains_key(&job_id) {
                return;
            }
            match prepared {
                Err(err) => Err(err),
                Ok(song) => {
                    let storage = inner.storage.clone();
                    let job = inner.jobs.get_mut(&job_id).expect("checked");
                    let suffix = if job.quality.is_original() {
                        song.suffix.clone()
                    } else {
                        job.quality.format().to_owned()
                    };
                    job.song = song;
                    job.final_relative = OfflineStorage::relative_song_path(&job.song_id, &suffix);
                    job.final_file = storage.absolute_path(&job.final_relative);
                    job.part_file = OfflineStorage::part_path(&job.final_file);
                    job.total = estimated_bytes(&job.song, &job.quality);
                    job.total_is_estimate = !job.quality.is_original();
                    let keep = job.quality.is_original() && !job.validator.is_empty();
                    Ok((job.part_file.clone(), keep))
                }
            }
        };
        match prep {
            Err(err) => {
                let song_id = {
                    let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(job) = inner.jobs.get_mut(&job_id) {
                        job.last_error = err;
                        job.song_id.clone()
                    } else {
                        return;
                    }
                };
                self.job_ended(job_id);
                self.emit(OfflineDownloaderEvent::FileStateChanged(song_id));
                self.schedule_overview();
            }
            Ok((part, keep)) => {
                let weak = Arc::downgrade(self);
                let runtime = Arc::clone(&self.runtime);
                self.runtime.spawn(Box::pin(async move {
                    let (tx, rx) = crate::runtime::oneshot();
                    runtime.spawn_blocking(Box::new(move || {
                        if let Some(parent) = Path::new(&part).parent() {
                            let _ = fs::create_dir_all(parent);
                        }
                        let size = if !keep {
                            let _ = fs::remove_file(&part);
                            0
                        } else {
                            fs::metadata(&part)
                                .ok()
                                .filter(|m| m.is_file())
                                .map(|m| m.len() as i64)
                                .unwrap_or(0)
                        };
                        tx.send(size);
                    }));
                    let Some(part_bytes) = rx.await else {
                        return;
                    };
                    if let Some(dl) = weak.upgrade() {
                        dl.on_file_prepared(job_id, part_bytes);
                    }
                }));
            }
        }
    }

    fn on_file_prepared(self: &Arc<Self>, job_id: u64, part_bytes: i64) {
        let req_or_err = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(client) = inner.client.clone() else {
                return;
            };
            let storage_root = inner.storage.root().to_owned();
            let free_fn = Arc::clone(&inner.free_bytes);
            let Some(job) = inner.jobs.get_mut(&job_id) else {
                return;
            };
            job.resuming = part_bytes > 0;
            let est = estimated_bytes(&job.song, &job.quality);
            let needed = (est - part_bytes).max(0);
            let free = free_fn(&storage_root);
            if free >= 0 && free < needed + Self::FREE_SPACE_MARGIN {
                Err(())
            } else {
                let url = match client.stream_url(
                    &job.song_id,
                    job.quality.bit_rate_kbps(),
                    0,
                    job.quality.format(),
                ) {
                    Ok(u) => u.to_string(),
                    Err(_) => String::new(),
                };
                let mut headers = Vec::new();
                if job.resuming {
                    headers.push(("Range".to_owned(), format!("bytes={part_bytes}-")));
                    headers.push(("If-Range".to_owned(), job.validator.clone()));
                }
                Ok(DownloadRequest {
                    id: job.id,
                    url,
                    destination: job.final_file.clone(),
                    headers,
                    resume: job.quality.is_original(),
                    expected_bytes: (job.quality.is_original() && job.song.size > 0)
                        .then_some(job.song.size as u64),
                })
            }
        };
        match req_or_err {
            Err(()) => {
                self.storage_failure(
                    StopReason::DiskFull,
                    "The disk has not enough free space for the next file.",
                );
            }
            Ok(req) => {
                self.downloader.enqueue(req);
            }
        }
    }

    fn on_download_event(self: &Arc<Self>, event: DownloadEvent) {
        match event {
            DownloadEvent::Progress(progress) => {
                let save_info = {
                    let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                    let now = (inner.clock)();
                    let Some(job) = inner.jobs.get_mut(&progress.id) else {
                        return;
                    };
                    job.received = progress.received_bytes as i64;
                    if let Some(total) = progress.total_bytes {
                        job.total = total as i64;
                        if job.quality.is_original() {
                            job.total_is_estimate = false;
                        }
                    }
                    let emit_progress = now - job.last_signal >= PROGRESS_SIGNAL_MS;
                    if emit_progress {
                        job.last_signal = now;
                    }
                    let save_db = now - job.last_saved >= PROGRESS_SAVE_MS;
                    if save_db {
                        job.last_saved = now;
                    }
                    (
                        emit_progress.then(|| job.song_id.clone()),
                        save_db.then(|| (job.song_id.clone(), job.received)),
                    )
                };
                if let Some(song_id) = save_info.0 {
                    self.emit(OfflineDownloaderEvent::ProgressChanged(song_id));
                }
                if let Some((song_id, done)) = save_info.1 {
                    self.database(move |store, _| {
                        let _ = store.set_progress(&song_id, done);
                    });
                }
            }
            DownloadEvent::Finished { id, outcome } => {
                self.on_download_finished(id, outcome);
            }
        }
    }

    fn on_download_finished(self: &Arc<Self>, job_id: u64, outcome: DownloadOutcome) {
        let snapshot = {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(job) = inner.jobs.get(&job_id) else {
                return;
            };
            (
                job.song_id.clone(),
                job.song.clone(),
                job.quality.clone(),
                job.validator.clone(),
                job.final_relative.clone(),
                job.content_type.clone(),
                job.resuming,
            )
        };
        let (song_id, song, quality, validator, final_relative, content_type, resuming) = snapshot;
        match outcome {
            DownloadOutcome::Completed { bytes } => {
                {
                    let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(job) = inner.jobs.get_mut(&job_id) {
                        job.state = TransferState::Finishing;
                        job.received = bytes as i64;
                        job.total = bytes as i64;
                        job.total_is_estimate = false;
                    }
                }
                self.emit(OfflineDownloaderEvent::ProgressChanged(song_id.clone()));
                self.emit(OfflineDownloaderEvent::FileStateChanged(song_id.clone()));

                let finished = FinishedFile {
                    song_id: song_id.clone(),
                    path: final_relative,
                    size: bytes as i64,
                    suffix: if quality.is_original() {
                        song.suffix.clone()
                    } else {
                        quality.format().to_owned()
                    },
                    content_type,
                    quality: quality.key(),
                    server: crate::offline_store::ServerFileInfo {
                        size: song.size,
                        suffix: song.suffix,
                        marker: song.updated_at,
                    },
                };
                let weak = Arc::downgrade(self);
                self.database_then(
                    move |store, _| {
                        let replaced = store.record_finished(&finished);
                        let needed = store.is_needed(&finished.song_id).unwrap_or(true);
                        (replaced, needed)
                    },
                    move |(replaced_res, needed)| {
                        let Some(dl) = weak.upgrade() else {
                            return;
                        };
                        let still_active = dl
                            .inner
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .jobs
                            .contains_key(&job_id);
                        if !still_active {
                            return;
                        }
                        let Ok(replaced) = replaced_res else {
                            dl.fail(
                                job_id,
                                OfflineError::with_code(OfflineErrorCode::Database),
                                true,
                            );
                            return;
                        };
                        if !replaced.is_empty() {
                            let storage = dl.storage();
                            let abs = storage.absolute_path(&replaced);
                            if !abs.is_empty() {
                                dl.runtime.spawn_blocking(Box::new(move || {
                                    let _ = storage.remove_file(&abs);
                                }));
                            }
                        }
                        {
                            let mut inner = dl.inner.lock().unwrap_or_else(|e| e.into_inner());
                            inner.attempts.remove(&song_id);
                        }
                        dl.job_ended(job_id);
                        dl.emit(OfflineDownloaderEvent::FileStateChanged(song_id));
                        dl.emit(OfflineDownloaderEvent::PlayableFilesChanged);
                        dl.schedule_overview();
                        if !needed {
                            dl.collect_garbage();
                        }
                    },
                );
            }
            DownloadOutcome::Failed { error, .. } => {
                if error == "restart-from-zero" || (resuming && error == "http-error:416") {
                    self.restart_from_zero(job_id);
                    return;
                }
                let offline_error = OfflineError::from_key(&error);
                if offline_error.code() == OfflineErrorCode::DiskFull {
                    self.storage_failure(
                        StopReason::DiskFull,
                        "The disk has no more space for the download.",
                    );
                    return;
                }
                if offline_error.code() == OfflineErrorCode::WriteError {
                    self.storage_failure(
                        StopReason::WriteError,
                        "The download file cannot be written.",
                    );
                    return;
                }
                let is_http_400_plus = offline_error.code() == OfflineErrorCode::HttpError
                    && offline_error.status() >= 400;
                let resumable = quality.is_original() && !validator.is_empty() && !is_http_400_plus;
                self.fail(job_id, offline_error, !resumable);
            }
            DownloadOutcome::Cancelled => {
                self.job_ended(job_id);
            }
        }
    }

    fn fail(self: &Arc<Self>, job_id: u64, error: OfflineError, remove_part: bool) {
        let (song_id, attempt, part_file, storage) = {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(job) = inner.jobs.get(&job_id) else {
                return;
            };
            (
                job.song_id.clone(),
                job.attempt,
                job.part_file.clone(),
                inner.storage.clone(),
            )
        };
        self.job_ended(job_id);
        if remove_part && !part_file.is_empty() {
            self.runtime.spawn_blocking(Box::new(move || {
                let _ = storage.remove_file(&part_file);
            }));
        }
        if attempt < Self::MAX_ATTEMPTS {
            let timer_to_start = {
                let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                let idx = (attempt - 1) as usize;
                let delay = inner
                    .retry_delays
                    .get(idx)
                    .copied()
                    .unwrap_or_else(|| inner.retry_delays.last().copied().unwrap_or(0))
                    as i64;
                let now = (inner.clock)();
                inner.attempts.insert(song_id.clone(), attempt);
                inner.waiting.insert(
                    song_id.clone(),
                    Waiting {
                        attempt,
                        retry_at: now + delay,
                        error,
                    },
                );
                if !inner.retry_timer_active {
                    inner.retry_timer_active = true;
                    inner.retry_timer_generation += 1;
                    Some((inner.retry_timer_generation, delay.clamp(50, 1000) as u64))
                } else {
                    None
                }
            };
            if let Some((timer_gen, sleep_ms)) = timer_to_start {
                self.spawn_retry_timer(timer_gen, sleep_ms);
            }
            let sid = song_id.clone();
            let weak = Arc::downgrade(self);
            self.database_then(
                move |store, _| store.requeue(&sid).is_ok(),
                move |_| {
                    if let Some(dl) = weak.upgrade() {
                        dl.emit(OfflineDownloaderEvent::FileStateChanged(song_id));
                        dl.schedule_overview();
                    }
                },
            );
            return;
        }
        {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.attempts.remove(&song_id);
        }
        let sid = song_id.clone();
        let weak = Arc::downgrade(self);
        self.database_then(
            move |store, _| store.mark_failed(&sid, error).is_ok(),
            move |_| {
                if let Some(dl) = weak.upgrade() {
                    dl.emit(OfflineDownloaderEvent::FileStateChanged(song_id));
                    dl.schedule_overview();
                }
            },
        );
    }

    fn restart_from_zero(self: &Arc<Self>, job_id: u64) {
        let song_id = {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(job) = inner.jobs.get(&job_id) else {
                return;
            };
            job.song_id.clone()
        };
        self.job_ended(job_id);
        let file = OfflineFile {
            song_id,
            ..OfflineFile::default()
        };
        self.start_job(file);
    }

    fn job_ended(self: &Arc<Self>, job_id: u64) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(job) = inner.jobs.remove(&job_id)
                && inner.job_by_song.get(&job.song_id) == Some(&job_id)
            {
                inner.job_by_song.remove(&job.song_id);
            }
            inner.queue_empty = false;
        }
        self.schedule_pump();
    }

    fn abort_job(self: &Arc<Self>, job_id: u64, remove_part: bool) {
        let (part_file, storage) = {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(job) = inner.jobs.get(&job_id) else {
                return;
            };
            (job.part_file.clone(), inner.storage.clone())
        };
        self.job_ended(job_id);
        self.downloader.cancel(job_id);
        if remove_part && !part_file.is_empty() {
            self.runtime.spawn_blocking(Box::new(move || {
                let _ = storage.remove_file(&part_file);
            }));
        }
    }

    fn abort_all(self: &Arc<Self>) {
        let job_list: Vec<(u64, String)> = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.cover_generation += 1;
            inner.cover_busy = false;
            inner
                .jobs
                .values()
                .map(|j| (j.id, j.song_id.clone()))
                .collect()
        };
        let empty = job_list.is_empty();
        for (job_id, song_id) in job_list {
            self.abort_job(job_id, false);
            let sid = song_id.clone();
            let weak = Arc::downgrade(self);
            self.database_then(
                move |store, _| store.requeue(&sid).is_ok(),
                move |_| {
                    if let Some(dl) = weak.upgrade() {
                        dl.emit(OfflineDownloaderEvent::FileStateChanged(song_id));
                    }
                },
            );
        }
        if !empty {
            self.schedule_overview();
        }
    }

    fn storage_failure(self: &Arc<Self>, reason: StopReason, message: &str) {
        let is_new = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let is_new = inner.problem == StopReason::None;
            if is_new || reason == StopReason::DiskFull {
                inner.problem = reason;
            }
            is_new
        };
        self.update_running();
        if is_new {
            self.emit(OfflineDownloaderEvent::StorageProblem {
                reason,
                message: message.to_owned(),
            });
        }
    }

    fn spawn_retry_timer(self: &Arc<Self>, timer_gen: u64, sleep_ms: u64) {
        let weak = Arc::downgrade(self);
        let runtime = Arc::clone(&self.runtime);
        self.runtime.spawn(Box::pin(async move {
            loop {
                runtime.sleep(Duration::from_millis(sleep_ms.max(1))).await;
                let Some(dl) = weak.upgrade() else {
                    break;
                };
                let active = {
                    let inner = dl.inner.lock().unwrap_or_else(|e| e.into_inner());
                    inner.retry_timer_generation == timer_gen && inner.retry_timer_active
                };
                if !active {
                    break;
                }
                dl.process_retries();
                let still_active = {
                    let inner = dl.inner.lock().unwrap_or_else(|e| e.into_inner());
                    inner.retry_timer_generation == timer_gen && inner.retry_timer_active
                };
                if !still_active {
                    break;
                }
            }
        }));
    }

    /// Check retry-waiting files against the current clock and reschedule due items.
    pub fn process_retries(self: &Arc<Self>) {
        let due_ids: Vec<String> = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let now = (inner.clock)();
            let due: Vec<String> = inner
                .waiting
                .iter()
                .filter(|(_, w)| w.retry_at <= now)
                .map(|(k, _)| k.clone())
                .collect();
            for id in &due {
                inner.waiting.remove(id);
            }
            if inner.waiting.is_empty() {
                inner.retry_timer_active = false;
                inner.retry_timer_generation += 1;
            }
            if !due.is_empty() {
                inner.queue_empty = false;
            }
            due
        };
        let had_due = !due_ids.is_empty();
        for id in due_ids {
            self.emit(OfflineDownloaderEvent::FileStateChanged(id));
        }
        if had_due {
            self.schedule_pump();
        }
    }

    fn schedule_overview(self: &Arc<Self>) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.overview_queued {
                inner.overview_dirty = true;
                return;
            }
            inner.overview_queued = true;
            inner.overview_dirty = false;
        }
        let weak = Arc::downgrade(self);
        self.database_then(
            |store, _| store.file_counts().unwrap_or_default(),
            move |counts| {
                let Some(dl) = weak.upgrade() else {
                    return;
                };
                let dirty = {
                    let mut inner = dl.inner.lock().unwrap_or_else(|e| e.into_inner());
                    inner.overview_queued = false;
                    inner.counts = counts;
                    inner.overview_dirty
                };
                dl.emit(OfflineDownloaderEvent::OverviewChanged);
                if dirty {
                    dl.schedule_overview();
                } else {
                    dl.schedule_pump();
                }
            },
        );
    }

    /// Delete records and files for unneeded songs, then schedule a stray-file sweep.
    pub fn collect_garbage(self: &Arc<Self>) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.garbage_busy {
                inner.sweep_wanted = true;
                return;
            }
            inner.garbage_busy = true;
        }
        let weak = Arc::downgrade(self);
        self.database_then(
            |store, _| {
                let mut removed = Vec::new();
                for file in store.files_to_remove().unwrap_or_default() {
                    if store.remove_file(&file.song_id).is_ok() {
                        removed.push(file);
                    }
                }
                removed
            },
            move |removed| {
                let Some(dl) = weak.upgrade() else {
                    return;
                };
                let removed_any = !removed.is_empty();
                let mut abort_ids = Vec::new();
                let mut paths = Vec::new();
                let storage = {
                    let mut inner = dl.inner.lock().unwrap_or_else(|e| e.into_inner());
                    let storage = inner.storage.clone();
                    for file in removed {
                        if let Some(id) = inner.job_by_song.get(&file.song_id).copied() {
                            abort_ids.push(id);
                        }
                        inner.waiting.remove(&file.song_id);
                        inner.attempts.remove(&file.song_id);
                        if !file.path.is_empty() && storage.is_valid() && !storage.root().is_empty()
                        {
                            let abs = storage.absolute_path(&file.path);
                            if !abs.is_empty() {
                                paths.push(abs);
                            }
                        }
                    }
                    storage
                };
                for id in abort_ids {
                    dl.abort_job(id, true);
                }
                let weak_done = Arc::downgrade(&dl);
                let runtime = Arc::clone(&dl.runtime);
                dl.runtime.spawn(Box::pin(async move {
                    let (tx, rx) = crate::runtime::oneshot();
                    runtime.spawn_blocking(Box::new(move || {
                        for path in paths {
                            let _ = storage.remove_file(&path);
                        }
                        tx.send(());
                    }));
                    let _ = rx.await;
                    let Some(dl) = weak_done.upgrade() else {
                        return;
                    };
                    {
                        let mut inner = dl.inner.lock().unwrap_or_else(|e| e.into_inner());
                        inner.garbage_busy = false;
                        inner.sweep_wanted = true;
                    }
                    if removed_any {
                        dl.emit(OfflineDownloaderEvent::PlayableFilesChanged);
                    }
                    dl.schedule_overview();
                    dl.schedule_pump();
                }));
            },
        );
    }

    fn sweep(self: &Arc<Self>) {
        let (storage, quality) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.sweeping || inner.garbage_busy || !inner.jobs.is_empty() || inner.cover_busy {
                return;
            }
            inner.sweep_wanted = false;
            inner.sweeping = true;
            (inner.storage.clone(), inner.quality.clone())
        };
        let weak = Arc::downgrade(self);
        self.database_then(
            move |store, library| {
                let mut known = store.known_paths().unwrap_or_default();
                for id in store.needed_cover_art_ids().unwrap_or_default() {
                    known.insert(OfflineStorage::relative_cover_path(&id));
                }
                let queued = store.files_to_download(1_000_000).unwrap_or_default();
                let ids: Vec<String> = queued.into_iter().map(|f| f.song_id).collect();
                let mut keep_parts = HashSet::new();
                for song in library.songs_by_ids(&ids).unwrap_or_default() {
                    keep_parts.insert(OfflineStorage::part_path(
                        &OfflineStorage::relative_song_path(&song.id, &song.suffix),
                    ));
                    if !quality.is_original() {
                        keep_parts.insert(OfflineStorage::part_path(
                            &OfflineStorage::relative_song_path(&song.id, quality.format()),
                        ));
                    }
                }
                (known, keep_parts)
            },
            move |(known, keep_parts)| {
                let Some(dl) = weak.upgrade() else {
                    return;
                };
                let weak_done = Arc::downgrade(&dl);
                let runtime = Arc::clone(&dl.runtime);
                dl.runtime.spawn(Box::pin(async move {
                    let (tx, rx) = crate::runtime::oneshot();
                    runtime.spawn_blocking(Box::new(move || {
                        for rel in storage.orphan_files(&known) {
                            let abs = storage.absolute_path(&rel);
                            if !abs.is_empty() {
                                let _ = storage.remove_file(&abs);
                            }
                        }
                        for part in storage.part_files() {
                            if !keep_parts.contains(&part)
                                && let Some(base) = part.strip_suffix(".part")
                            {
                                let abs = storage.absolute_path(base);
                                if !abs.is_empty() {
                                    let _ = storage.remove_file(&format!("{abs}.part"));
                                }
                            }
                        }
                        tx.send(());
                    }));
                    let _ = rx.await;
                    if let Some(dl) = weak_done.upgrade() {
                        {
                            let mut inner = dl.inner.lock().unwrap_or_else(|e| e.into_inner());
                            inner.sweeping = false;
                        }
                        dl.schedule_pump();
                    }
                }));
            },
        );
    }

    /// Write a cover to the storage root that is current at the time of the write.
    /// The lock stays held during the write. So [`Self::set_moving`] waits until the write ends.
    /// No cover is written while the storage moves.
    fn write_cover_now(&self, cover_art_id: &str, data: &[u8]) -> bool {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if inner.moving || !inner.storage.is_valid() {
            return false;
        }
        let file = inner
            .storage
            .absolute_path(&OfflineStorage::relative_cover_path(cover_art_id));
        !file.is_empty() && inner.storage.write_file(&file, data).is_ok()
    }

    fn pump_covers(self: &Arc<Self>) {
        let (check_missing, next_cover, storage, client, cover_gen) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.cover_busy {
                return;
            }
            let Some(client) = inner.client.clone() else {
                return;
            };
            if !inner.covers_checked {
                inner.cover_busy = true;
                (
                    true,
                    None,
                    inner.storage.clone(),
                    client,
                    inner.cover_generation,
                )
            } else if !inner.cover_queue.is_empty() {
                let id = inner.cover_queue.remove(0);
                inner.cover_busy = true;
                (
                    false,
                    Some(id),
                    inner.storage.clone(),
                    client,
                    inner.cover_generation,
                )
            } else {
                return;
            }
        };

        if check_missing {
            let weak = Arc::downgrade(self);
            self.database_then(
                |store, _| store.needed_cover_art_ids().unwrap_or_default(),
                move |ids| {
                    let Some(dl) = weak.upgrade() else {
                        return;
                    };
                    let weak_done = Arc::downgrade(&dl);
                    let runtime = Arc::clone(&dl.runtime);
                    dl.runtime.spawn(Box::pin(async move {
                        let (tx, rx) = crate::runtime::oneshot();
                        runtime.spawn_blocking(Box::new(move || {
                            let missing: Vec<String> = ids
                                .into_iter()
                                .filter(|id| {
                                    let abs = storage
                                        .absolute_path(&OfflineStorage::relative_cover_path(id));
                                    abs.is_empty() || !Path::new(&abs).exists()
                                })
                                .collect();
                            tx.send(missing);
                        }));
                        let Some(missing) = rx.await else {
                            return;
                        };
                        if let Some(dl) = weak_done.upgrade() {
                            {
                                let mut inner = dl.inner.lock().unwrap_or_else(|e| e.into_inner());
                                if inner.cover_generation != cover_gen {
                                    return;
                                }
                                inner.cover_queue = missing;
                                inner.covers_checked = true;
                                inner.cover_busy = false;
                            }
                            dl.schedule_pump();
                        }
                    }));
                },
            );
            return;
        }

        if let Some(cover_art_id) = next_cover {
            let Ok(url) = client.cover_art_url(&cover_art_id, COVER_SIZE) else {
                {
                    let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
                    if inner.cover_generation == cover_gen {
                        inner.cover_busy = false;
                    }
                }
                self.schedule_pump();
                return;
            };
            let fut = self
                .transport
                .fetch(HttpRequest::get(url, None), Gate::Respect);
            let weak = Arc::downgrade(self);
            self.runtime.spawn(Box::pin(async move {
                let res = fut.await;
                let Some(dl) = weak.upgrade() else {
                    return;
                };
                let data = match res {
                    Ok(resp)
                        if resp.status == 200
                            && resp.header("content-type").is_some_and(|ct| {
                                ct.to_ascii_lowercase().starts_with("image/")
                            })
                            && resp.body.len() <= MAX_COVER_BYTES =>
                    {
                        resp.body
                    }
                    _ => Vec::new(),
                };
                let valid_target = {
                    let inner = dl.inner.lock().unwrap_or_else(|e| e.into_inner());
                    inner.cover_generation == cover_gen && !data.is_empty()
                };
                if !valid_target {
                    {
                        let mut inner = dl.inner.lock().unwrap_or_else(|e| e.into_inner());
                        if inner.cover_generation == cover_gen {
                            inner.cover_busy = false;
                        }
                    }
                    dl.schedule_pump();
                    return;
                }
                let (tx, rx) = crate::runtime::oneshot();
                let owner = Arc::clone(&dl);
                dl.runtime.spawn_blocking(Box::new(move || {
                    tx.send(owner.write_cover_now(&cover_art_id, &data));
                }));
                let written = rx.await.unwrap_or(false);
                {
                    let mut inner = dl.inner.lock().unwrap_or_else(|e| e.into_inner());
                    if inner.cover_generation == cover_gen {
                        inner.cover_busy = false;
                    }
                }
                if written {
                    dl.emit(OfflineDownloaderEvent::AuxiliaryFilesChanged);
                }
                dl.schedule_pump();
            }));
        }
    }

    fn pump_lyrics(self: &Arc<Self>) {
        let (fetcher, next_song, skipped) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.lyrics_busy {
                return;
            }
            let Some(fetcher) = inner.lyrics.clone() else {
                return;
            };
            if !inner.lyrics_queue.is_empty() {
                let song = inner.lyrics_queue.remove(0);
                inner.lyrics_busy = true;
                (fetcher, Some(song), HashSet::new())
            } else if !inner.lyrics_checked {
                inner.lyrics_busy = true;
                (fetcher, None, inner.lyrics_skipped.clone())
            } else {
                return;
            }
        };

        if let Some(song) = next_song {
            let req = LyricsRequest {
                song_id: song.id.clone(),
                artist: song.artist_name.clone(),
                title: song.title.clone(),
                album: song.album_name.clone(),
                duration_ms: song.duration_ms,
            };
            let fut = fetcher.fetch(req);
            let weak = Arc::downgrade(self);
            self.runtime.spawn(Box::pin(async move {
                let outcome = fut.await;
                let Some(dl) = weak.upgrade() else {
                    return;
                };
                let (stored, source) = match outcome {
                    LyricsFetchOutcome::Failed => {
                        {
                            let mut inner = dl.inner.lock().unwrap_or_else(|e| e.into_inner());
                            inner.lyrics_skipped.insert(song.id);
                            inner.lyrics_busy = false;
                        }
                        dl.schedule_pump();
                        return;
                    }
                    LyricsFetchOutcome::NotFound => (None, String::new()),
                    LyricsFetchOutcome::Found { lyrics, source } => (Some(lyrics), source),
                };
                let sid = song.id;
                let weak_done = Arc::downgrade(&dl);
                dl.database_then(
                    move |store, _| store.set_lyrics(&sid, stored.as_ref(), &source).is_ok(),
                    move |_| {
                        if let Some(dl) = weak_done.upgrade() {
                            {
                                let mut inner = dl.inner.lock().unwrap_or_else(|e| e.into_inner());
                                inner.lyrics_busy = false;
                            }
                            dl.emit(OfflineDownloaderEvent::AuxiliaryFilesChanged);
                            dl.schedule_pump();
                        }
                    },
                );
            }));
            return;
        }

        let weak = Arc::downgrade(self);
        self.database_then(
            move |store, library| {
                let ids: Vec<String> = store
                    .songs_without_lyrics()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|id| !skipped.contains(id))
                    .take(LYRICS_BATCH)
                    .collect();
                library.songs_by_ids(&ids).unwrap_or_default()
            },
            move |songs| {
                let Some(dl) = weak.upgrade() else {
                    return;
                };
                {
                    let mut inner = dl.inner.lock().unwrap_or_else(|e| e.into_inner());
                    inner.lyrics_checked = songs.len() < LYRICS_BATCH;
                    inner.lyrics_queue = songs;
                    inner.lyrics_busy = false;
                }
                dl.schedule_pump();
            },
        );
    }
}

#[cfg(test)]
mod cover_write_tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use flutterplay_api::{ApiTransport, ConfirmedOrigins, ReqwestTransport};
    use tempfile::TempDir;

    use super::OfflineDownloader;
    use crate::offline_storage::OfflineStorage;
    use crate::reqwest_downloader::ReqwestDownloader;
    use crate::runtime::TokioRuntime;

    fn downloader() -> Arc<OfflineDownloader> {
        let handle = tokio::runtime::Handle::current();
        let transport = ApiTransport::new(Arc::new(ReqwestTransport::new(handle.clone()).unwrap()));
        let downloads =
            Arc::new(ReqwestDownloader::new(handle.clone(), ConfirmedOrigins::default()).unwrap());
        OfflineDownloader::new(transport, downloads, Arc::new(TokioRuntime::new(handle)))
    }

    fn cover_file(root: &str) -> PathBuf {
        PathBuf::from(
            OfflineStorage::new(root, "profile")
                .absolute_path(&OfflineStorage::relative_cover_path("al-1")),
        )
    }

    #[tokio::test]
    async fn a_cover_is_written_to_the_storage_root_that_is_current_at_the_write() {
        let dir = TempDir::new().unwrap();
        let old = dir.path().join("old").display().to_string();
        let new = dir.path().join("new").display().to_string();
        let downloader = downloader();
        downloader.set_storage(&old, "profile");
        downloader.set_storage(&new, "profile");

        assert!(downloader.write_cover_now("al-1", b"image"));

        assert_eq!(std::fs::read(cover_file(&new)).unwrap(), b"image");
        assert!(!cover_file(&old).exists());
    }

    #[tokio::test]
    async fn a_cover_is_not_written_while_the_storage_moves() {
        let dir = TempDir::new().unwrap();
        let old = dir.path().join("old").display().to_string();
        let downloader = downloader();
        downloader.set_storage(&old, "profile");
        downloader.set_moving(true);

        assert!(!downloader.write_cover_now("al-1", b"image"));

        assert!(!cover_file(&old).exists());
    }
}
