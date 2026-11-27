// SPDX-License-Identifier: GPL-3.0-or-later
//! Helpers that the tests of the handle share: a listener that collects the updates, a player and a secret store
//! that do nothing, and the waits.

use std::sync::{Arc, Mutex};

use flutterplay_testserver::{FakeServer, FakeServerOptions};

use crate::handle::{AppPaths, CoreHandle, UpdateListener};
use crate::library::ListFilter;
use crate::offline::{DownloadsView, OfflineView};
use crate::playback::{PlayerView, QueueChange};
use crate::player::{ForeignAudioPlayer, LoadSpec, NextTrackSpec, PlayerEventSink};
use crate::secrets::ForeignSecretStore;
use crate::session::CoreUpdate;

/// Collects the updates that the core sends to Kotlin.
#[derive(Default)]
pub(crate) struct Collector(Mutex<Vec<CoreUpdate>>);

impl UpdateListener for Collector {
    fn on_update(&self, update: CoreUpdate) {
        self.0.lock().expect("lock").push(update);
    }
}

impl Collector {
    /// The state of the player and the play order, as the last updates give them.
    pub(crate) fn last_player(&self) -> Option<PlayerView> {
        self.0
            .lock()
            .expect("lock")
            .iter()
            .rev()
            .find_map(|update| match update {
                CoreUpdate::Player { player } => Some(player.clone()),
                _ => None,
            })
    }

    pub(crate) fn notices(&self) -> Vec<crate::notices::NoticeView> {
        self.0
            .lock()
            .expect("lock")
            .iter()
            .filter_map(|update| match update {
                CoreUpdate::Notice { notice } => Some(notice.clone()),
                _ => None,
            })
            .collect()
    }

    /// The last update of the equalizer.
    pub(crate) fn last_equalizer(&self) -> Option<crate::equalizer::EqualizerStateView> {
        self.0
            .lock()
            .expect("lock")
            .iter()
            .rev()
            .find_map(|update| match update {
                CoreUpdate::Equalizer { state } => Some(state.clone()),
                _ => None,
            })
    }

    /// The last update of scrobbling.
    pub(crate) fn last_scrobble(&self) -> Option<crate::session::ScrobbleView> {
        self.0
            .lock()
            .expect("lock")
            .iter()
            .rev()
            .find_map(|update| match update {
                CoreUpdate::Scrobble { scrobble } => Some(*scrobble),
                _ => None,
            })
    }

    /// The last update of the downloads.
    pub(crate) fn last_downloads(&self) -> Option<DownloadsView> {
        self.0
            .lock()
            .expect("lock")
            .iter()
            .rev()
            .find_map(|update| match update {
                CoreUpdate::Downloads { downloads } => Some(downloads.clone()),
                _ => None,
            })
    }

    /// The last update of the group state.
    pub(crate) fn last_group(&self) -> Option<crate::group::GroupStateView> {
        self.0
            .lock()
            .expect("lock")
            .iter()
            .rev()
            .find_map(|update| match update {
                CoreUpdate::Group { group } => Some(group.clone()),
                _ => None,
            })
    }

    /// The last update of the offline mode.
    pub(crate) fn last_session(&self) -> Option<crate::session::SessionView> {
        self.0
            .lock()
            .expect("lock")
            .iter()
            .rev()
            .find_map(|update| match update {
                CoreUpdate::Session { session } => Some(session.clone()),
                _ => None,
            })
    }

    pub(crate) fn last_offline(&self) -> Option<OfflineView> {
        self.0
            .lock()
            .expect("lock")
            .iter()
            .rev()
            .find_map(|update| match update {
                CoreUpdate::Offline { offline } => Some(*offline),
                _ => None,
            })
    }

    pub(crate) fn session_ready(&self) -> bool {
        self.sessions_ready() > 0
    }

    /// How many updates said that the session is ready.
    pub(crate) fn sessions_ready(&self) -> usize {
        self.0
            .lock()
            .expect("lock")
            .iter()
            .filter(|update| {
                matches!(update, CoreUpdate::Session { session } if session.phase == crate::session::PhaseView::Ready)
            })
            .count()
    }

    /// The rows of the queue, as the diffs of the core give them.
    pub(crate) fn queue_song_ids(&self) -> Vec<String> {
        let mut rows: Vec<String> = Vec::new();
        for update in self.0.lock().expect("lock").iter() {
            let CoreUpdate::Queue { change } = update else {
                continue;
            };
            let ids = |rows: &[crate::playback::QueueRow]| -> Vec<String> {
                rows.iter().map(|row| row.song.id.clone()).collect()
            };
            match change {
                QueueChange::Reset { rows: new } => rows = ids(new),
                QueueChange::Insert { at, rows: new } => {
                    let at = (*at as usize).min(rows.len());
                    rows.splice(at..at, ids(new));
                }
                QueueChange::Remove { at, count } => {
                    rows.drain(*at as usize..(*at + *count) as usize);
                }
                QueueChange::Move { from, to, count } => {
                    let moved: Vec<String> = rows
                        .drain(*from as usize..(*from + *count) as usize)
                        .collect();
                    let to = (*to as usize).min(rows.len());
                    rows.splice(to..to, moved);
                }
                QueueChange::Replace { at, rows: new } => {
                    for (offset, id) in ids(new).into_iter().enumerate() {
                        rows[*at as usize + offset] = id;
                    }
                }
            }
        }
        rows
    }

