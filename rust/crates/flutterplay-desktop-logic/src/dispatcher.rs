//! Who gets which update.
//!
//! Each QObject that shows state of the core registers a filter and a sink. The filter is a function from `&Update` to an optional delta.
//! The delta is a small plain value that holds only what the object needs. The sink brings the delta to the object. The pump thread
//! calls `Dispatcher::dispatch`. It never touches a QObject: the sink of a QObject queues a call on the thread of the object.
//!
//! The registration ends when the `Registration` value is dropped. The object does that in its destructor. It also ends when the sink says that
//! its object is gone. The dispatcher drops a dead sink without an error.

use std::marker::PhantomData;
use std::sync::{Arc, Mutex, MutexGuard, Weak};

use flutterplay_core::Update;

/// The place that a delta goes to.
pub trait Sink<D>: Send + Sync + 'static {
    /// Bring the delta to its object. Returns false when the object is gone. The call never waits for the object.
    fn deliver(&self, delta: D) -> bool;
}

trait Subscriber: Send + Sync {
    /// Returns false when the sink is gone.
    fn dispatch(&self, update: &Update) -> bool;
}

struct Subscription<D, F, S> {
    filter: F,
    sink: S,
    delta: PhantomData<fn() -> D>,
}

impl<D, F, S> Subscriber for Subscription<D, F, S>
where
    D: 'static,
    F: Fn(&Update) -> Option<D> + Send + Sync + 'static,
    S: Sink<D>,
{
    fn dispatch(&self, update: &Update) -> bool {
        match (self.filter)(update) {
            Some(delta) => self.sink.deliver(delta),
            None => true,
        }
    }
}

#[derive(Default)]
struct Registry {
    next_id: u64,
    entries: Vec<(u64, Arc<dyn Subscriber>)>,
}

/// The registry of the objects. One dispatcher serves the whole program.
#[derive(Default)]
pub struct Dispatcher {
    registry: Mutex<Registry>,
}

fn lock(registry: &Mutex<Registry>) -> MutexGuard<'_, Registry> {
    registry
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Dispatcher {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Register an object. The returned value ends the registration when it is dropped.
    pub fn register<D, F, S>(self: &Arc<Self>, filter: F, sink: S) -> Registration
    where
        D: 'static,
        F: Fn(&Update) -> Option<D> + Send + Sync + 'static,
        S: Sink<D>,
    {
        let subscription = Arc::new(Subscription {
            filter,
            sink,
            delta: PhantomData,
        });
        let mut registry = lock(&self.registry);
        let id = registry.next_id;
        registry.next_id += 1;
        registry.entries.push((id, subscription));
        Registration {
            dispatcher: Arc::downgrade(self),
            id,
        }
    }

    /// Give an update to all objects that want it. The pump thread calls this.
    pub fn dispatch(&self, update: &Update) {
        // The lock is free while the sinks run, so a sink can call a function of the registry.
        let entries: Vec<(u64, Arc<dyn Subscriber>)> = lock(&self.registry).entries.clone();
        let dead: Vec<u64> = entries
            .iter()
            .filter(|(_, subscriber)| !subscriber.dispatch(update))
            .map(|(id, _)| *id)
            .collect();
        if !dead.is_empty() {
            lock(&self.registry)
                .entries
                .retain(|(id, _)| !dead.contains(id));
        }
    }

    /// The number of registered objects.
    pub fn len(&self) -> usize {
        lock(&self.registry).entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn unregister(&self, id: u64) {
        lock(&self.registry)
            .entries
            .retain(|(entry, _)| *entry != id);
    }
}

/// The registration of one object. Dropping it ends the registration.
pub struct Registration {
    dispatcher: Weak<Dispatcher>,
    id: u64,
}

impl Drop for Registration {
    fn drop(&mut self) {
        if let Some(dispatcher) = self.dispatcher.upgrade() {
            dispatcher.unregister(self.id);
        }
    }
}

/// A delta that can join a newer delta of the same object.
pub trait Delta: Send + 'static {
    /// Put `newer` after `self`. For a scalar property the result is `newer`. For a list the result holds both changes in order.
    fn merge(&mut self, newer: Self);
}

/// The place for the one pending delta of an object. The pump puts deltas in. The object takes them out on its own thread.
/// So at most one call is queued for an object at a time, however fast the core sends values ("latest wins").
pub struct Mailbox<D> {
    slot: Mutex<Option<D>>,
}

impl<D: Delta> Default for Mailbox<D> {
    fn default() -> Self {
        Self {
            slot: Mutex::new(None),
        }
    }
}

impl<D: Delta> Mailbox<D> {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Put a delta in. Returns true when the slot was empty: then the caller has to queue a call that runs `take`.
    pub fn put(&self, delta: D) -> bool {
        let mut slot = self
            .slot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match slot.as_mut() {
            Some(pending) => {
                pending.merge(delta);
                false
            }
            None => {
                *slot = Some(delta);
                true
            }
        }
    }

