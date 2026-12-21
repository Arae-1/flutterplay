// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests of the actor with a transport that records the requests and a player that records the calls. No server runs.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use flutterplay_platform::{
    AudioPlayer, BoxFuture, EngineState, EqSettings, LoadRequest, Paths, PlayerCaps, PlayerEvents,
    SecretError, SecretStore,
};
use flutterplay_playback::EqualizerPreset;
use flutterplay_queue::QueueEntry;

use crate::group_sim::{SimPlayer, SimState, TestClock};
use crate::testing::RecordingTransport;
use flutterplay_types::{ErrorKind, ItemKind};

use crate::{
    Command, Core, CoreConfig, ErrorCode, MarkChange, MarkFailure, OfflineKind, OfflineState,
    Platform, PlayerState, SessionPhase, SessionState, StreamFormat, StreamQuality, Update,
    UpdateStream,
};

mod bare_songs;
mod history;
mod library_changes;
mod library_queries;
mod mobile_profile;
mod plain_http;
mod playback_events;
mod playback_modes;
mod player_errors;
mod playlists;
mod session_state;
mod similar_songs;
mod song_lookup;
mod speed;
mod star_notice;

const WAIT: Duration = Duration::from_secs(10);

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

struct TempPaths(std::path::PathBuf);

impl Paths for TempPaths {
    fn data_dir(&self) -> String {
        self.0.join("data").display().to_string()
    }
    fn cache_dir(&self) -> String {
        self.0.join("cache").display().to_string()
    }
    fn config_dir(&self) -> String {
        self.0.join("config").display().to_string()
    }
    fn download_dir(&self) -> String {
        self.0.join("downloads").display().to_string()
    }
}

struct SilentPlayer(Arc<dyn PlayerEvents>);

impl AudioPlayer for SilentPlayer {
    fn capabilities(&self) -> PlayerCaps {
        PlayerCaps::default()
    }
    fn load(&self, req: LoadRequest) {
        if !req.url.is_empty() {
            self.0.state(EngineState::Loading);
        }
    }
    fn set_paused(&self, _: bool) {}
    fn seek(&self, _: u64) {}
    fn set_speed(&self, _: f64) {}
    fn set_volume(&self, _: f32) {}
    fn set_equalizer(&self, _: Option<EqSettings>) {}
}

/// The calls that a `RecordingPlayer` received.
#[derive(Default)]
struct PlayerCalls {
    /// The sink for the events of the player. A test uses it to play the part of the engine.
    events: Option<Arc<dyn PlayerEvents>>,
    loads: Vec<LoadRequest>,
    equalizers: Vec<Option<EqSettings>>,
    volumes: Vec<f32>,
    gains: Vec<f64>,
    analysis: Vec<bool>,
    analysis_requests: usize,
    nexts: Vec<Option<flutterplay_platform::NextTrack>>,
}

/// A player that records its calls. The tests choose the capabilities.
struct RecordingPlayer {
    events: Arc<dyn PlayerEvents>,
    calls: Arc<Mutex<PlayerCalls>>,
    caps: PlayerCaps,
}

impl AudioPlayer for RecordingPlayer {
    fn capabilities(&self) -> PlayerCaps {
        self.caps
    }
    fn load(&self, req: LoadRequest) {
        if !req.url.is_empty() {
            self.events.state(EngineState::Loading);
        }
        self.calls.lock().expect("lock").loads.push(req);
    }
    fn set_paused(&self, _: bool) {}
    fn seek(&self, _: u64) {}
    fn set_speed(&self, _: f64) {}
    fn set_volume(&self, volume: f32) {
        self.calls.lock().expect("lock").volumes.push(volume);
    }
    fn set_equalizer(&self, eq: Option<EqSettings>) {
        self.calls.lock().expect("lock").equalizers.push(eq);
    }
    fn set_gain(&self, gain_db: f64) {
        self.calls.lock().expect("lock").gains.push(gain_db);
    }
    fn set_next(&self, next: Option<flutterplay_platform::NextTrack>) {
        self.calls.lock().expect("lock").nexts.push(next);
    }
    fn set_analysis_enabled(&self, enabled: bool) {
        self.calls.lock().expect("lock").analysis.push(enabled);
    }
    fn request_analysis(&self) {
        self.calls.lock().expect("lock").analysis_requests += 1;
    }
}

/// A core with a mock transport. It reads the updates and keeps the state that they build.
struct Harness {
    core: Core,
    updates: UpdateStream,
    transport: Arc<RecordingTransport>,
    session: SessionState,
    /// The number of session updates that the harness read.
    session_updates: usize,
    player: PlayerState,
    scrobble: crate::ScrobbleState,
    failures: Vec<MarkFailure>,
    offline: OfflineState,
    downloads: crate::DownloadsState,
    notices: Vec<crate::NoticeCode>,
    pin_failures: Vec<crate::PinFailure>,
    first_update: bool,
    queue: Vec<QueueEntry>,
    replay_gain: Option<crate::ReplayGainSettings>,
    equalizer: Option<crate::EqualizerState>,
    sleep: Option<crate::SleepTimerState>,
    sleep_finished: usize,
    bookmark_changes: usize,
    radio_changes: usize,
    stored_settings: Vec<crate::StoredOfflineSettings>,
    folder_problems: Vec<crate::RootProblem>,
    move_results: Vec<(bool, bool, crate::StorageMoveError)>,
    radio_failures: Vec<crate::CoreError>,
    /// The number of `Update::GoOnlineFailed` that the harness read.
    go_online_failures: usize,
    playlist_events: Vec<crate::PlaylistEvent>,
    playlist_failures: Vec<crate::CoreError>,
    playlist_exports: Vec<crate::PlaylistExport>,
    notice_details: Vec<(crate::NoticeCode, String)>,
    bookmark_failures: Vec<crate::CoreError>,
    similar_failures: Vec<crate::CoreError>,
    group: crate::GroupState,
    group_events: Vec<crate::GroupEvent>,
    found: Vec<crate::FoundGroup>,
    revision: u64,
    stream_info: Option<flutterplay_platform::StreamInfo>,
    levels: usize,
    plays_began: Vec<flutterplay_types::Song>,
    plays_ended: usize,
    seeks: Vec<i64>,
    engine_speeds: Vec<f64>,
    commands_done: Vec<crate::CommandId>,
    player_updates: usize,
    _paths: tempfile::TempDir,
}

impl Harness {
    /// The core connects to a server that answers each request with "ok", except the routes that the caller made.
    fn connected(transport: Arc<RecordingTransport>) -> Self {
        Self::connected_with(transport, &[])
    }

    /// The commands go to the core before the connect.
    fn connected_with(transport: Arc<RecordingTransport>, commands: &[Command]) -> Self {
        Self::connected_with_player(
            transport,
            commands,
            Box::new(|events| Arc::new(SilentPlayer(events))),
        )
    }

    /// Like `connected_with`, with a player that records its calls.
    fn connected_recording(
        transport: Arc<RecordingTransport>,
        commands: &[Command],
        caps: PlayerCaps,
    ) -> (Self, Arc<Mutex<PlayerCalls>>) {
        let calls = Arc::new(Mutex::new(PlayerCalls::default()));
        let recorded = Arc::clone(&calls);
        let harness = Self::connected_with_player(
            transport,
            commands,
            Box::new(move |events| {
                recorded.lock().expect("lock").events = Some(Arc::clone(&events));
                Arc::new(RecordingPlayer {
                    events,
                    calls: recorded,
                    caps,
                })
            }),
        );
        (harness, calls)
    }

    fn connected_with_player(
        transport: Arc<RecordingTransport>,
        commands: &[Command],
        player: crate::PlayerFactory,
    ) -> Self {
        Self::connected_with_decks(transport, commands, player, None, None)
    }

    /// A core in a group test: it has the sim player, the clock, and no discovery. The player comes back with it.
    fn connected_group(transport: Arc<RecordingTransport>, clock: &TestClock) -> (Self, SimPlayer) {
        Self::connected_group_with(transport, clock, None)
    }

    /// Like `connected_group`, with a discovery browser.
    fn connected_group_with(
        transport: Arc<RecordingTransport>,
        clock: &TestClock,
        browser: Option<Arc<dyn flutterplay_platform::DiscoveryBrowser>>,
    ) -> (Self, SimPlayer) {
        Self::connected_group_timed(transport, clock, browser, 1)
    }

    /// Like `connected_group_with`, with a play tracker that runs `tracker_factor` times faster than the real time.
    fn connected_group_timed(
        transport: Arc<RecordingTransport>,
        clock: &TestClock,
        browser: Option<Arc<dyn flutterplay_platform::DiscoveryBrowser>>,
        tracker_factor: u32,
    ) -> (Self, SimPlayer) {
        let slot: Arc<Mutex<Option<SimPlayer>>> = Arc::default();
        let (recorded, player_clock) = (Arc::clone(&slot), clock.clone());
        let harness = Self::connected_with_tracker(
            transport,
            &[],
            Box::new(move |events| {
                let player = SimPlayer::new(events, player_clock);
                *recorded.lock().expect("lock") = Some(player.clone());
                Arc::new(player)
            }),
            None,
            Some(crate::GroupPlatform {
                clock: Arc::new(clock.clone()),
                publisher: None,
                browser,
            }),
            tracker_factor,
        );
        let player = slot
            .lock()
            .expect("lock")
            .take()
            .expect("the player exists");
        (harness, player)
    }

    /// A core with two recording players. The second one is the deck for the crossfade.
    fn connected_crossfade(
        transport: Arc<RecordingTransport>,
        commands: &[Command],
    ) -> (Self, Arc<Mutex<PlayerCalls>>, Arc<Mutex<PlayerCalls>>) {
        let factory = |calls: &Arc<Mutex<PlayerCalls>>| -> crate::PlayerFactory {
            let calls = Arc::clone(calls);
            Box::new(move |events| {
                calls.lock().expect("lock").events = Some(Arc::clone(&events));
                Arc::new(RecordingPlayer {
                    events,
                    calls,
                    caps: PlayerCaps::default(),
                })
            })
        };
        let (first, second) = (
            Arc::new(Mutex::new(PlayerCalls::default())),
            Arc::new(Mutex::new(PlayerCalls::default())),
        );
        let harness = Self::connected_with_decks(
            transport,
            commands,
            factory(&first),
            Some(factory(&second)),
            None,
        );
        (harness, first, second)
    }

    fn connected_with_decks(
        transport: Arc<RecordingTransport>,
        commands: &[Command],
        player: crate::PlayerFactory,
        secondary_player: Option<crate::PlayerFactory>,
        group: Option<crate::GroupPlatform>,
    ) -> Self {
        Self::connected_with_tracker(transport, commands, player, secondary_player, group, 1)
    }

    fn connected_with_tracker(
        transport: Arc<RecordingTransport>,
        commands: &[Command],
        player: crate::PlayerFactory,
        secondary_player: Option<crate::PlayerFactory>,
        group: Option<crate::GroupPlatform>,
        tracker_factor: u32,
    ) -> Self {
        Self::connected_with_config(
            transport,
            commands,
            player,
            secondary_player,
            group,
            tracker_factor,
            CoreConfig::default(),
        )
    }