    pub(crate) fn last_up_next(&self) -> Option<Vec<u64>> {
        self.0
            .lock()
            .expect("lock")
            .iter()
            .rev()
            .find_map(|update| match update {
                CoreUpdate::UpNext { entry_ids } => Some(entry_ids.clone()),
                _ => None,
            })
    }

    pub(crate) fn last_playlist_export(&self) -> Option<crate::sharing::PlaylistExportView> {
        self.0
            .lock()
            .expect("lock")
            .iter()
            .rev()
            .find_map(|update| match update {
                CoreUpdate::PlaylistExport { export } => Some(export.clone()),
                _ => None,
            })
    }

    pub(crate) fn library_revisions(&self) -> usize {
        self.0
            .lock()
            .expect("lock")
            .iter()
            .filter(|update| matches!(update, CoreUpdate::LibraryChanged { .. }))
            .count()
    }

    pub(crate) fn has_bookmarks_changed(&self) -> bool {
        self.0
            .lock()
            .expect("lock")
            .iter()
            .any(|update| matches!(update, CoreUpdate::BookmarksChanged))
    }

    pub(crate) fn has_radio_stations_changed(&self) -> bool {
        self.0
            .lock()
            .expect("lock")
            .iter()
            .any(|update| matches!(update, CoreUpdate::RadioStationsChanged))
    }
}

/// A player that does nothing. It reports the capabilities of the player of Android through the bridge.
pub(crate) struct SilentPlayer;

impl ForeignAudioPlayer for SilentPlayer {
    fn attach(&self, _events: Arc<PlayerEventSink>) {}
    fn load(&self, _request: LoadSpec) {}
    fn set_paused(&self, _paused: bool) {}
    fn seek(&self, _position_ms: u64) {}
    fn set_speed(&self, _speed: f64) {}
    fn set_pitch_correction(&self, _enabled: bool) {}
    fn set_volume(&self, _volume: f32) {}
    fn set_gain(&self, _gain_db: f64) {}
    fn set_equalizer(&self, _eq: Option<crate::equalizer::EqSettingsView>) {}
    fn set_next(&self, _next: Option<NextTrackSpec>) {}
    fn can_seek_to(&self, _position_ms: u64) -> bool {
        false
    }
}

pub(crate) struct NoSecrets;

#[async_trait::async_trait]
impl ForeignSecretStore for NoSecrets {
    async fn get(&self, _key: String) -> Result<Option<String>, crate::secrets::SecretFailure> {
        Ok(None)
    }
    async fn put(
        &self,
        _key: String,
        _secret: String,
    ) -> Result<(), crate::secrets::SecretFailure> {
        Ok(())
    }
    async fn delete(&self, _key: String) -> Result<(), crate::secrets::SecretFailure> {
        Ok(())
    }
}

