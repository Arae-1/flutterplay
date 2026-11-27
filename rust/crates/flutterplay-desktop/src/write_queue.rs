//! `WriteQueue`, the number of the writes that wait for the server. It is the Rust port of the property `pendingCount` of the C++ class
//! `WriteQueue` (`src/core/offline/writequeue.h`). The writes themselves (scrobbles, stars, ratings, the saved play queue) are in the core.
//!
//! The core counts the writes in `SessionState::pending_writes`. The object shows the number. The signals other than `pendingChanged`
//! keep the signatures of the C++ class for the contract. The core gives no event for them, so the object never sends them.

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use flutterplay_core::Update;
use flutterplay_desktop_logic::backend::pending_count;
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};

use crate::backend::WriteQueue;
use crate::qt_support::dispatcher::subscribe;

/// The state of `WriteQueue`.
#[derive(Default)]
pub struct WriteQueueRust {
    pub(crate) pending_count: i32,
    registration: Option<Registration>,
}

/// The newest count of the writes.
struct Pending(i32);

impl Delta for Pending {
    fn merge(&mut self, newer: Self) {
        self.0 = newer.0;
    }
}

impl cxx_qt::Initialize for WriteQueue {
    fn initialize(mut self: Pin<&mut Self>) {
        let registration = subscribe(
            self.qt_thread(),
            |update| match update {
                Update::Session(state) => Some(Pending(pending_count(state))),
                _ => None,
            },
            Self::apply_pending,
        );
        self.as_mut().rust_mut().get_mut().registration = Some(registration);
    }
}

impl WriteQueue {
    fn apply_pending(mut self: Pin<&mut Self>, pending: Pending) {
        if self.rust().pending_count != pending.0 {
            self.as_mut().rust_mut().get_mut().pending_count = pending.0;
            self.pending_changed();
        }
    }
}