    /// A core that has the given configuration. The other parts are as in the tests of the core.
    fn connected_with_config_and_default_player(
        transport: Arc<RecordingTransport>,
        config: CoreConfig,
    ) -> Self {
        Self::connected_with_config(
            transport,
            &[],
            Box::new(|events| Arc::new(SilentPlayer(events))),
            None,
            None,
            1,
            config,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn connected_with_config(
        transport: Arc<RecordingTransport>,
        commands: &[Command],
        player: crate::PlayerFactory,
        secondary_player: Option<crate::PlayerFactory>,
        group: Option<crate::GroupPlatform>,
        tracker_factor: u32,
        config: CoreConfig,
    ) -> Self {
        let directory = tempfile::tempdir().expect("temporary directory");
        let paths = Arc::new(TempPaths(directory.path().to_path_buf()));
        let platform = Platform {
            tracker_clock: crate::system_tracker_clock(),
            sleep_clock: crate::system_tracker_clock(),
            paths,
            secrets: Arc::new(MemorySecrets(Mutex::default())),
            player,
            secondary_player,
            transport: Some(transport.clone()),
            group,
        };
        let (core, updates) = Core::start_with_fast_tracker(config, platform, tracker_factor);
        let mut harness = Self {
            core,
            updates,
            transport,
            session: SessionState::default(),
            session_updates: 0,
            player: PlayerState::default(),
            failures: Vec::new(),
            offline: OfflineState::default(),
            downloads: crate::DownloadsState::default(),
            notices: Vec::new(),
            pin_failures: Vec::new(),
            first_update: false,
            queue: Vec::new(),
            replay_gain: None,
            equalizer: None,
            sleep: None,
            sleep_finished: 0,
            bookmark_changes: 0,
            radio_changes: 0,
            stored_settings: Vec::new(),
            folder_problems: Vec::new(),
            move_results: Vec::new(),
            radio_failures: Vec::new(),
            go_online_failures: 0,
            playlist_events: Vec::new(),
            playlist_failures: Vec::new(),
            playlist_exports: Vec::new(),
            notice_details: Vec::new(),
            bookmark_failures: Vec::new(),
            similar_failures: Vec::new(),
            group: crate::GroupState::default(),
            group_events: Vec::new(),
            found: Vec::new(),
            revision: 0,
            stream_info: None,
            levels: 0,
            plays_began: Vec::new(),
            plays_ended: 0,
            seeks: Vec::new(),
            engine_speeds: Vec::new(),
            commands_done: Vec::new(),
            player_updates: 0,
            scrobble: crate::ScrobbleState::default(),
            _paths: directory,
        };
        harness.until("the setup form", |h| {
            h.session.phase == SessionPhase::NoServer
        });
        for command in commands {
            harness.core.send(command.clone());
        }
        harness.core.send(Command::Connect {
            name: "Test".to_owned(),
            url: "http://music.example".to_owned(),
            user_name: "user".to_owned(),
            password: "password".to_owned(),
        });
        harness.until("the question", |h| h.session.awaiting_plain_http);
        harness.core.send(Command::ConfirmPlainHttp);
        harness.until("the session", |h| h.session.phase == SessionPhase::Ready);
        harness
    }

    fn until(&mut self, what: &str, done: impl Fn(&Harness) -> bool) {
        let end = Instant::now() + WAIT;
        while !done(self) {
            assert!(
                Instant::now() < end,
                "timeout while waiting for: {what}; session: {:?}",
                self.session
            );
            match self.updates.try_recv() {
                Some(Update::Session(state)) => {
                    self.session = state;
                    self.session_updates += 1;
                    self.first_update = true;
                }
                Some(Update::Player(state)) => {
                    self.player = state;
                    self.player_updates += 1;
                }
                Some(Update::Scrobble(state)) => self.scrobble = state,
                Some(Update::MarkFailed(failure)) => self.failures.push(failure),
                Some(Update::Offline(state)) => self.offline = state,
                Some(Update::Downloads(state)) => self.downloads = state,
                Some(Update::Notice(notice)) => {
                    self.notices.push(notice.code);
                    self.notice_details.push((notice.code, notice.detail));
                }
                Some(Update::PinFailed(failure)) => self.pin_failures.push(failure),
                Some(Update::Queue(diff)) => diff.apply(&mut self.queue),
                Some(Update::BookmarksChanged) => self.bookmark_changes += 1,
                Some(Update::OfflineSettings(settings)) => self.stored_settings.push(settings),
                Some(Update::FolderRejected(problem)) => self.folder_problems.push(problem),
                Some(Update::StorageMoveFinished {
                    ok,
                    cancelled,
                    error,
                }) => self.move_results.push((ok, cancelled, error)),
                Some(Update::RadioStationsChanged) => self.radio_changes += 1,
                Some(Update::RadioStationFailed(error)) => self.radio_failures.push(error),
                Some(Update::GoOnlineFailed(_)) => self.go_online_failures += 1,
                Some(Update::PlaylistDone(event)) => self.playlist_events.push(event),
                Some(Update::PlaylistFailed(error)) => self.playlist_failures.push(error),
                Some(Update::PlaylistExport(export)) => self.playlist_exports.push(export),
                Some(Update::BookmarkFailed(error)) => self.bookmark_failures.push(error),
                Some(Update::SimilarSongsFailed(error)) => self.similar_failures.push(error),
                Some(Update::SleepTimer(state)) => self.sleep = Some(state),
                Some(Update::SleepTimerFinished) => self.sleep_finished += 1,
                Some(Update::Equalizer(state)) => self.equalizer = Some(state),
                Some(Update::Group(state)) => self.group = state,
                Some(Update::GroupEvent(event)) => self.group_events.push(event),
                Some(Update::GroupsFound(found)) => self.found = found,
                Some(Update::ReplayGain(settings)) => self.replay_gain = Some(settings),
                Some(Update::LibraryChanged { revision }) => self.revision = revision,
                Some(Update::StreamInfo(info)) => self.stream_info = Some(info),
                Some(Update::Levels(_)) => self.levels += 1,
                Some(Update::PlayBegan(song)) => self.plays_began.push(song),
                Some(Update::PlayEnded) => self.plays_ended += 1,
                Some(Update::Seeked(position_ms)) => self.seeks.push(position_ms),
                Some(Update::EngineSpeedChanged(speed)) => self.engine_speeds.push(speed),
                Some(Update::CommandDone(id)) => self.commands_done.push(id),
                Some(_) => {}
                None => std::thread::sleep(Duration::from_millis(10)),
            }
        }
    }

    /// Wait until the server got `count` requests of an endpoint.
    fn until_requests(&mut self, endpoint: &str, count: usize) -> Vec<String> {
        let transport = Arc::clone(&self.transport);
        let name = endpoint.to_owned();
        self.until(endpoint, move |_| {
            transport.queries_of(&name).len() >= count
        });
        self.transport.queries_of(endpoint)
    }
}

fn play_queue_answer(ids: &[&str], current: &str, position_ms: i64) -> String {
    let entries: Vec<String> = ids
        .iter()
        .map(|id| format!(r#"{{"id":"{id}","title":"Title {id}","duration":200}}"#))
        .collect();
    format!(
        r#"{{"subsonic-response":{{"status":"ok","version":"1.16.1","playQueue":{{"current":"{current}","position":{position_ms},"entry":[{}]}}}}}}"#,
        entries.join(",")
    )
}

#[test]
fn the_queue_of_the_server_comes_back_at_the_start_and_an_edit_goes_out() {
    let transport = RecordingTransport::ok();
    transport.route(
        "getPlayQueue",
        &play_queue_answer(&["s1", "s2", "s3"], "s2", 1500),
    );
    let mut harness = Harness::connected(transport);
    harness.until("the restored queue", |h| h.queue.len() == 3);
    let ids: Vec<&str> = harness
        .queue
        .iter()
        .map(|entry| entry.song.id.as_str())
        .collect();
    assert_eq!(ids, ["s1", "s2", "s3"]);
    harness.until("the current song", |h| h.player.queue_index == Some(1));
    assert_eq!(harness.player.position_ms, 1500);
    assert!(!harness.player.playing);
    // The restore is no edit: nothing goes back to the server.
    std::thread::sleep(Duration::from_millis(2_500));
    assert!(harness.transport.queries_of("savePlayQueue").is_empty());

    // An edit of the user goes out after the delay, with the current song and the position of the restore.
    let first = harness.queue[0].id;
    harness.core.send(Command::QueueRemove {
        entry_ids: vec![first],
    });
    let saves = harness.until_requests("savePlayQueue", 1);
    assert!(
        saves[0].contains("id=s2") && saves[0].contains("id=s3"),
        "{}",
        saves[0]
    );
    assert!(!saves[0].contains("id=s1"), "{}", saves[0]);
    assert!(saves[0].contains("position=1500"), "{}", saves[0]);
}

#[test]
fn with_the_restore_off_the_server_queue_is_not_read() {
    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", &play_queue_answer(&["s1"], "s1", 0));
    let mut harness = Harness::connected_with(transport, &[Command::SetRestoreQueue(false)]);
    std::thread::sleep(Duration::from_millis(300));
    harness.until("the idle state", |h| h.queue.is_empty());
    assert!(harness.transport.queries_of("getPlayQueue").is_empty());
}

const SERVER_REFUSAL: &str = r#"{"subsonic-response":{"status":"failed","version":"1.16.1","error":{"code":70,"message":"Data not found"}}}"#;

fn queue_of_two() -> Arc<RecordingTransport> {
    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", &play_queue_answer(&["s1", "s2"], "s1", 0));
    transport
}

fn song_of_row(harness: &Harness, row: usize) -> flutterplay_types::Song {
    harness.queue[row].song.clone()
}

#[test]
fn a_star_shows_at_once_goes_to_the_server_and_a_star_is_taken_away() {
    let mut harness = Harness::connected(queue_of_two());
    harness.until("the restored queue", |h| h.queue.len() == 2);
    harness.core.send(Command::Star {
        kind: ItemKind::Song,
        id: "s2".to_owned(),
    });
    harness.until("the star in the queue", |h| {
        !song_of_row(h, 1).starred_at.is_empty()
    });
    let calls = harness.until_requests("star", 1);
    assert!(calls[0].contains("id=s2"), "{}", calls[0]);
    harness.core.send(Command::Unstar {
        kind: ItemKind::Song,
        id: "s2".to_owned(),
    });
    harness.until("the star away", |h| song_of_row(h, 1).starred_at.is_empty());
    let calls = harness.until_requests("unstar", 1);
    assert!(calls[0].contains("id=s2"), "{}", calls[0]);
    assert!(harness.failures.is_empty());
}

#[test]
fn an_album_and_an_artist_use_their_own_arguments() {
    let mut harness = Harness::connected(RecordingTransport::ok());
    harness.core.send(Command::Star {
        kind: ItemKind::Album,
        id: "al1".to_owned(),
    });
    harness.core.send(Command::Star {
        kind: ItemKind::Artist,
        id: "ar1".to_owned(),
    });
    let calls = harness.until_requests("star", 2);
    // The two writes run as tasks, so the requests can arrive in any order.
    assert!(
        calls.iter().any(|call| call.contains("albumId=al1")),
        "{calls:?}"
    );
    assert!(
        calls.iter().any(|call| call.contains("artistId=ar1")),
        "{calls:?}"
    );
}

#[test]
fn a_rating_goes_to_the_server_in_the_range_of_0_to_5() {
    let mut harness = Harness::connected(queue_of_two());
    harness.until("the restored queue", |h| h.queue.len() == 2);
    harness.core.send(Command::SetRating {
        song_id: "s1".to_owned(),
        rating: 9,
    });
    harness.until("the rating in the queue", |h| song_of_row(h, 0).rating == 5);
    let calls = harness.until_requests("setRating", 1);
    assert!(
        calls[0].contains("id=s1") && calls[0].contains("rating=5"),
        "{}",
        calls[0]
    );
}

#[test]
fn a_refused_star_puts_the_earlier_value_back_and_tells_the_ui() {
    let transport = queue_of_two();
    transport.route("star", SERVER_REFUSAL);
    let mut harness = Harness::connected(transport);
    harness.until("the restored queue", |h| h.queue.len() == 2);
    harness.core.send(Command::Star {
        kind: ItemKind::Song,
        id: "s2".to_owned(),
    });
    harness.until("the refusal", |h| !h.failures.is_empty());
    let failure = &harness.failures[0];
    assert_eq!(
        (failure.change, failure.kind, failure.item_id.as_str()),
        (MarkChange::Star, ItemKind::Song, "s2")
    );
    assert_eq!(failure.error.code, crate::ErrorCode::Api(ErrorKind::Server));
    // The failure carries the value that the core put back: the star was empty before.
    assert_eq!(failure.previous, crate::Mark::Star(String::new()));
    harness.until("the earlier value", |h| {
        song_of_row(h, 1).starred_at.is_empty()
    });
}

#[test]
fn a_refused_rating_puts_the_earlier_value_back() {
    let transport = queue_of_two();
    transport.route("setRating", SERVER_REFUSAL);
    let mut harness = Harness::connected(transport);
    harness.until("the restored queue", |h| h.queue.len() == 2);
    harness.core.send(Command::SetRating {
        song_id: "s1".to_owned(),
        rating: 3,
    });
    harness.until("the refusal", |h| !h.failures.is_empty());
    assert_eq!(harness.failures[0].change, MarkChange::Rating);
    assert_eq!(harness.failures[0].previous, crate::Mark::Rating(0));
    harness.until("the earlier value", |h| song_of_row(h, 0).rating == 0);
}

const EXTENSIONS: &str = r#"{"subsonic-response":{"status":"ok","version":"1.16.1","openSubsonicExtensions":[{"name":"songLyrics","versions":[1]}]}}"#;
const SYNCED_LYRICS: &str = r#"{"subsonic-response":{"status":"ok","version":"1.16.1","lyricsList":{"structuredLyrics":[{"synced":true,"lang":"en","offset":0,"line":[{"start":1000,"value":"one"},{"start":2000,"value":"two"}]}]}}}"#;
const NO_LYRICS: &str =
    r#"{"subsonic-response":{"status":"ok","version":"1.16.1","lyricsList":{}}}"#;

fn lyrics_request(song_id: &str) -> crate::LyricsRequest {
    crate::LyricsRequest {
        song_id: song_id.to_owned(),
        artist: "Some Artist".to_owned(),
        title: "Some Title".to_owned(),
        album: "Some Album".to_owned(),
        duration_ms: 215_500,
    }
}

fn find_lyrics(harness: &Harness, song_id: &str) -> crate::LyricsResult {
    tokio::runtime::Runtime::new()
        .expect("runtime")
        .block_on(harness.core.lyrics(lyrics_request(song_id)))
        .expect("answer")
}

#[test]
fn lyrics_come_from_the_structured_call_and_the_cache_keeps_them() {
    let transport = RecordingTransport::ok();
    transport.route("getOpenSubsonicExtensions", EXTENSIONS);
    transport.route("getLyricsBySongId", SYNCED_LYRICS);
    let harness = Harness::connected(transport);
    let crate::LyricsResult::Found(lyrics) = find_lyrics(&harness, "s1") else {
        panic!("the lyrics are found");
    };
    assert!(lyrics.synced);
    assert_eq!(lyrics.source, crate::LyricsSource::Server);
    assert_eq!(lyrics.lines.len(), 2);
    assert_eq!(lyrics.lines[1].start_ms, 2000);
    assert_eq!(
        find_lyrics(&harness, "s1"),
        crate::LyricsResult::Found(lyrics)
    );
    let calls = harness.transport.queries_of("getLyricsBySongId");
    assert_eq!(calls.len(), 1);
    assert!(calls[0].contains("id=s1"), "{}", calls[0]);
}

#[test]
fn a_server_without_the_extension_gets_the_old_call_with_artist_and_title() {
    let transport = RecordingTransport::ok();
    transport.route(
        "getLyrics",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","lyrics":{"value":"[00:01.00]hello"}}}"#,
    );
    let harness = Harness::connected(transport);
    let crate::LyricsResult::Found(lyrics) = find_lyrics(&harness, "s1") else {
        panic!("the lyrics are found");
    };
    assert!(lyrics.synced);
    assert_eq!(lyrics.lines[0].text, "hello");
    assert!(harness.transport.queries_of("getLyricsBySongId").is_empty());
    let calls = harness.transport.queries_of("getLyrics");
    assert!(
        calls[0].contains("artist=Some+Artist") || calls[0].contains("artist=Some%20Artist"),
        "{}",
        calls[0]
    );
}

#[test]
fn a_song_without_lyrics_is_kept_and_a_failure_is_not() {
    let transport = RecordingTransport::ok();
    transport.route("getOpenSubsonicExtensions", EXTENSIONS);
    transport.route("getLyricsBySongId", NO_LYRICS);
    let harness = Harness::connected(Arc::clone(&transport));
    assert_eq!(find_lyrics(&harness, "s1"), crate::LyricsResult::NotFound);
    assert_eq!(find_lyrics(&harness, "s1"), crate::LyricsResult::NotFound);
    assert_eq!(transport.queries_of("getLyricsBySongId").len(), 1);

    transport.route("getLyricsBySongId", SERVER_REFUSAL);
    assert_eq!(find_lyrics(&harness, "s2"), crate::LyricsResult::Failed);
    transport.route("getLyricsBySongId", SYNCED_LYRICS);
    assert!(matches!(
        find_lyrics(&harness, "s2"),
        crate::LyricsResult::Found(_)
    ));
}

#[test]
fn no_server_gives_a_failed_lookup() {
    let transport = RecordingTransport::ok();
    let directory = tempfile::tempdir().expect("temporary directory");
    let platform = Platform {
        tracker_clock: crate::system_tracker_clock(),
        sleep_clock: crate::system_tracker_clock(),
        paths: Arc::new(TempPaths(directory.path().to_path_buf())),
        secrets: Arc::new(MemorySecrets(Mutex::default())),
        player: Box::new(|events| Arc::new(SilentPlayer(events))),
        secondary_player: None,
        transport: Some(transport),
        group: None,
    };
    let (core, _updates) = Core::start(CoreConfig::default(), platform);
    let result = tokio::runtime::Runtime::new()
        .expect("runtime")
        .block_on(core.lyrics(lyrics_request("s1")))
        .expect("answer");
    assert_eq!(result, crate::LyricsResult::Failed);
}

#[test]
fn the_start_checks_the_server_once_and_the_sync_runs_once() {
    let transport = RecordingTransport::ok();
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.until_requests("getScanStatus", 1);
    harness.until("the end of the wait", |h| !h.session.awaiting_server);
    // One ping tests the login at the connect, and one ping is the check of the offline mode.
    assert_eq!(transport.queries_of("ping").len(), 2);
    assert_eq!(transport.queries_of("getScanStatus").len(), 1);
    assert_eq!(harness.offline.kind, OfflineKind::Online);
}

#[test]
fn manual_offline_mode_stops_the_sync_and_leaving_it_starts_the_sync() {
    let transport = RecordingTransport::ok();
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.until_requests("getScanStatus", 1);
    harness.until("the end of the wait", |h| !h.session.awaiting_server);
    harness.core.send(Command::SetOfflineMode(true));
    harness.until("the manual state", |h| {
        h.offline.kind == OfflineKind::Manual
    });
    harness.core.send(Command::Refresh { force: true });
    harness.core.send(Command::SetOfflineMode(false));
    harness.until("the online state", |h| {
        h.offline.kind == OfflineKind::Online && !h.offline.probing
    });
    harness.until_requests("getScanStatus", 2);
    // The refresh in offline mode did nothing, and the return to online mode started one sync.
    assert_eq!(transport.queries_of("getScanStatus").len(), 2);
}

#[test]
fn a_server_that_does_not_answer_at_the_start_ends_the_session_without_a_cached_library() {
    let transport = RecordingTransport::ok();
    transport.fail_pings_after(1);
    let mut harness = Harness::connected_with(Arc::clone(&transport), &[]);
    harness.until("the failed session", |h| {
        h.session.phase == SessionPhase::NoServer
            && h.session
                .error
                .as_ref()
                .is_some_and(|error| error.code == ErrorCode::NoCachedLibrary)
    });
    assert_eq!(harness.offline.kind, OfflineKind::Automatic);
    assert!(!harness.session.awaiting_server);
    assert!(transport.queries_of("getScanStatus").is_empty());
}

const SONG_ANSWER: &str = r#"{"subsonic-response":{"status":"ok","version":"1.16.1","song":{"id":"s1","title":"One","album":"A","albumId":"a1","artist":"B","duration":200,"size":1000,"suffix":"mp3"}}}"#;

#[test]
fn a_pin_needs_a_chosen_folder_and_the_server() {
    let transport = RecordingTransport::ok();
    transport.route("getSong", SONG_ANSWER);
    let mut harness = Harness::connected(transport);
    harness.core.send(Command::Pin {
        kind: crate::PinKind::Song,
        item_id: "s1".to_owned(),
    });
    harness.until("the question for the folder", |h| {
        h.notices.contains(&crate::NoticeCode::FolderChoiceNeeded)
    });
    harness.core.send(Command::SetOfflineMode(true));
    harness.until("the manual state", |h| {
        h.offline.kind == OfflineKind::Manual
    });
    harness.core.send(Command::SetOfflineSettings {
        storage_directory: String::new(),
        quality_key: "original".to_owned(),
        storage_chosen: true,
    });
    harness.until("the folder", |h| h.downloads.storage_chosen);
    harness.core.send(Command::Pin {
        kind: crate::PinKind::Song,
        item_id: "s1".to_owned(),
    });
    harness.until("the refusal in offline mode", |h| {
        h.notices.contains(&crate::NoticeCode::OfflineNotPossible)
    });
}

#[test]
fn a_pin_of_a_song_is_stored_and_unpin_takes_it_away() {
    let transport = RecordingTransport::ok();
    transport.route("getSong", SONG_ANSWER);
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.core.send(Command::SetOfflineSettings {
        storage_directory: String::new(),
        quality_key: "original".to_owned(),
        storage_chosen: true,
    });
    harness.until("the folder", |h| h.downloads.storage_chosen);
    harness.core.send(Command::Pin {
        kind: crate::PinKind::Song,
        item_id: "s1".to_owned(),
    });
    let core = &harness.core;
    let end = Instant::now() + WAIT;
    let mut pins = Vec::new();
    while pins.is_empty() && Instant::now() < end {
        pins = tokio::runtime::Runtime::new()
            .expect("runtime")
            .block_on(core.pins());
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(pins.len(), 1);
    assert_eq!(pins[0].item_id, "s1");
    assert!(harness.pin_failures.is_empty());
    harness.core.send(Command::Unpin {
        kind: crate::PinKind::Song,
        item_id: "s1".to_owned(),
    });
    let end = Instant::now() + WAIT;
    while Instant::now() < end {
        let left = tokio::runtime::Runtime::new()
            .expect("runtime")
            .block_on(harness.core.pins());
        if left.is_empty() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("the pin is still there");
}

#[test]
fn the_offline_snapshot_has_the_pin_and_its_needed_song_in_one_read() {
    let transport = RecordingTransport::ok();
    transport.route("getSong", SONG_ANSWER);
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.core.send(Command::SetOfflineSettings {
        storage_directory: String::new(),
        quality_key: "original".to_owned(),
        storage_chosen: true,
    });
    harness.until("the folder", |h| h.downloads.storage_chosen);
    harness.core.send(Command::Pin {
        kind: crate::PinKind::Song,
        item_id: "s1".to_owned(),
    });
    let end = Instant::now() + WAIT;
    loop {
        let snapshot = block_on(harness.core.offline_snapshot());
        if !snapshot.pins.is_empty() {
            assert_eq!(snapshot.pins.len(), 1);
            assert_eq!(snapshot.pins[0].item_id, "s1");
            assert!(snapshot.songs.contains_key("s1"));
            assert!(!snapshot.songs["s1"].has_file);
            return;
        }
        assert!(Instant::now() < end, "the pin does not show");
        std::thread::sleep(Duration::from_millis(20));
    }
}

const TRANSCODE_EXTENSIONS: &str = r#"{"subsonic-response":{"status":"ok","version":"1.16.1","openSubsonicExtensions":[{"name":"transcodeOffset","versions":[1]}]}}"#;

/// A queue of one song with a bit rate. The server says that the song is at `position_ms`.
/// The command for a limit with the server default format.
fn stream_limit(max_bit_rate: i32) -> Command {
    Command::SetStreamQuality(StreamQuality::with_limit(max_bit_rate))
}

fn stream_quality(max_bit_rate: i32, format: StreamFormat) -> Command {
    Command::SetStreamQuality(StreamQuality {
        max_bit_rate,
        format,
    })
}

fn one_song_queue(bit_rate: i32, position_ms: i64) -> String {
    format!(
        r#"{{"subsonic-response":{{"status":"ok","version":"1.16.1","playQueue":{{"current":"s1","position":{position_ms},"entry":[{{"id":"s1","title":"One","duration":300,"bitRate":{bit_rate}}}]}}}}}}"#
    )
}

fn last_load_url(calls: &Arc<Mutex<PlayerCalls>>) -> String {
    calls
        .lock()
        .expect("lock")
        .loads
        .last()
        .map(|load| load.url.clone())
        .unwrap_or_default()
}

fn last_load_gain(calls: &Arc<Mutex<PlayerCalls>>) -> Option<f64> {
    calls
        .lock()
        .expect("lock")
        .loads
        .last()
        .and_then(|load| load.replaygain_db)
}

#[test]
fn the_stream_asks_for_the_original_file_and_then_for_the_limit() {
    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", &one_song_queue(320, 0));
    let (mut harness, calls) = Harness::connected_recording(transport, &[], PlayerCaps::default());
    harness.until("the restored queue", |h| h.queue.len() == 1);
    harness.core.send(Command::PlayIndex(0));
    harness.until("the first load", |_| !last_load_url(&calls).is_empty());
    let url = last_load_url(&calls);
    assert!(
        url.contains("format=raw") && !url.contains("maxBitRate"),
        "{url}"
    );

    // 100 is not a value of the list: nothing changes.
    harness.core.send(stream_limit(100));
    harness.core.send(stream_limit(128));
    harness.core.send(Command::PlayIndex(0));
    harness.until("the load with the limit", |_| {
        last_load_url(&calls).contains("maxBitRate=128")
    });
    assert!(!last_load_url(&calls).contains("format=raw"));
}

#[test]
fn the_stream_asks_for_the_chosen_format() {
    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", &one_song_queue(320, 0));
    let (mut harness, calls) = Harness::connected_recording(transport, &[], PlayerCaps::default());
    harness.until("the restored queue", |h| h.queue.len() == 1);
    for (format, expected) in [
        (StreamFormat::Mp3, "format=mp3"),
        (StreamFormat::Opus, "format=opus"),
        (StreamFormat::Aac, "format=aac"),
        (StreamFormat::ServerDefault, "format=raw"),
    ] {
        harness.core.send(stream_quality(0, format));
        harness.core.send(Command::PlayIndex(0));
        harness.until(expected, |_| last_load_url(&calls).contains(expected));
        // A format without a limit sends no limit.
        assert!(!last_load_url(&calls).contains("maxBitRate"));
    }
    // The server default with a limit sends the limit and no format.
    harness.core.send(stream_limit(128));
    harness.core.send(Command::PlayIndex(0));
    harness.until("the limit without a format", |_| {
        let url = last_load_url(&calls);
        url.contains("maxBitRate=128") && !url.contains("format=")
    });
    // The format and the limit go together.
    harness.core.send(stream_quality(128, StreamFormat::Opus));
    harness.core.send(Command::PlayIndex(0));
    harness.until("the format and the limit", |_| {
        let url = last_load_url(&calls);
        url.contains("format=opus") && url.contains("maxBitRate=128")
    });
}

#[test]
fn a_negative_limit_leaves_the_format_as_it_was_while_arbitrary_positive_limits_work() {
    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", &one_song_queue(320, 0));
    let (mut harness, calls) = Harness::connected_recording(transport, &[], PlayerCaps::default());
    harness.until("the restored queue", |h| h.queue.len() == 1);
    harness.core.send(stream_quality(160, StreamFormat::Mp3));
    // A negative limit does nothing: the format Opus does not apply.
    harness.core.send(stream_quality(-1, StreamFormat::Opus));
    harness.core.send(Command::PlayIndex(0));
    harness.until("the load", |_| {
        let url = last_load_url(&calls);
        url.contains("format=mp3") && url.contains("maxBitRate=160")
    });
}

#[test]
fn a_stream_of_a_chosen_format_starts_at_the_offset_without_a_limit() {
    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", &one_song_queue(320, 61_000));
    transport.route("getOpenSubsonicExtensions", TRANSCODE_EXTENSIONS);
    let (mut harness, calls) = Harness::connected_recording(
        transport,
        &[stream_quality(0, StreamFormat::Mp3)],
        PlayerCaps::default(),
    );
    harness.until("the position", |h| h.player.position_ms == 61_000);
    harness.core.send(Command::Resume);
    harness.until("the load", |_| !last_load_url(&calls).is_empty());
    let url = last_load_url(&calls);
    assert!(
        url.contains("timeOffset=61") && url.contains("format=mp3") && !url.contains("maxBitRate"),
        "{url}"
    );
}

#[test]
fn a_transcoded_stream_starts_at_the_offset_only_with_the_server_extension() {
    for (extensions, expect_offset) in [(true, true), (false, false)] {
        let transport = RecordingTransport::ok();
        transport.route("getPlayQueue", &one_song_queue(320, 61_000));
        if extensions {
            transport.route("getOpenSubsonicExtensions", TRANSCODE_EXTENSIONS);
        }
        let (mut harness, calls) =
            Harness::connected_recording(transport, &[stream_limit(128)], PlayerCaps::default());
        harness.until("the restored queue", |h| h.queue.len() == 1);
        harness.until("the position", |h| h.player.position_ms == 61_000);
        harness.core.send(Command::Resume);
        harness.until("the load", |_| !last_load_url(&calls).is_empty());
        let url = last_load_url(&calls);
        assert_eq!(url.contains("timeOffset=61"), expect_offset, "{url}");
        assert!(url.contains("maxBitRate=128"), "{url}");
    }
}

#[test]
fn a_song_below_the_limit_streams_without_an_offset() {
    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", &one_song_queue(96, 61_000));
    transport.route("getOpenSubsonicExtensions", TRANSCODE_EXTENSIONS);
    let (mut harness, calls) =
        Harness::connected_recording(transport, &[stream_limit(128)], PlayerCaps::default());
    harness.until("the position", |h| h.player.position_ms == 61_000);
    harness.core.send(Command::Resume);
    harness.until("the load", |_| !last_load_url(&calls).is_empty());
    assert!(!last_load_url(&calls).contains("timeOffset"));
}

#[test]
fn the_replay_gain_settings_are_limited_and_the_next_load_uses_them() {
    use crate::ReplayGainSettings;
    use flutterplay_playback::ReplayGainMode;

    let transport = RecordingTransport::ok();
    transport.route(
        "getPlayQueue",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","playQueue":{"current":"s1","position":0,"entry":[{"id":"s1","title":"One","duration":300,"replayGain":{"trackGain":-6.0,"trackPeak":1.0}}]}}}"#,
    );
    let (mut harness, calls) = Harness::connected_recording(
        transport,
        &[Command::SetReplayGain(ReplayGainSettings {
            mode: ReplayGainMode::Track,
            preamp_db: 40.0,
            fallback_db: 0.0,
            prevent_clipping: false,
        })],
        PlayerCaps::default(),
    );
    harness.until("the limited settings", |h| {
        h.replay_gain
            .is_some_and(|settings| settings.mode == ReplayGainMode::Track)
    });
    assert_eq!(
        harness.replay_gain.map(|settings| settings.preamp_db),
        Some(15.0)
    );
    harness.until("the queue", |h| h.queue.len() == 1);
    harness.core.send(Command::PlayIndex(0));
    harness.until("the load", |_| !last_load_url(&calls).is_empty());
    // The track gain of -6 dB plus the preamp of 15 dB.
    assert_eq!(last_load_gain(&calls), Some(9.0));

    harness
        .core
        .send(Command::SetReplayGain(ReplayGainSettings {
            mode: ReplayGainMode::Off,
            ..ReplayGainSettings::default()
        }));
    harness.core.send(Command::PlayIndex(0));
    harness.until("the load without gain", |_| {
        last_load_gain(&calls) == Some(0.0)
    });
}

fn equalizer_caps() -> PlayerCaps {
    PlayerCaps {
        equalizer: true,
        ..PlayerCaps::default()
    }
}

fn current_preset(harness: &Harness) -> Option<String> {
    harness
        .equalizer
        .as_ref()
        .and_then(|state| state.current_preset.clone())
}

#[test]
fn the_equalizer_commands_limit_the_values_and_reach_the_player() {
    let (mut harness, calls) =
        Harness::connected_recording(RecordingTransport::ok(), &[], equalizer_caps());
    harness.until("the first state", |h| h.equalizer.is_some());
    // The flat start matches the built-in preset "flat".
    assert_eq!(current_preset(&harness).as_deref(), Some("flat"));

    harness.core.send(Command::SetEqualizerEnabled(true));
    harness.core.send(Command::SetEqualizerBand {
        band: 3,
        gain_db: 20.0,
    });
    // A band that does not exist does nothing.
    harness.core.send(Command::SetEqualizerBand {
        band: 10,
        gain_db: 5.0,
    });
    harness.core.send(Command::SetEqualizerPreamp(-30.0));
    harness.until("the limited values", |h| {
        h.equalizer.as_ref().is_some_and(|state| {
            state.settings.enabled
                && state.settings.gains_db[3] == 12.0
                && state.settings.preamp_db == -12.0
        })
    });
    let state = harness.equalizer.clone().expect("state");
    assert_eq!(state.current_preset, None);
    assert_eq!(
        state
            .settings
            .gains_db
            .iter()
            .filter(|g| **g != 0.0)
            .count(),
        1
    );
    // Each change reaches the player with the full settings. The player never gets `None`.
    let sent = calls.lock().expect("lock").equalizers.clone();
    assert_eq!(sent.len(), 3);
    assert!(sent.iter().all(Option::is_some));
    assert_eq!(sent.last().copied().flatten(), Some(state.settings));
}

#[test]
fn a_preset_sets_the_gains_and_keeps_the_switches() {
    let (mut harness, calls) =
        Harness::connected_recording(RecordingTransport::ok(), &[], equalizer_caps());
    harness.core.send(Command::SetEqualizerEnabled(true));
    harness.core.send(Command::SetEqualizerAutoHeadroom(true));
    harness.core.send(Command::ApplyEqualizerPreset {
        id: "bass-boost".to_owned(),
    });
    harness.until("the preset", |h| {
        current_preset(h).as_deref() == Some("bass-boost")
    });
    let state = harness.equalizer.clone().expect("state");
    assert!(state.settings.enabled && state.settings.auto_headroom);
    assert_eq!(state.settings.gains_db[0], 6.0);

    // An unknown id does nothing.
    let before = calls.lock().expect("lock").equalizers.len();
    harness.core.send(Command::ApplyEqualizerPreset {
        id: "unknown".to_owned(),
    });
    // A user preset comes from the list of the UI. An id without the prefix does not count.
    let mut mine = EqualizerPreset {
        id: "user:Night".to_owned(),
        ..EqualizerPreset::default()
    };
    mine.gains_db[9] = -4.0;
    let foreign = EqualizerPreset {
        id: "night".to_owned(),
        ..EqualizerPreset::default()
    };
    harness
        .core
        .send(Command::SetEqualizerUserPresets(vec![mine, foreign]));
    harness.core.send(Command::ApplyEqualizerPreset {
        id: "user:Night".to_owned(),
    });
    harness.until("the user preset", |h| {
        current_preset(h).as_deref() == Some("user:Night")
    });
    assert_eq!(calls.lock().expect("lock").equalizers.len(), before + 1);
    harness.core.send(Command::ApplyEqualizerPreset {
        id: "night".to_owned(),
    });
    harness
        .core
        .send(Command::SetEqualizer(EqSettings::default()));
    harness.until("flat again", |h| {
        current_preset(h).as_deref() == Some("flat")
    });
}

#[test]
fn the_crossfade_time_is_limited_and_the_player_state_shows_it() {
    let mut harness = Harness::connected(RecordingTransport::ok());
    harness.core.send(Command::SetCrossfadeSeconds(99));
    harness.until("the limit", |h| h.player.crossfade_seconds == 12);
    harness.core.send(Command::SetCrossfadeSeconds(-3));
    harness.until("off", |h| h.player.crossfade_seconds == 0);
}

fn engine_events(calls: &Arc<Mutex<PlayerCalls>>) -> Arc<dyn PlayerEvents> {
    calls
        .lock()
        .expect("lock")
        .events
        .clone()
        .expect("the core made the player")
}

#[test]
fn the_next_song_starts_on_the_second_deck_and_the_first_deck_stops_after_the_fade() {
    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", &play_queue_answer(&["s1", "s2"], "s1", 0));
    let (mut harness, first, second) =
        Harness::connected_crossfade(transport, &[Command::SetCrossfadeSeconds(5)]);
    harness.until("the restored queue", |h| h.queue.len() == 2);
    harness.core.send(Command::PlayIndex(0));
    harness.until("the first song", |_| !last_load_url(&first).is_empty());
    assert!(last_load_url(&first).contains("id=s1"));
    // The first player plays the song and is one second before its end (the songs are 200 seconds long).
    let events = engine_events(&first);
    events.state(EngineState::Ready);
    events.position(flutterplay_platform::PositionSample {
        media_us: 199_000_000,
        clock_ns: 1,
    });
    harness.until("the next song on the second deck", |_| {
        last_load_url(&second).contains("id=s2")
    });
    harness.until("the next song is current", |h| {
        h.player.queue_index == Some(1)
    });
    // The fade ends after its time. Then the core stops the first deck, which loads an empty address.
    harness.until("the stop of the first deck", |_| {
        last_load_url(&first).is_empty()
    });
}

fn sleep_mode(harness: &Harness) -> Option<crate::SleepTimerMode> {
    harness.sleep.map(|state| state.mode)
}

#[test]
fn a_sleep_timer_counts_down_is_cancelled_and_starts_again_with_the_last_minutes() {
    use crate::SleepTimerMode;

    let mut harness = Harness::connected(RecordingTransport::ok());
    harness.until("the first state", |h| h.sleep.is_some());
    assert_eq!(sleep_mode(&harness), Some(SleepTimerMode::Off));
    // The time of 0 minutes becomes 1 minute.
    harness.core.send(Command::StartSleepTimer { minutes: 0 });
    harness.until("the timer", |h| {
        h.sleep.is_some_and(|state| {
            state.mode == SleepTimerMode::Time
                && (59..=60).contains(&state.remaining_seconds)
                && state.last_minutes == 1
        })
    });
    harness.core.send(Command::CancelSleepTimer);
    harness.until("off", |h| {
        h.sleep
            .is_some_and(|state| state.mode == SleepTimerMode::Off && state.remaining_seconds == 0)
    });
    harness
        .core
        .send(Command::StartSleepTimer { minutes: 5000 });
    harness.until("the long timer", |h| {
        h.sleep
            .is_some_and(|state| state.last_minutes == 720 && state.remaining_seconds > 43_000)
    });
    harness.core.send(Command::ToggleSleepTimer);
    harness.until("the toggle cancels", |h| {
        sleep_mode(h) == Some(SleepTimerMode::Off)
    });
    harness.core.send(Command::ToggleSleepTimer);
    harness.until("the toggle starts", |h| {
        sleep_mode(h) == Some(SleepTimerMode::Time)
    });
    // The modes Off and Time cannot start at the end of a song.
    harness.core.send(Command::CancelSleepTimer);
    harness
        .core
        .send(Command::StartSleepTimerAtEnd(SleepTimerMode::Time));
    harness.until("off again", |h| sleep_mode(h) == Some(SleepTimerMode::Off));
}

#[test]
fn a_sleep_timer_at_the_end_of_the_song_stops_the_playback_and_ends() {
    use crate::SleepTimerMode;

    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", &play_queue_answer(&["s1", "s2"], "s1", 0));
    let (mut harness, calls) = Harness::connected_recording(transport, &[], PlayerCaps::default());
    harness.until("the restored queue", |h| h.queue.len() == 2);
    harness.core.send(Command::PlayIndex(0));
    harness.until("the first song", |_| !last_load_url(&calls).is_empty());
    let events = engine_events(&calls);
    events.state(EngineState::Ready);
    harness.until("playing", |h| h.player.playing);
    harness
        .core
        .send(Command::StartSleepTimerAtEnd(SleepTimerMode::EndOfSong));
    harness.until("the mode", |h| {
        sleep_mode(h) == Some(SleepTimerMode::EndOfSong)
    });
    events.state(EngineState::Ended);
    harness.until("the end of the timer", |h| {
        sleep_mode(h) == Some(SleepTimerMode::Off)
    });
    harness.until("stopped", |h| !h.player.playing);
    // The queue goes to the next song and waits there. It does not play it.
    assert_eq!(harness.player.queue_index, Some(1));
}

#[test]
fn a_sleep_timer_that_ends_sends_one_finished_update_and_a_cancel_does_not() {
    use crate::SleepTimerMode;

    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", &play_queue_answer(&["s1", "s2"], "s1", 0));
    let (mut harness, calls) = Harness::connected_recording(transport, &[], PlayerCaps::default());
    harness.until("the restored queue", |h| h.queue.len() == 2);
    harness.core.send(Command::PlayIndex(0));
    harness.until("the first song", |_| !last_load_url(&calls).is_empty());
    let events = engine_events(&calls);
    events.state(EngineState::Ready);
    harness.until("playing", |h| h.player.playing);
    harness
        .core
        .send(Command::StartSleepTimerAtEnd(SleepTimerMode::EndOfSong));
    harness.until("the mode", |h| {
        sleep_mode(h) == Some(SleepTimerMode::EndOfSong)
    });
    events.state(EngineState::Ended);
    harness.until("the finished update", |h| h.sleep_finished == 1);
    assert_eq!(harness.sleep_finished, 1);
    // The controller cleared the flag at the end, so the timer does not set it again.
    harness.until("the flag is clear", |h| !h.player.stop_after_current);

    // A timer that the user cancels ends without the finished update.
    harness.core.send(Command::StartSleepTimer { minutes: 5 });
    harness.until("the time timer", |h| {
        sleep_mode(h) == Some(SleepTimerMode::Time)
    });
    harness.core.send(Command::CancelSleepTimer);
    harness.until("cancelled", |h| sleep_mode(h) == Some(SleepTimerMode::Off));
    assert_eq!(harness.sleep_finished, 1);
}

#[test]
fn a_sleep_timer_at_the_end_of_the_queue_waits_for_the_last_song() {
    use crate::SleepTimerMode;

    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", &play_queue_answer(&["s1", "s2"], "s1", 0));
    let (mut harness, calls) = Harness::connected_recording(transport, &[], PlayerCaps::default());
    harness.until("the restored queue", |h| h.queue.len() == 2);
    harness.core.send(Command::PlayIndex(0));
    harness.until("the first song", |_| !last_load_url(&calls).is_empty());
    let events = engine_events(&calls);
    events.state(EngineState::Ready);
    harness
        .core
        .send(Command::StartSleepTimerAtEnd(SleepTimerMode::EndOfQueue));
    harness.until("the mode", |h| {
        sleep_mode(h) == Some(SleepTimerMode::EndOfQueue)
    });
    // The queue changes to the last song. Now the end of the song is the end of the queue.
    harness.core.send(Command::PlayIndex(1));
    harness.until("the last song", |h| h.player.queue_index == Some(1));
    events.state(EngineState::Ready);
    events.state(EngineState::Ended);
    harness.until("the end of the timer", |h| {
        sleep_mode(h) == Some(SleepTimerMode::Off)
    });
    harness.until("stopped", |h| !h.player.playing);
}

const BOOKMARKS_ANSWER: &str = r#"{"subsonic-response":{"status":"ok","version":"1.16.1","bookmarks":{"bookmark":[{"entry":{"id":"s7","title":"Seven","duration":600},"position":5000,"username":"user","comment":"later","created":"2026-01-01T00:00:00Z","changed":"2026-01-02T00:00:00Z"}]}}}"#;

fn block_on<T>(future: impl std::future::Future<Output = T>) -> T {
    tokio::runtime::Runtime::new()
        .expect("runtime")
        .block_on(future)
}

#[test]
fn a_bookmark_of_the_current_song_goes_to_the_server_and_the_list_changes() {
    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", &play_queue_answer(&["s1"], "s1", 1500));
    transport.route("getBookmarks", BOOKMARKS_ANSWER);
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.until("the position of the restore", |h| {
        h.player.position_ms == 1500
    });
    harness.core.send(Command::BookmarkCurrent {
        comment: "  halfway  ".to_owned(),
    });
    let saves = harness.until_requests("createBookmark", 1);
    assert!(saves[0].contains("id=s1"), "{}", saves[0]);
    assert!(saves[0].contains("position=1500"), "{}", saves[0]);
    assert!(
        saves[0].contains("comment=halfway&") || saves[0].ends_with("comment=halfway"),
        "{}",
        saves[0]
    );
    harness.until("the change of the list", |h| h.bookmark_changes == 1);
    assert!(harness.notices.contains(&crate::NoticeCode::BookmarkSaved));

    let list = block_on(harness.core.bookmarks()).expect("the bookmarks");
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].entry.id, "s7");
    assert_eq!(list[0].position_ms, 5000);
    assert_eq!(list[0].comment, "later");

    harness.core.send(Command::DeleteBookmark {
        song_id: "s7".to_owned(),
    });
    let deletes = harness.until_requests("deleteBookmark", 1);
    assert!(deletes[0].contains("id=s7"), "{}", deletes[0]);
    harness.until("the second change", |h| h.bookmark_changes == 2);
    assert!(
        harness
            .notices
            .contains(&crate::NoticeCode::BookmarkDeleted)
    );
}

#[test]
fn a_refused_bookmark_gives_the_error_and_offline_mode_gives_a_notice() {
    let transport = RecordingTransport::ok();
    transport.route("createBookmark", SERVER_REFUSAL);
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.core.send(Command::CreateBookmark {
        song_id: "s1".to_owned(),
        position_ms: -5,
        comment: String::new(),
    });
    harness.until("the refusal", |h| !h.bookmark_failures.is_empty());
    assert_eq!(harness.bookmark_failures[0].api_code, 70);
    assert_eq!(harness.bookmark_changes, 0);
    // The core sends a negative position as 0.
    assert!(transport.queries_of("createBookmark")[0].contains("position=0"));

    harness.core.send(Command::SetOfflineMode(true));
    harness.until("offline", |h| h.offline.kind == OfflineKind::Manual);
    harness.core.send(Command::DeleteBookmark {
        song_id: "s1".to_owned(),
    });
    harness.until("the notice", |h| {
        h.notices.contains(&crate::NoticeCode::OfflineNotPossible)
    });
    assert!(transport.queries_of("deleteBookmark").is_empty());
    let error = block_on(harness.core.bookmarks()).expect_err("no list in offline mode");
    assert_eq!(error.code, ErrorCode::Offline);
}

#[test]
fn a_bookmark_plays_its_own_song_from_the_position_or_seeks_in_the_current_song() {
    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", &play_queue_answer(&["s1"], "s1", 0));
    let (mut harness, calls) = Harness::connected_recording(transport, &[], PlayerCaps::default());
    harness.until("the restored queue", |h| h.queue.len() == 1);
    let song = flutterplay_types::Song {
        id: "s7".to_owned(),
        title: "Seven".to_owned(),
        duration_ms: 600_000,
        ..flutterplay_types::Song::default()
    };
    harness.core.send(Command::PlayBookmark {
        song: Box::new(song.clone()),
        position_ms: 5000,
    });
    harness.until("the song of the bookmark", |h| {
        h.player.song.as_ref().is_some_and(|song| song.id == "s7") && h.player.position_ms == 5000
    });
    assert!(last_load_url(&calls).contains("id=s7"));
    let loads = calls.lock().expect("lock").loads.len();

    // The song is the current song now: no new load, only a seek and a play.
    harness.core.send(Command::PlayBookmark {
        song: Box::new(song),
        position_ms: 9000,
    });
    harness.until("the new position", |h| h.player.position_ms == 9000);
    assert_eq!(calls.lock().expect("lock").loads.len(), loads);
}

fn play_radio_command(stream_url: &str) -> Command {
    Command::PlayRadio {
        station_id: "r1".to_owned(),
        name: "Radio One".to_owned(),
        stream_url: stream_url.to_owned(),
        cover_art_id: "ra-1".to_owned(),
    }
}

#[test]
fn a_radio_station_plays_from_its_own_address() {
    let (mut harness, calls) =
        Harness::connected_recording(RecordingTransport::ok(), &[], PlayerCaps::default());
    harness.core.send(stream_limit(64));
    harness
        .core
        .send(play_radio_command("  http://radio.example/live  "));
    harness.until("the load", |_| !last_load_url(&calls).is_empty());
    // The stream holds no login data and no limit of the bit rate.
    assert_eq!(last_load_url(&calls), "http://radio.example/live");
    harness.until("the song", |h| h.player.song.is_some());
    let song = harness.player.song.clone().expect("song");
    assert_eq!((song.id.as_str(), song.title.as_str()), ("r1", "Radio One"));
    assert!(song.is_radio());
    assert_eq!(song.cover_art_key(), "ra-1");
    assert_eq!(harness.queue.len(), 1);

    // A station without an id uses its address as the id.
    harness.core.send(Command::PlayRadio {
        station_id: String::new(),
        name: "No id".to_owned(),
        stream_url: "https://radio.example/b".to_owned(),
        cover_art_id: String::new(),
    });
    harness.until("the second song", |h| {
        h.player
            .song
            .as_ref()
            .is_some_and(|song| song.id == "https://radio.example/b")
    });
}

#[test]
fn a_radio_station_needs_a_valid_address_and_the_server() {
    let (mut harness, calls) =
        Harness::connected_recording(RecordingTransport::ok(), &[], PlayerCaps::default());
    for address in ["ftp://radio.example/live", "radio.example", "http://", ""] {
        harness.core.send(play_radio_command(address));
    }
    harness.until("the notices", |h| {
        h.notices
            .iter()
            .filter(|code| **code == crate::NoticeCode::RadioAddressInvalid)
            .count()
            == 4
    });
    harness.core.send(Command::SetOfflineMode(true));
    harness.until("offline", |h| h.offline.kind == OfflineKind::Manual);
    harness
        .core
        .send(play_radio_command("http://radio.example/live"));
    harness.until("the notice for offline mode", |h| {
        h.notices.contains(&crate::NoticeCode::OfflineNotPossible)
    });
    assert!(last_load_url(&calls).is_empty());
    assert!(harness.queue.is_empty());
}

#[test]
fn the_radio_stations_come_from_the_server() {
    let transport = RecordingTransport::ok();
    transport.route(
        "getInternetRadioStations",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","internetRadioStations":{"internetRadioStation":[{"id":"r1","name":"Radio One","streamUrl":"http://radio.example/live","homePageUrl":"http://radio.example"}]}}}"#,
    );
    let harness = Harness::connected(transport);
    let stations = block_on(harness.core.radio_stations()).expect("the stations");
    assert_eq!(stations.len(), 1);
    assert_eq!(stations[0].name, "Radio One");
    assert_eq!(stations[0].stream_url, "http://radio.example/live");
}

#[test]
fn the_flag_stop_after_current_is_set_shows_in_the_player_state_and_stops_the_playback() {
    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", &play_queue_answer(&["s1", "s2"], "s1", 0));
    let (mut harness, calls) = Harness::connected_recording(transport, &[], PlayerCaps::default());
    harness.until("the restored queue", |h| h.queue.len() == 2);
    harness.core.send(Command::PlayIndex(0));
    harness.until("the first song", |_| !last_load_url(&calls).is_empty());
    let events = engine_events(&calls);
    events.state(EngineState::Ready);
    harness.until("playing", |h| h.player.playing);
    assert!(!harness.player.stop_after_current);
    harness.core.send(Command::SetStopAfterCurrent(true));
    harness.until("the flag", |h| h.player.stop_after_current);
    events.state(EngineState::Ended);
    harness.until("stopped", |h| !h.player.playing);
    harness.until("the flag ends", |h| !h.player.stop_after_current);
    assert_eq!(harness.player.queue_index, Some(1));
}

#[test]
fn the_flag_stop_after_current_can_be_taken_away() {
    let mut harness = Harness::connected(RecordingTransport::ok());
    harness.core.send(Command::SetStopAfterCurrent(true));
    harness.until("the flag", |h| h.player.stop_after_current);
    harness.core.send(Command::SetStopAfterCurrent(false));
    harness.until("the flag is off", |h| !h.player.stop_after_current);
}

#[test]
fn a_change_of_the_replay_gain_reaches_the_song_that_plays() {
    use crate::ReplayGainSettings;
    use flutterplay_playback::ReplayGainMode;

    let transport = RecordingTransport::ok();
    transport.route(
        "getPlayQueue",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","playQueue":{"current":"s1","position":0,"entry":[{"id":"s1","title":"One","duration":300,"replayGain":{"trackGain":-6.0,"trackPeak":1.0}}]}}}"#,
    );
    let settings = ReplayGainSettings {
        mode: ReplayGainMode::Track,
        preamp_db: 0.0,
        fallback_db: 0.0,
        prevent_clipping: false,
    };
    let (mut harness, calls) = Harness::connected_recording(
        transport,
        &[Command::SetReplayGain(settings)],
        PlayerCaps::default(),
    );
    harness.until("the queue", |h| h.queue.len() == 1);
    harness.core.send(Command::PlayIndex(0));
    harness.until("the load", |_| !last_load_url(&calls).is_empty());
    assert_eq!(last_load_gain(&calls), Some(-6.0));
    engine_events(&calls).state(EngineState::Ready);
    harness.until("playing", |h| h.player.playing);

    let loads = calls.lock().expect("lock").loads.len();
    harness
        .core
        .send(Command::SetReplayGain(ReplayGainSettings {
            preamp_db: 3.0,
            ..settings
        }));
    harness.until("the live gain", |_| {
        calls.lock().expect("lock").gains.last() == Some(&-3.0)
    });
    // The song does not load again.
    assert_eq!(calls.lock().expect("lock").loads.len(), loads);
}

#[test]
fn a_radio_station_is_checked_and_then_created_changed_and_deleted_on_the_server() {
    use crate::NoticeCode;

    let transport = RecordingTransport::ok();
    let mut harness = Harness::connected(Arc::clone(&transport));
    // The name and the stream address are needed. The home page address must be valid when it is not empty.
    for (name, stream, home) in [
        ("  ", "http://radio.example/live", ""),
        ("Radio", "ftp://radio.example/live", ""),
        ("Radio", "", ""),
    ] {
        harness.core.send(Command::CreateRadioStation {
            name: name.to_owned(),
            stream_url: stream.to_owned(),
            home_page_url: home.to_owned(),
        });
    }
    harness.core.send(Command::CreateRadioStation {
        name: "Radio".to_owned(),
        stream_url: "http://radio.example/live".to_owned(),
        home_page_url: "radio.example".to_owned(),
    });
    harness.until("the notices", |h| {
        h.notices
            .iter()
            .filter(|code| **code == NoticeCode::RadioInputInvalid)
            .count()
            == 3
            && h.notices.contains(&NoticeCode::RadioHomePageInvalid)
    });
    assert!(
        transport
            .queries_of("createInternetRadioStation")
            .is_empty()
    );

    harness.core.send(Command::CreateRadioStation {
        name: "  Radio One ".to_owned(),
        stream_url: " http://radio.example/live ".to_owned(),
        home_page_url: String::new(),
    });
    harness.until("the change", |h| h.radio_changes == 1);
    let calls = transport.queries_of("createInternetRadioStation");
    assert_eq!(calls.len(), 1);
    assert!(calls[0].contains("name=Radio+One&") || calls[0].contains("name=Radio%20One&"));
    assert!(calls[0].contains("streamUrl=http"), "{}", calls[0]);
    assert!(!calls[0].contains("homepageUrl"), "{}", calls[0]);
    assert!(harness.notices.contains(&NoticeCode::RadioStationCreated));

    harness.core.send(Command::UpdateRadioStation {
        id: "r1".to_owned(),
        name: "Radio Two".to_owned(),
        stream_url: "https://radio.example/two".to_owned(),
        home_page_url: "https://radio.example".to_owned(),
    });
    harness.until("the second change", |h| h.radio_changes == 2);
    let calls = transport.queries_of("updateInternetRadioStation");
    assert!(
        calls[0].contains("id=r1") && calls[0].contains("homepageUrl=https"),
        "{}",
        calls[0]
    );
    assert!(
        harness
            .notice_details
            .contains(&(NoticeCode::RadioStationUpdated, "r1".to_owned()))
    );

    // An empty id does nothing.
    harness
        .core
        .send(Command::DeleteRadioStation { id: String::new() });
    harness.core.send(Command::UpdateRadioStation {
        id: String::new(),
        name: "Radio".to_owned(),
        stream_url: "http://radio.example".to_owned(),
        home_page_url: String::new(),
    });
    harness.core.send(Command::DeleteRadioStation {
        id: "r1".to_owned(),
    });
    harness.until("the third change", |h| h.radio_changes == 3);
    assert_eq!(transport.queries_of("deleteInternetRadioStation").len(), 1);
    assert_eq!(transport.queries_of("updateInternetRadioStation").len(), 1);
    assert!(
        harness
            .notice_details
            .contains(&(NoticeCode::RadioStationDeleted, "r1".to_owned()))
    );
}

#[test]
fn a_refused_radio_call_gives_the_error_and_offline_mode_gives_a_notice() {
    let transport = RecordingTransport::ok();
    transport.route("deleteInternetRadioStation", SERVER_REFUSAL);
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.core.send(Command::DeleteRadioStation {
        id: "r1".to_owned(),
    });
    harness.until("the refusal", |h| !h.radio_failures.is_empty());
    assert_eq!(harness.radio_failures[0].api_code, 70);
    assert_eq!(harness.radio_changes, 0);

    harness.core.send(Command::SetOfflineMode(true));
    harness.until("offline", |h| h.offline.kind == OfflineKind::Manual);
    harness.core.send(Command::CreateRadioStation {
        name: "Radio".to_owned(),
        stream_url: "http://radio.example/live".to_owned(),
        home_page_url: String::new(),
    });
    harness.until("the notice", |h| {
        h.notices.contains(&crate::NoticeCode::OfflineNotPossible)
    });
    assert!(
        transport
            .queries_of("createInternetRadioStation")
            .is_empty()
    );
}

/// The core after a restore of three songs and an edit of the queue. The write of the queue waits for its delay.
fn harness_with_an_edited_queue(transport: Arc<RecordingTransport>) -> Harness {
    transport.route(
        "getPlayQueue",
        &play_queue_answer(&["s1", "s2", "s3"], "s2", 1500),
    );
    let mut harness = Harness::connected(transport);
    harness.until("the restored queue", |h| h.queue.len() == 3);
    harness.until("the current song", |h| h.player.queue_index == Some(1));
    let first = harness.queue[0].id;
    harness.core.send(Command::QueueRemove {
        entry_ids: vec![first],
    });
    harness.until("the edit", |h| h.queue.len() == 2);
    harness
}

#[test]
fn the_end_of_the_program_writes_the_queue_at_once() {
    let transport = RecordingTransport::ok();
    let harness = harness_with_an_edited_queue(Arc::clone(&transport));
    let started = Instant::now();
    block_on(harness.core.shutdown());
    assert!(started.elapsed() < Duration::from_millis(1_500));
    let saves = transport.queries_of("savePlayQueue");
    assert_eq!(saves.len(), 1);
    assert!(
        saves[0].contains("id=s2") && saves[0].contains("id=s3") && !saves[0].contains("id=s1"),
        "{}",
        saves[0]
    );
    // A second call after the end does not wait.
    block_on(harness.core.shutdown());
}

#[test]
fn the_end_of_the_program_waits_for_the_answer_of_the_write() {
    let transport = RecordingTransport::ok();
    transport.delay("savePlayQueue", Duration::from_millis(700));
    let harness = harness_with_an_edited_queue(Arc::clone(&transport));
    let started = Instant::now();
    block_on(harness.core.shutdown());
    let waited = started.elapsed();
    assert!(waited >= Duration::from_millis(600), "{waited:?}");
    assert!(waited < Duration::from_millis(1_900), "{waited:?}");
    assert_eq!(transport.queries_of("savePlayQueue").len(), 1);
}

#[test]
fn the_end_of_the_program_waits_only_two_seconds_for_the_write() {
    let transport = RecordingTransport::ok();
    transport.delay("savePlayQueue", Duration::from_secs(6));
    let harness = harness_with_an_edited_queue(Arc::clone(&transport));
    let started = Instant::now();
    block_on(harness.core.shutdown());
    let waited = started.elapsed();
    assert!(waited >= Duration::from_millis(1_500), "{waited:?}");
    assert!(waited < Duration::from_millis(3_500), "{waited:?}");
}

#[test]
fn the_end_of_the_program_without_a_server_does_not_wait() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let platform = Platform {
        tracker_clock: crate::system_tracker_clock(),
        sleep_clock: crate::system_tracker_clock(),
        paths: Arc::new(TempPaths(directory.path().to_path_buf())),
        secrets: Arc::new(MemorySecrets(Mutex::default())),
        player: Box::new(|events| Arc::new(SilentPlayer(events))),
        secondary_player: None,
        transport: Some(RecordingTransport::ok()),
        group: None,
    };
    let (core, _updates) = Core::start(CoreConfig::default(), platform);
    let started = Instant::now();
    block_on(core.shutdown());
    assert!(started.elapsed() < Duration::from_millis(500));
}

#[test]
fn the_end_of_the_program_waits_for_a_play_in_flight() {
    let transport = RecordingTransport::ok();
    transport.route(
        "getPlayQueue",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","playQueue":{"current":"s1","position":0,"entry":[{"id":"s1","title":"One","duration":31}]}}}"#,
    );
    transport.delay("scrobble", Duration::from_millis(900));
    let (mut harness, calls) =
        Harness::connected_recording(Arc::clone(&transport), &[], PlayerCaps::default());
    harness.until("the queue", |h| h.queue.len() == 1);
    harness.core.send(Command::PlayIndex(0));
    harness.until("the load", |_| !last_load_url(&calls).is_empty());
    engine_events(&calls).state(EngineState::Ready);
    // The play counts at half of the song. The fast speed makes the test short.
    harness.core.send(Command::SetSpeed(4.0));
    let counted = |transport: &RecordingTransport| {
        transport
            .queries_of("scrobble")
            .iter()
            .any(|call| call.contains("submission=true"))
    };
    let end = Instant::now() + Duration::from_secs(12);
    while !counted(&transport) {
        assert!(Instant::now() < end, "the play does not count");
        harness.until("an update", |_| true);
        std::thread::sleep(Duration::from_millis(20));
    }
    let started = Instant::now();
    block_on(harness.core.shutdown());
    let waited = started.elapsed();
    assert!(waited >= Duration::from_millis(300), "{waited:?}");
    assert!(waited < Duration::from_millis(1_900), "{waited:?}");
}

#[test]
fn a_cover_comes_from_the_server_once_and_then_from_the_cache_directory() {
    let transport = RecordingTransport::ok();
    transport.route_typed("getCoverArt", "image data", "image/png");
    let harness = Harness::connected(Arc::clone(&transport));
    let first = block_on(harness.core.cover_art("al-1".to_owned(), 128, true)).expect("image");
    assert_eq!(first, b"image data");
    let second = block_on(harness.core.cover_art("al-1".to_owned(), 128, true)).expect("image");
    assert_eq!(second, first);
    assert_eq!(transport.queries_of("getCoverArt").len(), 1);
    let path = block_on(harness.core.cover_art_file("al-1".to_owned(), 128)).expect("a path");
    assert!(path.contains("covers"), "{path}");
    assert_eq!(std::fs::read(&path).expect("file"), b"image data");
    assert_eq!(
        block_on(harness.core.cover_art_file("al-1".to_owned(), 64)),
        None
    );
    let error = block_on(harness.core.cover_art(String::new(), 128, true)).expect_err("no id");
    assert_eq!(error.code, ErrorCode::Api(ErrorKind::Server));
}

#[test]
fn a_cover_without_a_server_is_an_error() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let platform = Platform {
        tracker_clock: crate::system_tracker_clock(),
        sleep_clock: crate::system_tracker_clock(),
        paths: Arc::new(TempPaths(directory.path().to_path_buf())),
        secrets: Arc::new(MemorySecrets(Mutex::default())),
        player: Box::new(|events| Arc::new(SilentPlayer(events))),
        secondary_player: None,
        transport: Some(RecordingTransport::ok()),
        group: None,
    };
    let (core, _updates) = Core::start(CoreConfig::default(), platform);
    let error = block_on(core.cover_art("al-1".to_owned(), 64, true)).expect_err("no server");
    assert_eq!(error.code, ErrorCode::NoServer);
    assert_eq!(block_on(core.cover_art_file("al-1".to_owned(), 64)), None);
}

fn directory_text(directory: &tempfile::TempDir, name: &str) -> String {
    directory.path().join(name).display().to_string()
}

#[test]
fn a_pin_without_a_folder_waits_and_starts_when_the_folder_is_confirmed() {
    use crate::{NoticeCode, PinKind, PinRequest, RootProblem};

    let transport = RecordingTransport::ok();
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.until("the downloads", |h| !h.downloads.storage_chosen);
    harness.core.send(Command::Pin {
        kind: PinKind::Album,
        item_id: "al1".to_owned(),
    });
    harness.until("the notice", |h| {
        h.notices.contains(&NoticeCode::FolderChoiceNeeded)
    });
    harness.until("the held pin", |h| {
        h.downloads.pending_pin
            == Some(PinRequest {
                kind: PinKind::Album,
                item_id: "al1".to_owned(),
            })
    });
    assert!(transport.queries_of("getAlbum").is_empty());

    // The core keeps only the last request.
    harness.core.send(Command::Pin {
        kind: PinKind::Playlist,
        item_id: "pl1".to_owned(),
    });
    harness.until("the last pin", |h| {
        h.downloads
            .pending_pin
            .as_ref()
            .is_some_and(|request| request.item_id == "pl1")
    });

    // A folder that is not usable keeps the request and the choice.
    harness.core.send(Command::ConfirmFolder {
        directory: "relative/path".to_owned(),
    });
    harness.until("the problem", |h| !h.folder_problems.is_empty());
    assert_eq!(harness.folder_problems, [RootProblem::NotAbsolute]);
    assert!(harness.downloads.pending_pin.is_some());
    assert!(!harness.downloads.storage_chosen);

    harness.core.send(Command::Pin {
        kind: PinKind::Album,
        item_id: "al1".to_owned(),
    });
    let folder = directory_text(&harness._paths, "offline files");
    harness.core.send(Command::ConfirmFolder {
        directory: folder.clone(),
    });
    harness.until("the settings", |h| !h.stored_settings.is_empty());
    let stored = &harness.stored_settings[0];
    assert_eq!(stored.storage_directory, folder);
    assert!(stored.storage_chosen);
    harness.until("the chosen folder", |h| {
        h.downloads.storage_chosen && h.downloads.pending_pin.is_none()
    });
    // The pin that waited has started.
    harness.until_requests("getAlbum", 1);
}

#[test]
fn the_default_folder_is_stored_as_an_empty_text_and_a_cancel_drops_the_request() {
    use crate::PinKind;

    let mut harness = Harness::connected(RecordingTransport::ok());
    harness.until("the downloads", |h| !h.downloads.storage_chosen);
    harness.core.send(Command::Pin {
        kind: PinKind::Song,
        item_id: "s1".to_owned(),
    });
    harness.until("the held pin", |h| h.downloads.pending_pin.is_some());
    harness.core.send(Command::CancelFolderChoice);
    harness.until("no held pin", |h| h.downloads.pending_pin.is_none());

    // An unpin of the song that waits drops the request too.
    harness.core.send(Command::Pin {
        kind: PinKind::Song,
        item_id: "s2".to_owned(),
    });
    harness.until("the held pin", |h| h.downloads.pending_pin.is_some());
    harness.core.send(Command::Unpin {
        kind: PinKind::Song,
        item_id: "s2".to_owned(),
    });
    harness.until("no held pin", |h| h.downloads.pending_pin.is_none());

    let default_folder = directory_text(&harness._paths, "data/offline");
    harness.core.send(Command::ConfirmFolder {
        directory: format!("{default_folder}/"),
    });
    harness.until("the settings", |h| !h.stored_settings.is_empty());
    assert_eq!(harness.stored_settings[0].storage_directory, "");
    assert!(harness.stored_settings[0].storage_chosen);
}

#[test]
fn the_offline_files_move_to_a_new_folder_and_the_new_folder_goes_to_the_ui() {
    use crate::StorageMoveError;

    let mut harness = Harness::connected(RecordingTransport::ok());
    harness.until("the downloads", |_| true);
    // Before the first choice the change is the choice.
    let first = directory_text(&harness._paths, "first");
    harness.core.send(Command::ChangeStorageDirectory {
        directory: first.clone(),
    });
    harness.until("the first choice", |h| !h.stored_settings.is_empty());
    assert_eq!(harness.stored_settings[0].storage_directory, first);
    assert!(harness.move_results.is_empty());

    let second = directory_text(&harness._paths, "second");
    harness.core.send(Command::ChangeStorageDirectory {
        directory: second.clone(),
    });
    harness.until("the move", |h| !h.move_results.is_empty());
    assert_eq!(
        harness.move_results[0],
        (true, false, StorageMoveError::None)
    );
    harness.until("the new folder", |h| h.stored_settings.len() == 2);
    assert_eq!(harness.stored_settings[1].storage_directory, second);
    assert!(!harness.downloads.moving);

    // The same folder, and a folder inside the folder, do not start a move.
    for (directory, expected) in [
        (second.clone(), StorageMoveError::SameFolder),
        (format!("{second}/inner"), StorageMoveError::Nested),
        ("relative".to_owned(), StorageMoveError::NotAbsolute),
    ] {
        let before = harness.move_results.len();
        harness
            .core
            .send(Command::ChangeStorageDirectory { directory });
        harness.until("the refusal", |h| h.move_results.len() == before + 1);
        assert_eq!(harness.move_results[before], (false, false, expected));
    }
    assert_eq!(harness.stored_settings.len(), 2);
    harness.core.send(Command::CancelStorageMove);
}

#[test]
fn a_redownload_without_songs_says_that_nothing_is_to_do() {
    use crate::NoticeCode;

    let mut harness = Harness::connected(RecordingTransport::ok());
    harness.core.send(Command::RedownloadAll);
    harness.until("the notice", |h| {
        h.notices.contains(&NoticeCode::RedownloadNothingToDo)
    });
}

#[test]
fn a_song_file_that_is_gone_is_reported_and_the_song_streams() {
    use std::collections::HashMap;

    let mut harness = Harness::connected(RecordingTransport::ok());
    let folder = directory_text(&harness._paths, "offline files");
    harness.core.send(Command::ConfirmFolder {
        directory: folder.clone(),
    });
    harness.until("the folder", |h| h.downloads.storage_chosen);
    let server = harness.core.current_server().expect("a server");
    let downloads = server.downloads.clone().expect("the downloads");
    let relative = flutterplay_offline::OfflineStorage::relative_song_path("s1", "mp3");
    downloads
        .local_files()
        .set_files(HashMap::from([("s1".to_owned(), relative.clone())]));
    let path = downloads.local_files().song_path("s1");
    assert!(path.starts_with(&folder), "{path}");
    let song = flutterplay_types::Song {
        id: "s1".to_owned(),
        ..flutterplay_types::Song::default()
    };
    let shared = harness.core.shared_handle();
    // The index lists a file that is not on the disk.
    assert_eq!(shared.local_file(&song), "");
    assert!(!downloads.local_files().has_song("s1"));

    downloads
        .local_files()
        .set_files(HashMap::from([("s1".to_owned(), relative)]));
    std::fs::create_dir_all(std::path::Path::new(&path).parent().expect("folder")).expect("dir");
    std::fs::write(&path, b"audio").expect("file");
    assert_eq!(shared.local_file(&song), path);
    // A radio item and an unknown song have no file.
    assert_eq!(shared.local_file(&flutterplay_types::Song::default()), "");
}

const LRCLIB_SYNCED: &str = r#"{"syncedLyrics":"[00:01.00]from lrclib\n[00:02.00]second","plainLyrics":"from lrclib\nsecond"}"#;
const LRCLIB_PLAIN: &str = r#"{"syncedLyrics":null,"plainLyrics":"plain one\nplain two"}"#;

/// A server that has the extension for the structured call, and answers it with `answer`.
fn lyrics_transport(answer: &str) -> Arc<RecordingTransport> {
    let transport = RecordingTransport::ok();
    transport.route("getOpenSubsonicExtensions", EXTENSIONS);
    transport.route("getLyricsBySongId", answer);
    transport
}

#[test]
fn lrclib_is_not_asked_while_the_setting_is_off_and_a_server_answer_wins() {
    let transport = lyrics_transport(NO_LYRICS);
    transport.route("get", LRCLIB_SYNCED);
    let harness = Harness::connected(Arc::clone(&transport));
    assert_eq!(find_lyrics(&harness, "s1"), crate::LyricsResult::NotFound);
    assert!(transport.queries_of("get").is_empty());

    // The lyrics of the server win over lrclib.net.
    harness.core.send(Command::SetLookupOnLrclib(true));
    transport.route("getLyricsBySongId", SYNCED_LYRICS);
    let crate::LyricsResult::Found(lyrics) = find_lyrics(&harness, "s2") else {
        panic!("the lyrics are found");
    };
    assert_eq!(lyrics.source, crate::LyricsSource::Server);
    assert!(transport.queries_of("get").is_empty());
}

#[test]
fn lrclib_gets_only_the_song_data_and_gives_synced_or_plain_lyrics() {
    let transport = lyrics_transport(NO_LYRICS);
    transport.route("get", LRCLIB_SYNCED);
    let harness = Harness::connected(Arc::clone(&transport));
    harness.core.send(Command::SetLookupOnLrclib(true));
    let crate::LyricsResult::Found(lyrics) = find_lyrics(&harness, "s1") else {
        panic!("the lyrics are found");
    };
    assert_eq!(lyrics.source, crate::LyricsSource::Lrclib);
    assert!(lyrics.synced);
    assert_eq!(lyrics.lines[0].text, "from lrclib");
    let requests = transport.requests_of("get");
    assert_eq!(requests.len(), 1);
    let url = &requests[0].url;
    assert_eq!(url.host_str(), Some("lrclib.net"));
    assert_eq!(url.scheme(), "https");
    let query = url.query().unwrap_or_default();
    assert!(query.contains("artist_name=Some+Artist"), "{query}");
    assert!(query.contains("track_name=Some+Title"), "{query}");
    assert!(query.contains("album_name=Some+Album"), "{query}");
    assert!(query.contains("duration=216"), "{query}");
    // No secret of the server goes to the service.
    for secret in ["password", "user", "music.example", "&t=", "&s=", "u="] {
        assert!(!url.as_str().contains(secret), "{secret}: {url}");
    }
    assert!(!requests[0].follow_redirects);
    assert!(requests[0].headers.iter().all(|(name, _)| {
        !name.eq_ignore_ascii_case("authorization") && !name.eq_ignore_ascii_case("cookie")
    }));

    transport.route("get", LRCLIB_PLAIN);
    let crate::LyricsResult::Found(plain) = find_lyrics(&harness, "s2") else {
        panic!("the lyrics are found");
    };
    assert!(!plain.synced);
    assert_eq!(plain.lines.len(), 2);
}

#[test]
fn lrclib_not_found_is_kept_and_an_error_or_a_redirect_is_not() {
    let transport = lyrics_transport(NO_LYRICS);
    transport.route_status("get", "", 404);
    let harness = Harness::connected(Arc::clone(&transport));
    harness.core.send(Command::SetLookupOnLrclib(true));
    assert_eq!(find_lyrics(&harness, "s1"), crate::LyricsResult::NotFound);
    assert_eq!(find_lyrics(&harness, "s1"), crate::LyricsResult::NotFound);
    assert_eq!(transport.queries_of("get").len(), 1);

    transport.route_status("get", "{}", 500);
    assert_eq!(find_lyrics(&harness, "s2"), crate::LyricsResult::Failed);
    assert_eq!(find_lyrics(&harness, "s2"), crate::LyricsResult::Failed);
    assert_eq!(transport.queries_of("get").len(), 3);

    // A redirect is a failure and is not kept.
    transport.route_status("get", LRCLIB_SYNCED, 200);
    transport.answer_from("get", "https://elsewhere.example/api/get");
    assert_eq!(find_lyrics(&harness, "s3"), crate::LyricsResult::Failed);

    // An instrumental song has no lyrics.
    transport.route("get", r#"{"instrumental":true,"plainLyrics":"x"}"#);
    assert_eq!(find_lyrics(&harness, "s4"), crate::LyricsResult::Failed);
}

#[test]
fn a_server_error_is_not_kept_and_lrclib_is_not_asked() {
    let transport = lyrics_transport(SERVER_REFUSAL);
    transport.route("get", LRCLIB_SYNCED);
    let harness = Harness::connected(Arc::clone(&transport));
    harness.core.send(Command::SetLookupOnLrclib(true));
    assert_eq!(find_lyrics(&harness, "s1"), crate::LyricsResult::Failed);
    assert!(transport.queries_of("get").is_empty());
    transport.route("getLyricsBySongId", SYNCED_LYRICS);
    assert!(matches!(
        find_lyrics(&harness, "s1"),
        crate::LyricsResult::Found(_)
    ));
}

#[test]
fn a_change_of_the_setting_makes_the_core_forget_the_none_entries() {
    let transport = lyrics_transport(NO_LYRICS);
    transport.route("get", LRCLIB_SYNCED);
    let harness = Harness::connected(Arc::clone(&transport));
    assert_eq!(find_lyrics(&harness, "s1"), crate::LyricsResult::NotFound);
    harness.core.send(Command::SetLookupOnLrclib(true));
    // The command runs on the actor. The lookup that follows asks again.
    let end = Instant::now() + WAIT;
    loop {
        if matches!(find_lyrics(&harness, "s1"), crate::LyricsResult::Found(_)) {
            break;
        }
        assert!(Instant::now() < end, "the setting does not reach the core");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(transport.queries_of("get").len(), 1);
}

#[test]
fn a_lookup_in_flight_starts_again_when_the_setting_changes() {
    for turned_on in [true, false] {
        let transport = lyrics_transport(NO_LYRICS);
        transport.route("get", LRCLIB_SYNCED);
        transport.delay("getLyricsBySongId", Duration::from_millis(600));
        let mut harness = if turned_on {
            Harness::connected(Arc::clone(&transport))
        } else {
            Harness::connected_with(Arc::clone(&transport), &[Command::SetLookupOnLrclib(true)])
        };
        let core = harness.core.clone();
        let runtime = tokio::runtime::Runtime::new().expect("runtime");
        let lookup = runtime.spawn(async move { core.lyrics(lyrics_request("s1")).await });
        // The server call is on its way. The setting changes before it ends.
        harness.until_requests("getLyricsBySongId", 1);
        harness.core.send(Command::SetLookupOnLrclib(turned_on));
        let result = runtime
            .block_on(lookup)
            .expect("the task ends")
            .expect("answer");
        if turned_on {
            // The core drops the "none" of the old setting. The new lookup asks lrclib.net.
            assert!(
                matches!(result, crate::LyricsResult::Found(_)),
                "{result:?}"
            );
        } else {
            // The core drops the lrclib.net lyrics of the old setting.
            assert_eq!(result, crate::LyricsResult::NotFound);
        }
    }
}

#[test]
fn a_lookup_right_after_the_setting_uses_the_new_setting() {
    // The "none" of the cache is from the setting that was off. The lookup that starts at once after the setting uses the new one.
    let transport = lyrics_transport(NO_LYRICS);
    transport.route("get", LRCLIB_SYNCED);
    let harness = Harness::connected(Arc::clone(&transport));
    assert_eq!(find_lyrics(&harness, "s1"), crate::LyricsResult::NotFound);
    harness.core.send(Command::SetLookupOnLrclib(true));
    let crate::LyricsResult::Found(lyrics) = find_lyrics(&harness, "s1") else {
        panic!("the lyrics of lrclib.net are found");
    };
    assert_eq!(lyrics.source, crate::LyricsSource::Lrclib);
}

#[test]
fn lrclib_uses_the_address_of_the_configuration() {
    let transport = lyrics_transport(NO_LYRICS);
    transport.route("get", LRCLIB_SYNCED);
    let config = CoreConfig {
        lrclib_address: Some("http://127.0.0.1:9/lrc".to_owned()),
        ..CoreConfig::default()
    };
    let harness = Harness::connected_with_config_and_default_player(Arc::clone(&transport), config);
    harness.core.send(Command::SetLookupOnLrclib(true));
    assert!(matches!(
        find_lyrics(&harness, "s1"),
        crate::LyricsResult::Found(_)
    ));
    let requests = transport.requests_of("get");
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].url.host_str(), Some("127.0.0.1"));
    assert_eq!(requests[0].url.scheme(), "http");
    assert_eq!(requests[0].url.path(), "/lrc/api/get");
}

/// Put a record of lyrics into the offline cache of the library, as the downloader does for a pinned song.
fn store_offline_lyrics(harness: &Harness, song_id: &str, found: bool) {
    let server = harness.core.current_server().expect("a server");
    let id = song_id.to_owned();
    block_on(server.library.run(move |store| {
        let offline = flutterplay_offline::OfflineStore::new(store);
        offline.pin_song(&id, "Song", "")?;
        let lyrics = flutterplay_types::StructuredLyrics {
            synced: true,
            lines: vec![flutterplay_types::LyricLine {
                start_ms: 1000,
                text: "offline line".to_owned(),
                cues: Vec::new(),
            }],
            ..flutterplay_types::StructuredLyrics::default()
        };
        offline.set_lyrics(&id, found.then_some(&lyrics), "lrclib")?;
        Ok(())
    }))
    .expect("the record is stored");
    // The manager reads the index of the records when the core sets a server.
    let downloads = server.downloads.clone().expect("the downloads");
    downloads.set_server(
        Some(server.library.handle()),
        Some(Arc::clone(&server.subsonic)),
        None,
        "profile",
    );
    let end = Instant::now() + WAIT;
    while block_on(downloads.look_up_lyrics(song_id)).is_none() {
        assert!(Instant::now() < end, "the index does not show the record");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn the_offline_cache_answers_before_the_server_and_in_offline_mode() {
    let transport = lyrics_transport(SYNCED_LYRICS);
    transport.route("get", LRCLIB_SYNCED);
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.core.send(Command::SetLookupOnLrclib(true));
    store_offline_lyrics(&harness, "s1", true);
    store_offline_lyrics(&harness, "s2", false);
    let crate::LyricsResult::Found(lyrics) = find_lyrics(&harness, "s1") else {
        panic!("the lyrics are found");
    };
    assert_eq!(lyrics.source, crate::LyricsSource::Lrclib);
    assert_eq!(lyrics.lines[0].text, "offline line");
    // A record "none" ends the lookup: no server call and no lrclib.net call.
    assert_eq!(find_lyrics(&harness, "s2"), crate::LyricsResult::NotFound);
    assert!(transport.queries_of("getLyricsBySongId").is_empty());
    assert!(transport.queries_of("get").is_empty());

    // In offline mode a song without a record gives a failure, and a song with a record gives its lyrics.
    harness.core.send(Command::SetOfflineMode(true));
    harness.until("offline", |h| h.offline.kind == OfflineKind::Manual);
    assert_eq!(find_lyrics(&harness, "s9"), crate::LyricsResult::Failed);
    assert_eq!(find_lyrics(&harness, "s2"), crate::LyricsResult::NotFound);
    assert!(transport.queries_of("get").is_empty());
}

#[test]
fn the_downloader_gets_the_lyrics_of_the_core_with_the_source() {
    use flutterplay_offline::{LyricsFetchOutcome, LyricsFetcher};

    let transport = lyrics_transport(NO_LYRICS);
    transport.route("get", LRCLIB_SYNCED);
    let harness = Harness::connected(Arc::clone(&transport));
    harness.core.send(Command::SetLookupOnLrclib(true));
    let fetcher =
        crate::lyrics::OfflineLyricsFetcher::new(Arc::downgrade(&harness.core.shared_handle()));
    let request = |song_id: &str| flutterplay_offline::LyricsRequest {
        song_id: song_id.to_owned(),
        artist: "Some Artist".to_owned(),
        title: "Some Title".to_owned(),
        album: "Some Album".to_owned(),
        duration_ms: 1000,
    };
    // The setting reaches the actor after the command: ask until the lookup uses it.
    let end = Instant::now() + WAIT;
    let outcome = loop {
        let outcome = block_on(fetcher.fetch(request("s1")));
        if matches!(outcome, LyricsFetchOutcome::Found { .. }) {
            break outcome;
        }
        assert!(Instant::now() < end, "{outcome:?}");
        std::thread::sleep(Duration::from_millis(20));
    };
    let LyricsFetchOutcome::Found { lyrics, source } = outcome else {
        panic!("found");
    };
    assert_eq!(source, "lrclib");
    assert!(lyrics.synced);
    assert_eq!(lyrics.lines.len(), 2);
    transport.route_status("get", "", 404);
    harness.core.send(Command::SetLookupOnLrclib(false));
    harness.core.send(Command::SetLookupOnLrclib(true));
    let end = Instant::now() + WAIT;
    while block_on(fetcher.fetch(request("s2"))) != LyricsFetchOutcome::NotFound {
        assert!(Instant::now() < end, "no answer");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn group_song(id: &str) -> flutterplay_types::Song {
    flutterplay_types::Song {
        id: id.to_owned(),
        title: format!("Title {id}"),
        artist_name: "Artist".to_owned(),
        album_name: "Album".to_owned(),
        duration_ms: 200_000,
        ..flutterplay_types::Song::default()
    }
}

/// A host and a member on the loopback address. Both have the sim player and the same clock.
struct GroupPair {
    host: Harness,
    host_player: SimPlayer,
    member: Harness,
    member_player: SimPlayer,
}

impl GroupPair {
    /// The host has a group with the name "Group" and the mode of the argument, and the member has joined it.
    fn joined(mode: crate::GroupMode) -> Self {
        Self::joined_timed(mode, 1)
    }

    /// Like `joined`, with play trackers that run `tracker_factor` times faster than the real time.
    fn joined_timed(mode: crate::GroupMode, tracker_factor: u32) -> Self {
        let clock = TestClock::new();
        let (mut host, host_player) =
            Harness::connected_group_timed(queue_of_two(), &clock, None, tracker_factor);
        let (mut member, member_player) =
            Harness::connected_group_timed(RecordingTransport::ok(), &clock, None, tracker_factor);
        host.core.send(Command::GroupHost {
            group_name: "Group".to_owned(),
            display_name: "Host".to_owned(),
            mode,
            port: 0,
        });
        host.until("the group of the host", |h| {
            h.group.in_group && h.group.port != 0 && !h.group.join_key.is_empty()
        });
        member.core.send(Command::GroupJoin {
            address: "127.0.0.1".to_owned(),
            port: host.group.port,
            key: host.group.join_key.clone(),
            name: "Member".to_owned(),
        });
        member.until("the member in the group", |h| {
            h.group.in_group && h.group.members.len() == 2
        });
        host.until("two members", |h| h.group.members.len() == 2);
        Self {
            host,
            host_player,
            member,
            member_player,
        }
    }
}

#[test]
fn a_member_joins_a_host_and_both_play_the_same_song_in_step() {
    let mut pair = GroupPair::joined(crate::GroupMode::Equal);
    assert_eq!(pair.host.group.role, crate::GroupRole::Host);
    assert_eq!(pair.member.group.role, crate::GroupRole::Member);
    assert_eq!(pair.host.group.group_name, "Group");
    assert_eq!(pair.member.group.group_name, "Group");
    assert!(pair.member.group.join_key.is_empty());
    assert!(
        !pair
            .host
            .group_events
            .contains(&crate::GroupEvent::Unavailable)
    );
    // The own queue of the host waits aside.
    assert!(pair.host.group.queue.is_empty());

    pair.host.core.send(Command::PlayBookmark {
        song: Box::new(group_song("g1")),
        position_ms: 0,
    });
    pair.member
        .until("the queue of the group", |h| h.group.queue.len() == 1);
    assert_eq!(pair.member.group.queue[0].song.song_id, "g1");
    assert_eq!(pair.member.group.queue[0].song.title, "Title g1");
    assert_eq!(pair.member.group.queue[0].added_by, "Host");
    let (host_player, member_player) = (&pair.host_player, &pair.member_player);
    pair.member.until("the player of the member", |_| {
        member_player.state() == SimState::Playing && host_player.state() == SimState::Playing
    });
    assert!(
        member_player
            .loads()
            .iter()
            .any(|url| url.contains("id=g1")),
        "{:?}",
        member_player.loads()
    );
    pair.host
        .until("the current item", |h| h.group.current_item_id != 0);
    pair.member.until("the current item of the member", |h| {
        h.group.current_item_id != 0
    });
    assert_eq!(
        pair.member.group.current_item_id,
        pair.host.group.current_item_id
    );
    assert!(pair.member.group.playing);
    // Both players are in step.
    std::thread::sleep(Duration::from_millis(1_500));
    let distance = (host_player.position_ms() - member_player.position_ms()).abs();
    assert!(distance < 500, "the players are {distance} ms apart");
    assert!((member_player.speed() - 1.0).abs() < 0.1);

    // A pause of the host stops both players.
    pair.host.core.send(Command::Pause);
    pair.member.until("the pause", |_| {
        member_player.state() == SimState::Paused && host_player.state() == SimState::Paused
    });
    pair.member
        .until("the state of the member", |h| !h.group.playing);
}

#[test]
fn leaving_ends_the_group_for_the_member_and_gives_the_queue_back() {
    let mut pair = GroupPair::joined(crate::GroupMode::Equal);
    pair.member.core.send(Command::GroupLeave);
    pair.member.until("the member out", |h| !h.group.in_group);
    assert_eq!(pair.member.group.role, crate::GroupRole::None);
    pair.host
        .until("one member", |h| h.group.members.len() == 1);
    assert!(pair.host.group.in_group);
    pair.host.core.send(Command::GroupLeave);
    pair.host.until("the host out", |h| !h.group.in_group);
    // The own queue of the host comes back, paused at its old position.
    pair.host.until("the own queue", |h| h.queue.len() == 2);
    assert!(!pair.host.player.playing);
    assert!(
        !pair
            .host
            .group_events
            .iter()
            .any(|event| matches!(event, crate::GroupEvent::HostFailed))
    );
}

#[test]
fn a_wrong_key_gives_a_failed_join_and_no_group() {
    let pair = GroupPair::joined(crate::GroupMode::Equal);
    let (mut other, _player) =
        Harness::connected_group(RecordingTransport::ok(), &TestClock::new());
    other.core.send(Command::GroupJoin {
        address: "127.0.0.1".to_owned(),
        port: pair.host.group.port,
        key: "wrong".to_owned(),
        name: "Other".to_owned(),
    });
    other.until("the failed join", |h| {
        h.group_events
            .iter()
            .any(|event| matches!(event, crate::GroupEvent::JoinFailed(_)))
    });
    assert!(!other.group.in_group);
    assert_eq!(pair.host.group.members.len(), 2);
}

/// Put songs into the library cache of a core. The commands with song ids then find them.
fn fill_library(harness: &Harness, ids: &[&str]) {
    let songs: Vec<flutterplay_types::Song> = ids.iter().map(|id| group_song(id)).collect();
    let server = harness.core.current_server().expect("a set-up server");
    server
        .library
        .run_now(move |store| store.upsert_songs(&songs, 1))
        .expect("the songs are stored");
}

#[test]
fn the_host_changes_the_mode_and_a_member_cannot_control_in_mode_two() {
    let mut pair = GroupPair::joined(crate::GroupMode::HostControl);
    pair.member.until("the mode", |h| {
        h.group.mode == crate::GroupMode::HostControl
    });
    assert!(!pair.member.group.can_control);
    assert!(pair.host.group.can_control);
    pair.member.core.send(Command::Resume);
    pair.member.until("the refusal", |h| {
        h.group_events.iter().any(|event| {
            matches!(
                event,
                crate::GroupEvent::CommandRefused {
                    reason: crate::GroupCommandResult::NotAllowed,
                    ..
                }
            )
        })
    });
    pair.host
        .core
        .send(Command::GroupSetMode(crate::GroupMode::Equal));
    pair.member.until("the new mode", |h| {
        h.group.mode == crate::GroupMode::Equal && h.group.can_control
    });
}

#[test]
fn the_mute_and_the_latency_offset_stay_on_the_device_and_the_offset_is_limited() {
    let mut pair = GroupPair::joined(crate::GroupMode::Equal);
    pair.member.core.send(Command::GroupSetMute(true));
    pair.member.core.send(Command::GroupSetLatencyOffset(5000));
    pair.member.until("the settings", |h| {
        h.group.muted && h.group.latency_offset_ms == 2000
    });
    pair.host.core.send(Command::GroupSetLatencyOffset(-5000));
    pair.host.until("the offset of the host", |h| {
        h.group.latency_offset_ms == -2000
    });
    assert!(!pair.host.group.muted);
    pair.member.core.send(Command::GroupSetMute(false));
    pair.member.until("no mute", |h| !h.group.muted);
}

#[test]
fn the_host_removes_a_member_with_a_kick() {
    let mut pair = GroupPair::joined(crate::GroupMode::Equal);
    let key = pair.host.group.join_key.clone();
    let member_id = pair.member.group.self_id;
    assert_ne!(member_id, 0);
    pair.host.core.send(Command::GroupKick { member_id });
    pair.member.until("the end of the session", |h| {
        h.group_events
            .contains(&crate::GroupEvent::SessionEnded(crate::GroupError::Kicked))
    });
    pair.member.until("out of the group", |h| !h.group.in_group);
    pair.host
        .until("one member", |h| h.group.members.len() == 1);
    // The join key changes after a kick.
    pair.host.until("the new key", |h| {
        h.group.join_key != key && !h.group.join_key.is_empty()
    });
}

#[test]
fn songs_go_to_the_queue_of_the_group_and_edits_follow_the_group() {
    let mut pair = GroupPair::joined(crate::GroupMode::Equal);
    fill_library(&pair.host, &["l1", "l2", "l3"]);
    fill_library(&pair.member, &["l1", "l2", "l3"]);
    pair.host.core.send(Command::QueueAppend {
        song_ids: vec!["l1".to_owned(), "l2".to_owned()],
    });
    pair.member.until("the songs", |h| h.group.queue.len() == 2);
    // The play next of a member goes to the host, after the current song.
    pair.member.core.send(Command::QueuePlayNext {
        song_ids: vec!["l3".to_owned()],
    });
    pair.host.until("three songs", |h| h.group.queue.len() == 3);
    let ids = |harness: &Harness| -> Vec<String> {
        harness
            .group
            .queue
            .iter()
            .map(|item| item.song.song_id.clone())
            .collect()
    };
    assert_eq!(ids(&pair.host), ["l3", "l1", "l2"]);
    // The queue of the player shows the same songs.
    pair.host.until("the player queue", |h| h.queue.len() == 3);
    // An edit of the local queue goes to the group.
    let entry = pair.host.queue[0].id;
    pair.host.core.send(Command::QueueRemove {
        entry_ids: vec![entry],
    });
    pair.member
        .until("one song less", |h| h.group.queue.len() == 2);
    assert_eq!(ids(&pair.member), ["l1", "l2"]);
    let first = pair.member.group.queue[0].item_id;
    pair.member.core.send(Command::GroupMove {
        item_id: first,
        after_item_id: pair.member.group.queue[1].item_id,
    });
    pair.host.until("the move", |h| ids(h) == ["l2", "l1"]);
    pair.host.core.send(Command::GroupClear);
    pair.member.until("the clear", |h| h.group.queue.is_empty());
}

#[test]
fn a_suggestion_of_a_member_goes_to_the_host_who_accepts_it() {
    let mut pair = GroupPair::joined(crate::GroupMode::HostControl);
    fill_library(&pair.member, &["l1"]);
    pair.member.core.send(Command::GroupSuggest {
        song: Box::new(group_song("l1")),
    });
    pair.host
        .until("the suggestion", |h| h.group.suggestions.len() == 1);
    assert_eq!(pair.host.group.suggestions[0].member_name, "Member");
    assert_eq!(pair.host.group.suggestions[0].song.song_id, "l1");
    let id = pair.host.group.suggestions[0].suggestion_id;
    pair.host.core.send(Command::GroupAccept {
        suggestion_id: id,
        at_end: true,
    });
    pair.member
        .until("the song in the queue", |h| h.group.queue.len() == 1);
    pair.member
        .until("no suggestion", |h| h.group.suggestions.is_empty());
    pair.host.until("the event of the suggestion", |h| {
        h.group_events
            .iter()
            .any(|event| matches!(event, crate::GroupEvent::SuggestionAdded(_)))
    });
}

#[test]
fn the_search_lists_the_groups_that_the_platform_finds() {
    let clock = TestClock::new();
    let browser = Arc::new(crate::group_sim::FakeBrowser::default());
    let (mut harness, _player) = Harness::connected_group_with(
        RecordingTransport::ok(),
        &clock,
        Some(Arc::clone(&browser) as Arc<dyn flutterplay_platform::DiscoveryBrowser>),
    );
    harness.core.send(Command::GroupStartBrowsing);
    let waiting = Arc::clone(&browser);
    harness.until("the search", |_| waiting.running());
    let record = flutterplay_group_discovery::record::GroupRecord {
        name: "Evening".to_owned(),
        group_id: vec![7; 16],
        member_count: 3,
        ..Default::default()
    };
    browser.find(flutterplay_platform::DiscoveredService {
        key: "evening".to_owned(),
        host_name: "host.local".to_owned(),
        addresses: vec!["192.168.1.5".parse().expect("an address")],
        port: 4444,
        txt: flutterplay_group_discovery::record::to_txt(&record).expect("a record"),
    });
    harness.until("the group", |h| h.found.len() == 1);
    assert_eq!(harness.found[0].name, "Evening");
    assert_eq!(harness.found[0].port, 4444);
    assert_eq!(harness.found[0].member_count, 3);
    assert_eq!(harness.found[0].status, crate::FoundGroupStatus::Joinable);
    assert_eq!(harness.found[0].host_name, "host.local");
    assert_eq!(
        harness.found[0].protocol_version,
        flutterplay_group_discovery::record::RECORD_VERSION
    );
    harness.core.send(Command::GroupStopBrowsing);
    harness.until("the end of the search", |_| !browser.running());
}

#[test]
fn a_group_without_a_name_is_listed_by_its_host_name() {
    let clock = TestClock::new();
    let browser = Arc::new(crate::group_sim::FakeBrowser::default());
    let (mut harness, _player) = Harness::connected_group_with(
        RecordingTransport::ok(),
        &clock,
        Some(Arc::clone(&browser) as Arc<dyn flutterplay_platform::DiscoveryBrowser>),
    );
    harness.core.send(Command::GroupStartBrowsing);
    let waiting = Arc::clone(&browser);
    harness.until("the search", |_| waiting.running());
    let record = flutterplay_group_discovery::record::GroupRecord {
        group_id: vec![8; 16],
        member_count: 1,
        ..Default::default()
    };
    browser.find(flutterplay_platform::DiscoveredService {
        key: "unnamed".to_owned(),
        host_name: "laptop.local".to_owned(),
        addresses: vec!["192.168.1.6".parse().expect("an address")],
        port: 4445,
        txt: flutterplay_group_discovery::record::to_txt(&record).expect("a record"),
    });
    harness.until("the group", |h| h.found.len() == 1);
    assert_eq!(harness.found[0].name, "laptop.local");
    assert_eq!(harness.found[0].host_name, "laptop.local");
    harness.core.send(Command::GroupStopBrowsing);
    harness.until("the end of the search", |_| !browser.running());
}

#[test]
fn the_search_updates_a_group_in_place_and_removes_it_when_it_leaves_or_stops() {
    let clock = TestClock::new();
    let browser = Arc::new(crate::group_sim::FakeBrowser::default());
    let (mut harness, _player) = Harness::connected_group_with(
        RecordingTransport::ok(),
        &clock,
        Some(Arc::clone(&browser) as Arc<dyn flutterplay_platform::DiscoveryBrowser>),
    );
    let service = |members: i32| {
        let record = flutterplay_group_discovery::record::GroupRecord {
            name: "Evening".to_owned(),
            group_id: vec![7; 16],
            member_count: members,
            ..Default::default()
        };
        flutterplay_platform::DiscoveredService {
            key: "evening".to_owned(),
            host_name: "host.local".to_owned(),
            addresses: vec!["192.168.1.5".parse().expect("an address")],
            port: 4444,
            txt: flutterplay_group_discovery::record::to_txt(&record).expect("a record"),
        }
    };
    harness.core.send(Command::GroupStartBrowsing);
    harness.until("the search", |_| browser.running());
    browser.find(service(3));
    harness.until("the group", |h| h.found.len() == 1);
    // The same key with new text replaces the entry: the list has no second row.
    browser.find(service(4));
    harness.until("the new count", |h| {
        h.found.first().is_some_and(|group| group.member_count == 4)
    });
    assert_eq!(harness.found.len(), 1);
    // The service leaves the network.
    browser.remove("evening");
    harness.until("the group is gone", |h| h.found.is_empty());
    // A group that is found again and a stop of the search both empty the list.
    browser.find(service(2));
    harness.until("the group again", |h| h.found.len() == 1);
    harness.core.send(Command::GroupStopBrowsing);
    harness.until("the empty list after the stop", |h| h.found.is_empty());
    harness.until("the end of the search", |_| !browser.running());
}

#[test]
fn a_device_in_a_group_cannot_start_a_second_group() {
    let mut pair = GroupPair::joined(crate::GroupMode::Equal);
    pair.host.core.send(Command::GroupHost {
        group_name: "Other".to_owned(),
        display_name: "Host".to_owned(),
        mode: crate::GroupMode::Equal,
        port: 0,
    });
    pair.host.until("the refusal of the host", |h| {
        h.group_events.contains(&crate::GroupEvent::HostFailed)
    });
    assert_eq!(pair.host.group.group_name, "Group");
    assert!(pair.host.group.in_group);
}

#[test]
fn a_join_to_a_port_without_a_host_gives_a_failed_join() {
    let port = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a free port");
        listener.local_addr().expect("the address").port()
    };
    let clock = TestClock::new();
    let (mut member, _player) = Harness::connected_group(RecordingTransport::ok(), &clock);
    member.core.send(Command::GroupJoin {
        address: "127.0.0.1".to_owned(),
        port,
        key: "any".to_owned(),
        name: "Member".to_owned(),
    });
    member.until("the failed join", |h| {
        h.group_events.contains(&crate::GroupEvent::JoinFailed(
            crate::GroupError::HostUnreachable,
        ))
    });
    assert!(!member.group.in_group);
    assert!(!member.group.joining);
}

#[test]
fn the_end_of_the_group_by_the_host_ends_the_session_of_the_members() {
    let mut pair = GroupPair::joined(crate::GroupMode::Equal);
    pair.host.core.send(Command::GroupLeave);
    pair.host.until("the host out", |h| !h.group.in_group);
    pair.member.until("the end of the session", |h| {
        h.group_events
            .iter()
            .any(|event| matches!(event, crate::GroupEvent::SessionEnded(_)))
    });
    pair.member.until("the member out", |h| !h.group.in_group);
    assert_eq!(pair.member.group.role, crate::GroupRole::None);
    assert!(!pair.member.group.joining);
}

#[test]
fn a_core_without_a_group_platform_answers_a_group_command_with_unavailable() {
    let mut harness = Harness::connected(RecordingTransport::ok());
    harness.core.send(Command::GroupHost {
        group_name: "G".to_owned(),
        display_name: "H".to_owned(),
        mode: crate::GroupMode::Equal,
        port: 0,
    });
    harness.until("the answer", |h| {
        h.group_events.contains(&crate::GroupEvent::Unavailable)
    });
    harness.core.send(Command::GroupStartBrowsing);
    harness.until("no search", |h| {
        h.group_events
            .contains(&crate::GroupEvent::BrowsingUnavailable)
    });
}

#[test]
fn the_queue_of_a_group_is_not_stored_on_the_server_and_the_sync_goes_on_after_the_group() {
    let clock = TestClock::new();
    let (mut host, _player) = Harness::connected_group(queue_of_two(), &clock);
    host.until("the restored queue", |h| h.queue.len() == 2);
    host.core.send(Command::GroupHost {
        group_name: "Group".to_owned(),
        display_name: "Host".to_owned(),
        mode: crate::GroupMode::Equal,
        port: 0,
    });
    host.until("the group", |h| h.group.in_group);
    host.until("the empty queue", |h| h.queue.is_empty());
    fill_library(&host, &["l1"]);
    host.core.send(Command::QueueAppend {
        song_ids: vec!["l1".to_owned()],
    });
    host.until("the song in the group", |h| h.group.queue.len() == 1);
    // The edits of the group do not go to the server: the debounce time of the sync is long gone.
    std::thread::sleep(Duration::from_millis(3_000));
    assert!(host.transport.queries_of("savePlayQueue").is_empty());

    host.core.send(Command::GroupLeave);
    host.until("the own queue", |h| h.queue.len() == 2 && !h.group.in_group);
    let first = host.queue[0].id;
    host.core.send(Command::QueueRemove {
        entry_ids: vec![first],
    });
    let saves = host.until_requests("savePlayQueue", 1);
    assert!(saves[0].contains("id=s2"), "{}", saves[0]);
    assert!(!saves[0].contains("id=l1"), "{}", saves[0]);
}

#[test]
fn a_member_keeps_its_own_queue_out_of_the_server_while_in_a_group() {
    let clock = TestClock::new();
    let (mut host, _host_player) = Harness::connected_group(RecordingTransport::ok(), &clock);
    host.core.send(Command::GroupHost {
        group_name: "Group".to_owned(),
        display_name: "Host".to_owned(),
        mode: crate::GroupMode::Equal,
        port: 0,
    });
    host.until("the group", |h| h.group.in_group && h.group.port != 0);
    let (mut member, _member_player) = Harness::connected_group(queue_of_two(), &clock);
    member.until("the own queue of the member", |h| h.queue.len() == 2);
    member.core.send(Command::GroupJoin {
        address: "127.0.0.1".to_owned(),
        port: host.group.port,
        key: host.group.join_key.clone(),
        name: "Member".to_owned(),
    });
    member.until("the member in the group", |h| h.group.in_group);
    // The queue of the member is the queue of the group now, and the server gets no save for it.
    fill_library(&member, &["l1"]);
    member.core.send(Command::QueueAppend {
        song_ids: vec!["l1".to_owned()],
    });
    member.until("the song in the group", |h| h.group.queue.len() == 1);
    std::thread::sleep(Duration::from_millis(3_000));
    assert!(member.transport.queries_of("savePlayQueue").is_empty());

    member.core.send(Command::GroupLeave);
    member.until("the own queue", |h| h.queue.len() == 2 && !h.group.in_group);
    let first = member.queue[0].id;
    member.core.send(Command::QueueRemove {
        entry_ids: vec![first],
    });
    let saves = member.until_requests("savePlayQueue", 1);
    assert!(saves[0].contains("id=s2"), "{}", saves[0]);
    assert!(!saves[0].contains("id=l1"), "{}", saves[0]);
}

#[test]
fn a_group_refuses_the_manual_offline_mode_and_the_offline_mode_ends_the_availability() {
    let clock = TestClock::new();
    let (mut host, _player) = Harness::connected_group(RecordingTransport::ok(), &clock);
    host.core.send(Command::GroupHost {
        group_name: "Group".to_owned(),
        display_name: "Host".to_owned(),
        mode: crate::GroupMode::Equal,
        port: 0,
    });
    host.until("the group", |h| h.group.in_group);
    // The core refuses the manual offline mode in a group.
    host.core.send(Command::SetOfflineMode(true));
    let end = Instant::now() + Duration::from_millis(500);
    host.until("the time", |_| Instant::now() >= end);
    assert_eq!(host.offline.kind, OfflineKind::Online);
    host.core.send(Command::GroupLeave);
    host.until("out of the group", |h| !h.group.in_group);
    host.core.send(Command::SetOfflineMode(true));
    host.until("manual offline", |h| h.offline.kind == OfflineKind::Manual);
    // A group is not available in offline mode: the host does not start.
    host.until("no group", |h| !h.group.available);
    host.core.send(Command::GroupHost {
        group_name: "Group".to_owned(),
        display_name: "Host".to_owned(),
        mode: crate::GroupMode::Equal,
        port: 0,
    });
    host.until("the answer", |h| {
        h.group_events.contains(&crate::GroupEvent::Unavailable)
    });
    assert!(!host.group.in_group);
    host.core.send(Command::SetOfflineMode(false));
    host.until("the group is available again", |h| h.group.available);
}

/// Three connection failures of a server call, each from a refresh. The refresh calls the scan status of the server.
/// A refresh during a running sync does nothing. The syncs of the connect may still run.
/// So a refresh that did not reach the server runs again after the running sync ends. The next session update shows it.
fn fail_the_server_three_times(harness: &mut Harness, transport: &RecordingTransport) {
    transport.fail_endpoint("getScanStatus", true);
    let start = transport.queries_of("getScanStatus").len();
    for count in 1..=3 {
        let target = start + count;
        while transport.queries_of("getScanStatus").len() < target {
            let before = harness.session_updates;
            harness.core.send(Command::Refresh { force: true });
            harness.until("the request or the end of a sync", |h| {
                transport.queries_of("getScanStatus").len() >= target
                    || (h.session_updates > before && !h.session.syncing)
            });
        }
    }
}

#[test]
fn three_connection_failures_switch_a_device_outside_a_group_to_offline_mode() {
    let transport = RecordingTransport::ok();
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.until("the online state", |h| {
        h.offline.kind == OfflineKind::Online && !h.offline.probing
    });
    fail_the_server_three_times(&mut harness, &transport);
    harness.until("the automatic offline state", |h| {
        h.offline.kind == OfflineKind::Automatic
    });
}

#[test]
fn connection_failures_do_not_switch_a_host_in_a_group_to_offline_mode() {
    let clock = TestClock::new();
    let transport = RecordingTransport::ok();
    let (mut host, _player) = Harness::connected_group(Arc::clone(&transport), &clock);
    host.core.send(Command::GroupHost {
        group_name: "Group".to_owned(),
        display_name: "Host".to_owned(),
        mode: crate::GroupMode::Equal,
        port: 0,
    });
    host.until("the group", |h| h.group.in_group);
    host.until("the online state", |h| {
        h.offline.kind == OfflineKind::Online && !h.offline.probing
    });
    fail_the_server_three_times(&mut host, &transport);
    // The group ends the failures. The state stays online while the group runs.
    let end = Instant::now() + Duration::from_millis(500);
    host.until("the time", |_| Instant::now() >= end);
    assert_eq!(host.offline.kind, OfflineKind::Online);
    assert!(host.group.in_group);
}

#[test]
fn a_member_in_a_group_cannot_go_offline_manually_and_a_join_is_unavailable_offline() {
    let mut pair = GroupPair::joined(crate::GroupMode::Equal);
    pair.member.core.send(Command::SetOfflineMode(true));
    let end = Instant::now() + Duration::from_millis(500);
    pair.member.until("the time", |_| Instant::now() >= end);
    assert_eq!(pair.member.offline.kind, OfflineKind::Online);
    assert!(pair.member.group.in_group);

    let clock = TestClock::new();
    let (mut offline, _player) = Harness::connected_group(RecordingTransport::ok(), &clock);
    offline.core.send(Command::SetOfflineMode(true));
    offline.until("manual offline", |h| h.offline.kind == OfflineKind::Manual);
    offline.core.send(Command::GroupJoin {
        address: "127.0.0.1".to_owned(),
        port: pair.host.group.port,
        key: pair.host.group.join_key.clone(),
        name: "Offline".to_owned(),
    });
    offline.until("the answer", |h| {
        h.group_events.contains(&crate::GroupEvent::Unavailable)
    });
    assert!(!offline.group.in_group);
    assert!(!offline.group.joining);
}

#[test]
fn a_radio_station_is_not_possible_in_a_group_and_a_bookmark_needs_the_control() {
    let mut pair = GroupPair::joined(crate::GroupMode::HostControl);
    // The host plays no radio station in a group.
    pair.host.core.send(Command::PlayRadio {
        station_id: "r1".to_owned(),
        name: "Radio".to_owned(),
        stream_url: "http://radio.example/stream".to_owned(),
        cover_art_id: String::new(),
    });
    pair.host.until("the notice of the radio", |h| {
        h.notices.contains(&crate::NoticeCode::NotAvailableInGroup)
    });
    // A member in the mode "host controls" plays no bookmark.
    pair.member.core.send(Command::PlayBookmark {
        song: Box::new(group_song("b1")),
        position_ms: 5_000,
    });
    pair.member.until("the notice of the bookmark", |h| {
        h.notices.contains(&crate::NoticeCode::HostControlsGroup)
    });
    // The host can. The song goes to the queue of the group.
    pair.host.core.send(Command::PlayBookmark {
        song: Box::new(group_song("b1")),
        position_ms: 0,
    });
    pair.member.until("the song", |h| h.group.queue.len() == 1);
    assert_eq!(pair.member.group.queue[0].song.song_id, "b1");
    assert!(
        !pair
            .host
            .notices
            .contains(&crate::NoticeCode::HostControlsGroup)
    );
    // Outside of the group the radio station plays.
    pair.host.core.send(Command::GroupLeave);
    pair.host.until("out of the group", |h| !h.group.in_group);
    pair.host.core.send(Command::PlayRadio {
        station_id: "r1".to_owned(),
        name: "Radio".to_owned(),
        stream_url: "http://radio.example/stream".to_owned(),
        cover_art_id: String::new(),
    });
    pair.host.until("the station", |h| {
        h.player.song.as_ref().is_some_and(|song| song.id == "r1")
    });
}

#[test]
fn a_group_ends_the_sleep_timer_for_the_end_of_a_song_and_a_member_without_control_has_no_timer() {
    let clock = TestClock::new();
    let (mut host, _player) = Harness::connected_group(queue_of_two(), &clock);
    host.until("the restored queue", |h| h.queue.len() == 2);
    host.core.send(Command::StartSleepTimerAtEnd(
        crate::SleepTimerMode::EndOfSong,
    ));
    host.until("the timer", |h| {
        h.sleep
            .is_some_and(|state| state.mode == crate::SleepTimerMode::EndOfSong)
    });
    host.core.send(Command::GroupHost {
        group_name: "Group".to_owned(),
        display_name: "Host".to_owned(),
        mode: crate::GroupMode::HostControl,
        port: 0,
    });
    host.until("no timer", |h| {
        h.sleep.is_some_and(|state| {
            state.mode == crate::SleepTimerMode::Off && !state.end_available && state.time_available
        })
    });
    let (mut member, _member_player) = Harness::connected_group(RecordingTransport::ok(), &clock);
    member.core.send(Command::GroupJoin {
        address: "127.0.0.1".to_owned(),
        port: {
            host.until("the port", |h| h.group.port != 0);
            host.group.port
        },
        key: host.group.join_key.clone(),
        name: "Member".to_owned(),
    });
    member.until("no time timer", |h| {
        h.group.in_group
            && h.sleep
                .is_some_and(|state| !state.time_available && !state.end_available)
    });
    host.core
        .send(Command::GroupSetMode(crate::GroupMode::Equal));
    member.until("the time timer", |h| {
        h.sleep.is_some_and(|state| state.time_available)
    });
    member.core.send(Command::GroupLeave);
    member.until("both timers", |h| {
        !h.group.in_group
            && h.sleep
                .is_some_and(|state| state.time_available && state.end_available)
    });
}

#[test]
fn in_a_group_a_song_without_a_bit_rate_can_start_at_an_offset() {
    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", &one_song_queue(0, 0));
    transport.route("getOpenSubsonicExtensions", TRANSCODE_EXTENSIONS);
    let clock = TestClock::new();
    let (mut host, _player) = Harness::connected_group(transport, &clock);
    host.until("the restored queue", |h| h.queue.len() == 1);
    host.core.send(stream_limit(128));
    let shared = host.core.shared_handle();
    let waiting = Arc::clone(&shared);
    host.until("the limit", |_| {
        waiting.stream_quality().max_bit_rate == 128
    });
    let song = song_of_row(&host, 0);
    assert_eq!(song.bit_rate, 0);
    // Outside of a group the server sends such a song as it is: no offset.
    assert!(shared.seek_url(&song, 30).is_empty());
    host.core.send(Command::GroupHost {
        group_name: "Group".to_owned(),
        display_name: "Host".to_owned(),
        mode: crate::GroupMode::Equal,
        port: 0,
    });
    host.until("the group", |h| h.group.in_group);
    host.until("the offset", |_| !shared.seek_url(&song, 30).is_empty());
    let url = shared.seek_url(&song, 30);
    assert!(
        url.contains("timeOffset=30") && url.contains("maxBitRate=128"),
        "{url}"
    );
    host.core.send(Command::GroupLeave);
    host.until("out of the group", |h| !h.group.in_group);
    host.until("no offset", |_| shared.seek_url(&song, 30).is_empty());
}

/// The scrobble requests of a transport as pairs of the song id and the value of `submission`, in the order of the requests.
fn scrobbles_of(transport: &RecordingTransport) -> Vec<(String, bool)> {
    let value = |call: &str, name: &str| -> String {
        call.split('&')
            .find_map(|part| part.strip_prefix(name))
            .unwrap_or_default()
            .to_owned()
    };
    transport
        .queries_of("scrobble")
        .iter()
        .map(|call| (value(call, "id="), value(call, "submission=") == "true"))
        .collect()
}

#[test]
fn each_device_counts_its_own_plays() {
    // The tracker runs 20 times faster than the real time, so a song of 40 seconds counts after one second.
    let mut pair = GroupPair::joined_timed(crate::GroupMode::Equal, 20);
    for player in [&pair.host_player, &pair.member_player] {
        player.set_song_length(Duration::from_secs(2));
    }
    let songs: Vec<flutterplay_types::Song> = ["a", "b"]
        .iter()
        .map(|id| flutterplay_types::Song {
            duration_ms: 40_000,
            ..group_song(id)
        })
        .collect();
    let server = pair.host.core.current_server().expect("a set-up server");
    server
        .library
        .run_now(move |store| store.upsert_songs(&songs, 1))
        .expect("the songs are stored");
    pair.host.core.send(Command::QueueAppend {
        song_ids: vec!["a".to_owned(), "b".to_owned()],
    });
    pair.host
        .until("the queue of the host", |h| h.group.queue.len() == 2);
    pair.member
        .until("the queue of the member", |h| h.group.queue.len() == 2);
    pair.host.core.send(Command::PlayIndex(0));

    // Song a plays to its end, and song b starts without a gap. Each device sends its own requests.
    let expected = vec![
        ("a".to_owned(), false),
        ("a".to_owned(), true),
        ("b".to_owned(), false),
        ("b".to_owned(), true),
    ];
    let transports = [
        Arc::clone(&pair.host.transport),
        Arc::clone(&pair.member.transport),
    ];
    pair.member.until("the plays of both devices", |_| {
        transports.iter().all(|t| scrobbles_of(t) == expected)
    });
    // No third request comes later.
    std::thread::sleep(Duration::from_millis(1_500));
    for transport in &transports {
        assert_eq!(scrobbles_of(transport), expected);
    }
}

/// Put songs with one title and one artist into the library cache of a core.
fn fill_library_titled(harness: &Harness, ids: &[&str], title: &str) {
    let songs: Vec<flutterplay_types::Song> = ids
        .iter()
        .map(|id| flutterplay_types::Song {
            title: title.to_owned(),
            ..group_song(id)
        })
        .collect();
    let server = harness.core.current_server().expect("a set-up server");
    server
        .library
        .run_now(move |store| store.upsert_songs(&songs, 1))
        .expect("the songs are stored");
}

const SAME_SONG_ANSWER: &str = r#"{"subsonic-response":{"status":"ok","version":"1.16.1","song":{"id":"x","title":"Same","artist":"Artist","album":"Album"}}}"#;

/// A host with songs in its library and a member that answers `getSong` with the body. The host starts the group when the
/// library is full, so that the probe finds the songs. The result is the event of the probe of the member.
fn probe_result(member_answer: &str) -> (Harness, Harness) {
    let clock = TestClock::new();
    let (mut host, _host_player) = Harness::connected_group(RecordingTransport::ok(), &clock);
    fill_library_titled(&host, &["p1", "p2", "p3"], "Same");
    let transport = RecordingTransport::ok();
    transport.route("getSong", member_answer);
    let (mut member, _member_player) = Harness::connected_group(transport, &clock);
    host.core.send(Command::GroupHost {
        group_name: "Group".to_owned(),
        display_name: "Host".to_owned(),
        mode: crate::GroupMode::Equal,
        port: 0,
    });
    host.until("the group", |h| h.group.in_group && h.group.port != 0);
    // The host needs a moment to read the songs for the probe.
    std::thread::sleep(Duration::from_millis(300));
    member.core.send(Command::GroupJoin {
        address: "127.0.0.1".to_owned(),
        port: host.group.port,
        key: host.group.join_key.clone(),
        name: "Member".to_owned(),
    });
    member.until("the probe", |h| {
        h.group_events
            .iter()
            .any(|event| matches!(event, crate::GroupEvent::ServerProbeFinished { .. }))
    });
    (host, member)
}

#[test]
fn the_probe_of_a_member_with_the_same_songs_finds_a_match() {
    let (_host, member) = probe_result(SAME_SONG_ANSWER);
    assert!(
        member
            .group_events
            .contains(&crate::GroupEvent::ServerProbeFinished {
                matched: 3,
                checked: 3,
            })
    );
    assert!(!member.group.other_server_suspected);
}

#[test]
fn the_probe_of_a_member_whose_server_lacks_the_songs_suspects_another_server() {
    let (_host, mut member) = probe_result(SERVER_REFUSAL);
    assert!(
        member
            .group_events
            .contains(&crate::GroupEvent::ServerProbeFinished {
                matched: 0,
                checked: 3,
            })
    );
    member.until("the suspicion", |h| h.group.other_server_suspected);
}

#[test]
fn the_duration_the_stream_information_and_the_levels_of_the_player_reach_the_ui() {
    let transport = RecordingTransport::ok();
    // The song has no duration on the server, so the duration of the player counts.
    transport.route(
        "getPlayQueue",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","playQueue":{"current":"s1","position":0,"entry":[{"id":"s1","title":"One"}]}}}"#,
    );
    let (mut harness, calls) = Harness::connected_recording(transport, &[], PlayerCaps::default());
    harness.until("the queue", |h| h.queue.len() == 1);
    harness.core.send(Command::PlayIndex(0));
    harness.until("the load", |_| !last_load_url(&calls).is_empty());
    let events = engine_events(&calls);
    events.state(EngineState::Ready);
    harness.until("playing", |h| h.player.playing);

    events.duration(Some(183_000));
    harness.until("the duration", |h| h.player.duration_ms == 183_000);
    let info = flutterplay_platform::StreamInfo {
        codec: "flac".to_owned(),
        bit_rate: 900_000,
        sample_rate: 44_100,
        channels: 2,
    };
    events.stream_info(info.clone());
    harness.until("the stream information", |h| {
        h.stream_info.as_ref() == Some(&info)
    });

    harness.core.send(Command::SetAnalysisEnabled(true));
    harness.until("the analysis", |_| {
        calls.lock().expect("lock").analysis.last() == Some(&true)
    });
    harness.core.send(Command::RequestAnalysis);
    harness.until("the request", |_| {
        calls.lock().expect("lock").analysis_requests == 1
    });
    events.levels(flutterplay_platform::AnalysisFrame::silent());
    harness.until("the levels", |h| h.levels == 1);
}

#[test]
fn a_stream_without_a_reported_bit_rate_gets_the_requested_limit() {
    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", &one_song_queue(900, 0));
    let (mut harness, calls) = Harness::connected_recording(transport, &[], PlayerCaps::default());
    harness.until("the queue", |h| h.queue.len() == 1);
    harness.core.send(stream_limit(128));
    harness.core.send(Command::PlayIndex(0));
    harness.until("the load", |_| {
        last_load_url(&calls).contains("maxBitRate=128")
    });
    let events = engine_events(&calls);
    events.state(EngineState::Ready);
    // The player knows the codec and not the bit rate.
    events.stream_info(flutterplay_platform::StreamInfo {
        codec: "mp3".to_owned(),
        ..flutterplay_platform::StreamInfo::default()
    });
    harness.until("the limit as bit rate", |h| {
        h.stream_info
            .as_ref()
            .is_some_and(|info| info.bit_rate == 128_000)
    });
    // A bit rate that the player reports stays as it is.
    events.stream_info(flutterplay_platform::StreamInfo {
        codec: "mp3".to_owned(),
        bit_rate: 126_000,
        ..flutterplay_platform::StreamInfo::default()
    });
    harness.until("the reported bit rate", |h| {
        h.stream_info
            .as_ref()
            .is_some_and(|info| info.bit_rate == 126_000)
    });
}

#[test]
fn a_stream_with_an_unknown_bit_rate_stays_unknown() {
    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", &one_song_queue(0, 0));
    let (mut harness, calls) = Harness::connected_recording(transport, &[], PlayerCaps::default());
    harness.until("the queue", |h| h.queue.len() == 1);
    harness.core.send(Command::PlayIndex(0));
    harness.until("the load", |_| !last_load_url(&calls).is_empty());
    let events = engine_events(&calls);
    events.state(EngineState::Ready);
    let info = flutterplay_platform::StreamInfo {
        codec: "flac".to_owned(),
        ..flutterplay_platform::StreamInfo::default()
    };
    events.stream_info(info.clone());
    harness.until("the stream information", |h| {
        h.stream_info.as_ref() == Some(&info)
    });
}

/// Gives a song an entry in the index of the local files and a file on the disk.
type GiveFile = Arc<dyn Fn(&str) + Send + Sync>;

/// A server queue with two songs, and a core that records the calls of the player. The song `s2` has a file in the index.
fn two_songs_and_a_file_for_the_second() -> (Harness, Arc<Mutex<PlayerCalls>>, GiveFile) {
    let transport = RecordingTransport::ok();
    transport.route("getPlayQueue", &play_queue_answer(&["s1", "s2"], "s1", 0));
    let (mut harness, calls) = Harness::connected_recording(transport, &[], PlayerCaps::default());
    harness.until("the queue", |h| h.queue.len() == 2);
    let folder = directory_text(&harness._paths, "offline files");
    harness
        .core
        .send(Command::ConfirmFolder { directory: folder });
    harness.until("the folder", |h| h.downloads.storage_chosen);
    let server = harness.core.current_server().expect("a server");
    let downloads = server.downloads.clone().expect("the downloads");
    let library = Arc::clone(&server.library);
    // The function gives the song a file on the disk and a record in the library. The downloads read the index of the local
    // files from the library at any time, so a record in the index alone does not last. The downloader removes the files that
    // the library does not know, so the function waits until the downloader has no work.
    let give_file = Arc::new(move |id: &str| {
        let end = Instant::now() + WAIT;
        while !downloads.downloader().is_idle() {
            assert!(Instant::now() < end, "the downloader has no work");
            std::thread::sleep(Duration::from_millis(5));
        }
        let relative = flutterplay_offline::OfflineStorage::relative_song_path(id, "mp3");
        let path = downloads.downloader().storage().absolute_path(&relative);
        std::fs::create_dir_all(std::path::Path::new(&path).parent().expect("folder"))
            .expect("dir");
        std::fs::write(&path, b"audio").expect("file");
        let (song_id, finished_path) = (id.to_owned(), relative);
        library
            .run_now(move |store| {
                let offline = flutterplay_offline::OfflineStore::new(store);
                offline.pin_song(&song_id, "Song", "")?;
                offline
                    .record_finished(&flutterplay_offline::FinishedFile {
                        song_id,
                        path: finished_path,
                        ..flutterplay_offline::FinishedFile::default()
                    })
                    .map(|_| ())
            })
            .expect("the record of the file");
        // The read starts after the record. A read that was in flight before runs again.
        downloads.reload_local_state();
        let end = Instant::now() + WAIT;
        while !downloads.local_files().has_song(id) {
            assert!(Instant::now() < end, "the index lists the file of {id}");
            std::thread::sleep(Duration::from_millis(5));
        }
    });
    (harness, calls, give_file)
}

#[test]
fn offline_mode_skips_the_songs_without_a_file_and_online_mode_plays_all() {
    let (mut harness, calls, give_file) = two_songs_and_a_file_for_the_second();
    give_file("s2");
    let shared = harness.core.shared_handle();
    let song = |id: &str| flutterplay_types::Song {
        id: id.to_owned(),
        ..flutterplay_types::Song::default()
    };
    assert!(shared.is_playable(&song("s1")));

    harness.core.send(Command::SetOfflineMode(true));
    harness.until("the manual state", |h| {
        h.offline.kind == OfflineKind::Manual
    });
    assert!(!shared.is_playable(&song("s1")));
    assert!(shared.is_playable(&song("s2")));
    // A radio station does not play offline.
    let radio = flutterplay_types::Song {
        stream_url: "http://radio.example/live".to_owned(),
        ..song("")
    };
    assert!(radio.is_radio());
    assert!(!shared.is_playable(&radio));

    // The song s1 cannot play, so the queue skips it and plays the file of s2.
    harness.core.send(Command::PlayIndex(0));
    harness.until("the load of s2", |_| {
        last_load_url(&calls).ends_with(".mp3")
    });
    harness.until("the song", |h| {
        h.player.song.as_ref().is_some_and(|song| song.id == "s2")
    });

    harness.core.send(Command::SetOfflineMode(false));
    harness.until("the online state", |h| {
        h.offline.kind == OfflineKind::Online && !h.offline.probing
    });
    assert!(shared.is_playable(&song("s1")));
}

#[test]
fn a_file_for_the_next_song_changes_the_address_of_the_next_file() {
    let (mut harness, calls, give_file) = two_songs_and_a_file_for_the_second();
    harness.core.send(Command::PlayIndex(0));
    harness.until("the load", |_| !last_load_url(&calls).is_empty());
    engine_events(&calls).state(EngineState::Ready);
    harness.until("playing", |h| h.player.playing);
    // The controller sets the next file after the load.
    harness.until("the next file", |_| {
        calls
            .lock()
            .expect("lock")
            .nexts
            .last()
            .and_then(|next| next.as_ref())
            .is_some_and(|next| next.url.contains("stream"))
    });

    // The next song gets a file. The address of the next file is the file now.
    give_file("s2");
    harness.until("the new next file", |_| {
        calls
            .lock()
            .expect("lock")
            .nexts
            .last()
            .and_then(|next| next.as_ref())
            .is_some_and(|next| next.url.ends_with(".mp3"))
    });
}

#[test]
fn a_removed_pin_raises_the_revision_of_the_downloads_even_when_no_count_changes() {
    let transport = RecordingTransport::ok();
    transport.route("getSong", SONG_ANSWER);
    let mut harness = Harness::connected(Arc::clone(&transport));
    harness.core.send(Command::SetOfflineSettings {
        storage_directory: String::new(),
        quality_key: "original".to_owned(),
        storage_chosen: true,
    });
    harness.until("the folder", |h| h.downloads.storage_chosen);
    harness.core.send(Command::Pin {
        kind: crate::PinKind::Song,
        item_id: "s1".to_owned(),
    });
    harness.until("the pin", |h| h.downloads.revision > 0);
    let before = harness.downloads.revision;
    harness.core.send(Command::Unpin {
        kind: crate::PinKind::Song,
        item_id: "s1".to_owned(),
    });
    harness.until("the revision after the unpin", |h| {
        h.downloads.revision > before
    });
}

#[test]
fn shutting_down_the_core_with_a_group_drops_the_players_and_server_handles() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct DropCountPlayer {
        drops: Arc<AtomicUsize>,
    }

    impl Drop for DropCountPlayer {
        fn drop(&mut self) {
            self.drops.fetch_add(1, Ordering::SeqCst);
        }
    }

    impl AudioPlayer for DropCountPlayer {
        fn capabilities(&self) -> PlayerCaps {
            PlayerCaps::default()
        }
        fn load(&self, _: LoadRequest) {}
        fn set_paused(&self, _: bool) {}
        fn seek(&self, _: u64) {}
        fn set_speed(&self, _: f64) {}
        fn set_volume(&self, _: f32) {}
        fn set_equalizer(&self, _: Option<EqSettings>) {}
    }

    for with_hosted_group in [false, true] {
        let drops = Arc::new(AtomicUsize::new(0));
        let make_factory = |drops: &Arc<AtomicUsize>| -> crate::PlayerFactory {
            let drops = Arc::clone(drops);
            Box::new(move |_events| Arc::new(DropCountPlayer { drops }))
        };
        let clock = TestClock::new();
        let transport = RecordingTransport::ok();
        let harness = Harness::connected_with_decks(
            transport,
            &[Command::SetCrossfadeSeconds(5)],
            make_factory(&drops),
            Some(make_factory(&drops)),
            Some(crate::GroupPlatform {
                clock: Arc::new(clock),
                publisher: None,
                browser: None,
            }),
        );
        if with_hosted_group {
            let state =
                harness
                    .core
                    .host_group_now("Room", "Host", flutterplay_group::GroupMode::Equal, 0);
            assert!(state.is_some());
        }
        let server = Arc::downgrade(&harness.core.current_server().expect("server handles"));
        block_on(harness.core.shutdown());
        drop(harness);
        assert_eq!(
            drops.load(Ordering::SeqCst),
            2,
            "players leaked (with_hosted_group={with_hosted_group})"
        );
        assert_eq!(
            server.strong_count(),
            0,
            "server handles leaked (with_hosted_group={with_hosted_group})"
        );
    }
}

#[test]
fn noop_commands_emit_command_done_without_spurious_player_deltas() {
    let transport = RecordingTransport::ok();
    let mut harness = Harness::connected(transport);
    harness.until("initial player update", |h| h.player_updates > 0);
    let initial_player_updates = harness.player_updates;
    let current_volume = harness.player.volume;
    let current_repeat = harness.player.repeat;

    let id_toggle = harness.core.send(Command::TogglePlayPause);
    let id_volume = harness.core.send(Command::SetVolume(current_volume));
    let id_repeat = harness.core.send(Command::SetRepeat(current_repeat));
    let id_seek = harness.core.send(Command::Seek { position_ms: 5_000 });
    let id_clear = harness.core.send(Command::QueueClear);

    assert!(id_toggle < id_volume);
    assert!(id_volume < id_repeat);
    assert!(id_repeat < id_seek);
    assert!(id_seek < id_clear);

    harness.until("all no-op commands acknowledged", |h| {
        h.commands_done.contains(&id_clear)
    });

    let tail: Vec<_> = harness
        .commands_done
        .iter()
        .copied()
        .filter(|id| *id >= id_toggle)
        .collect();
    assert_eq!(
        tail,
        vec![id_toggle, id_volume, id_repeat, id_seek, id_clear]
    );
    assert_eq!(harness.player_updates, initial_player_updates);
    assert!(!harness.player.playing);
    assert_eq!(harness.player.position_ms, 0);
}

#[test]
fn rapid_player_commands_flush_player_state_before_command_done() {
    let transport = RecordingTransport::ok();
    let mut harness = Harness::connected(transport);
    harness.until("initial player update", |h| h.player_updates > 0);

    let id_first = harness.core.send(Command::SetVolume(40));
    let id_second = harness.core.send(Command::SetVolume(25));

    harness.until("second command done", |h| {
        h.commands_done.contains(&id_second)
    });

    assert!(harness.commands_done.contains(&id_first));
    assert_eq!(harness.player.volume, 25);
}

#[test]
fn group_queue_clear_resends_queue_after_ack_until_group_clears() {
    let mut pair = GroupPair::joined(crate::GroupMode::Equal);
    fill_library(&pair.host, &["l1", "l2"]);
    fill_library(&pair.member, &["l1", "l2"]);
    pair.host.core.send(Command::QueueAppend {
        song_ids: vec!["l1".to_owned(), "l2".to_owned()],
    });
    pair.member
        .until("two songs on member", |h| h.queue.len() == 2);

    // The host switches to HostControl. The core refuses the member QueueClear and starts a Queue Reset after CommandDone.
    pair.host
        .core
        .send(Command::GroupSetMode(crate::GroupMode::HostControl));
    pair.member.until("host control", |h| !h.group.can_control);
    let refused_clear = pair.member.core.send(Command::QueueClear);
    pair.member.until("refused clear acked", |h| {
        h.commands_done.contains(&refused_clear)
    });
    assert_eq!(pair.member.queue.len(), 2);

    // Host switches back to Equal: member QueueClear succeeds across both devices.
    pair.host
        .core
        .send(Command::GroupSetMode(crate::GroupMode::Equal));
    pair.member.until("equal mode", |h| h.group.can_control);
    let equal_clear = pair.member.core.send(Command::QueueClear);
    pair.member.until("equal clear acked", |h| {
        h.commands_done.contains(&equal_clear)
    });
    pair.member
        .until("member queue cleared", |h| h.queue.is_empty());
    pair.host
        .until("host queue cleared", |h| h.queue.is_empty());
}

#[test]
fn detail_queries_fall_back_to_server_when_uncached_and_map_not_found() {
    let transport = RecordingTransport::ok();
    transport.route_matching(
        "getAlbum",
        "id=al_new",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","album":{"id":"al_new","name":"Fresh Album","artistId":"ar_new","artist":"Fresh Artist","song":[{"id":"s_new","title":"Track 1","albumId":"al_new","artistId":"ar_new"}]}}}"#,
    );
    transport.route_matching("getAlbum", "id=al_missing", SERVER_REFUSAL);
    transport.route(
        "getArtist",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","artist":{"id":"ar_new","name":"Fresh Artist","album":[{"id":"al_new","name":"Fresh Album","artistId":"ar_new"}]}}}"#,
    );
    transport.route(
        "getPlaylist",
        r#"{"subsonic-response":{"status":"ok","version":"1.16.1","playlist":{"id":"pl_new","name":"Fresh Mix","entry":[{"id":"s_new","title":"Track 1"}]}}}"#,
    );

    let mut harness = Harness::connected(transport);
    harness.until("ready", |h| h.session.phase == SessionPhase::Ready);

    let (album, album_songs) =
        block_on(harness.core.album_detail("al_new".to_owned())).expect("uncached album_detail succeeds");
    assert_eq!(album.id, "al_new");
    assert_eq!(album_songs.len(), 1);
    assert_eq!(album_songs[0].id, "s_new");

    let (artist, artist_albums) =
        block_on(harness.core.artist_detail("ar_new".to_owned())).expect("uncached artist_detail succeeds");
    assert_eq!(artist.id, "ar_new");
    assert_eq!(artist_albums.len(), 1);
    assert_eq!(artist_albums[0].id, "al_new");

    let (playlist, playlist_songs) =
        block_on(harness.core.playlist_detail("pl_new".to_owned())).expect("uncached playlist_detail succeeds");
    assert_eq!(playlist.id, "pl_new");
    assert_eq!(playlist_songs.len(), 1);
    assert_eq!(playlist_songs[0].id, "s_new");

    let err = block_on(harness.core.album_detail("al_missing".to_owned()))
        .expect_err("missing album returns NotFound");
    assert_eq!(err.code, ErrorCode::NotFound);

    // Offline mode with uncached id returns NotFound without hitting the server.
    harness.core.send(Command::SetOfflineMode(true));
    harness.until("offline", |h| h.offline.kind == OfflineKind::Manual);
    let offline_err = block_on(harness.core.artist_detail("ar_missing".to_owned()))
        .expect_err("offline uncached artist returns NotFound");
    assert_eq!(offline_err.code, ErrorCode::NotFound);
}

#[test]
fn scrobble_accounts_add_toggle_remove_and_validate() {
    let transport = RecordingTransport::ok();
    transport.route_matching(
        "ping",
        "u=baduser",
        r#"{"subsonic-response":{"status":"failed","version":"1.16.1","error":{"code":40,"message":"Wrong username or password"}}}"#,
    );
    let mut harness = Harness::connected(transport);
    harness.until("ready", |h| h.session.phase == SessionPhase::Ready);

    // Empty username / password / matching primary username rejected.
    let err = block_on(harness.core.add_scrobble_account("".to_owned(), "pw".to_owned()))
        .expect_err("empty username");
    assert_eq!(err.code, ErrorCode::ServerInputInvalid);

    let err = block_on(harness.core.add_scrobble_account("extra1".to_owned(), "".to_owned()))
        .expect_err("empty password");
    assert_eq!(err.code, ErrorCode::PasswordMissing);

    let err = block_on(harness.core.add_scrobble_account("user".to_owned(), "pw".to_owned()))
        .expect_err("matches primary account");
    assert_eq!(err.code, ErrorCode::ServerInputInvalid);

    // Auth failure rejected without saving.
    let err = block_on(harness.core.add_scrobble_account("baduser".to_owned(), "pw".to_owned()))
        .expect_err("bad credentials");
    assert!(err.is_auth());

    // Valid extra account succeeds and emits Update::Scrobble.
    let info = block_on(harness.core.add_scrobble_account("extra1".to_owned(), "secret1".to_owned()))
        .expect("add extra1");
    assert_eq!(info.user_name, "extra1");
    assert!(info.enabled);
    harness.until("scrobble account added", |h| {
        h.scrobble.accounts.len() == 1 && h.scrobble.accounts[0].user_name == "extra1"
    });

    // Duplicate username rejected.
    let err = block_on(harness.core.add_scrobble_account("extra1".to_owned(), "secret1".to_owned()))
        .expect_err("duplicate username");
    assert_eq!(err.code, ErrorCode::ServerInputInvalid);

    // Toggle disabled & re-enabled.
    block_on(harness.core.set_scrobble_account_enabled(info.id.clone(), false))
        .expect("disable extra1");
    harness.until("scrobble account disabled", |h| {
        h.scrobble.accounts.len() == 1 && !h.scrobble.accounts[0].enabled
    });

    // Remove account.
    block_on(harness.core.remove_scrobble_account(info.id.clone())).expect("remove extra1");
    harness.until("scrobble account removed", |h| h.scrobble.accounts.is_empty());
}
