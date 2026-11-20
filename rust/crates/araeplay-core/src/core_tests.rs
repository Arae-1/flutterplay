// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests of the actor with a transport that records the requests and a player that records the calls. No server runs.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use araeplay_platform::{
    AudioPlayer, BoxFuture, EngineState, EqSettings, LoadRequest, Paths, PlayerCaps, PlayerEvents,
    SecretError, SecretStore,
};
use araeplay_queue::QueueEntry;

use crate::testing::RecordingTransport;
use crate::{
    Command, Core, CoreConfig, Platform, PlayerState, SessionPhase, SessionState, Update,
    UpdateStream,
};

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

/// A core with a mock transport. It reads the updates and keeps the state that they build.
struct Harness {
    core: Core,
    updates: UpdateStream,
    transport: Arc<RecordingTransport>,
    session: SessionState,
    player: PlayerState,
    queue: Vec<QueueEntry>,
    _paths: tempfile::TempDir,
}

impl Harness {
    /// The core connects to a server that answers each request with "ok", except the routes that the caller made.
    fn connected(transport: Arc<RecordingTransport>) -> Self {
        Self::connected_with(transport, &[])
    }

    /// The commands go to the core before the connect.
    fn connected_with(transport: Arc<RecordingTransport>, commands: &[Command]) -> Self {
        let directory = tempfile::tempdir().expect("temporary directory");
        let paths = Arc::new(TempPaths(
            tempfile::tempdir_in(directory.path()).expect("paths"),
        ));
        let platform = Platform {
            paths,
            secrets: Arc::new(MemorySecrets(Mutex::default())),
            player: Box::new(|events| Arc::new(SilentPlayer(events))),
            transport: Some(transport.clone()),
        };
        let (core, updates) = Core::start(CoreConfig::default(), platform);
        let mut harness = Self {
            core,
            updates,
            transport,
            session: SessionState::default(),
            player: PlayerState::default(),
            queue: Vec::new(),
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
            assert!(Instant::now() < end, "timeout while waiting for: {what}");
            match self.updates.try_recv() {
                Some(Update::Session(state)) => self.session = state,
                Some(Update::Player(state)) => self.player = state,
                Some(Update::Queue(diff)) => diff.apply(&mut self.queue),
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
