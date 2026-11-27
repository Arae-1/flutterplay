// SPDX-License-Identifier: GPL-3.0-or-later
//! A scripted session without a UI: login, sync, browse, search, and play with a fake player, against `flutterplay-fakeserver`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use flutterplay_core::{
    Command, Core, CoreConfig, ErrorCode, MarkFailure, NoticeCode, PageRequest, Platform,
    PlayOrderEntry, PlayerState, ScrobbleState, SessionPhase, SessionState, SyncPhase, Update,
    UpdateStream,
};
use flutterplay_platform::{
    AudioPlayer, BoxFuture, EngineState, EqSettings, LoadRequest, NextTrack, Paths, PlayerCaps,
    PlayerEvents, PositionSample, SecretError, SecretStore,
};
use flutterplay_queue::{QueueEntry, RepeatMode};
use flutterplay_store::LibraryQuery;
use flutterplay_testserver::{FakeServer, FakeServerOptions, PlayQueueState, StateUpdate};
use flutterplay_types::ErrorKind;

const WAIT: Duration = Duration::from_secs(20);

struct MemorySecrets(Mutex<HashMap<String, String>>);

impl SecretStore for MemorySecrets {
    fn get(&self, key: &str) -> BoxFuture<Result<Option<String>, SecretError>> {
        let value = self.0.lock().expect("lock").get(key).cloned();
        Box::pin(async move { Ok(value) })
    }

    fn put(&self, key: &str, secret: &str) -> BoxFuture<Result<(), SecretError>> {
        self.0
            .lock()
            .expect("lock")
            .insert(key.to_owned(), secret.to_owned());
        Box::pin(async { Ok(()) })
    }

    fn delete(&self, key: &str) -> BoxFuture<Result<(), SecretError>> {
        self.0.lock().expect("lock").remove(key);
        Box::pin(async { Ok(()) })
    }
}

struct TempPaths(tempfile::TempDir);

impl Paths for TempPaths {
    fn data_dir(&self) -> String {
        self.0.path().join("data").display().to_string()
    }
    fn cache_dir(&self) -> String {
        self.0.path().join("cache").display().to_string()
    }
    fn config_dir(&self) -> String {
        self.0.path().join("config").display().to_string()
    }
    fn download_dir(&self) -> String {
        self.0.path().join("downloads").display().to_string()
    }
}

/// An audio player that only remembers the calls. The test plays the part of the engine.
struct FakePlayer {
    events: Arc<dyn PlayerEvents>,
    /// True when the player reports gapless playback, as the player of Android does.
    gapless: bool,
    /// The next tracks that the core gave to the player, in the order of the calls.
    nexts: Mutex<Vec<Option<NextTrack>>>,
    loads: Mutex<Vec<LoadRequest>>,
    pauses: Mutex<Vec<bool>>,
    seeks: Mutex<Vec<u64>>,
}

impl AudioPlayer for FakePlayer {
    fn capabilities(&self) -> PlayerCaps {
        PlayerCaps {
            gapless: self.gapless,
            ..PlayerCaps::default()
        }
    }
    fn set_next(&self, next: Option<NextTrack>) {
        self.nexts.lock().expect("lock").push(next);
    }
    fn load(&self, req: LoadRequest) {
        if !req.url.is_empty() {
            self.loads.lock().expect("lock").push(req);
            self.events.state(EngineState::Loading);
        }
    }
    fn set_paused(&self, paused: bool) {
        self.pauses.lock().expect("lock").push(paused);
    }
    fn seek(&self, position_ms: u64) {
        self.seeks.lock().expect("lock").push(position_ms);
    }
    fn set_speed(&self, _: f64) {}
    fn set_volume(&self, _: f32) {}
    fn set_equalizer(&self, _: Option<EqSettings>) {}
}

impl FakePlayer {
    /// The last next track that the core gave to the player. `None` when the core gave none or took it back.
    fn last_next(&self) -> Option<NextTrack> {
        self.nexts.lock().expect("lock").last().cloned().flatten()
    }

    fn load_count(&self) -> usize {
        self.loads.lock().expect("lock").len()
    }

