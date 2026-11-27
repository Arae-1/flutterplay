//! `OfflineMode`, the offline mode of the application as QML sees it. It is the Rust port of the C++ class `OfflineMode`
//! (`src/core/offline/offlinemode.h`). The state machine (the failure count, the probe, the switch) is in the core. The object shows the
//! state of `Update::Offline` and sends `Command::SetOfflineMode`.
//!
//! The C++ class changes its state at once when the user chooses the manual mode or leaves it. The object does the same: it shows the
//! new state before the core answers, and the core sends the probe result later. The C++ class sent `manualOfflineChanged`,
//! `wentOnline`, and `wentOffline` itself. The object makes them from the change of the state (`offline_signals`). It sends
//! `goOnlineFailed` when the core reports a failed probe of `goOnline`. It never sends `startedOffline`: the core does not tell it.
//! A device in a group cannot choose the manual offline mode (the C++ class returned false): the object follows the group state and refuses.

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use flutterplay_core::{Command, CommandId, OfflineKind, OfflineState, Update};
use flutterplay_desktop_logic::backend::{
    OfflineSignals, api_error_kind_code, manual_choice, offline_signals,
};
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_desktop_logic::sent::ack_cmd;

use crate::backend::ffi::make_api_error;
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
    /// True while the device is in a group. A group needs the server. So the manual offline mode is refused.
    in_group: bool,
    /// The last state that the object showed. It holds the state of the user choice too, until the core answers.
    shown: OfflineState,
    /// The latest authoritative state received from the core.
    core_state: OfflineState,
    /// The user choice that the core has not answered yet: `Some(true)` waits for the manual state, `Some(false)` waits for the
    /// state that is not manual. A state of the core that does not match is an older one, and it is not shown.
    pending_manual: Option<bool>,
    /// Command id of the pending manual/online choice.
    pending_cmd: Option<CommandId>,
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
            core_state: OfflineState::default(),
            pending_manual: None,
            pending_cmd: None,
            registration: None,
        }
    }
}

/// The newest state of the offline mode and the newest group flag. A value that came later replaces an earlier one. Every failed
/// probe of `goOnline` is kept, in order.
#[derive(Default)]
struct Offline {
    state: Option<OfflineState>,
    in_group: Option<bool>,
    go_online_failures: Vec<flutterplay_types::ApiError>,
    command_done: Option<CommandId>,
}

impl Delta for Offline {
    fn merge(&mut self, newer: Self) {
        // The signals compare the shown state with the newest state, so an older state in between does not matter.
        self.state = newer.state.or(self.state);
        self.in_group = newer.in_group.or(self.in_group);
        self.go_online_failures.extend(newer.go_online_failures);
        self.command_done = match (self.command_done, newer.command_done) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
    }
}

impl cxx_qt::Initialize for OfflineMode {
    fn initialize(mut self: Pin<&mut Self>) {
        let registration = subscribe(
            self.qt_thread(),
            |update| match update {
                Update::Offline(state) => Some(Offline {
                    state: Some(*state),
                    ..Offline::default()
                }),
                Update::GoOnlineFailed(error) => Some(Offline {
                    go_online_failures: vec![error.clone()],
                    ..Offline::default()
                }),
                Update::Group(group) => Some(Offline {
                    in_group: Some(group.in_group),
                    ..Offline::default()
                }),
                Update::CommandDone(id) => Some(Offline {
                    command_done: Some(*id),
                    ..Offline::default()
                }),
                _ => None,
            },
            Self::apply_state,
        );
        self.as_mut().rust_mut().get_mut().registration = Some(registration);
    }
}

impl OfflineMode {
    /// True while the offline state that the object shows is offline.
    pub(crate) fn is_shown_offline(&self) -> bool {
        self.rust().offline
    }

    fn apply_state(mut self: Pin<&mut Self>, offline: Offline) {
        if let Some(in_group) = offline.in_group {
            self.as_mut().rust_mut().get_mut().in_group = in_group;
        }
        if let Some(new) = offline.state {
            self.as_mut().rust_mut().get_mut().core_state = new;
            let answers_choice = match self.rust().pending_manual {
                Some(manual) => (new.kind == OfflineKind::Manual) == manual,
                None => true,
            };
            if answers_choice {
                let state = self.as_mut().rust_mut().get_mut();
                state.pending_manual = None;
                state.pending_cmd = None;
                self.as_mut().show(new);
            }
        }
        if let Some(done_id) = offline.command_done {
            let acked = ack_cmd(&mut self.as_mut().rust_mut().get_mut().pending_cmd, done_id);
            if acked {
                self.as_mut().rust_mut().get_mut().pending_manual = None;
                let core_state = self.rust().core_state;
                if self.rust().shown != core_state {
                    self.as_mut().show(core_state);
                }
            }
        }
        for error in &offline.go_online_failures {
            self.as_mut().report_go_online_failed(error);
        }
    }

    /// Show a state. The signals follow the change from the state that the object showed before.
    fn show(mut self: Pin<&mut Self>, new: OfflineState) {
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

    /// Send the error of a failed probe as the `ApiError` of the signal `goOnlineFailed`.
    fn report_go_online_failed(mut self: Pin<&mut Self>, error: &flutterplay_types::ApiError) {
        let detail = QString::from(error.detail.as_str());
        let made = make_api_error(api_error_kind_code(error.kind), &detail, error.code);
        if let Some(made) = made.as_ref() {
            self.as_mut().go_online_failed(made);
        }
    }

    /// Tell that the device is in a group, or leaves it. The group object calls it at once. The C++ class has `setGroupActive`.
    pub(crate) fn set_group_active(mut self: Pin<&mut Self>, active: bool) {
        self.as_mut().rust_mut().get_mut().in_group = active;
    }

    /// Choose offline mode (true) or leave it (false). The state changes at once, as in the C++ class.
    pub(crate) fn set_manual_offline(mut self: Pin<&mut Self>, manual: bool) -> bool {
        if !manual {
            self.go_online();
            return true;
        }
        // A group needs the server for the songs, so the device does not go offline by choice while it is in a group.
        if self.rust().in_group {
            return false;
        }
        let new = manual_choice(self.rust().shown, true);
        let cmd_id = runtime::core().map(|core| core.send(Command::SetOfflineMode(true)));
        {
            let state = self.as_mut().rust_mut().get_mut();
            state.pending_manual = Some(true);
            state.pending_cmd = cmd_id;
        }
        self.as_mut().show(new);
        true
    }

    /// Leave an offline state. The state changes at once. The core probes the server.
    pub(crate) fn go_online(mut self: Pin<&mut Self>) {
        if self.rust().shown.kind == OfflineKind::Online {
            return;
        }
        let new = manual_choice(self.rust().shown, false);
        let cmd_id = runtime::core().map(|core| core.send(Command::SetOfflineMode(false)));
        {
            let state = self.as_mut().rust_mut().get_mut();
            state.pending_manual = Some(false);
            state.pending_cmd = cmd_id;
        }
        self.as_mut().show(new);
    }
}
