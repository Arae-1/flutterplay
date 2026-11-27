//! The clear of the play queue that the program applies at once. The queue object clears its rows and publishes the clear. The
//! playback object subscribes and drops its current song, as the C++ playback object has the current song in the queue.
//!
//! A listener runs on the thread of the publisher. A listener of a Qt object only queues a call on its own thread, so it never waits.

use std::sync::Mutex;

use flutterplay_core::CommandId;

type Listener = Box<dyn Fn(Option<CommandId>) + Send + Sync>;

static LISTENERS: Mutex<(u64, Vec<(u64, Listener)>)> = Mutex::new((0, Vec::new()));

fn listeners() -> std::sync::MutexGuard<'static, (u64, Vec<(u64, Listener)>)> {
    LISTENERS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The registration of a listener. The listener stays while the value lives.
pub struct ClearRegistration {
    id: u64,
}

/// Register a listener for the clears that the object applies.
pub fn subscribe(
    listener: impl Fn(Option<CommandId>) + Send + Sync + 'static,
) -> ClearRegistration {
    let mut all = listeners();
    all.0 += 1;
    let id = all.0;
    all.1.push((id, Box::new(listener)));
    ClearRegistration { id }
}

impl Drop for ClearRegistration {
    fn drop(&mut self) {
        listeners().1.retain(|(id, _)| *id != self.id);
    }
}

/// Tell all listeners that the queue is cleared.
pub fn publish(cmd_id: Option<CommandId>) {
    for (_, listener) in &listeners().1 {
        listener(cmd_id);
    }
}
