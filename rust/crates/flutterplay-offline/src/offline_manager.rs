// SPDX-License-Identifier: GPL-3.0-or-later
//! High-level offline cache coordinator: pins, sync, storage moves, and local lyrics/files.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use flutterplay_api::{ApiTransport, SubsonicClient};
use flutterplay_platform::{Downloader, Paths};
use flutterplay_types::{Album, ApiError, ApiResult, Artist, ErrorKind, Playlist, Song};

use crate::offline_downloader::{
    LyricsFetchOutcome, LyricsFetcher, OfflineDownloader, OfflineDownloaderEvent,
};
use crate::offline_error::{PinError, StorageMoveError};
use crate::offline_local_files::OfflineLocalFiles;
use crate::offline_settings::{OfflineSettings, clean_path};
use crate::offline_storage::{MoveProgress, OfflineStorage, RootProblem};
use crate::offline_store::{OfflineFile, OfflinePin, OfflineStore, PinKind, RemoteState};
use crate::runtime::{AsyncRuntime, BoxFuture, LibraryHandle, oneshot};

const NOT_FOUND_CODE: i32 = 70;

/// The pins and the needed songs of one read of the library.
#[derive(Debug, Clone, Default)]
pub struct OfflineSnapshot {
    pub pins: Vec<OfflinePin>,
    /// The state of each needed song, keyed by song id.
    pub songs: std::collections::HashMap<String, crate::offline_store::NeededSong>,
}

/// Outcome of [`OfflineManager::sync`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]

pub enum OfflineSyncOutcome {
    #[default]
    Done,
    Unreachable,
    NotAllowed,
    NoServer,
}

/// Summary of an offline pin sync run.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OfflineSyncReport {
    pub outcome: OfflineSyncOutcome,
    pub error: String,
    pub pins_checked: i32,
    pub pins_failed: i32,
    pub songs_added: i32,
    pub songs_removed: i32,
    pub songs_changed: i32,
    pub songs_missing: i32,
}

/// Events emitted by [`OfflineManager`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OfflineManagerEvent {
    PinFinished {
        kind: PinKind,
        item_id: String,
        error: PinError,
    },
    UnpinFinished {
        kind: PinKind,
        item_id: String,
    },
    StorageNotChosen,
    PinsChanged,
    SyncStarted,
    SyncFinished(OfflineSyncReport),
    SettingsChanged(OfflineSettings),
    StorageMoveProgress(MoveProgress),
    StorageMoveFinished {
        ok: bool,
        cancelled: bool,
        error: StorageMoveError,
    },
    RedownloadQueued(i32),
}

type Listener = Arc<dyn Fn(OfflineManagerEvent) + Send + Sync>;

#[derive(Debug, Clone)]
struct Container {
    kind: PinKind,
    id: String,
    name: String,
    cover_art_id: String,
    songs: Vec<Song>,
    album: Option<Album>,
    playlist: Option<Playlist>,
}

#[derive(Debug, Default)]
struct ApplyResult {
    ok: bool,
    error: String,
    added: i32,
    removed: i32,
    changed: i32,
    missing: i32,
}

struct SyncRun {
    queue: Vec<OfflinePin>,
    report: OfflineSyncReport,
}

struct Inner {
    library: Option<Arc<LibraryHandle>>,
    server_generation: u64,
    client: Option<Arc<SubsonicClient>>,
    profile_id: String,
    songs_with_lyrics: HashSet<String>,
    reloading_files: bool,
    reload_files_again: bool,
    album_row_ids: HashSet<String>,
    album_rows_busy: bool,
    settings: OfflineSettings,
    allowed: bool,
    /// The most bytes that the files of all pins can hold. 0 means no limit.
    limit_bytes: i64,
    pinning: HashSet<String>,
    syncing: bool,
    run: Option<SyncRun>,
    moving: bool,
    move_cancelled: Option<Arc<AtomicBool>>,
    next_listener_id: u64,
    listeners: Vec<(u64, Listener)>,
}

fn is_not_found(error: &ApiError) -> bool {
    error.kind == ErrorKind::Server && error.code == NOT_FOUND_CODE
}

fn changed_on_the_server(file: &OfflineFile, song: &Song) -> bool {
    if file.server.size != song.size || file.server.suffix != song.suffix {
        return true;
    }
    !file.server.marker.is_empty()
        && !song.updated_at.is_empty()
        && file.server.marker != song.updated_at
}

fn is_lost_connection(error: &ApiError) -> bool {
    matches!(
        error.kind,
        ErrorKind::Network
            | ErrorKind::Certificate
            | ErrorKind::NotTls
            | ErrorKind::TlsFailed
            | ErrorKind::NeedsTls
            | ErrorKind::Auth
            | ErrorKind::Http
            | ErrorKind::Offline
    )
}

fn pin_error_of(error: &ApiError) -> PinError {
    if is_lost_connection(error) {
        return PinError::Unreachable;
    }
    if is_not_found(error) {
        return PinError::NotFound;
    }
    if error.kind == ErrorKind::Storage {
        PinError::Database
    } else {
        PinError::ServerError
    }
}

fn describe_error(error: &ApiError) -> String {
    match error.kind {
        ErrorKind::Network => "The server cannot be reached.".to_owned(),
        ErrorKind::Auth => "The server refused the login.".to_owned(),
        ErrorKind::Http => format!("The server answered with the HTTP status {}.", error.code),
        ErrorKind::Server => format!(
            "The server answered with an error (code {}): {}",
            error.code, error.detail
        ),
        ErrorKind::Parse => "The answer of the server is not valid.".to_owned(),
        ErrorKind::Storage => format!("The library cache failed: {}", error.detail),
        _ => "The secure connection to the server failed.".to_owned(),
    }
}

