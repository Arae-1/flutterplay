//! `OfflineMode`, the offline mode of the application as QML sees it. It is the Rust port of the C++ class `OfflineMode`
//! (`src/core/offline/offlinemode.h`). The state machine (the failure count, the probe, the switch) is in the core. The object shows the
//! state of `Update::Offline` and sends `Command::SetOfflineMode`.
//!
//! The C++ class sent `manualOfflineChanged`, `wentOnline`, and `wentOffline` itself. The core gives no event for them, so the object makes
//! them from the change of the state (`offline_signals`). It never sends `startedOffline` and `goOnlineFailed`: the core does not tell them.
//! A device in a group cannot choose the manual offline mode (the C++ class returned false): the object follows the group state and refuses.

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
    /// True while the device is in a group. A group needs the server, so the manual offline mode is refused.
    in_group: bool,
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
            in_group: false,
            shown: OfflineState::default(),
            registration: None,
        }
    }
}

/// The newest state of the offline mode and the newest group flag. A value that came later replaces an earlier one.
#[derive(Default)]
struct Offline {
    state: Option<OfflineState>,
    in_group: Option<bool>,
}

impl Delta for Offline {
    fn merge(&mut self, newer: Self) {
        // The signals compare the shown state with the newest state, so an older state in between does not matter.
        self.state = newer.state.or(self.state);
        self.in_group = newer.in_group.or(self.in_group);
    }
}

impl cxx_qt::Initialize for OfflineMode {
    fn initialize(mut self: Pin<&mut Self>) {
        let registration = subscribe(
            self.qt_thread(),
            |update| match update {
                Update::Offline(state) => Some(Offline {
                    state: Some(*state),
                    in_group: None,
                }),
                Update::Group(group) => Some(Offline {
                    state: None,
                    in_group: Some(group.in_group),
                }),
                _ => None,
            },
            Self::apply_state,
        );
        self.as_mut().rust_mut().get_mut().registration = Some(registration);
    }
}

impl OfflineMode {
    fn apply_state(mut self: Pin<&mut Self>, offline: Offline) {
        if let Some(in_group) = offline.in_group {
            self.as_mut().rust_mut().get_mut().in_group = in_group;
        }
        let Some(new) = offline.state else {
            return;
        };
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
        // A group needs the server for the songs, so the device does not go offline by choice while it is in a group.
        if manual && self.rust().in_group {
            return false;
        }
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
