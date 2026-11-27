//! What the list objects of the pages see of the session: the number of the server, whether the library is ready, and the offline mode.
//!
//! The C++ objects reloaded on `Session::libraryChanged` (a server set up or discarded, or the library opened) and on the change of the
//! offline mode. The core sends the same facts in `Update::Session` and `Update::Offline`. The filter `observe` keeps them. The object
//! keeps the last values in a `SessionWatch` and reads again when one of them changes.

use flutterplay_core::{SessionPhase, Update};

use crate::dispatcher::Delta;

/// The newest facts of one update kind. A new value replaces the older one of the same kind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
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
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SessionWatch {
    epoch: Option<u64>,
    ready: bool,
    offline: bool,
}

impl SessionWatch {
    /// Create a watch seeded with the state that the object already saw when it attached to a session.
    pub fn seeded(epoch: u64, ready: bool, offline: bool) -> Self {
        let mut watch = Self::default();
        watch.seed(epoch, ready, offline);
        watch
    }

    /// Seed the watch with the current session and offline state. When an object attaches after the session is already `Ready`,
    /// later `Update::Session` messages for the same `epoch` and `ready` state do not trigger a spurious reload.
    pub fn seed(&mut self, epoch: u64, ready: bool, offline: bool) {
        self.epoch = Some(epoch);
        self.ready = ready;
        self.offline = offline;
    }

    /// Keep the new facts. True when the object must read again: the server changed, the library became ready, or the offline mode
    /// changed. When the watch was not seeded, the first observation counts as a change because the object may have missed an
    /// earlier transition.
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

#[cfg(test)]
mod tests {
    use flutterplay_core::{OfflineKind, OfflineState, SessionState, SyncPhase};

    use super::*;

    fn session_update(epoch: u64, phase: SessionPhase, sync_phase: SyncPhase) -> Update {
        Update::Session(SessionState {
            server_epoch: epoch,
            phase,
            sync_phase,
            syncing: sync_phase != SyncPhase::Idle,
            ..SessionState::default()
        })
    }

    #[test]
    fn a_seeded_ready_watch_ignores_sync_updates_for_the_same_epoch() {
        let mut watch = SessionWatch::seeded(1, true, false);
        let sync_progress = observe(&session_update(1, SessionPhase::Ready, SyncPhase::Albums))
            .expect("session update is observed");
        assert!(!watch.changed_by(&sync_progress));
        assert!(!watch.is_offline());

        // Switching servers or forgetting the server changes the epoch and triggers a reload.
        let forgotten = observe(&session_update(2, SessionPhase::NoServer, SyncPhase::Idle))
            .expect("session update is observed");
        assert!(watch.changed_by(&forgotten));
    }

    #[test]
    fn a_seeded_not_ready_watch_reloads_when_the_library_becomes_ready() {
        let mut watch = SessionWatch::seeded(0, false, false);
        let initial_no_server =
            observe(&session_update(0, SessionPhase::NoServer, SyncPhase::Idle))
                .expect("session update is observed");
        assert!(!watch.changed_by(&initial_no_server));

        let connecting = observe(&session_update(
            1,
            SessionPhase::Connecting,
            SyncPhase::Idle,
        ))
        .expect("session update is observed");
        assert!(watch.changed_by(&connecting));

        let ready = observe(&session_update(1, SessionPhase::Ready, SyncPhase::Checking))
            .expect("session update is observed");
        assert!(watch.changed_by(&ready));
    }

    #[test]
    fn a_seeded_offline_watch_knows_offline_state_and_reloads_on_transitions() {
        let mut watch = SessionWatch::seeded(1, true, true);
        assert!(watch.is_offline());

        let same_offline = observe(&Update::Offline(OfflineState {
            kind: OfflineKind::Manual,
            probing: false,
        }))
        .expect("offline update is observed");
        assert!(!watch.changed_by(&same_offline));

        let online = observe(&Update::Offline(OfflineState {
            kind: OfflineKind::Online,
            probing: false,
        }))
        .expect("offline update is observed");
        assert!(watch.changed_by(&online));
        assert!(!watch.is_offline());
    }

    #[test]
    fn an_unseeded_watch_reloads_on_first_observation_and_merges_latest_deltas() {
        let mut watch = SessionWatch::default();
        let mut delta = observe(&session_update(
            1,
            SessionPhase::Connecting,
            SyncPhase::Idle,
        ))
        .expect("session update is observed");
        let newer = observe(&session_update(1, SessionPhase::Ready, SyncPhase::Artists))
            .expect("session update is observed");
        delta.merge(newer);

        assert!(watch.changed_by(&delta));
        assert!(!watch.changed_by(&delta));
    }
}