/// Coordinates offline pins, sync, storage directory moves, and download scheduling.
pub struct OfflineManager {
    downloader: Arc<OfflineDownloader>,
    local_files: Arc<OfflineLocalFiles>,
    paths: Arc<dyn Paths>,
    runtime: Arc<dyn AsyncRuntime>,
    inner: Mutex<Inner>,
}

impl OfflineManager {
    /// Create a manager backed by `transport`, `downloader`, `paths`, and `runtime`.
    pub fn new(
        transport: Arc<ApiTransport>,
        downloader: Arc<dyn Downloader>,
        paths: Arc<dyn Paths>,
        runtime: Arc<dyn AsyncRuntime>,
    ) -> Arc<Self> {
        let dl = OfflineDownloader::new(transport, downloader, Arc::clone(&runtime));
        Self::from_downloader(dl, paths, runtime)
    }

    /// Create a manager using an already constructed [`OfflineDownloader`].
    pub fn from_downloader(
        downloader: Arc<OfflineDownloader>,
        paths: Arc<dyn Paths>,
        runtime: Arc<dyn AsyncRuntime>,
    ) -> Arc<Self> {
        let local_files = Arc::new(OfflineLocalFiles::new());
        let manager = Arc::new(Self {
            downloader: Arc::clone(&downloader),
            local_files,
            paths,
            runtime,
            inner: Mutex::new(Inner {
                library: None,
                server_generation: 0,
                client: None,
                profile_id: String::new(),
                songs_with_lyrics: HashSet::new(),
                reloading_files: false,
                reload_files_again: false,
                album_row_ids: HashSet::new(),
                album_rows_busy: false,
                settings: OfflineSettings::default(),
                allowed: true,
                limit_bytes: 0,
                pinning: HashSet::new(),
                syncing: false,
                run: None,
                moving: false,
                move_cancelled: None,
                next_listener_id: 0,
                listeners: Vec::new(),
            }),
        });
        let weak = Arc::downgrade(&manager);
        downloader.add_listener(Arc::new(move |event| {
            let Some(mgr) = weak.upgrade() else {
                return;
            };
            match event {
                OfflineDownloaderEvent::OverviewChanged => {
                    mgr.emit(OfflineManagerEvent::PinsChanged);
                }
                OfflineDownloaderEvent::PlayableFilesChanged
                | OfflineDownloaderEvent::AuxiliaryFilesChanged => {
                    mgr.reload_local_state();
                }
                _ => {}
            }
        }));
        manager
    }

    /// Create a manager. It uses a [`crate::ReqwestDownloader`] with header metadata callbacks.
    #[cfg(feature = "reqwest-downloader")]
    pub fn with_reqwest_downloader(
        transport: Arc<ApiTransport>,
        reqwest_dl: Arc<crate::ReqwestDownloader>,
        paths: Arc<dyn Paths>,
        runtime: Arc<dyn AsyncRuntime>,
    ) -> Arc<Self> {
        let dl_trait: Arc<dyn Downloader> = reqwest_dl.clone();
        let dl = OfflineDownloader::new(transport, dl_trait, Arc::clone(&runtime));
        let weak_dl = Arc::downgrade(&dl);
        reqwest_dl.set_metadata_listener(Some(Arc::new(move |id, meta| {
            if let Some(d) = weak_dl.upgrade() {
                d.on_transfer_metadata(id, meta);
            }
        })));
        Self::from_downloader(dl, paths, runtime)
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

    fn emit(&self, event: OfflineManagerEvent) {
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

    /// Return the underlying [`OfflineDownloader`].
    pub fn downloader(&self) -> &Arc<OfflineDownloader> {
        &self.downloader
    }

    /// Return the in-memory [`OfflineLocalFiles`] index.
    pub fn local_files(&self) -> &Arc<OfflineLocalFiles> {
        &self.local_files
    }

    /// Return current offline settings.
    pub fn settings(&self) -> OfflineSettings {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .settings
            .clone()
    }

    /// Return the effective storage root directory derived from settings and [`Paths`].
    pub fn storage_root(&self) -> String {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.settings.effective_directory_from_paths(&*self.paths)
    }

    /// Return `true` when the user has chosen a storage folder.
    pub fn storage_chosen(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .settings
            .storage_chosen
    }

    /// Return `true` when network activity is allowed.
    pub fn is_allowed(&self) -> bool {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).allowed
    }

    /// Return `true` while a sync is running.
    pub fn is_syncing(&self) -> bool {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).syncing
    }

