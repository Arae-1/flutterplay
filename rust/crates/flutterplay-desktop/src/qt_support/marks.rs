//! The marks that the program applies at once to its objects. The object that sets a mark (`Annotations`) publishes it. The objects that
//! show items (`Search`) subscribe and change their copies. The core sends the marks of the server later, so this channel is local.
//!
//! A listener runs on the thread of the publisher. A listener of a Qt object only queues a call on its own thread, so it never waits.

use std::collections::HashMap;
use std::sync::Mutex;

use flutterplay_desktop_logic::annotations::MarkApplied;
use flutterplay_types::ItemKind;

type Listener = Box<dyn Fn(&MarkApplied) + Send + Sync>;

struct Listeners {
    next: u64,
    list: Vec<(u64, Listener)>,
}

static LISTENERS: Mutex<Listeners> = Mutex::new(Listeners {
    next: 0,
    list: Vec::new(),
});

static ITEM_NAMES: Mutex<Option<HashMap<(u8, String), String>>> = Mutex::new(None);

fn kind_key(kind: ItemKind) -> u8 {
    match kind {
        ItemKind::Song => 0,
        ItemKind::Album => 1,
        ItemKind::Artist => 2,
    }
}

/// Store the display name of a marked item so `Notifier` can format failure texts.
pub fn remember_name(kind: ItemKind, id: &str, name: &str) {
    if id.is_empty() || name.is_empty() {
        return;
    }
    let mut guard = ITEM_NAMES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let map = guard.get_or_insert_with(HashMap::new);
    map.insert((kind_key(kind), id.to_owned()), name.to_owned());
}

/// Read the last stored display name of an item, if any.
pub fn lookup_name(kind: ItemKind, id: &str) -> Option<String> {
    let guard = ITEM_NAMES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard
        .as_ref()
        .and_then(|map| map.get(&(kind_key(kind), id.to_owned())).cloned())
}

fn listeners() -> std::sync::MutexGuard<'static, Listeners> {
    LISTENERS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The registration of a listener. The listener stays while the value lives.
pub struct MarkRegistration {
    id: u64,
}

/// Register a listener for the marks that the object applies.
pub fn subscribe(listener: impl Fn(&MarkApplied) + Send + Sync + 'static) -> MarkRegistration {
    let mut all = listeners();
    all.next += 1;
    let id = all.next;
    all.list.push((id, Box::new(listener)));
    MarkRegistration { id }
}

impl Drop for MarkRegistration {
    fn drop(&mut self) {
        listeners().list.retain(|(id, _)| *id != self.id);
    }
}

/// Give a mark to all listeners.
pub fn publish(mark: &MarkApplied) {
    for (_, listener) in &listeners().list {
        listener(mark);
    }
}
