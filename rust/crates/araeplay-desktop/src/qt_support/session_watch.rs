//! What the list objects of the pages see of the session: the number of the server, whether the library is ready, and the offline mode.
//!
//! The C++ objects reloaded on `Session::libraryChanged` (a server set up or discarded, or the library opened) and on the change of the
//! offline mode. The core sends the same facts in `Update::Session` and `Update::Offline`. The filter `observe` keeps them. The object
//! keeps the last values in a `SessionWatch` and reads again when one of them changes.

use araeplay_core::{SessionPhase, Update};
use araeplay_desktop_logic::dispatcher::Delta;

/// The newest facts of one update kind. A new value replaces the older one of the same kind.
#[derive(Default)]
pub struct Observed {
    /// The number of the server, and whether the library is ready.
    pub session: Option<(u64, bool)>,
    /// True when the application is offline.
    pub offline: Option<bool>,
}

impl Delta for Observed {
    fn merge(&mut self, newer: Self) {
        if newer.session.is_some() {
            self.session = newer.session;
        }
        if newer.offline.is_some() {
            self.offline = newer.offline;
        }
    }
}

/// The filter of the subscription. It runs on the pump thread.
pub fn observe(update: &Update) -> Option<Observed> {
    match update {
        Update::Session(state) => Some(Observed {
            session: Some((state.server_epoch, state.phase == SessionPhase::Ready)),
            offline: None,
        }),
        Update::Offline(state) => Some(Observed {
            session: None,
            offline: Some(state.is_offline()),
        }),
        _ => None,
    }
}

/// The last facts that an object saw.
#[derive(Default)]
pub struct SessionWatch {
    epoch: Option<u64>,
    ready: bool,
    offline: bool,
}

impl SessionWatch {
    /// Keep the new facts. True when the object must read again: the server changed, the library became ready, or the offline mode
    /// changed. The first observation counts as a change: the object subscribes after the core may have changed, so it cannot tell
    /// which number it missed (the first observed change of a server is a forget or a set-up). A reload costs one read of the cache,
    /// and the lifetime rules keep it from sending a request.
    pub fn changed_by(&mut self, observed: &Observed) -> bool {
        let mut reload = false;
        if let Some((epoch, ready)) = observed.session {
            reload |= self.epoch.is_none_or(|old| old != epoch) || (ready && !self.ready);
            self.epoch = Some(epoch);
            self.ready = ready;
        }
        if let Some(offline) = observed.offline {
            reload |= offline != self.offline;
            self.offline = offline;
        }
        reload
    }

    /// True when the application is offline. An object sends no request then.
    pub fn is_offline(&self) -> bool {
        self.offline
    }
}
