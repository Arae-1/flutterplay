//! A timer for a QObject that runs on its own thread and calls the object on its Qt thread.
//!
//! cxx-qt-lib has no `QTimer`. The ticker sleeps for the interval and queues one call on the thread of the object. A call that waits in
//! the queue is not queued a second time, so a slow main thread does not get a backlog. A stopped ticker ends its thread after the
//! sleep that runs. The interval can change while the ticker runs.

use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use cxx_qt::{CxxQtThread, Threading};

pub struct Ticker {
    stop: Arc<AtomicBool>,
    interval_ms: Arc<AtomicU64>,
}

impl Ticker {
    /// Start a ticker. `tick` runs on the thread of the object after each interval. The first call comes after one interval.
    pub fn start<T>(thread: CxxQtThread<T>, interval_ms: u64, tick: fn(Pin<&mut T>)) -> Self
    where
        T: Threading + 'static,
    {
        let stop = Arc::new(AtomicBool::new(false));
        let interval = Arc::new(AtomicU64::new(interval_ms));
        let queued = Arc::new(AtomicBool::new(false));
        let (thread_stop, thread_interval) = (Arc::clone(&stop), Arc::clone(&interval));
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_millis(
                    thread_interval.load(Ordering::SeqCst),
                ));
                if thread_stop.load(Ordering::SeqCst) {
                    break;
                }
                if queued.swap(true, Ordering::SeqCst) {
                    continue;
                }
                let (queued, stop) = (Arc::clone(&queued), Arc::clone(&thread_stop));
                let result = thread.queue(move |object| {
                    queued.store(false, Ordering::SeqCst);
                    if !stop.load(Ordering::SeqCst) {
                        tick(object);
                    }
                });
                if result.is_err() {
                    break;
                }
            }
        });
        Self {
            stop,
            interval_ms: interval,
        }
    }

    /// Change the interval. The change takes effect after the sleep that runs.
    pub fn set_interval(&self, interval_ms: u64) {
        self.interval_ms.store(interval_ms, Ordering::SeqCst);
    }
}

impl Drop for Ticker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}
