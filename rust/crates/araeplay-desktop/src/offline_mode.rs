//! `OfflineMode`, the offline mode of the application as QML sees it. It is the Rust port of the C++ class `OfflineMode`
//! (`src/core/offline/offlinemode.h`). The state machine (the failure count, the probe, the switch) is in the core. The object shows the
//! state of `Update::Offline` and sends `Command::SetOfflineMode`.
//!
//! The C++ class sent `manualOfflineChanged`, `wentOnline`, and `wentOffline` itself. The core gives no event for them, so the object makes
//! them from the change of the state (`offline_signals`). It never sends `startedOffline` and `goOnlineFailed`: the core does not tell them.
//! The refusal of a manual offline mode in a group (the C++ class returned false) belongs to the group slice: the object never refuses.

use std::pin::Pin;

use araeplay_core::{Command, OfflineKind, OfflineState, Update};
use araeplay_desktop_logic::backend::{OfflineSignals, offline_signals};
use araeplay_desktop_logic::dispatcher::{Delta, Registration};
use cxx_qt::{CxxQtType, Threading};

use crate::backend::{OfflineMode, OfflineModeState};
use crate::qt_support::dispatcher::subscribe;
use crate::runtime;

/// The state of `OfflineMode`.
pub struct OfflineModeRust {
    pub(crate) state: OfflineModeState,
    pub(crate) offline: bool,
    pub(crate) manual_offline: bool,
    pub(crate) group_available: bool,
    pub(crate) probing: bool,
    /// The last state of the core that the object showed.
    shown: OfflineState,
    registration: Option<Registration>,
}

impl Default for OfflineModeRust {
    fn default() -> Self {
        Self {
            state: OfflineModeState::Online,
            offline: false,
            manual_offline: false,
            group_available: true,
            probing: false,
            shown: OfflineState::default(),
            registration: None,
        }
    }
}

/// The newest state of the offline mode.
struct Offline(OfflineState);

impl Delta for Offline {
    fn merge(&mut self, newer: Self) {
        // The signals compare the shown state with the newest state, so an older state in between does not matter.
        *self = newer;
    }
}

impl cxx_qt::Initialize for OfflineMode {
    fn initialize(mut self: Pin<&mut Self>) {
        let registration = subscribe(
            self.qt_thread(),
            |update| match update {
                Update::Offline(state) => Some(Offline(*state)),
                _ => None,
            },
            Self::apply_state,
        );
        self.as_mut().rust_mut().get_mut().registration = Some(registration);
    }
}

impl OfflineMode {
    fn apply_state(mut self: Pin<&mut Self>, offline: Offline) {
        let new = offline.0;
        let signals = offline_signals(self.rust().shown, new);
        {
            let shown = self.as_mut().rust_mut().get_mut();
            shown.shown = new;
            shown.state = match new.kind {
                OfflineKind::Online => OfflineModeState::Online,
                OfflineKind::Manual => OfflineModeState::OfflineManual,
                OfflineKind::Automatic => OfflineModeState::OfflineAutomatic,
            };
            shown.offline = new.is_offline();
            shown.manual_offline = new.kind == OfflineKind::Manual;
            shown.group_available = !new.is_offline();
            shown.probing = new.probing;
        }
        self.emit_signals(signals);
    }

    fn emit_signals(mut self: Pin<&mut Self>, signals: OfflineSignals) {
        if signals.state {
            self.as_mut().state_changed();
        }
        if signals.probing {
            self.as_mut().probing_changed();
        }
        if let Some(manual) = signals.manual_offline {
            self.as_mut().manual_offline_changed(manual);
        }
        if signals.went_offline {
            self.as_mut().went_offline();
        }
        if signals.went_online {
            self.as_mut().went_online();
        }
    }

    pub(crate) fn set_manual_offline(self: Pin<&mut Self>, manual: bool) -> bool {
        if let Some(core) = runtime::core() {
            core.send(Command::SetOfflineMode(manual));
        }
        true
    }

    pub(crate) fn go_online(self: Pin<&mut Self>) {
        if let Some(core) = runtime::core() {
            core.send(Command::SetOfflineMode(false));
        }
    }
}
