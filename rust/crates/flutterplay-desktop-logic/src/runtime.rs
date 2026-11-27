//! The core, its update stream, and the one thread that gives the updates to the dispatcher.
//!
//! `AppRuntime` owns the `Core`. The `UpdateStream` goes to the pump thread. The pump waits for an update with `blocking_recv`
//! and calls `Dispatcher::dispatch`. The pump never touches a QObject: the sinks of the dispatcher queue calls on the Qt threads.

use std::sync::Arc;
use std::thread::{self, JoinHandle};

use flutterplay_core::{Core, CoreConfig, Platform, Update, UpdateStream};

use crate::dispatcher::Dispatcher;

/// A source of updates that the pump can wait on.
pub trait UpdateSource: Send + 'static {
    /// Wait for the next update. `None` when no update can come any more.
    fn next_update(&mut self) -> Option<Update>;

    /// Return the next already-queued update without blocking, if any.
    fn try_next_update(&mut self) -> Option<Update> {
        None
    }
}

impl UpdateSource for UpdateStream {
    fn next_update(&mut self) -> Option<Update> {
        self.blocking_recv()
    }

    fn try_next_update(&mut self) -> Option<Update> {
        self.try_recv()
    }
}

/// The thread that reads a source and gives each update to a dispatcher. It ends when the source ends.
pub struct Pump {
    thread: Option<JoinHandle<()>>,
}

impl Pump {
    /// Start the thread and dispatch any already-queued initial updates before returning.
    ///
    /// # Panics
    /// Panics when the operating system cannot start the thread.
    pub fn spawn(mut source: impl UpdateSource, dispatcher: Arc<Dispatcher>) -> Self {
        let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<()>(1);
        let thread = thread::Builder::new()
            .name("flutterplay-update-pump".into())
            .spawn(move || {
                while let Some(update) = source.try_next_update() {
                    dispatcher.dispatch(&update);
                }
                let _ = ready_tx.send(());
                while let Some(update) = source.next_update() {
                    dispatcher.dispatch(&update);
                }
            })
            .expect("the update pump thread starts");
        let _ = ready_rx.recv();
        Self {
            thread: Some(thread),
        }
    }

    /// True while the thread runs.
    pub fn is_running(&self) -> bool {
        self.thread
            .as_ref()
            .is_some_and(|thread| !thread.is_finished())
    }

