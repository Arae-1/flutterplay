//! The core, its update stream, and the one thread that gives the updates to the dispatcher.
//!
//! `AppRuntime` owns the `Core`. The `UpdateStream` goes to the pump thread. The pump waits for an update with `blocking_recv`
//! and calls `Dispatcher::dispatch`. The pump never touches a QObject: the sinks of the dispatcher queue calls on the Qt threads.

use std::sync::Arc;
use std::thread::{self, JoinHandle};

use araeplay_core::{Core, CoreConfig, Platform, Update, UpdateStream};

use crate::dispatcher::Dispatcher;

/// A source of updates that the pump can wait on.
pub trait UpdateSource: Send + 'static {
    /// Wait for the next update. `None` when no update can come any more.
    fn next_update(&mut self) -> Option<Update>;
}

impl UpdateSource for UpdateStream {
    fn next_update(&mut self) -> Option<Update> {
        self.blocking_recv()
    }
}

/// The thread that reads a source and gives each update to a dispatcher. It ends when the source ends.
pub struct Pump {
    thread: Option<JoinHandle<()>>,
}

impl Pump {
    /// Start the thread.
    ///
    /// # Panics
    /// Panics when the operating system cannot start the thread.
    pub fn spawn(mut source: impl UpdateSource, dispatcher: Arc<Dispatcher>) -> Self {
        let thread = thread::Builder::new()
            .name("araeplay-update-pump".into())
            .spawn(move || {
                while let Some(update) = source.next_update() {
                    dispatcher.dispatch(&update);
                }
            })
            .expect("the update pump thread starts");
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

    use araeplay_core::{Notice, NoticeCode};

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
            ["araeplay-update-pump:a", "araeplay-update-pump:b"]
        );
    }

    #[test]
    fn shutdown_drops_the_players_and_stops_the_pump() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        use araeplay_platform::{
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
            tracker_clock: araeplay_core::system_tracker_clock(),
            sleep_clock: araeplay_core::system_tracker_clock(),
        };
        let runtime = AppRuntime::start(CoreConfig::default(), platform, Dispatcher::new());
        assert!(runtime.pump_is_running());
        runtime.shutdown();
        assert_eq!(drops.load(Ordering::SeqCst), 2);
    }
}
