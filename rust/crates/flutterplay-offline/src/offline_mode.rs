// SPDX-License-Identifier: GPL-3.0-or-later
//! Offline mode state machine controlling network access and automatic server probing.

use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use flutterplay_api::{ApiTransport, SubsonicClient};
use flutterplay_types::{ApiError, ErrorKind};

use crate::runtime::AsyncRuntime;

/// Current online/offline state of the application.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum OfflineModeState {
    #[default]
    Online,
    OfflineManual,
    OfflineAutomatic,
}

/// Events emitted by [`OfflineMode`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OfflineModeEvent {
    StateChanged,
    ProbingChanged,
    ManualOfflineChanged(bool),
    WentOnline,
    WentOffline,
    StartedOffline,
    GoOnlineFailed(ApiError),
}

type Listener = Arc<dyn Fn(OfflineModeEvent) + Send + Sync>;

struct Inner {
    client: Option<Arc<SubsonicClient>>,
    state: OfflineModeState,
    failures: i32,
    group_active: bool,
    probe_running: bool,
    generation: u64,
    timer_generation: u64,
    probe_interval_ms: u64,
    next_listener_id: u64,
    listeners: Vec<(u64, Listener)>,
}

/// Controls when the application uses the network and probes the server for recovery.
pub struct OfflineMode {
    transport: Arc<ApiTransport>,
    runtime: Arc<dyn AsyncRuntime>,
    inner: Mutex<Inner>,
}

impl OfflineMode {
    /// Number of consecutive connection failures that switch to [`OfflineModeState::OfflineAutomatic`].
    pub const FAILURES_BEFORE_OFFLINE: i32 = 3;
    /// Default interval between automatic probes in milliseconds.
    pub const PROBE_INTERVAL_MS: u64 = 30_000;
    /// Timeout of one server probe in milliseconds.
    pub const PROBE_TIMEOUT_MS: u64 = 8_000;

    /// Create an offline mode controller attached to `transport` and `runtime`.
    pub fn new(transport: Arc<ApiTransport>, runtime: Arc<dyn AsyncRuntime>) -> Arc<Self> {
        let mode = Arc::new(Self {
            transport: Arc::clone(&transport),
            runtime,
            inner: Mutex::new(Inner {
                client: None,
                state: OfflineModeState::Online,
                failures: 0,
                group_active: false,
                probe_running: false,
                generation: 0,
                timer_generation: 0,
                probe_interval_ms: Self::PROBE_INTERVAL_MS,
                next_listener_id: 0,
                listeners: Vec::new(),
            }),
        });
        let weak: Weak<Self> = Arc::downgrade(&mode);
        transport.set_api_observer(Some(Arc::new(move |error| {
            if let Some(mode) = weak.upgrade() {
                mode.on_api_result(error);
            }
        })));
        mode
    }

    /// Register an event listener and return its subscription id.
    pub fn add_listener(&self, listener: Listener) -> u64 {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.next_listener_id += 1;
        let id = inner.next_listener_id;
        inner.listeners.push((id, listener));
        id
    }