    /// Return `true` while a storage directory move is running.
    pub fn is_moving_storage(&self) -> bool {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).moving
    }

    /// Switch the active server, library cache, client, lyrics fetcher, and profile id.
    pub fn set_server(
        self: &Arc<Self>,
        library: Option<Arc<LibraryHandle>>,
        client: Option<Arc<SubsonicClient>>,
        lyrics: Option<Arc<dyn LyricsFetcher>>,
        profile_id: &str,
    ) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.server_generation += 1;
        }
        self.downloader.set_client(client.clone());
        self.downloader.set_lyrics_fetcher(lyrics);
        self.downloader.set_library(library.clone());

        let (cancelled_sync, moving) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.songs_with_lyrics.clear();
            inner.library = library;
            inner.client = client;
            inner.profile_id = profile_id.to_owned();
            inner.pinning.clear();
            inner.album_row_ids.clear();
            inner.album_rows_busy = false;
            inner.reloading_files = false;
            inner.reload_files_again = false;
            let cancelled = if inner.run.take().is_some() {
                inner.syncing = false;
                true
            } else {
                false
            };
            (cancelled, inner.moving)
        };

        if cancelled_sync {
            self.emit(OfflineManagerEvent::SyncFinished(OfflineSyncReport {
                outcome: OfflineSyncOutcome::NoServer,
                ..OfflineSyncReport::default()
            }));
        }
        if !moving {
            self.apply_storage();
        }
        self.reload_local_state();
    }

    fn apply_storage(&self) {
        let (root, profile_id) = {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let root = if inner.settings.storage_chosen {
                inner.settings.effective_directory_from_paths(&*self.paths)
            } else {
                String::new()
            };
            (root, inner.profile_id.clone())
        };
        self.downloader.set_storage(&root, &profile_id);
        self.local_files.set_storage(&root, &profile_id);
    }

    /// Apply new offline settings. The call does nothing while a storage move runs.
    pub fn set_settings(self: &Arc<Self>, settings: OfflineSettings) {
        let quality = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.moving {
                return;
            }
            inner.settings = settings;
            inner.settings.quality.clone()
        };
        self.downloader.set_quality(quality);
        self.apply_storage();
        self.downloader.kick();
    }

    /// Set the download limit in bytes. 0 means no limit. A pin that would go over the limit gets `PinError::OverLimit`.
    /// The limit never deletes files. It does not change pins that exist.
    pub fn set_limit_bytes(&self, limit_bytes: i64) {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .limit_bytes = limit_bytes.max(0);
    }

    fn limit_bytes(&self) -> i64 {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .limit_bytes
    }

    /// True when the songs that no pin needs yet, with the files that the pins hold or still need, are more than `limit` bytes.
    /// The check uses the sizes of the original files, so it is cautious for a transcoded quality.
    async fn exceeds_limit(&self, songs: &[Song], limit: i64) -> bool {
        let library = self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .library
            .clone();
        let Some(library) = library else {
            return false;
        };
        let sizes: HashMap<String, i64> = songs
            .iter()
            .map(|song| (song.id.clone(), song.size.max(0)))
            .collect();
        let rx = library.run(move |lib| {
            let store = OfflineStore::new(lib);
            let needed = store.needed_songs().unwrap_or_default();
            let held = store.file_counts().unwrap_or_default();
            let new_bytes: i64 = sizes
                .iter()
                .filter(|(id, _)| !needed.contains_key(*id))
                .map(|(_, size)| *size)
                .sum();
            held.ready_bytes
                .saturating_add(held.pending_bytes)
                .saturating_add(new_bytes)
                > limit
        });
        rx.await.unwrap_or(false)
    }

    /// Start the downloader.
    pub fn start(&self) {
        self.downloader.start();
    }

    /// Allow or disallow network operations for offline mode.
    pub fn set_allowed(self: &Arc<Self>, allowed: bool) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.allowed = allowed;
        }
        self.downloader.set_allowed(allowed);
        if allowed {
            self.pump_album_rows();
        }
    }

    /// Read the index of the local files and the lyrics records from the library again. A read that is in flight runs once more
    /// after it ends.
    pub fn reload_local_state(self: &Arc<Self>) {
        let (library, generation) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(library) = inner.library.clone() else {
                drop(inner);
                self.local_files.set_files(HashMap::new());
                self.inner
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .songs_with_lyrics
                    .clear();
                return;
            };
            if inner.reloading_files {
                inner.reload_files_again = true;
                return;
            }
            inner.reloading_files = true;
            (library, inner.server_generation)
        };

        let rx = library.run(|lib| {
            let store = OfflineStore::new(lib);
            (
                store.playable_paths().unwrap_or_default(),
                store.songs_with_lyrics().unwrap_or_default(),
            )
        });
        let weak = Arc::downgrade(self);
        self.runtime.spawn(Box::pin(async move {
            let Some((paths, with_lyrics)) = rx.await else {
                return;
            };
            let Some(mgr) = weak.upgrade() else {
                return;
            };
            let again = {
                let mut inner = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                if generation != inner.server_generation {
                    return;
                }
                inner.reloading_files = false;
                inner.songs_with_lyrics = with_lyrics;
                let again = inner.reload_files_again;
                inner.reload_files_again = false;
                again
            };
            mgr.local_files.set_files(paths);
            if again {
                mgr.reload_local_state();
            }
        }));
    }

    /// Look up cached offline lyrics for `song_id`.
    /// Return `None` when no offline record exists for `song_id`.
    pub fn look_up_lyrics(&self, song_id: &str) -> BoxFuture<Option<LyricsFetchOutcome>> {
        let (library, has_record) = {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            (
                inner.library.clone(),
                inner.songs_with_lyrics.contains(song_id),
            )
        };
        let Some(library) = library else {
            return Box::pin(async { None });
        };
        if !has_record {
            return Box::pin(async { None });
        }
        let sid = song_id.to_owned();
        let rx = library.run(move |lib| OfflineStore::new(lib).lyrics(&sid).ok().flatten());
        Box::pin(async move {
            let stored = rx.await.flatten()?;
            if !stored.found {
                return Some(LyricsFetchOutcome::NotFound);
            }
            Some(LyricsFetchOutcome::Found {
                lyrics: stored.lyrics,
                source: stored.source,
            })
        })
    }

    /// Mark a missing local song file as lost and queue it for re-download.
    pub fn report_lost_file(self: &Arc<Self>, song_id: &str) {
        self.local_files.remove(song_id);
        let (library, storage, generation) = {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let root = if self.local_files.has_storage() {
                inner.settings.effective_directory_from_paths(&*self.paths)
            } else {
                String::new()
            };
            (
                inner.library.clone(),
                OfflineStorage::new(&root, &inner.profile_id),
                inner.server_generation,
            )
        };
        let Some(library) = library else {
            return;
        };
        if !storage.is_valid() || !Path::new(&storage.profile_directory()).is_dir() {
            return;
        }
        let sid = song_id.to_owned();
        let rx = library.run(move |lib| OfflineStore::new(lib).mark_file_lost(&sid).is_ok());
        let weak = Arc::downgrade(self);
        self.runtime.spawn(Box::pin(async move {
            let _ = rx.await;
            let Some(mgr) = weak.upgrade() else {
                return;
            };
            let current_gen = mgr
                .inner
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .server_generation;
            if current_gen == generation {
                mgr.downloader.kick();
                mgr.emit(OfflineManagerEvent::PinsChanged);
            }
        }));
    }

    fn fetch_container(
        self: &Arc<Self>,
        kind: PinKind,
        item_id: &str,
        done: impl FnOnce(ApiResult<Container>) + Send + 'static,
    ) {
        let (client, generation) = {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            (inner.client.clone(), inner.server_generation)
        };
        let Some(client) = client else {
            return;
        };
        let id = item_id.to_owned();
        let fut: BoxFuture<ApiResult<Container>> = match kind {
            PinKind::Album => Box::pin(async move {
                let detail = client.get_album(&id).await?;
                let mut songs = detail.songs;
                for song in &mut songs {
                    if song.album_id.is_empty() {
                        song.album_id = id.clone();
                    }
                }
                Ok(Container {
                    kind: PinKind::Album,
                    id,
                    name: detail.album.name.clone(),
                    cover_art_id: detail.album.cover_art_id.clone(),
                    songs,
                    album: Some(detail.album),
                    playlist: None,
                })
            }),
            PinKind::Playlist => Box::pin(async move {
                let detail = client.get_playlist(&id).await?;
                Ok(Container {
                    kind: PinKind::Playlist,
                    id,
                    name: detail.playlist.name.clone(),
                    cover_art_id: detail.playlist.cover_art_id.clone(),
                    songs: detail.songs,
                    album: None,
                    playlist: Some(detail.playlist),
                })
            }),
            PinKind::Song => Box::pin(async move {
                let song = client.get_song(&id).await?;
                let cover = song.cover_art_key().to_owned();
                Ok(Container {
                    kind: PinKind::Song,
                    id,
                    name: song.title.clone(),
                    cover_art_id: cover,
                    songs: vec![song],
                    album: None,
                    playlist: None,
                })
            }),
        };
        let weak = Arc::downgrade(self);
        self.runtime.spawn(Box::pin(async move {
            let result = fut.await;
            let Some(mgr) = weak.upgrade() else {
                return;
            };
            let current_gen = mgr
                .inner
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .server_generation;
            if current_gen == generation {
                done(result);
            }
        }));
    }

    fn apply_container(
        self: &Arc<Self>,
        container: Container,
        create: bool,
        keep_missing: Vec<String>,
        done: impl FnOnce(ApplyResult) + Send + 'static,
    ) {
        let library = self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .library
            .clone();
        let Some(library) = library else {
            return;
        };
        let lib_notify = Arc::clone(&library);
        let rx = library.run(move |lib| {
            let mut result = ApplyResult::default();
            let fail = |msg: String| ApplyResult {
                ok: false,
                error: if msg.is_empty() {
                    "The library cache failed.".to_owned()
                } else {
                    msg
                },
                ..ApplyResult::default()
            };

            let ids: Vec<String> = container.songs.iter().map(|s| s.id.clone()).collect();
            let mut existing = HashMap::new();
            for song in lib.songs_by_ids(&ids).unwrap_or_default() {
                existing.insert(song.id.clone(), song);
            }
            let mut songs = container.songs.clone();
            let mut artists = Vec::new();
            for song in &mut songs {
                if let Some(known) = existing.get(&song.id)
                    && !known.cover_art_id.is_empty()
                {
                    song.cover_art_id = known.cover_art_id.clone();
                } else if let Some(album) = &container.album
                    && !album.cover_art_id.is_empty()
                {
                    song.cover_art_id = album.cover_art_id.clone();
                }
                if !song.artist_id.is_empty() {
                    artists.push(Artist {
                        id: song.artist_id.clone(),
                        name: song.artist_name.clone(),
                        ..Artist::default()
                    });
                }
            }
            let generation = lib.current_generation().unwrap_or(0);
            if lib.upsert_songs(&songs, generation).is_err() {
                return fail(lib.last_error().to_owned());
            }
            if let Some(album) = &container.album {
                if !album.artist_id.is_empty() {
                    artists.push(Artist {
                        id: album.artist_id.clone(),
                        name: album.artist_name.clone(),
                        ..Artist::default()
                    });
                }
                if lib
                    .upsert_albums(std::slice::from_ref(album), generation)
                    .is_err()
                {
                    return fail(lib.last_error().to_owned());
                }
            }
            if lib.insert_missing_artists(&artists, generation).is_err() {
                return fail(lib.last_error().to_owned());
            }
            if let Some(playlist) = &container.playlist
                && (lib.upsert_playlist(playlist).is_err()
                    || lib.set_playlist_songs(&container.id, &ids).is_err())
            {
                return fail(lib.last_error().to_owned());
            }

            let store = OfflineStore::new(lib);
            let old_members = store
                .member_song_ids(container.kind, &container.id)
                .unwrap_or_default();
            let mut members = ids.clone();
            for id in &keep_missing {
                if !members.contains(id) {
                    members.push(id.clone());
                }
            }
            let stored = if create {
                store.pin(
                    container.kind,
                    &container.id,
                    &container.name,
                    &container.cover_art_id,
                    &members,
                )
            } else {
                store
                    .update_pin_info(
                        container.kind,
                        &container.id,
                        &container.name,
                        &container.cover_art_id,
                    )
                    .and_then(|()| store.set_members(container.kind, &container.id, &members))
            };
            if let Err(err) = stored {
                return fail(err.to_string());
            }
            for id in &members {
                if !old_members.contains(id) {
                    result.added += 1;
                }
            }
            for id in &old_members {
                if !members.contains(id) {
                    result.removed += 1;
                }
            }

            let from_server: HashSet<&str> = ids.iter().map(String::as_str).collect();
            let current = lib.songs_by_ids(&ids).unwrap_or_default();
            for song in current {
                let Ok(Some(mut state)) = store.file(&song.id) else {
                    continue;
                };
                if state.remote == RemoteState::Missing && store.mark_present(&song.id).is_ok() {
                    state.remote = RemoteState::Current;
                }
                if state.has_file()
                    && state.remote == RemoteState::Current
                    && changed_on_the_server(&state, &song)
                    && store.mark_changed(&song.id).is_ok()
                {
                    result.changed += 1;
                }
            }
            for id in &keep_missing {
                let Ok(Some(file)) = store.file(id) else {
                    continue;
                };
                if !from_server.contains(id.as_str())
                    && file.remote != RemoteState::Missing
                    && store.mark_missing(id).is_ok()
                {
                    result.missing += 1;
                }
            }
            result.ok = true;
            result
        });
        self.runtime.spawn(Box::pin(async move {
            let Some(result) = rx.await else {
                return;
            };
            lib_notify.notify_changed();
            done(result);
        }));
    }

    fn mark_all_missing(
        self: &Arc<Self>,
        kind: PinKind,
        item_id: &str,
        done: impl FnOnce(ApplyResult) + Send + 'static,
    ) {
        let library = self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .library
            .clone();
        let Some(library) = library else {
            return;
        };
        let item = item_id.to_owned();
        let rx = library.run(move |lib| {
            let store = OfflineStore::new(lib);
            let mut result = ApplyResult::default();
            for id in store.member_song_ids(kind, &item).unwrap_or_default() {
                if let Ok(Some(file)) = store.file(&id)
                    && file.remote != RemoteState::Missing
                    && store.mark_missing(&id).is_ok()
                {
                    result.missing += 1;
                }
            }
            result.ok = true;
            result
        });
        self.runtime.spawn(Box::pin(async move {
            if let Some(result) = rx.await {
                done(result);
            }
        }));
    }

    fn request_album_rows(self: &Arc<Self>, songs: &[Song]) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            for song in songs {
                if !song.album_id.is_empty() {
                    inner.album_row_ids.insert(song.album_id.clone());
                }
            }
        }
        self.pump_album_rows();
    }

    fn pump_album_rows(self: &Arc<Self>) {
        let (library, generation, wanted) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.album_rows_busy
                || inner.album_row_ids.is_empty()
                || inner.client.is_none()
                || !inner.allowed
            {
                return;
            }
            let Some(library) = inner.library.clone() else {
                return;
            };
            inner.album_rows_busy = true;
            let wanted: Vec<String> = inner.album_row_ids.drain().collect();
            (library, inner.server_generation, wanted)
        };
        let rx = library.run(move |lib| lib.missing_album_ids(&wanted).unwrap_or_default());
        let weak = Arc::downgrade(self);
        self.runtime.spawn(Box::pin(async move {
            let Some(missing) = rx.await else {
                return;
            };
            if let Some(mgr) = weak.upgrade() {
                let current = mgr
                    .inner
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .server_generation;
                if current == generation {
                    mgr.fetch_album_rows(missing, Vec::new());
                }
            }
        }));
    }

    fn fetch_album_rows(self: &Arc<Self>, mut missing: Vec<String>, mut found: Vec<Album>) {
        let (generation, client, allowed, library) = {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            (
                inner.server_generation,
                inner.client.clone(),
                inner.allowed,
                inner.library.clone(),
            )
        };
        if missing.is_empty() || client.is_none() || !allowed {
            let finish = move |mgr: Arc<Self>| {
                let current = mgr
                    .inner
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .server_generation;
                if current == generation {
                    mgr.inner
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .album_rows_busy = false;
                    mgr.pump_album_rows();
                }
            };
            if found.is_empty() {
                finish(Arc::clone(self));
                return;
            }
            let Some(library) = library else {
                finish(Arc::clone(self));
                return;
            };
            let lib_notify = Arc::clone(&library);
            let rx = library.run(move |lib| {
                let mut artists = Vec::new();
                for album in &found {
                    if !album.artist_id.is_empty() {
                        artists.push(Artist {
                            id: album.artist_id.clone(),
                            name: album.artist_name.clone(),
                            ..Artist::default()
                        });
                    }
                }
                let current = lib.current_generation().unwrap_or(0);
                let _ = lib.upsert_albums(&found, current);
                let _ = lib.insert_missing_artists(&artists, current);
            });
            let weak = Arc::downgrade(self);
            self.runtime.spawn(Box::pin(async move {
                let _ = rx.await;
                let Some(mgr) = weak.upgrade() else {
                    return;
                };
                let current = mgr
                    .inner
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .server_generation;
                if current == generation {
                    lib_notify.notify_changed();
                }
                finish(mgr);
            }));
            return;
        }

        let id = missing.remove(0);
        let client = client.expect("checked");
        let fut = client.get_album(&id);
        let weak = Arc::downgrade(self);
        self.runtime.spawn(Box::pin(async move {
            let result = fut.await;
            let Some(mgr) = weak.upgrade() else {
                return;
            };
            let current = mgr
                .inner
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .server_generation;
            if current != generation {
                return;
            }
            match result {
                Ok(detail) => found.push(detail.album),
                Err(err) if is_lost_connection(&err) => missing.clear(),
                Err(_) => {}
            }
            mgr.fetch_album_rows(missing, found);
        }));
    }

    /// Pin an album, playlist, or song from the server and queue its downloads.
    pub fn pin(self: &Arc<Self>, kind: PinKind, item_id: &str) {
        let key = format!("{}/{item_id}", kind as i32);
        let busy = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.client.is_none() {
                Some(PinError::NoServer)
            } else if inner.pinning.contains(&key) {
                Some(PinError::Busy)
            } else {
                inner.pinning.insert(key.clone());
                None
            }
        };
        let item_owned = item_id.to_owned();
        let finish = move |mgr: Arc<Self>, error: PinError| {
            let storage_chosen = {
                let mut inner = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                inner.pinning.remove(&key);
                inner.settings.storage_chosen
            };
            mgr.emit(OfflineManagerEvent::PinFinished {
                kind,
                item_id: item_owned,
                error,
            });
            if error == PinError::None {
                mgr.emit(OfflineManagerEvent::PinsChanged);
                mgr.downloader.kick();
                if !storage_chosen {
                    mgr.emit(OfflineManagerEvent::StorageNotChosen);
                }
            }
        };
        if let Some(err) = busy {
            let weak = Arc::downgrade(self);
            self.runtime.spawn(Box::pin(async move {
                if let Some(mgr) = weak.upgrade() {
                    finish(mgr, err);
                }
            }));
            return;
        }
        let weak = Arc::downgrade(self);
        self.fetch_container(kind, item_id, move |result| {
            let Some(mgr) = weak.upgrade() else {
                return;
            };
            let container = match result {
                Ok(c) => c,
                Err(err) => {
                    finish(mgr, pin_error_of(&err));
                    return;
                }
            };
            let limit = mgr.limit_bytes();
            let runtime = Arc::clone(&mgr.runtime);
            runtime.spawn(Box::pin(async move {
                if limit > 0 && mgr.exceeds_limit(&container.songs, limit).await {
                    finish(mgr, PinError::OverLimit);
                    return;
                }
                let songs = container.songs.clone();
                let mgr_done = Arc::clone(&mgr);
                mgr.apply_container(container, true, Vec::new(), move |applied| {
                    let ok = applied.ok;
                    let mgr_rows = Arc::clone(&mgr_done);
                    finish(
                        mgr_done,
                        if ok {
                            PinError::None
                        } else {
                            PinError::Database
                        },
                    );
                    if ok {
                        mgr_rows.request_album_rows(&songs);
                    }
                });
            }));
        });
    }

    /// Unpin an item and trigger garbage collection for unneeded files.
    pub fn unpin(self: &Arc<Self>, kind: PinKind, item_id: &str) {
        let library = self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .library
            .clone();
        let Some(library) = library else {
            return;
        };
        let id = item_id.to_owned();
        let id_emit = id.clone();
        let rx = library.run(move |lib| OfflineStore::new(lib).unpin(kind, &id).is_ok());
        let weak = Arc::downgrade(self);
        self.runtime.spawn(Box::pin(async move {
            let _ = rx.await;
            let Some(mgr) = weak.upgrade() else {
                return;
            };
            mgr.downloader.collect_garbage();
            mgr.downloader.kick();
            mgr.emit(OfflineManagerEvent::UnpinFinished {
                kind,
                item_id: id_emit,
            });
            mgr.emit(OfflineManagerEvent::PinsChanged);
        }));
    }

    /// Query all pins sorted by name.
    pub fn pins(&self, done: impl FnOnce(Vec<OfflinePin>) + Send + 'static) {
        let library = self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .library
            .clone();
        let Some(library) = library else {
            done(Vec::new());
            return;
        };
        let rx = library.run(|lib| OfflineStore::new(lib).pins().unwrap_or_default());
        self.runtime.spawn(Box::pin(async move {
            done(rx.await.unwrap_or_default());
        }));
    }

    /// Query all pins asynchronously.
    pub async fn pins_async(&self) -> Vec<OfflinePin> {
        let (tx, rx) = oneshot();
        self.pins(move |list| tx.send(list));
        rx.await.unwrap_or_default()
    }

    /// Query the pins and the needed songs in one read of the library, so both come from the same state.
    pub async fn snapshot_async(&self) -> OfflineSnapshot {
        let library = self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .library
            .clone();
        let Some(library) = library else {
            return OfflineSnapshot::default();
        };
        let rx = library.run(|lib| {
            let store = OfflineStore::new(lib);
            OfflineSnapshot {
                pins: store.pins().unwrap_or_default(),
                songs: store.needed_songs().unwrap_or_default(),
            }
        });
        rx.await.unwrap_or_default()
    }

    /// Query one pin summary by kind and id.
    pub fn pin_by_id(
        &self,
        kind: PinKind,
        item_id: &str,
        done: impl FnOnce(Option<OfflinePin>) + Send + 'static,
    ) {
        let library = self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .library
            .clone();
        let Some(library) = library else {
            done(None);
            return;
        };
        let id = item_id.to_owned();
        let rx = library.run(move |lib| OfflineStore::new(lib).pin_by_id(kind, &id).ok().flatten());
        self.runtime.spawn(Box::pin(async move {
            done(rx.await.flatten());
        }));
    }

    /// Query one pin summary asynchronously.
    pub async fn pin_by_id_async(&self, kind: PinKind, item_id: &str) -> Option<OfflinePin> {
        let (tx, rx) = oneshot();
        self.pin_by_id(kind, item_id, move |pin| tx.send(pin));
        rx.await.flatten()
    }

    /// Sync all pinned items against the server.
    pub fn sync(self: &Arc<Self>) {
        let early = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.syncing {
                return;
            }
            if inner.client.is_none() {
                Some(OfflineSyncOutcome::NoServer)
            } else if !inner.allowed {
                Some(OfflineSyncOutcome::NotAllowed)
            } else {
                inner.syncing = true;
                inner.run = Some(SyncRun {
                    queue: Vec::new(),
                    report: OfflineSyncReport::default(),
                });
                None
            }
        };
        if let Some(outcome) = early {
            self.emit(OfflineManagerEvent::SyncFinished(OfflineSyncReport {
                outcome,
                ..OfflineSyncReport::default()
            }));
            return;
        }
        self.emit(OfflineManagerEvent::SyncStarted);
        let weak = Arc::downgrade(self);
        self.pins(move |pins| {
            let Some(mgr) = weak.upgrade() else {
                return;
            };
            {
                let mut inner = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                let Some(run) = inner.run.as_mut() else {
                    return;
                };
                run.queue = pins;
            }
            mgr.sync_next();
        });
    }

    fn sync_next(self: &Arc<Self>) {
        enum Step {
            Finish(OfflineSyncOutcome, String),
            Pin(OfflinePin),
        }
        let step = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let allowed = inner.allowed;
            let Some(run) = inner.run.as_mut() else {
                return;
            };
            if !allowed {
                Step::Finish(OfflineSyncOutcome::NotAllowed, String::new())
            } else if run.queue.is_empty() {
                Step::Finish(OfflineSyncOutcome::Done, run.report.error.clone())
            } else {
                Step::Pin(run.queue.remove(0))
            }
        };
        match step {
            Step::Finish(outcome, err) => self.finish_sync(outcome, err),
            Step::Pin(pin) => self.sync_pin(pin),
        }
    }

    fn sync_pin(self: &Arc<Self>, pin: OfflinePin) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(run) = inner.run.as_mut() else {
                return;
            };
            run.report.pins_checked += 1;
        }
        let kind = pin.kind;
        let item_id = pin.item_id.clone();
        let weak = Arc::downgrade(self);
        let item_id_req = item_id.clone();
        self.fetch_container(kind, &item_id_req, move |result| {
            let Some(mgr) = weak.upgrade() else {
                return;
            };
            {
                let inner = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                if inner.run.is_none() {
                    return;
                }
            }
            let container = match result {
                Ok(c) => c,
                Err(err) => {
                    if !is_not_found(&err) {
                        let msg = describe_error(&err);
                        if is_lost_connection(&err) {
                            mgr.finish_sync(OfflineSyncOutcome::Unreachable, msg);
                            return;
                        }
                        {
                            let mut inner = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                            if let Some(run) = inner.run.as_mut() {
                                run.report.error = msg;
                                run.report.pins_failed += 1;
                            }
                        }
                        mgr.sync_next();
                        return;
                    }
                    if kind == PinKind::Playlist {
                        mgr.sync_next();
                        return;
                    }
                    let mgr_next = Arc::clone(&mgr);
                    mgr.mark_all_missing(kind, &item_id, move |marked| {
                        {
                            let mut inner =
                                mgr_next.inner.lock().unwrap_or_else(|e| e.into_inner());
                            if let Some(run) = inner.run.as_mut() {
                                run.report.songs_missing += marked.missing;
                            }
                        }
                        mgr_next.sync_next();
                    });
                    return;
                }
            };

            let library = mgr
                .inner
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .library
                .clone();
            let Some(library) = library else {
                return;
            };
            let c_check = container.clone();
            let rx = library.run(move |lib| {
                let fresh: HashSet<&str> = c_check.songs.iter().map(|s| s.id.as_str()).collect();
                OfflineStore::new(lib)
                    .member_song_ids(c_check.kind, &c_check.id)
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|id| !fresh.contains(id.as_str()))
                    .collect::<Vec<_>>()
            });
            let weak_next = Arc::downgrade(&mgr);
            mgr.runtime.spawn(Box::pin(async move {
                let Some(removed) = rx.await else {
                    return;
                };
                if let Some(mgr) = weak_next.upgrade() {
                    let has_run = mgr
                        .inner
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .run
                        .is_some();
                    if has_run {
                        mgr.check_removed(container, removed, 0, Vec::new(), Vec::new());
                    }
                }
            }));
        });
    }

    fn check_removed(
        self: &Arc<Self>,
        container: Container,
        removed: Vec<String>,
        index: usize,
        mut keep: Vec<String>,
        mut missing: Vec<String>,
    ) {
        {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.run.is_none() {
                return;
            }
        }
        if index >= removed.len() {
            let mut keep_all = keep;
            keep_all.extend(missing);
            let songs = container.songs.clone();
            let weak = Arc::downgrade(self);
            self.apply_container(container, false, keep_all, move |applied| {
                let Some(mgr) = weak.upgrade() else {
                    return;
                };
                let has_run = {
                    let mut inner = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                    let Some(run) = inner.run.as_mut() else {
                        return;
                    };
                    if !applied.ok {
                        run.report.pins_failed += 1;
                        run.report.error = applied.error;
                        false
                    } else {
                        run.report.songs_added += applied.added;
                        run.report.songs_removed += applied.removed;
                        run.report.songs_changed += applied.changed;
                        run.report.songs_missing += applied.missing;
                        true
                    }
                };
                if has_run {
                    mgr.request_album_rows(&songs);
                }
                mgr.sync_next();
            });
            return;
        }

        let (client, generation) = {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            (inner.client.clone(), inner.server_generation)
        };
        let Some(client) = client else {
            return;
        };
        let id = removed[index].clone();
        let fut = client.get_song(&id);
        let weak = Arc::downgrade(self);
        self.runtime.spawn(Box::pin(async move {
            let result = fut.await;
            let Some(mgr) = weak.upgrade() else {
                return;
            };
            {
                let inner = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                if inner.run.is_none() || inner.server_generation != generation {
                    return;
                }
            }
            match result {
                Ok(_) => {}
                Err(err) if is_not_found(&err) => missing.push(id),
                Err(err) if is_lost_connection(&err) => {
                    let msg = describe_error(&err);
                    mgr.finish_sync(OfflineSyncOutcome::Unreachable, msg);
                    return;
                }
                Err(_) => keep.push(id),
            }
            mgr.check_removed(container, removed, index + 1, keep, missing);
        }));
    }

    fn finish_sync(&self, outcome: OfflineSyncOutcome, error: String) {
        let report = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(run) = inner.run.take() else {
                return;
            };
            inner.syncing = false;
            let mut report = run.report;
            report.outcome = outcome;
            report.error = error;
            report
        };
        self.downloader.collect_garbage();
        self.downloader.kick();
        self.emit(OfflineManagerEvent::PinsChanged);
        self.emit(OfflineManagerEvent::SyncFinished(report));
    }

    /// Requeue all ready/failed non-missing files whose stored quality differs from current settings.
    pub fn redownload_all(self: &Arc<Self>) {
        let (library, key) = {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            (inner.library.clone(), inner.settings.quality.key())
        };
        let Some(library) = library else {
            return;
        };
        let rx = library.run(move |lib| {
            OfflineStore::new(lib)
                .requeue_for_quality(&key)
                .unwrap_or(-1)
        });
        let weak = Arc::downgrade(self);
        self.runtime.spawn(Box::pin(async move {
            let Some(count) = rx.await else {
                return;
            };
            let Some(mgr) = weak.upgrade() else {
                return;
            };
            mgr.downloader.kick();
            mgr.emit(OfflineManagerEvent::RedownloadQueued(count));
            mgr.emit(OfflineManagerEvent::PinsChanged);
        }));
    }

    /// Cancel an active storage directory move.
    pub fn cancel_storage_move(&self) {
        if let Some(flag) = self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .move_cancelled
            .clone()
        {
            flag.store(true, Ordering::SeqCst);
        }
    }

    fn finish_move(&self, ok: bool, cancelled: bool, error: StorageMoveError) {
        {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.moving = false;
            inner.move_cancelled = None;
        }
        self.downloader.set_moving(false);
        self.downloader.kick();
        self.emit(OfflineManagerEvent::StorageMoveFinished {
            ok,
            cancelled,
            error,
        });
    }

    /// Move all offline files to `new_directory` safely with rollback on failure or cancellation.
    pub fn change_storage_directory(self: &Arc<Self>, new_directory: &str) {
        let validation = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.moving {
                return;
            }
            let target = OfflineSettings::clean_directory(new_directory);
            let old_root = clean_path(&inner.settings.effective_directory_from_paths(&*self.paths));
            if target.is_empty() {
                Err(StorageMoveError::NotAbsolute)
            } else if target == old_root {
                Err(StorageMoveError::SameFolder)
            } else if target.starts_with(&format!("{old_root}/"))
                || old_root.starts_with(&format!("{target}/"))
            {
                Err(StorageMoveError::Nested)
            } else if OfflineStorage::check_root(&target, true) != RootProblem::None {
                Err(StorageMoveError::NotUsable)
            } else {
                let cancelled = Arc::new(AtomicBool::new(false));
                inner.moving = true;
                inner.move_cancelled = Some(Arc::clone(&cancelled));
                Ok((old_root, target, cancelled))
            }
        };

        let (old_root, target, cancelled) = match validation {
            Ok(vals) => vals,
            Err(error) => {
                let weak = Arc::downgrade(self);
                self.runtime.spawn(Box::pin(async move {
                    if let Some(mgr) = weak.upgrade() {
                        mgr.emit(OfflineManagerEvent::StorageMoveFinished {
                            ok: false,
                            cancelled: false,
                            error,
                        });
                    }
                }));
                return;
            }
        };

        self.downloader.set_moving(true);
        let weak = Arc::downgrade(self);
        let runtime = Arc::clone(&self.runtime);
        self.runtime.spawn_blocking(Box::new(move || {
            let used = fs::read_dir(&old_root)
                .ok()
                .map(|entries| {
                    entries
                        .flatten()
                        .filter(|e| e.file_type().is_ok_and(|ft| ft.is_dir()))
                        .filter_map(|e| e.file_name().to_str().map(str::to_owned))
                        .map(|profile| OfflineStorage::new(&old_root, &profile).used_bytes())
                        .sum::<i64>()
                })
                .unwrap_or(0);
            let free = OfflineStorage::free_bytes(&target);
            if free >= 0 && free < used + OfflineDownloader::FREE_SPACE_MARGIN {
                if let Some(mgr) = weak.upgrade() {
                    mgr.finish_move(false, false, StorageMoveError::CopyFailed);
                }
                return;
            }

            let weak_progress = weak.clone();
            let copied = OfflineStorage::copy_root(
                &old_root,
                &target,
                |progress| {
                    if let Some(mgr) = weak_progress.upgrade() {
                        mgr.emit(OfflineManagerEvent::StorageMoveProgress(*progress));
                    }
                },
                || cancelled.load(Ordering::SeqCst),
            );
            if !copied.ok {
                if let Some(mgr) = weak.upgrade() {
                    mgr.finish_move(
                        false,
                        copied.cancelled,
                        if copied.cancelled {
                            StorageMoveError::None
                        } else {
                            StorageMoveError::CopyFailed
                        },
                    );
                }
                return;
            }

            let Some(mgr) = weak.upgrade() else {
                return;
            };
            let updated_settings = {
                let mut inner = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                inner.settings.storage_directory = target;
                inner.settings.clone()
            };
            mgr.apply_storage();
            mgr.emit(OfflineManagerEvent::SettingsChanged(updated_settings));

            let weak_remove = Arc::downgrade(&mgr);
            runtime.spawn_blocking(Box::new(move || {
                let removed = OfflineStorage::remove_root(&old_root).is_ok();
                if let Some(mgr) = weak_remove.upgrade() {
                    mgr.finish_move(
                        true,
                        false,
                        if removed {
                            StorageMoveError::None
                        } else {
                            StorageMoveError::OldNotRemoved
                        },
                    );
                }
            }));
        }));
    }
}

impl Drop for OfflineManager {
    fn drop(&mut self) {
        if let Some(flag) = self
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .move_cancelled
            .take()
        {
            flag.store(true, Ordering::SeqCst);
        }
    }
}
