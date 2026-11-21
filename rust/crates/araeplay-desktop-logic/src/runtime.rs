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

    /// Prepare the end of the program: let the core write its state (see `Core::shutdown`) and drop this handle of the core.
    /// The call blocks. It takes at most a few seconds. It does not wait for the pump: the stream ends only when the last handle
    /// of the core is gone, and an object can still hold a clone. The pump only queues calls, so it does no harm at the end.
    ///
    /// # Panics
    /// Panics when the operating system cannot make the small runtime that waits for the core.
    pub fn shutdown(self) {
        let waiter = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .expect("the runtime for the shutdown starts");
        waiter.block_on(self.core.shutdown());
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
}