    fn last_url(&self) -> String {
        self.loads
            .lock()
            .expect("lock")
            .last()
            .map(|load| load.url.clone())
            .unwrap_or_default()
    }

    /// The engine has opened the file: it plays.
    fn ready(&self, position_ms: i64) {
        self.events.state(EngineState::Ready);
        self.events.position(PositionSample {
            media_us: position_ms * 1000,
            clock_ns: position_ms * 1_000_000,
        });
    }
}

/// Reads the updates and keeps the state that they build, as a UI does.
struct Client {
    updates: UpdateStream,
    session: SessionState,
    player: PlayerState,
    scrobble: ScrobbleState,
    queue: Vec<QueueEntry>,
    order: Vec<u64>,
    play_order: Vec<PlayOrderEntry>,
    revision: u64,
    notices: Vec<NoticeCode>,
    mark_failures: Vec<MarkFailure>,
}

impl Client {
    async fn until(&mut self, what: &str, done: impl Fn(&Client) -> bool) {
        let result = tokio::time::timeout(WAIT, async {
            while !done(self) {
                let update = self
                    .updates
                    .recv()
                    .await
                    .expect("the update stream is open");
                match update {
                    Update::Session(state) => self.session = state,
                    Update::Player(state) => self.player = state,
                    Update::Scrobble(state) => self.scrobble = state,
                    Update::MarkFailed(failure) => self.mark_failures.push(failure),
                    Update::Queue(diff) => diff.apply(&mut self.queue),
                    Update::QueueOrder(order) => self.order = order,
                    Update::PlayOrder(order) => self.play_order = order,
                    Update::LibraryChanged { revision } => self.revision = revision,
                    Update::Notice(notice) => self.notices.push(notice.code),
                    Update::PlayBegan(_)
                    | Update::PlayEnded
                    | Update::Seeked(_)
                    | Update::EngineSpeedChanged(_)
                    | Update::Offline(_)
                    | Update::GoOnlineFailed(_)
                    | Update::Downloads(_)
                    | Update::PinFailed(_)
                    | Update::OfflineSettings(_)
                    | Update::FolderRejected(_)
                    | Update::StorageMoveFinished { .. }
                    | Update::ReplayGain(_)
                    | Update::Equalizer(_)
                    | Update::StreamInfo(_)
                    | Update::Levels(_)
                    | Update::SleepTimer(_)
                    | Update::SleepTimerFinished
                    | Update::BookmarksChanged
                    | Update::BookmarkFailed(_)
                    | Update::RadioStationsChanged
                    | Update::RadioStationFailed(_)
                    | Update::PlaylistDone(_)
                    | Update::PlaylistFailed(_)
                    | Update::PlaylistExport(_)
                    | Update::SimilarSongsFailed(_)
                    | Update::Group(_)
                    | Update::GroupEvent(_)
                    | Update::GroupsFound(_)
                    | Update::CommandDone(_) => {}
                }
            }
        })
        .await;
        assert!(result.is_ok(), "timeout while waiting for: {what}");
    }

    async fn synced(&mut self) {
        self.until("the end of the sync", |c| {
            c.session.phase == SessionPhase::Ready
                && c.session.last_sync.is_some()
                && c.session.sync_phase == SyncPhase::Idle
        })
        .await;
    }
}