    /// Wait until the thread has ended.
    pub fn join(mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The core with its pump. One value serves the whole program.
pub struct AppRuntime {
    core: Core,
    pump: Pump,
}

impl AppRuntime {
    /// Start the core and the pump. The updates go to `dispatcher`.
    pub fn start(config: CoreConfig, platform: Platform, dispatcher: Arc<Dispatcher>) -> Self {
        let (core, stream) = Core::start(config, platform);
        Self {
            core,
            pump: Pump::spawn(stream, dispatcher),
        }
    }

    /// True while the pump thread runs.
    pub fn pump_is_running(&self) -> bool {
        self.pump.is_running()
    }

    /// The handle of the core. It is cheap to clone.
    pub fn core(&self) -> &Core {
        &self.core
    }

    /// Prepare the end of the program: let the core write its state (see `Core::shutdown`), shut down the core, and join the pump thread.
    /// The call blocks and takes at most a few seconds.
    ///
    /// # Panics
    /// Panics when the operating system cannot make the small runtime that waits for the core.
    pub fn shutdown(self) {
        let waiter = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .expect("the runtime for the shutdown starts");
        waiter.block_on(self.core.shutdown());
        drop(waiter);
        drop(self.core);
        self.pump.join();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::mpsc;

    use flutterplay_core::{Notice, NoticeCode};

    use super::*;
    use crate::dispatcher::Sink;

    struct ChannelSource(mpsc::Receiver<Update>);

    impl UpdateSource for ChannelSource {
        fn next_update(&mut self) -> Option<Update> {
            self.0.recv().ok()
        }
    }

    struct ThreadNameSink {
        names: Arc<Mutex<Vec<String>>>,
    }

    impl Sink<String> for ThreadNameSink {
        fn deliver(&self, delta: String) -> bool {
            let name = thread::current().name().unwrap_or("").to_owned();
            self.names.lock().unwrap().push(format!("{name}:{delta}"));
            true
        }
    }

    fn notice(detail: &str) -> Update {
        Update::Notice(Notice {
            code: NoticeCode::SongsSkipped,
            detail: detail.into(),
        })
    }

    #[test]
    fn the_pump_gives_the_updates_in_order_on_its_own_thread_and_ends_with_the_source() {
        let dispatcher = Dispatcher::new();
        let names = Arc::new(Mutex::new(Vec::new()));
        let _registration = dispatcher.register(
            |update: &Update| match update {
                Update::Notice(notice) => Some(notice.detail.clone()),
                _ => None,
            },
            ThreadNameSink {
                names: Arc::clone(&names),
            },
        );
        let (sender, receiver) = mpsc::channel();
        let pump = Pump::spawn(ChannelSource(receiver), dispatcher);
        sender.send(notice("a")).unwrap();
        sender.send(Update::BookmarksChanged).unwrap();
        sender.send(notice("b")).unwrap();
        drop(sender);
        pump.join();
        assert_eq!(
            *names.lock().unwrap(),
            ["flutterplay-update-pump:a", "flutterplay-update-pump:b"]
        );
    }

    #[test]
    fn shutdown_drops_the_players_and_stops_the_pump() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        use flutterplay_platform::{
            AudioPlayer, BoxFuture, EqSettings, LoadRequest, Paths, PlayerCaps, PlayerEvents,
            SecretError, SecretStore,
        };

        struct DropPlayer(Arc<AtomicUsize>);
        impl Drop for DropPlayer {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }
        impl AudioPlayer for DropPlayer {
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

        struct MemPaths(String);
        impl Paths for MemPaths {
            fn data_dir(&self) -> String {
                format!("{}/data", self.0)
            }
            fn cache_dir(&self) -> String {
                format!("{}/cache", self.0)
            }
            fn config_dir(&self) -> String {
                format!("{}/config", self.0)
            }
            fn download_dir(&self) -> String {
                format!("{}/downloads", self.0)
            }
        }

        struct NoSecrets;
        impl SecretStore for NoSecrets {
            fn get(&self, _: &str) -> BoxFuture<Result<Option<String>, SecretError>> {
                Box::pin(async { Ok(None) })
            }
            fn put(&self, _: &str, _: &str) -> BoxFuture<Result<(), SecretError>> {
                Box::pin(async { Ok(()) })
            }
            fn delete(&self, _: &str) -> BoxFuture<Result<(), SecretError>> {
                Box::pin(async { Ok(()) })
            }
        }

        let dir = tempfile::tempdir().expect("tempdir");
        let drops = Arc::new(AtomicUsize::new(0));
        let make_player = |drops: &Arc<AtomicUsize>| {
            let drops = Arc::clone(drops);
            Box::new(move |_: Arc<dyn PlayerEvents>| -> Arc<dyn AudioPlayer> {
                Arc::new(DropPlayer(drops))
            })
        };
        let platform = Platform {
            paths: Arc::new(MemPaths(dir.path().display().to_string())),
            secrets: Arc::new(NoSecrets),
            player: make_player(&drops),
            secondary_player: Some(make_player(&drops)),
            transport: None,
            group: None,
            tracker_clock: flutterplay_core::system_tracker_clock(),
            sleep_clock: flutterplay_core::system_tracker_clock(),
        };
        let runtime = AppRuntime::start(CoreConfig::default(), platform, Dispatcher::new());
        assert!(runtime.pump_is_running());
        runtime.shutdown();
        assert_eq!(drops.load(Ordering::SeqCst), 2);
    }

    struct MemPaths(String);
    impl flutterplay_platform::Paths for MemPaths {
        fn data_dir(&self) -> String {
            format!("{}/data", self.0)
        }
        fn cache_dir(&self) -> String {
            format!("{}/cache", self.0)
        }
        fn config_dir(&self) -> String {
            format!("{}/config", self.0)
        }
        fn download_dir(&self) -> String {
            format!("{}/downloads", self.0)
        }
    }

    struct SilentPlayer;
    impl flutterplay_platform::AudioPlayer for SilentPlayer {
        fn capabilities(&self) -> flutterplay_platform::PlayerCaps {
            flutterplay_platform::PlayerCaps::default()
        }
        fn load(&self, _: flutterplay_platform::LoadRequest) {}
        fn set_paused(&self, _: bool) {}
        fn seek(&self, _: u64) {}
        fn set_speed(&self, _: f64) {}
        fn set_volume(&self, _: f32) {}
        fn set_equalizer(&self, _: Option<flutterplay_platform::EqSettings>) {}
    }

    struct PendingSecrets;
    impl flutterplay_platform::SecretStore for PendingSecrets {
        fn get(
            &self,
            _: &str,
        ) -> flutterplay_platform::BoxFuture<
            Result<Option<String>, flutterplay_platform::SecretError>,
        > {
            Box::pin(std::future::pending())
        }
        fn put(
            &self,
            _: &str,
            _: &str,
        ) -> flutterplay_platform::BoxFuture<Result<(), flutterplay_platform::SecretError>>
        {
            Box::pin(async { Ok(()) })
        }
        fn delete(
            &self,
            _: &str,
        ) -> flutterplay_platform::BoxFuture<Result<(), flutterplay_platform::SecretError>>
        {
            Box::pin(async { Ok(()) })
        }
    }

    fn test_platform(root: &std::path::Path) -> Platform {
        Platform {
            paths: Arc::new(MemPaths(root.display().to_string())),
            secrets: Arc::new(PendingSecrets),
            player: Box::new(|_| Arc::new(SilentPlayer)),
            secondary_player: None,
            transport: None,
            group: None,
            tracker_clock: flutterplay_core::system_tracker_clock(),
            sleep_clock: flutterplay_core::system_tracker_clock(),
        }
    }

    #[test]
    fn start_dispatches_initial_updates_before_returning() {
        use flutterplay_core::{OfflineState, PlayerState, SessionPhase, SessionState};

        let dir = tempfile::tempdir().expect("tempdir");
        let dispatcher = Dispatcher::new();
        let sessions = Arc::new(Mutex::new(Vec::<SessionState>::new()));
        let players = Arc::new(Mutex::new(Vec::<PlayerState>::new()));
        let offlines = Arc::new(Mutex::new(Vec::<OfflineState>::new()));

        struct PushSink<T>(Arc<Mutex<Vec<T>>>);
        impl<T: Send + 'static> Sink<T> for PushSink<T> {
            fn deliver(&self, delta: T) -> bool {
                self.0.lock().unwrap().push(delta);
                true
            }
        }

        let _reg_session = dispatcher.register(
            |update| match update {
                Update::Session(state) => Some(state.clone()),
                _ => None,
            },
            PushSink(Arc::clone(&sessions)),
        );
        let _reg_player = dispatcher.register(
            |update| match update {
                Update::Player(state) => Some(state.clone()),
                _ => None,
            },
            PushSink(Arc::clone(&players)),
        );
        let _reg_offline = dispatcher.register(
            |update| match update {
                Update::Offline(state) => Some(*state),
                _ => None,
            },
            PushSink(Arc::clone(&offlines)),
        );

        let runtime =
            AppRuntime::start(CoreConfig::default(), test_platform(dir.path()), dispatcher);

        let got_sessions = sessions.lock().unwrap();
        assert_eq!(got_sessions.len(), 1);
        assert_eq!(got_sessions[0].phase, SessionPhase::NoServer);
        assert_eq!(players.lock().unwrap().len(), 1);
        assert_eq!(offlines.lock().unwrap().len(), 1);
        drop(got_sessions);

        runtime.shutdown();
    }

    #[test]
    fn start_with_saved_profile_and_silent_secrets_dispatches_profile_without_hanging() {
        use flutterplay_core::{SessionPhase, SessionState};
        use flutterplay_store::ProfileStore;
        use flutterplay_types::ServerProfile;

        let dir = tempfile::tempdir().expect("tempdir");
        let data_dir = dir.path().join("data");
        std::fs::create_dir_all(&data_dir).expect("create data dir");
        let mut profiles = ProfileStore::new();
        profiles
            .open(data_dir.join("app.sqlite"))
            .expect("open profile store");
        let mut profile = ServerProfile::new("http://127.0.0.1:4533", "ann");
        profile.name = "Home server".to_owned();
        profile.confirm_plain_http();
        profiles.save(&mut profile).expect("save profile");
        drop(profiles);

        let dispatcher = Dispatcher::new();
        let sessions = Arc::new(Mutex::new(Vec::<SessionState>::new()));

        struct SessionSink(Arc<Mutex<Vec<SessionState>>>);
        impl Sink<SessionState> for SessionSink {
            fn deliver(&self, delta: SessionState) -> bool {
                self.0.lock().unwrap().push(delta);
                true
            }
        }

        let _reg = dispatcher.register(
            |update| match update {
                Update::Session(state) => Some(state.clone()),
                _ => None,
            },
            SessionSink(Arc::clone(&sessions)),
        );

        let runtime =
            AppRuntime::start(CoreConfig::default(), test_platform(dir.path()), dispatcher);

        let got = sessions.lock().unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].phase, SessionPhase::Connecting);
        assert_eq!(got[0].server_url, "http://127.0.0.1:4533");
        assert_eq!(got[0].profile_name, "Home server");
        assert_eq!(got[0].server_name, "Home server");
        assert_eq!(got[0].user_name, "ann");
        assert!(got[0].uses_plain_http);
        drop(got);

        runtime.shutdown();
    }
}