pub(crate) fn wait_for(what: &str, mut condition: impl FnMut() -> bool) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !condition() {
        assert!(
            std::time::Instant::now() < end,
            "timeout while waiting for: {what}"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

pub(crate) fn plain_filter(own_playlists_only: bool) -> ListFilter {
    ListFilter {
        sort: None,
        album_id: String::new(),
        artist_id: String::new(),
        genre: String::new(),
        playlist_id: String::new(),
        starred_only: false,
        own_playlists_only,
        shared_playlists_only: false,
        text: String::new(),
        playable_only: false,
    }
}

/// Run `check` until it is true. `check` reads the core through the async calls of the handle.
pub(crate) fn until_async<F: std::future::Future<Output = bool>>(
    runtime: &tokio::runtime::Runtime,
    what: &str,
    mut check: impl FnMut() -> F,
) {
    wait_for(what, || runtime.block_on(check()));
}

/// Run a future on the calling thread with no tokio runtime, as Kotlin polls the async calls of the handle.
/// A call that needs a tokio runtime and does not enter the one of the core panics here, as it does on Android.
pub(crate) fn block_on<T>(future: impl std::future::Future<Output = T>) -> T {
    struct ThreadWaker(std::thread::Thread);
    impl std::task::Wake for ThreadWaker {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = std::task::Waker::from(Arc::new(ThreadWaker(std::thread::current())));
    let mut context = std::task::Context::from_waker(&waker);
    let mut future = std::pin::pin!(future);
    loop {
        if let std::task::Poll::Ready(value) = future.as_mut().poll(&mut context) {
            return value;
        }
        std::thread::park();
    }
}

/// Run `check` until it is true, on the executor of `block_on`.
pub(crate) fn until_plain<F: std::future::Future<Output = bool>>(
    what: &str,
    mut check: impl FnMut() -> F,
) {
    wait_for(what, || block_on(check()));
}

/// A player that remembers what the core loads. Tests read the loads to see which address the core gives to the player.
#[derive(Default)]
pub(crate) struct RecordingPlayer {
    loads: Mutex<Vec<LoadSpec>>,
    gains: Mutex<Vec<f64>>,
    pitches: Mutex<Vec<bool>>,
}

impl RecordingPlayer {
    pub(crate) fn loads(&self) -> Vec<LoadSpec> {
        self.loads.lock().expect("lock").clone()
    }

    /// The values of `set_pitch_correction`, in the order of the calls.
    pub(crate) fn pitches(&self) -> Vec<bool> {
        self.pitches.lock().expect("lock").clone()
    }

    /// The values of `set_gain`, in the order of the calls.
    pub(crate) fn gains(&self) -> Vec<f64> {
        self.gains.lock().expect("lock").clone()
    }
}

impl ForeignAudioPlayer for RecordingPlayer {
    fn attach(&self, _events: Arc<PlayerEventSink>) {}
    fn load(&self, request: LoadSpec) {
        self.loads.lock().expect("lock").push(request);
    }
    fn set_paused(&self, _paused: bool) {}
    fn seek(&self, _position_ms: u64) {}
    fn set_speed(&self, _speed: f64) {}
    fn set_pitch_correction(&self, enabled: bool) {
        self.pitches.lock().expect("lock").push(enabled);
    }
    fn set_volume(&self, _volume: f32) {}
    fn set_gain(&self, gain_db: f64) {
        self.gains.lock().expect("lock").push(gain_db);
    }
    fn set_equalizer(&self, _eq: Option<crate::equalizer::EqSettingsView>) {}
    fn set_next(&self, _next: Option<NextTrackSpec>) {}
    fn can_seek_to(&self, _position_ms: u64) -> bool {
        false
    }
}

/// A core with the configuration of the Android app, a fake server, and a signed-in session.
pub(crate) struct Fixture {
    /// The fake server starts and stops on this runtime. The calls of the handle do not use it.
    pub(crate) runtime: tokio::runtime::Runtime,
    pub(crate) server: FakeServer,
    pub(crate) directory: tempfile::TempDir,
    pub(crate) collector: Arc<Collector>,
    pub(crate) player: Arc<RecordingPlayer>,
    pub(crate) handle: Arc<CoreHandle>,
}

impl Fixture {
    pub(crate) fn start(options: FakeServerOptions) -> Self {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        let server = runtime
            .block_on(FakeServer::start(options))
            .expect("the fake server (set FLUTTERPLAY_FAKESERVER)");
        let directory = tempfile::tempdir().expect("a folder");
        let folder = |name: &str| directory.path().join(name).display().to_string();
        let collector = Arc::new(Collector::default());
        let player = Arc::new(RecordingPlayer::default());
        let handle = CoreHandle::start(
            AppPaths {
                data_dir: folder("data"),
                cache_dir: folder("cache"),
                config_dir: folder("config"),
                download_dir: folder("downloads"),
            },
            Arc::new(NoSecrets),
            player.clone(),
            Arc::new(SilentPlayer),
            collector.clone(),
            None,
            None,
        );
        let fixture = Self {
            runtime,
            server,
            directory,
            collector,
            player,
            handle,
        };
        // The app sends the folder before the first sign in, as it does at each start.
        fixture
            .handle
            .set_offline_settings(String::new(), "original".to_owned(), true);
        fixture.sign_in();
        fixture
    }

    pub(crate) fn sign_in(&self) {
        let ready_before = self.collector.sessions_ready();
        self.handle.sign_in(
            self.server.base_url().to_owned(),
            self.server.user().to_owned(),
            self.server.password().to_owned(),
            true,
        );
        wait_for("the session", || {
            self.collector.sessions_ready() > ready_before
        });
    }

    /// The albums of the library cache, in the order of the default list. Waits for the sync.
    pub(crate) fn albums(&self, wanted: i32) -> Vec<crate::library::AlbumRow> {
        until_plain("the synced albums", || async {
            self.handle
                .albums(plain_filter(false), 0, wanted)
                .await
                .is_ok_and(|page| page.rows.len() == wanted as usize)
        });
        block_on(self.handle.albums(plain_filter(false), 0, wanted))
            .expect("albums")
            .rows
    }

    pub(crate) fn song_ids(&self, album_id: &str) -> Vec<String> {
        let filter = ListFilter {
            album_id: album_id.to_owned(),
            ..plain_filter(false)
        };
        until_plain("the synced songs", || async {
            self.handle
                .songs(filter.clone(), 0, 50)
                .await
                .is_ok_and(|page| !page.rows.is_empty())
        });
        block_on(self.handle.songs(filter, 0, 50))
            .expect("songs")
            .rows
            .into_iter()
            .map(|row| row.id)
            .collect()
    }
}