    /// Take the pending delta.
    pub fn take(&self) -> Option<D> {
        self.slot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use flutterplay_core::{Notice, NoticeCode};

    use super::*;

    /// A sink that keeps the deltas in a list. `alive` ends the sink.
    struct ListSink {
        got: Arc<Mutex<Vec<u32>>>,
        alive: Arc<AtomicBool>,
    }

    impl Sink<u32> for ListSink {
        fn deliver(&self, delta: u32) -> bool {
            if !self.alive.load(Ordering::SeqCst) {
                return false;
            }
            self.got.lock().unwrap().push(delta);
            true
        }
    }

    fn notice() -> Update {
        Update::Notice(Notice {
            code: NoticeCode::SongsSkipped,
            detail: "3".into(),
        })
    }

    fn only_notices(update: &Update) -> Option<u32> {
        match update {
            Update::Notice(notice) => notice.detail.parse().ok(),
            _ => None,
        }
    }

    fn list_sink() -> (ListSink, Arc<Mutex<Vec<u32>>>, Arc<AtomicBool>) {
        let got = Arc::new(Mutex::new(Vec::new()));
        let alive = Arc::new(AtomicBool::new(true));
        (
            ListSink {
                got: Arc::clone(&got),
                alive: Arc::clone(&alive),
            },
            got,
            alive,
        )
    }

    #[test]
    fn the_filter_decides_which_updates_an_object_gets() {
        let dispatcher = Dispatcher::new();
        let (sink, got, _alive) = list_sink();
        let _registration = dispatcher.register(only_notices, sink);
        dispatcher.dispatch(&Update::BookmarksChanged);
        dispatcher.dispatch(&notice());
        assert_eq!(*got.lock().unwrap(), [3]);
    }

    #[test]
    fn each_object_gets_its_own_delta_of_an_update() {
        let dispatcher = Dispatcher::new();
        let (first, first_got, _a) = list_sink();
        let (second, second_got, _b) = list_sink();
        let _one = dispatcher.register(only_notices, first);
        let _two = dispatcher.register(|update| only_notices(update).map(|n| n * 10), second);
        dispatcher.dispatch(&notice());
        assert_eq!(*first_got.lock().unwrap(), [3]);
        assert_eq!(*second_got.lock().unwrap(), [30]);
    }

    #[test]
    fn a_dropped_registration_gets_nothing_more() {
        let dispatcher = Dispatcher::new();
        let (sink, got, _alive) = list_sink();
        let registration = dispatcher.register(only_notices, sink);
        assert_eq!(dispatcher.len(), 1);
        drop(registration);
        assert!(dispatcher.is_empty());
        dispatcher.dispatch(&notice());
        assert!(got.lock().unwrap().is_empty());
    }

    #[test]
    fn a_dead_sink_is_dropped_without_an_error() {
        let dispatcher = Dispatcher::new();
        let (dead, _got, alive) = list_sink();
        let (live, live_got, _alive) = list_sink();
        let _dead_registration = dispatcher.register(only_notices, dead);
        let _live_registration = dispatcher.register(only_notices, live);
        alive.store(false, Ordering::SeqCst);
        dispatcher.dispatch(&notice());
        assert_eq!(dispatcher.len(), 1);
        dispatcher.dispatch(&notice());
        assert_eq!(live_got.lock().unwrap().len(), 2);
    }

    #[test]
    fn a_registration_can_end_after_the_dispatcher() {
        let dispatcher = Dispatcher::new();
        let (sink, _got, _alive) = list_sink();
        let registration = dispatcher.register(only_notices, sink);
        drop(dispatcher);
        drop(registration);
    }

    #[test]
    fn a_sink_can_end_its_own_registration() {
        struct Selfish {
            registration: Mutex<Option<Registration>>,
            calls: Arc<AtomicUsize>,
        }
        impl Sink<u32> for Selfish {
            fn deliver(&self, _delta: u32) -> bool {
                self.calls.fetch_add(1, Ordering::SeqCst);
                self.registration.lock().unwrap().take();
                true
            }
        }
        let dispatcher = Dispatcher::new();
        let calls = Arc::new(AtomicUsize::new(0));
        let sink = Arc::new(Selfish {
            registration: Mutex::new(None),
            calls: Arc::clone(&calls),
        });
        struct Shared(Arc<Selfish>);
        impl Sink<u32> for Shared {
            fn deliver(&self, delta: u32) -> bool {
                self.0.deliver(delta)
            }
        }
        let registration = dispatcher.register(only_notices, Shared(Arc::clone(&sink)));
        *sink.registration.lock().unwrap() = Some(registration);
        dispatcher.dispatch(&notice());
        dispatcher.dispatch(&notice());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(dispatcher.is_empty());
    }

    struct Latest(u32);

    impl Delta for Latest {
        fn merge(&mut self, newer: Self) {
            self.0 = newer.0;
        }
    }

    #[test]
    fn the_mailbox_keeps_one_delta_and_the_latest_value() {
        let mailbox = Mailbox::<Latest>::new();
        assert!(mailbox.put(Latest(1)), "the first put asks for a wake call");
        assert!(!mailbox.put(Latest(2)));
        assert!(!mailbox.put(Latest(3)));
        assert_eq!(mailbox.take().map(|delta| delta.0), Some(3));
        assert!(mailbox.take().is_none());
        assert!(mailbox.put(Latest(4)), "after take the next put asks again");
    }

    #[test]
    fn the_merge_of_a_list_keeps_the_order() {
        struct Changes(Vec<u32>);
        impl Delta for Changes {
            fn merge(&mut self, newer: Self) {
                self.0.extend(newer.0);
            }
        }
        let mailbox = Mailbox::<Changes>::new();
        mailbox.put(Changes(vec![1]));
        mailbox.put(Changes(vec![2, 3]));
        assert_eq!(mailbox.take().unwrap().0, [1, 2, 3]);
    }
}
