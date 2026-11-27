//! The registration of a QObject for the updates of the core.
//!
//! The pump thread of the runtime calls the filter of each registered object and gives the delta to a `QtSink`. The sink puts the delta in the
//! mailbox of the object and queues one call on the thread of the object. The call applies the delta. So the pump never touches a QObject,
//! and an object has at most one queued call at a time. A dead object makes `deliver` return false, and the dispatcher drops the sink.

use std::pin::Pin;
use std::sync::{Arc, OnceLock};

use cxx_qt::{CxxQtThread, Threading};
use flutterplay_core::Update;
use flutterplay_desktop_logic::dispatcher::{Delta, Dispatcher, Mailbox, Registration, Sink};

/// The dispatcher of the program. The runtime and the objects use this one value.
pub fn global() -> Arc<Dispatcher> {
    static DISPATCHER: OnceLock<Arc<Dispatcher>> = OnceLock::new();
    Arc::clone(DISPATCHER.get_or_init(Dispatcher::new))
}

/// The sink of one QObject.
pub struct QtSink<T: Threading, D: Delta> {
    thread: CxxQtThread<T>,
    mailbox: Arc<Mailbox<D>>,
    apply: fn(Pin<&mut T>, D),
}

impl<T, D> Sink<D> for QtSink<T, D>
where
    T: Threading + 'static,
    D: Delta,
{
    fn deliver(&self, delta: D) -> bool {
        if !self.mailbox.put(delta) {
            // A call is queued already. It takes the merged delta.
            return true;
        }
        let mailbox = Arc::clone(&self.mailbox);
        let apply = self.apply;
        self.thread
            .queue(move |object| {
                // Run on the thread of the object. Qt can run the call after a later put: then `take` gives the merged delta.
                if let Some(delta) = mailbox.take() {
                    apply(object, delta);
                }
            })
            .is_ok()
    }
}

/// Register a QObject. `filter` runs on the pump thread. `apply` runs on the thread of the object. Keep the returned value in the object:
/// when the object is destroyed, the registration ends.
pub fn subscribe<T, D>(
    thread: CxxQtThread<T>,
    filter: impl Fn(&Update) -> Option<D> + Send + Sync + 'static,
    apply: fn(Pin<&mut T>, D),
) -> Registration
where
    T: Threading + 'static,
    D: Delta,
{
    global().register(
        filter,
        QtSink {
            thread,
            mailbox: Mailbox::new(),
            apply,
        },
    )
}