    /// Remove a previously registered listener.
    pub fn remove_listener(&self, id: u64) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.listeners.retain(|(entry_id, _)| *entry_id != id);
    }

    fn emit(&self, event: OfflineModeEvent) {
        let listeners: Vec<Listener> = {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner
                .listeners
                .iter()
                .map(|(_, cb)| Arc::clone(cb))
                .collect()
        };
        for cb in listeners {
            cb(event.clone());
        }
    }

    /// Return the current state.
    pub fn state(&self) -> OfflineModeState {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).state
    }

    /// Return `true` in both manual and automatic offline states.
    pub fn is_offline(&self) -> bool {
        self.state() != OfflineModeState::Online
    }

    /// Return `true` when the user chose offline mode.
    pub fn is_manual_offline(&self) -> bool {
        self.state() == OfflineModeState::OfflineManual
    }

    /// Return `true` when group sessions are available (not offline).
    pub fn group_available(&self) -> bool {
        !self.is_offline()
    }

    /// Return `true` while a server probe is in flight.
    pub fn is_probing(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .probe_running
    }

    fn set_state(self: &Arc<Self>, state: OfflineModeState) {
        let timer_to_start = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.state == state {
                return;
            }
            inner.state = state;
            let offline = state != OfflineModeState::Online;
            self.transport.set_blocked(offline);
            inner.timer_generation += 1;
            if state == OfflineModeState::OfflineAutomatic && inner.client.is_some() {
                Some((inner.timer_generation, inner.probe_interval_ms))
            } else {
                None
            }
        };
        if let Some((timer_gen, interval_ms)) = timer_to_start {
            self.spawn_probe_timer(timer_gen, interval_ms);
        }
        self.emit(OfflineModeEvent::StateChanged);
    }

    fn spawn_probe_timer(self: &Arc<Self>, timer_gen: u64, interval_ms: u64) {
        let weak = Arc::downgrade(self);
        let runtime = Arc::clone(&self.runtime);
        let interval = Duration::from_millis(interval_ms.max(1));
        self.runtime.spawn(Box::pin(async move {
            loop {
                runtime.sleep(interval).await;
                let Some(mode) = weak.upgrade() else {
                    break;
                };
                let should_fire = {
                    let inner = mode.inner.lock().unwrap_or_else(|e| e.into_inner());
                    inner.timer_generation == timer_gen
                        && inner.state == OfflineModeState::OfflineAutomatic
                        && inner.client.is_some()
                };
                if !should_fire {
                    break;
                }
                mode.probe(false, false);
            }
        }));
    }

    /// Set the active client, or `None` when no server is configured.
    pub fn set_client(self: &Arc<Self>, client: Option<Arc<SubsonicClient>>) {
        let (probing_stopped, leave_automatic) = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let same = match (&inner.client, &client) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            };
            if same {
                return;
            }
            let had_client_none = client.is_none();
            inner.client = client;
            inner.generation += 1;
            inner.failures = 0;
            let probing_stopped = if inner.probe_running {
                inner.probe_running = false;
                true
            } else {
                false
            };
            if had_client_none {
                inner.timer_generation += 1;
            }
            let leave_automatic =
                had_client_none && inner.state == OfflineModeState::OfflineAutomatic;
            (probing_stopped, leave_automatic)
        };
        if probing_stopped {
            self.emit(OfflineModeEvent::ProbingChanged);
        }
        if leave_automatic {
            self.set_state(OfflineModeState::Online);
        }
    }

    /// Set the interval between automatic probes in milliseconds.
    pub fn set_probe_interval_ms(self: &Arc<Self>, interval_ms: u64) {
        let restart = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.probe_interval_ms = interval_ms;
            if inner.state == OfflineModeState::OfflineAutomatic && inner.client.is_some() {
                inner.timer_generation += 1;
                Some((inner.timer_generation, interval_ms))
            } else {
                None
            }
        };
        if let Some((timer_gen, interval)) = restart {
            self.spawn_probe_timer(timer_gen, interval);
        }
    }

    /// Set whether the device is in an active group session.
    pub fn set_group_active(&self, active: bool) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.group_active = active;
        inner.failures = 0;
    }

    /// Immediately switch to automatic offline mode when the system reports loss of network connectivity.
    /// Does nothing when no client is configured, already offline (manual or automatic), or in a group.
    pub fn on_network_lost(self: &Arc<Self>) {
        let should_switch = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.client.is_none()
                || inner.state != OfflineModeState::Online
                || inner.group_active
            {
                false
            } else {
                inner.failures = 0;
                true
            }
        };
        if should_switch {
            self.set_state(OfflineModeState::OfflineAutomatic);
            self.emit(OfflineModeEvent::WentOffline);
        }
    }

    /// Enable or disable manual offline mode. Return `false` when the change is refused, which happens while in a group.
    pub fn set_manual_offline(self: &Arc<Self>, manual: bool) -> bool {
        if !manual {
            self.go_online();
            return true;
        }
        let changed = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.group_active {
                return false;
            }
            if inner.state != OfflineModeState::OfflineManual {
                inner.failures = 0;
                true
            } else {
                false
            }
        };
        if changed {
            self.set_state(OfflineModeState::OfflineManual);
            self.emit(OfflineModeEvent::ManualOfflineChanged(true));
        }
        true
    }

    /// Leave offline mode and probe the server immediately.
    pub fn go_online(self: &Arc<Self>) {
        let left_manual = {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.state == OfflineModeState::Online {
                return;
            }
            inner.state == OfflineModeState::OfflineManual
        };
        if left_manual {
            self.set_state(OfflineModeState::OfflineAutomatic);
            self.emit(OfflineModeEvent::ManualOfflineChanged(false));
        }
        self.probe(true, false);
    }

    /// Probe the server once at startup when not in manual offline mode.
    pub fn start(self: &Arc<Self>) {
        let should_probe = {
            let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.client.is_some() && inner.state != OfflineModeState::OfflineManual
        };
        if should_probe {
            self.probe(false, true);
        }
    }

    fn on_api_result(self: &Arc<Self>, error: Option<&ApiError>) {
        let switch = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if inner.client.is_none()
                || inner.state != OfflineModeState::Online
                || inner.probe_running
            {
                return;
            }
            if let Some(err) = error
                && err.kind == ErrorKind::Offline
            {
                return;
            }
            let is_conn_failure = error.is_some_and(ApiError::is_connection_failure);
            if inner.group_active || !is_conn_failure {
                inner.failures = 0;
                return;
            }
            inner.failures += 1;
            if inner.failures >= Self::FAILURES_BEFORE_OFFLINE {
                inner.failures = 0;
                true
            } else {
                false
            }
        };
        if switch {
            self.set_state(OfflineModeState::OfflineAutomatic);
            self.emit(OfflineModeEvent::WentOffline);
        }
    }

    fn probe(self: &Arc<Self>, by_user: bool, at_start: bool) {
        let Some((client, generation)) = ({
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let Some(client) = inner.client.clone() else {
                return;
            };
            if inner.probe_running {
                return;
            }
            inner.probe_running = true;
            Some((client, inner.generation))
        }) else {
            return;
        };
        self.emit(OfflineModeEvent::ProbingChanged);

        let weak = Arc::downgrade(self);
        let fut = client.ping(Some(Duration::from_millis(Self::PROBE_TIMEOUT_MS)));
        self.runtime.spawn(Box::pin(async move {
            let result = fut.await;
            let Some(mode) = weak.upgrade() else {
                return;
            };
            let (stale, state) = {
                let mut inner = mode.inner.lock().unwrap_or_else(|e| e.into_inner());
                if generation != inner.generation {
                    return;
                }
                inner.probe_running = false;
                (false, inner.state)
            };
            if stale {
                return;
            }
            mode.emit(OfflineModeEvent::ProbingChanged);

            let reached = match &result {
                Ok(_) => true,
                Err(err) => !err.is_connection_failure(),
            };
            if reached {
                if state != OfflineModeState::OfflineManual {
                    {
                        let mut inner = mode.inner.lock().unwrap_or_else(|e| e.into_inner());
                        inner.failures = 0;
                    }
                    mode.set_state(OfflineModeState::Online);
                    mode.emit(OfflineModeEvent::WentOnline);
                }
                return;
            }
            if at_start {
                {
                    let mut inner = mode.inner.lock().unwrap_or_else(|e| e.into_inner());
                    inner.failures = 0;
                }
                mode.set_state(OfflineModeState::OfflineAutomatic);
                mode.emit(OfflineModeEvent::WentOffline);
                mode.emit(OfflineModeEvent::StartedOffline);
            } else if by_user && let Err(err) = result {
                mode.emit(OfflineModeEvent::GoOnlineFailed(err));
            }
        }));
    }
}

impl Drop for OfflineMode {
    fn drop(&mut self) {
        self.transport.set_api_observer(None);
        self.transport.set_blocked(false);
    }
}