async fn eventually(what: &str, mut condition: impl FnMut() -> bool) {
    let result = tokio::time::timeout(WAIT, async {
        while !condition() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    assert!(result.is_ok(), "timeout while waiting for: {what}");
}

struct Setup {
    core: Core,
    client: Client,
    player: Arc<FakePlayer>,
    /// Keeps the temporary directory until the test ends.
    _paths: Arc<TempPaths>,
}

fn start(paths: Arc<TempPaths>, secrets: Arc<MemorySecrets>) -> Setup {
    start_with_player(paths, secrets, false)
}

fn start_with_player(paths: Arc<TempPaths>, secrets: Arc<MemorySecrets>, gapless: bool) -> Setup {
    let slot: Arc<OnceLock<Arc<FakePlayer>>> = Arc::new(OnceLock::new());
    let factory_slot = Arc::clone(&slot);
    let platform = Platform {
        tracker_clock: flutterplay_core::system_tracker_clock(),
        sleep_clock: flutterplay_core::system_tracker_clock(),
        paths: paths.clone(),
        secrets,
        player: Box::new(move |events| {
            let player = Arc::new(FakePlayer {
                events,
                gapless,
                nexts: Mutex::default(),
                loads: Mutex::default(),
                pauses: Mutex::default(),
                seeks: Mutex::default(),
            });
            let _ = factory_slot.set(Arc::clone(&player));
            player
        }),
        secondary_player: None,
        transport: None,
        group: None,
    };
    let (core, updates) = Core::start(CoreConfig::default(), platform);
    let client = Client {
        updates,
        session: SessionState::default(),
        player: PlayerState::default(),
        scrobble: ScrobbleState::default(),
        queue: Vec::new(),
        order: Vec::new(),
        play_order: Vec::new(),
        revision: 0,
        notices: Vec::new(),
        mark_failures: Vec::new(),
    };
    let player = Arc::clone(slot.get().expect("the factory ran"));
    Setup {
        core,
        client,
        player,
        _paths: paths,
    }
}

fn new_state() -> (Arc<TempPaths>, Arc<MemorySecrets>) {
    (
        Arc::new(TempPaths(tempfile::tempdir().expect("temporary directory"))),
        Arc::new(MemorySecrets(Mutex::default())),
    )
}

async fn server() -> FakeServer {
    FakeServer::start(FakeServerOptions {
        artists: 2,
        albums: 2,
        songs: 4,
        ..FakeServerOptions::default()
    })
    .await
    .expect("fakeserver starts")
}

fn connect(server: &FakeServer, password: &str) -> Command {
    Command::Connect {
        name: "Test".to_owned(),
        url: server.base_url().to_owned(),
        user_name: server.user().to_owned(),
        password: password.to_owned(),
    }
}

fn page(offset: i32) -> PageRequest {
    PageRequest { offset, limit: 50 }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_scripted_session_logs_in_browses_and_plays() {
    let server = server().await;
    let (paths, secrets) = new_state();
    let Setup {
        core,
        mut client,
        player,
        ..
    } = start(paths, secrets);

    // No profile is saved: the setup form is needed. Queries fail without a server.
    client
        .until("the first session state", |c| {
            c.session.phase == SessionPhase::NoServer
        })
        .await;
    let error = core
        .albums(LibraryQuery::default(), page(0))
        .await
        .expect_err("no server is set up");
    assert_eq!(error.code, ErrorCode::NoServer);

    // Login. The address uses http, so the core waits for the confirmation.
    core.send(connect(&server, server.password()));
    client
        .until("the plain http question", |c| c.session.awaiting_plain_http)
        .await;
    assert!(client.session.uses_plain_http);
    assert_eq!(client.session.profile_name, "Test");
    core.send(Command::ConfirmPlainHttp);
    client.synced().await;
    assert!(!client.session.awaiting_plain_http);
    assert!(client.session.error.is_none());
    assert!(client.session.sync_error.is_none());
    assert!(client.revision > 0);

    // Browse.
    let albums = core
        .albums(LibraryQuery::default(), page(0))
        .await
        .expect("albums");
    assert_eq!(albums.items.len(), 4);
    assert_eq!(albums.total_count, 4);
    let artists = core
        .artists(LibraryQuery::default(), page(0))
        .await
        .expect("artists");
    assert_eq!(artists.items.len(), 2);
    let songs = core
        .songs(LibraryQuery::default(), page(0))
        .await
        .expect("songs");
    assert_eq!(songs.items.len(), 16);
    let in_album = LibraryQuery {
        album_id: albums.items[0].id.clone(),
        ..LibraryQuery::default()
    };
    let album_songs = core.songs(in_album, page(0)).await.expect("album songs");
    assert_eq!(album_songs.items.len(), 4);
    let last = core
        .songs(LibraryQuery::default(), page(3))
        .await
        .expect("last page");
    assert_eq!((last.items.len(), last.total_count), (13, 16));

    // Search goes to the server.
    let title = songs.items[0].title.clone();
    let results = core
        .search(title.clone(), Default::default())
        .await
        .expect("search");
    assert!(results.songs.iter().any(|song| song.title == title));
    assert!(
        core.search("   ".to_owned(), Default::default())
            .await
            .expect("empty")
            .songs
            .is_empty()
    );

    // Play with the fake player. The ids come in a mixed order, with one that does not exist.
    let ids: Vec<String> = songs
        .items
        .iter()
        .take(4)
        .rev()
        .map(|song| song.id.clone())
        .collect();
    let mut request = ids.clone();
    request.insert(1, "no-such-song".to_owned());
    core.send(Command::Play {
        song_ids: request,
        start: 2,
    });
    client.until("the queue", |c| c.queue.len() == 4).await;
    let queued: Vec<&str> = client
        .queue
        .iter()
        .map(|entry| entry.song.id.as_str())
        .collect();
    assert_eq!(queued, ids.iter().map(String::as_str).collect::<Vec<_>>());
    eventually("the load", || player.load_count() == 1).await;
    // The start row counted the unknown id: row 2 of the request is row 1 of the songs.
    let url = player.last_url();
    assert!(url.contains(&format!("id={}", ids[1])), "{url}");
    assert!(url.contains("/rest/stream"), "{url}");
    client.until("loading", |c| c.player.loading).await;
    player.ready(1500);
    client
        .until("playing", |c| {
            c.player.playing && c.player.position_ms == 1500
        })
        .await;
    assert_eq!(
        client.player.song.as_ref().map(|song| song.id.as_str()),
        Some(ids[1].as_str())
    );
    assert_eq!(client.player.queue_index, Some(1));
    assert_eq!(client.player.current_entry_id, client.queue[1].id);
    assert_eq!(client.player.position_clock_ns, 1_500_000_000);

    // Transport commands reach the player.
    core.send(Command::Pause);
    client.until("paused", |c| !c.player.playing).await;
    assert_eq!(player.pauses.lock().expect("lock").last(), Some(&true));
    core.send(Command::Seek { position_ms: 4000 });
    eventually("the seek", || {
        player.seeks.lock().expect("lock").contains(&4000)
    })
    .await;
    core.send(Command::Next);
    eventually("the second load", || player.load_count() == 2).await;
    // The player was paused: the next song loads paused and stays paused (as in the C++ controller).
    assert!(player.loads.lock().expect("lock")[1].start_paused);
    player.ready(0);
    client
        .until("the next song", |c| {
            c.player.queue_index == Some(2) && !c.player.loading
        })
        .await;
    assert!(!client.player.playing);
    core.send(Command::Resume);
    client.until("playing", |c| c.player.playing).await;

    // Queue edits come as diffs with stable ids.
    let removed = client.queue[3].id;
    core.send(Command::QueueRemove {
        entry_ids: vec![removed],
    });
    core.send(Command::QueueMove {
        entry_id: client.queue[0].id,
        to: 2,
    });
    client
        .until("the queue edits", |c| {
            c.queue.len() == 3 && c.queue[2].song.id == ids[0]
        })
        .await;
    assert!(client.queue.iter().all(|entry| entry.id != removed));
    core.send(Command::SetShuffle(true));
    core.send(Command::SetRepeat(RepeatMode::All));
    core.send(Command::SetVolume(40));
    client
        .until("the modes", |c| {
            c.player.shuffle
                && c.player.repeat == RepeatMode::All
                && c.player.volume == 40
                && c.play_order.len() == 3
        })
        .await;
    core.send(Command::QueueClear);
    client
        .until("the empty queue", |c| c.queue.is_empty())
        .await;
    assert!(client.notices.is_empty(), "{:?}", client.notices);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_password_gives_an_auth_error_and_saves_nothing() {
    let server = server().await;
    let (paths, secrets) = new_state();
    let Setup {
        core, mut client, ..
    } = start(paths, Arc::clone(&secrets));
    core.send(connect(&server, "wrong"));
    client
        .until("the plain http question", |c| c.session.awaiting_plain_http)
        .await;
    core.send(Command::ConfirmPlainHttp);
    client
        .until("the error", |c| c.session.error.is_some())
        .await;
    assert_eq!(client.session.phase, SessionPhase::NoServer);
    let error = client.session.error.clone().expect("error");
    assert_eq!(error.code, ErrorCode::Api(ErrorKind::Auth));
    assert!(secrets.0.lock().expect("lock").is_empty());

    // The form checks come first. Cancel drops the question.
    core.send(Command::Connect {
        name: String::new(),
        url: String::new(),
        user_name: String::new(),
        password: "x".to_owned(),
    });
    client
        .until("the input error", |c| {
            c.session.error.as_ref().map(|e| e.code) == Some(ErrorCode::ServerInputInvalid)
        })
        .await;
    core.send(connect(&server, ""));
    client
        .until("the password error", |c| {
            c.session.error.as_ref().map(|e| e.code) == Some(ErrorCode::PasswordMissing)
        })
        .await;
    core.send(connect(&server, "wrong"));
    client
        .until("the question", |c| c.session.awaiting_plain_http)
        .await;
    core.send(Command::CancelPlainHttp);
    client
        .until("no question", |c| !c.session.awaiting_plain_http)
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_saved_profile_opens_again_and_forget_removes_it() {
    let server = server().await;
    let (paths, secrets) = new_state();
    {
        let Setup {
            core, mut client, ..
        } = start(Arc::clone(&paths), Arc::clone(&secrets));
        core.send(connect(&server, server.password()));
        client
            .until("the question", |c| c.session.awaiting_plain_http)
            .await;
        core.send(Command::ConfirmPlainHttp);
        client.synced().await;
    }

    // The second start reads the profile and the password. The cache shows at once.
    let Setup {
        core, mut client, ..
    } = start(Arc::clone(&paths), Arc::clone(&secrets));
    client.synced().await;
    assert_eq!(client.session.profile_name, "Test");
    let songs = core
        .songs(LibraryQuery::default(), page(0))
        .await
        .expect("songs");
    assert_eq!(songs.items.len(), 16);

    // A refresh with the same scan state skips the content steps but ends cleanly.
    let revision = client.revision;
    core.send(Command::Refresh { force: false });
    client
        .until("a library change", |c| c.revision > revision)
        .await;
    client.synced().await;

    core.send(Command::SignInAgain);
    client
        .until("the form", |c| c.session.phase == SessionPhase::NoServer)
        .await;
    assert_eq!(client.session.user_name, server.user());
    assert!(core.songs(LibraryQuery::default(), page(0)).await.is_err());

    core.send(Command::ForgetServer);
    client
        .until("the empty form", |c| c.session.server_url.is_empty())
        .await;
    eventually("the password is gone", || {
        secrets.0.lock().expect("lock").is_empty()
    })
    .await;
}

#[test]
fn a_blocking_client_reads_the_first_update_and_the_core_drops_outside_a_runtime() {
    let (paths, secrets) = new_state();
    let Setup {
        core, mut client, ..
    } = start(paths, secrets);
    let first = client.updates.blocking_recv().expect("an update");
    assert!(matches!(first, Update::Session(_) | Update::Player(_)));
    drop(core);
    drop(client);
}

/// Connect with the fake server and wait for the sync.
async fn ready_session(server: &FakeServer, setup: &mut Setup) {
    setup
        .client
        .until("the first state", |c| {
            c.session.phase == SessionPhase::NoServer
        })
        .await;
    setup.core.send(connect(server, server.password()));
    setup
        .client
        .until("the plain http question", |c| c.session.awaiting_plain_http)
        .await;
    setup.core.send(Command::ConfirmPlainHttp);
    setup.client.synced().await;
}

async fn first_song_ids(core: &Core, count: usize) -> Vec<String> {
    core.songs(LibraryQuery::default(), page(0))
        .await
        .expect("songs")
        .items
        .iter()
        .take(count)
        .map(|song| song.id.clone())
        .collect()
}

async fn wait_for_scrobble(server: &FakeServer, song_id: &str, submission: bool) {
    let result = tokio::time::timeout(WAIT, async {
        loop {
            let state = server.state().await.expect("state");
            if state
                .scrobbles
                .iter()
                .any(|call| call.song_id == song_id && call.submission == submission)
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    assert!(result.is_ok(), "no scrobble call for {song_id}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_song_that_runs_tells_the_server_and_the_private_mode_stops_it() {
    let server = server().await;
    let (paths, secrets) = new_state();
    let mut setup = start(paths, secrets);
    ready_session(&server, &mut setup).await;
    let ids = first_song_ids(&setup.core, 2).await;

    // The first update of the scrobble state: on, not private, nothing waits.
    assert!(setup.client.scrobble.enabled);
    assert!(!setup.client.scrobble.private_mode);
    assert_eq!(setup.client.scrobble.pending_count, 0);

    setup.core.send(Command::Play {
        song_ids: ids.clone(),
        start: 0,
    });
    eventually("the load", || setup.player.load_count() == 1).await;
    setup.player.ready(0);
    wait_for_scrobble(&server, &ids[0], false).await;

    // With the private mode on, the next song sends nothing.
    setup.core.send(Command::SetPrivateMode(true));
    setup
        .client
        .until("the private mode", |c| c.scrobble.private_mode)
        .await;
    setup.core.send(Command::Next);
    eventually("the second load", || setup.player.load_count() == 2).await;
    setup.player.ready(0);
    tokio::time::sleep(Duration::from_millis(500)).await;
    let state = server.state().await.expect("state");
    assert!(state.scrobbles.iter().all(|call| call.song_id != ids[1]));
}

/// Wait until the fake server has `count` saves of the play queue.
async fn wait_for_queue_saves(server: &FakeServer, count: i64) {
    let result = tokio::time::timeout(WAIT, async {
        while server.state().await.expect("state").play_queue_saves < count {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    assert!(result.is_ok(), "no save of the play queue");
}

/// The queue that another device wrote wins at the start, and the start sends no save of the play queue.
#[tokio::test(flavor = "multi_thread")]
async fn the_queue_of_the_server_wins_at_the_start_and_no_save_goes_out() {
    let server = server().await;
    let (paths, secrets) = new_state();
    let ids = {
        let mut setup = start(Arc::clone(&paths), Arc::clone(&secrets));
        setup.core.send(Command::SetRestoreQueue(false));
        ready_session(&server, &mut setup).await;
        let ids = first_song_ids(&setup.core, 5).await;
        setup.core.send(Command::Play {
            song_ids: ids[..2].to_vec(),
            start: 0,
        });
        eventually("the load", || setup.player.load_count() == 1).await;
        setup.player.ready(0);
        wait_for_queue_saves(&server, 1).await;
        setup.core.shutdown().await;
        ids
    };
    let saves_before = server.state().await.expect("state").play_queue_saves;

    // Another device wrote a different queue.
    let other = ids[2..5].to_vec();
    server
        .set_state(&StateUpdate {
            play_queue: Some(PlayQueueState {
                ids: other.clone(),
                current: 2,
                ..PlayQueueState::default()
            }),
            ..StateUpdate::default()
        })
        .await
        .expect("set the queue of the server");

    let Setup {
        mut client,
        core: _core,
        ..
    } = start(paths, secrets);
    client.synced().await;
    client
        .until("the queue of the server", |c| {
            c.queue
                .iter()
                .map(|entry| entry.song.id.clone())
                .eq(other.iter().cloned())
        })
        .await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let state = server.state().await.expect("state");
    assert_eq!(state.play_queue_saves, saves_before);
    assert_eq!(state.play_queue.ids, other);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_shuffle_changes_the_play_order_and_the_next_song_and_the_off_state_restores_it() {
    let server = server().await;
    let (paths, secrets) = new_state();
    let Setup {
        core,
        mut client,
        player,
        ..
    } = start(paths, secrets);
    core.send(connect(&server, server.password()));
    client
        .until("the plain http question", |c| c.session.awaiting_plain_http)
        .await;
    core.send(Command::ConfirmPlainHttp);
    client.synced().await;
    let songs = core
        .songs(LibraryQuery::default(), page(0))
        .await
        .expect("songs");
    let ids: Vec<String> = songs.items.iter().map(|song| song.id.clone()).collect();
    assert_eq!(ids.len(), 16);
    core.send(Command::Play {
        song_ids: ids.clone(),
        start: 0,
    });
    client.until("the queue", |c| c.queue.len() == 16).await;
    eventually("the load", || player.load_count() == 1).await;
    player.ready(0);
    client.until("playing", |c| c.player.playing).await;
    let rows: Vec<u64> = client.queue.iter().map(|entry| entry.id).collect();
    client
        .until("the order of the rows", |c| c.order == rows[1..])
        .await;

    core.send(Command::SetShuffle(true));
    client
        .until("the shuffle", |c| c.player.shuffle && c.order != rows[1..])
        .await;
    let mut sorted = client.order.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, rows[1..]);
    let first = client.order[0];

    core.send(Command::Next);
    client
        .until("the shuffled next song", |c| {
            c.player.current_entry_id == first
        })
        .await;

    core.send(Command::SetShuffle(false));
    client
        .until("the shuffle off", |c| {
            !c.player.shuffle && c.order.windows(2).all(|pair| pair[0] < pair[1])
        })
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_shuffle_that_was_set_before_the_play_shuffles_the_new_queue() {
    let server = server().await;
    let (paths, secrets) = new_state();
    let Setup {
        core,
        mut client,
        player,
        ..
    } = start(paths, secrets);
    core.send(connect(&server, server.password()));
    client
        .until("the plain http question", |c| c.session.awaiting_plain_http)
        .await;
    core.send(Command::ConfirmPlainHttp);
    client.synced().await;
    let songs = core
        .songs(LibraryQuery::default(), page(0))
        .await
        .expect("songs");
    let ids: Vec<String> = songs.items.iter().map(|song| song.id.clone()).collect();

    core.send(Command::SetShuffle(true));
    client.until("the shuffle", |c| c.player.shuffle).await;
    core.send(Command::Play {
        song_ids: ids,
        start: 0,
    });
    client.until("the queue", |c| c.queue.len() == 16).await;
    eventually("the load", || player.load_count() == 1).await;
    player.ready(0);
    client.until("playing", |c| c.player.playing).await;
    let rows: Vec<u64> = client.queue.iter().map(|entry| entry.id).collect();
    client
        .until("a shuffled order", |c| {
            c.player.shuffle && c.order.len() == 15 && c.order != rows[1..]
        })
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_gapless_player_gets_the_shuffled_next_song() {
    let server = server().await;
    let (paths, secrets) = new_state();
    let Setup {
        core,
        mut client,
        player,
        ..
    } = start_with_player(paths, secrets, true);
    core.send(connect(&server, server.password()));
    client
        .until("the plain http question", |c| c.session.awaiting_plain_http)
        .await;
    core.send(Command::ConfirmPlainHttp);
    client.synced().await;
    let songs = core
        .songs(LibraryQuery::default(), page(0))
        .await
        .expect("songs");
    let ids: Vec<String> = songs.items.iter().map(|song| song.id.clone()).collect();
    core.send(Command::Play {
        song_ids: ids.clone(),
        start: 0,
    });
    client.until("the queue", |c| c.queue.len() == 16).await;
    eventually("the load", || player.load_count() == 1).await;
    player.ready(0);
    client.until("playing", |c| c.player.playing).await;
    eventually("the next song in the order of the rows", || {
        player
            .last_next()
            .is_some_and(|next| next.url.contains(&format!("id={}", ids[1])))
    })
    .await;

    let rows: Vec<u64> = client.queue.iter().map(|entry| entry.id).collect();
    core.send(Command::SetShuffle(true));
    client
        .until("the shuffled order", |c| {
            c.player.shuffle && c.order != rows[1..]
        })
        .await;
    let first_entry = client.order[0];
    let first_song = client
        .queue
        .iter()
        .find(|entry| entry.id == first_entry)
        .expect("the first entry of the order is in the queue")
        .song
        .id
        .clone();
    eventually("the shuffled next song", || {
        player
            .last_next()
            .is_some_and(|next| next.url.contains(&format!("id={first_song}")))
    })
    .await;
    // The player moves on by itself at the end of the song. The core follows with the token.
    let token = player.last_next().expect("a next track").token;
    player.events.track_changed(token);
    client
        .until("the shuffled song plays", |c| {
            c.player.current_entry_id == first_entry
        })
        .await;
}
