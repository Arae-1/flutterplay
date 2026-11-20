// SPDX-License-Identifier: GPL-3.0-or-later
//! Runtime-agnostic async executor traits, clock utilities, and single-thread SQLite runner.

use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::task::{Context, Poll, Waker};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use araeplay_store::{LibraryStore, StoreResult};

/// Heap-allocated future returned across trait boundaries.
pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send + 'static>>;

/// Clock function returning milliseconds since 1 January 1970 UTC.
pub type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

/// Return the current wall-clock time in milliseconds since 1 January 1970 UTC.
pub fn system_now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

/// Return the default system clock function.
pub fn system_clock() -> Clock {
    Arc::new(system_now_ms)
}

/// Runtime abstraction for spawning async tasks, blocking work, and timers.
///
/// Core crates use this trait so builds without the default `reqwest-downloader`
/// feature compile without `tokio`.
pub trait AsyncRuntime: Send + Sync {
    fn spawn(&self, future: BoxFuture<()>);
    fn spawn_blocking(&self, work: Box<dyn FnOnce() + Send + 'static>);
    fn sleep(&self, duration: Duration) -> BoxFuture<()>;
}

/// Default [`AsyncRuntime`] backed by a Tokio runtime handle.
#[cfg(feature = "reqwest-downloader")]
#[derive(Clone, Debug)]
pub struct TokioRuntime {
    handle: tokio::runtime::Handle,
}

#[cfg(feature = "reqwest-downloader")]
impl TokioRuntime {
    /// Wrap a Tokio runtime handle. The runtime must have the time driver enabled.
    pub fn new(handle: tokio::runtime::Handle) -> Self {
        Self { handle }
    }
}

#[cfg(feature = "reqwest-downloader")]
impl AsyncRuntime for TokioRuntime {
    fn spawn(&self, future: BoxFuture<()>) {
        self.handle.spawn(future);
    }

    fn spawn_blocking(&self, work: Box<dyn FnOnce() + Send + 'static>) {
        self.handle.spawn_blocking(work);
    }

    fn sleep(&self, duration: Duration) -> BoxFuture<()> {
        Box::pin(tokio::time::sleep(duration))
    }
}

struct OneShotState<T> {
    value: Option<T>,
    closed: bool,
    waker: Option<Waker>,
}

/// Sender half of a runtime-agnostic oneshot channel.
pub(crate) struct OneShotSender<T> {
    state: Arc<Mutex<OneShotState<T>>>,
}

impl<T> OneShotSender<T> {
    pub fn send(self, value: T) {
        let waker = {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            guard.value = Some(value);
            guard.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

impl<T> Drop for OneShotSender<T> {
    fn drop(&mut self) {
        let waker = {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if guard.value.is_none() {
                guard.closed = true;
                guard.waker.take()
            } else {
                None
            }
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

/// Receiver future of a runtime-agnostic oneshot channel.
pub struct OneShotReceiver<T> {
    state: Arc<Mutex<OneShotState<T>>>,
}

impl<T> Future for OneShotReceiver<T> {
    type Output = Option<T>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(value) = guard.value.take() {
            return Poll::Ready(Some(value));
        }
        if guard.closed {
            return Poll::Ready(None);
        }
        guard.waker = Some(cx.waker().clone());
        Poll::Pending
    }
}

pub(crate) fn oneshot<T>() -> (OneShotSender<T>, OneShotReceiver<T>) {
    let state = Arc::new(Mutex::new(OneShotState {
        value: None,
        closed: false,
        waker: None,
    }));
    (
        OneShotSender {
            state: Arc::clone(&state),
        },
        OneShotReceiver { state },
    )
}

type DbJob = Box<dyn FnOnce(&mut LibraryStore) + Send + 'static>;

/// Single-thread owner of a [`LibraryStore`] connection.
///
/// Jobs run sequentially in FIFO order on one dedicated thread, keeping SQLite writes
/// serialized on one connection.
pub struct LibraryHandle {
    sender: Mutex<Option<mpsc::Sender<DbJob>>>,
    worker: Mutex<Option<thread::JoinHandle<()>>>,
    change_listener: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    closed: AtomicBool,
}

impl LibraryHandle {
    /// Spawn a dedicated store thread owning `store`.
    pub fn new(mut store: LibraryStore) -> Self {
        let (tx, rx) = mpsc::channel::<DbJob>();
        let worker = thread::Builder::new()
            .name("araeplay-library-store".to_owned())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    job(&mut store);
                }
            })
            .expect("spawn library store thread");
        Self {
            sender: Mutex::new(Some(tx)),
            worker: Mutex::new(Some(worker)),
            change_listener: Mutex::new(None),
            closed: AtomicBool::new(false),
        }
    }

    /// Open a SQLite library cache at `path` and wrap it in a [`LibraryHandle`].
    pub fn open(path: impl AsRef<Path>) -> StoreResult<Self> {
        let mut store = LibraryStore::new();
        store.open(path)?;
        Ok(Self::new(store))
    }

    /// Open an in-memory SQLite library cache and wrap it in a [`LibraryHandle`].
    pub fn open_in_memory() -> StoreResult<Self> {
        let mut store = LibraryStore::new();
        store.open_in_memory()?;
        Ok(Self::new(store))
    }

    /// Set a callback invoked when a caller reports a library cache change.
    pub fn set_change_listener(&self, listener: Option<Arc<dyn Fn() + Send + Sync>>) {
        *self
            .change_listener
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = listener;
    }

    /// Notify listeners that rows in the library cache changed.
    pub fn notify_changed(&self) {
        let listener = self
            .change_listener
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(cb) = listener {
            cb();
        }
    }

    /// Run `job` asynchronously on the dedicated store thread and return a receiver future.
    pub fn run<R: Send + 'static>(
        &self,
        job: impl FnOnce(&mut LibraryStore) -> R + Send + 'static,
    ) -> OneShotReceiver<R> {
        let (tx, rx) = oneshot();
        let sender = self
            .sender
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(sender) = sender {
            let boxed: DbJob = Box::new(move |store| {
                let result = job(store);
                tx.send(result);
            });
            let _ = sender.send(boxed);
        }
        rx
    }

    /// Run `job` on the dedicated store thread and block the calling thread until it completes.
    pub fn run_blocking<R: Send + 'static>(
        &self,
        job: impl FnOnce(&mut LibraryStore) -> R + Send + 'static,
    ) -> Option<R> {
        let (tx, rx) = mpsc::sync_channel(1);
        let sender = self
            .sender
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()?;
        let boxed: DbJob = Box::new(move |store| {
            let result = job(store);
            let _ = tx.send(result);
        });
        sender.send(boxed).ok()?;
        rx.recv().ok()
    }

    /// Close the channel and wait for the store thread to exit.
    pub fn shutdown(&self) {
        if self.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        self.sender.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(handle) = self.worker.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = handle.join();
        }
    }
}

impl Drop for LibraryHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}
