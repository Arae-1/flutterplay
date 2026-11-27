// SPDX-License-Identifier: GPL-3.0-or-later
//! Links between clock sync state machines and encrypted transports (`synctransportlink.*`).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use flutterplay_group_sync::syncguest::{GuestOutput, GuestTimer, SyncGuest};
use flutterplay_group_sync::synchost::{HostOutput, HostTimer, SyncHost};
use flutterplay_group_sync::{Clock, SyncPlayer, Text, TimerCommand};
use flutterplay_group_wire::DecodeError;
use flutterplay_group_wire::frames::MessageType;
use tokio::runtime::Handle;
use tokio::task::JoinHandle;

use crate::guest_transport::{GroupGuestTransport, GuestTransportEvent};
use crate::host_transport::{GroupHostTransport, HostTransportEvent, MemberId};
use crate::log::{group_warn, sync_debug};

/// Re-exported sync wire codecs matching C++ `SyncWire`.
pub mod sync_wire {
    pub use flutterplay_group_wire::sync::{
        PingMessage, PongMessage, StateMessage, decode_ping, decode_pong, decode_state,
        encode_ping, encode_pong, encode_state,
    };
}

use sync_wire::{
    StateMessage, decode_ping, decode_pong, decode_state, encode_ping, encode_pong, encode_state,
};

#[derive(Default)]
struct TimerSlot {
    generation: u64,
    handle: Option<JoinHandle<()>>,
}

impl TimerSlot {
    fn stop(&mut self) {
        self.generation += 1;
        if let Some(handle) = self.handle.take() {
            handle.abort();
        }
    }
}

impl Drop for TimerSlot {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            handle.abort();
        }
    }
}

#[derive(Default)]
struct HostTimers {
    heartbeat: TimerSlot,
    start: TimerSlot,
    adopt: TimerSlot,
}

impl HostTimers {
    fn slot_mut(&mut self, timer: HostTimer) -> &mut TimerSlot {
        match timer {
            HostTimer::Heartbeat => &mut self.heartbeat,
            HostTimer::Start => &mut self.start,
            HostTimer::Adopt => &mut self.adopt,
        }
    }
}

/// Connects [`SyncHost`] to [`GroupHostTransport`] and drives its timers on Tokio.
pub struct SyncHostLink<C: Clock + Send + Sync + 'static, P: SyncPlayer + Send + 'static> {
    host: Arc<Mutex<SyncHost<C, P>>>,
    transport: GroupHostTransport,
    timers: Arc<Mutex<HostTimers>>,
    runtime: Handle,
    rx_task: JoinHandle<()>,
}

impl<C: Clock + Send + Sync + 'static, P: SyncPlayer + Send + 'static> SyncHostLink<C, P> {
    pub fn new(host: SyncHost<C, P>, transport: GroupHostTransport) -> Self {
        Self::with_runtime(host, transport, Handle::current())
    }

    pub fn with_runtime(
        host: SyncHost<C, P>,
        transport: GroupHostTransport,
        runtime: Handle,
    ) -> Self {
        let host = Arc::new(Mutex::new(host));
        let timers = Arc::new(Mutex::new(HostTimers::default()));
        let mut rx = transport.subscribe();

        let host_ref = Arc::clone(&host);
        let transport_ref = transport.clone();
        let timers_ref = Arc::clone(&timers);
        let rt_ref = runtime.clone();

        let rx_task = runtime.spawn(async move {
            while let Some(event) = rx.recv().await {
                match event {
                    HostTransportEvent::MemberJoined(member) => {
                        let state = {
                            let guard = host_ref.lock().unwrap_or_else(|e| e.into_inner());
                            guard.current_state()
                        };
                        transport_ref.send(member, MessageType::State as u8, &encode_state(&state));
                    }
                    HostTransportEvent::MessageReceived {
                        member,
                        msg_type,
                        payload,
                    } if msg_type == MessageType::Ping as u8 => {
                        on_ping_message(
                            &host_ref,
                            &transport_ref,
                            &timers_ref,
                            &rt_ref,
                            member,
                            &payload,
                        );
                    }
                    _ => {}
                }
            }
        });

        Self {
            host,
            transport,
            timers,
            runtime,
            rx_task,
        }
    }

    pub fn start_track(&self, track_id: &Text, url: &str, lead_ns: i64, playing: bool) {
        let output = {
            let mut guard = self.host.lock().unwrap_or_else(|e| e.into_inner());
            guard.start_track(track_id, url, lead_ns, playing);
            guard.take_output()
        };
        apply_host_output(
            &self.host,
            &self.transport,
            &self.timers,
            &self.runtime,
            output,
        );
    }

    pub fn adopt_track(&self, track_id: &Text) {
        let output = {
            let mut guard = self.host.lock().unwrap_or_else(|e| e.into_inner());
            guard.adopt_track(track_id);
            guard.take_output()
        };
        apply_host_output(
            &self.host,
            &self.transport,
            &self.timers,
            &self.runtime,
            output,
        );
    }

    pub fn stop_track(&self) {
        let output = {
            let mut guard = self.host.lock().unwrap_or_else(|e| e.into_inner());
            guard.stop_track();
            guard.take_output()
        };
        apply_host_output(
            &self.host,
            &self.transport,
            &self.timers,
            &self.runtime,
            output,
        );
    }

    pub fn set_paused(&self, paused: bool) {
        let output = {
            let mut guard = self.host.lock().unwrap_or_else(|e| e.into_inner());
            guard.set_paused(paused);
            guard.take_output()
        };
        apply_host_output(
            &self.host,
            &self.transport,
            &self.timers,
            &self.runtime,
            output,
        );
    }

    pub fn seek_to(&self, position_ns: i64) {
        let output = {
            let mut guard = self.host.lock().unwrap_or_else(|e| e.into_inner());
            guard.seek_to(position_ns);
            guard.take_output()
        };
        apply_host_output(
            &self.host,
            &self.transport,
            &self.timers,
            &self.runtime,
            output,
        );
    }

    pub fn on_loaded(&self) {
        let output = {
            let mut guard = self.host.lock().unwrap_or_else(|e| e.into_inner());
            guard.on_loaded();
            guard.take_output()
        };
        apply_host_output(
            &self.host,
            &self.transport,
            &self.timers,
            &self.runtime,
            output,
        );
    }

    pub fn on_restarted(&self) {
        let output = {
            let mut guard = self.host.lock().unwrap_or_else(|e| e.into_inner());
            guard.on_restarted();
            guard.take_output()
        };
        apply_host_output(
            &self.host,
            &self.transport,
            &self.timers,
            &self.runtime,
            output,
        );
    }

    pub fn with_host<R>(&self, f: impl FnOnce(&SyncHost<C, P>) -> R) -> R {
        let guard = self.host.lock().unwrap_or_else(|e| e.into_inner());
        f(&guard)
    }

    pub fn close(&self) {
        self.rx_task.abort();
        let mut guard = self.timers.lock().unwrap_or_else(|e| e.into_inner());
        guard.heartbeat.stop();
        guard.start.stop();
        guard.adopt.stop();
    }
}

impl<C: Clock + Send + Sync + 'static, P: SyncPlayer + Send + 'static> Drop for SyncHostLink<C, P> {
    fn drop(&mut self) {
        self.close();
    }
}

fn decode_sync_logged<T>(
    kind: &str,
    payload: &[u8],
    decoder: impl FnOnce(&[u8]) -> Result<T, DecodeError>,
) -> Option<T> {
    match decoder(payload) {
        Ok(value) => Some(value),
        Err(err) => {
            group_warn(&format!(
                "A sync message of the kind {kind} cannot be read ({} bytes): {err}",
                payload.len()
            ));
            None
        }
    }
}

fn on_ping_message<C: Clock + Send + Sync + 'static, P: SyncPlayer + Send + 'static>(
    host: &Arc<Mutex<SyncHost<C, P>>>,
    transport: &GroupHostTransport,
    timers: &Arc<Mutex<HostTimers>>,
    runtime: &Handle,
    member: MemberId,
    payload: &[u8],
) {
    let Some(ping) = decode_sync_logged("ping", payload, decode_ping) else {
        return;
    };
    let (pong, output) = {
        let mut guard = host.lock().unwrap_or_else(|e| e.into_inner());
        let pong = guard.handle_ping(&ping);
        let output = guard.take_output();
        (pong, output)
    };
    transport.send(member, MessageType::Pong as u8, &encode_pong(&pong));
    apply_host_output(host, transport, timers, runtime, output);
}

fn apply_host_output<C: Clock + Send + Sync + 'static, P: SyncPlayer + Send + 'static>(
    host: &Arc<Mutex<SyncHost<C, P>>>,
    transport: &GroupHostTransport,
    timers: &Arc<Mutex<HostTimers>>,
    runtime: &Handle,
    output: Vec<HostOutput>,
) {
    for item in output {
        match item {
            HostOutput::StateChanged(state) => {
                sync_debug(&format!(
                    "state-send seq {} host-time {} position {}",
                    state.seq, state.host_time_ns, state.position_ns
                ));
                transport.send_to_all(MessageType::State as u8, &encode_state(&state));
            }
            HostOutput::Timer(cmd) => {
                let mut tguard = timers.lock().unwrap_or_else(|e| e.into_inner());
                match cmd {
                    TimerCommand::Stop(timer) => tguard.slot_mut(timer).stop(),
                    TimerCommand::Start {
                        timer,
                        interval_ms,
                        single_shot,
                    } => {
                        let slot = tguard.slot_mut(timer);
                        slot.stop();
                        let generation = slot.generation;
                        let host_ref = Arc::clone(host);
                        let transport_ref = transport.clone();
                        let timers_ref = Arc::clone(timers);
                        let rt_ref = runtime.clone();
                        slot.handle = Some(runtime.spawn(async move {
                            let delay = Duration::from_millis(interval_ms);
                            if single_shot {
                                tokio::time::sleep(delay).await;
                                let active = {
                                    let guard =
                                        timers_ref.lock().unwrap_or_else(|e| e.into_inner());
                                    let slot = match timer {
                                        HostTimer::Heartbeat => &guard.heartbeat,
                                        HostTimer::Start => &guard.start,
                                        HostTimer::Adopt => &guard.adopt,
                                    };
                                    slot.generation == generation
                                };
                                if !active {
                                    return;
                                }
                                let output = {
                                    let mut guard =
                                        host_ref.lock().unwrap_or_else(|e| e.into_inner());
                                    guard.on_timer(timer);
                                    guard.take_output()
                                };
                                apply_host_output(
                                    &host_ref,
                                    &transport_ref,
                                    &timers_ref,
                                    &rt_ref,
                                    output,
                                );
                            } else {
                                let mut interval = tokio::time::interval(delay);
                                interval.set_missed_tick_behavior(
                                    tokio::time::MissedTickBehavior::Delay,
                                );
                                interval.tick().await;
                                loop {
                                    interval.tick().await;
                                    let active = {
                                        let guard =
                                            timers_ref.lock().unwrap_or_else(|e| e.into_inner());
                                        let slot = match timer {
                                            HostTimer::Heartbeat => &guard.heartbeat,
                                            HostTimer::Start => &guard.start,
                                            HostTimer::Adopt => &guard.adopt,
                                        };
                                        slot.generation == generation
                                    };
                                    if !active {
                                        break;
                                    }
                                    let output = {
                                        let mut guard =
                                            host_ref.lock().unwrap_or_else(|e| e.into_inner());
                                        guard.on_timer(timer);
                                        guard.take_output()
                                    };
                                    apply_host_output(
                                        &host_ref,
                                        &transport_ref,
                                        &timers_ref,
                                        &rt_ref,
                                        output,
                                    );
                                }
                            }
                        }));
                    }
                }
            }
        }
    }
}

#[derive(Default)]
struct GuestTimers {
    ping: TimerSlot,
    control: TimerSlot,
    start: TimerSlot,
    wait: TimerSlot,
}

impl GuestTimers {
    fn slot_mut(&mut self, timer: GuestTimer) -> &mut TimerSlot {
        match timer {
            GuestTimer::Ping => &mut self.ping,
            GuestTimer::Control => &mut self.control,
            GuestTimer::Start => &mut self.start,
            GuestTimer::Wait => &mut self.wait,
        }
    }
}

/// Optional handler that intercepts host sync states before [`SyncGuest`].
pub type StateHandler = Arc<dyn Fn(StateMessage) + Send + Sync>;

/// Connects [`SyncGuest`] to [`GroupGuestTransport`] and drives its timers on Tokio.
pub struct SyncGuestLink<C: Clock + Send + Sync + 'static, P: SyncPlayer + Send + 'static> {
    guest: Arc<Mutex<SyncGuest<C, P>>>,
    transport: GroupGuestTransport,
    timers: Arc<Mutex<GuestTimers>>,
    runtime: Handle,
    rx_task: JoinHandle<()>,
}

impl<C: Clock + Send + Sync + 'static, P: SyncPlayer + Send + 'static> SyncGuestLink<C, P> {
    pub fn new(
        guest: SyncGuest<C, P>,
        transport: GroupGuestTransport,
        state_handler: Option<StateHandler>,
    ) -> Self {
        Self::with_runtime(guest, transport, state_handler, Handle::current())
    }

    pub fn with_runtime(
        guest: SyncGuest<C, P>,
        transport: GroupGuestTransport,
        state_handler: Option<StateHandler>,
        runtime: Handle,
    ) -> Self {
        let guest = Arc::new(Mutex::new(guest));
        let timers = Arc::new(Mutex::new(GuestTimers::default()));
        let mut rx = transport.subscribe();

        let guest_ref = Arc::clone(&guest);
        let transport_ref = transport.clone();
        let timers_ref = Arc::clone(&timers);
        let rt_ref = runtime.clone();

        let rx_task = runtime.spawn(async move {
            while let Some(event) = rx.recv().await {
                let GuestTransportEvent::MessageReceived { msg_type, payload } = event else {
                    continue;
                };
                if msg_type == MessageType::Pong as u8 {
                    let Some(pong) = decode_sync_logged("pong", &payload, decode_pong) else {
                        continue;
                    };
                    let output = {
                        let mut guard = guest_ref.lock().unwrap_or_else(|e| e.into_inner());
                        guard.handle_pong(&pong);
                        guard.take_output()
                    };
                    apply_guest_output(&guest_ref, &transport_ref, &timers_ref, &rt_ref, output);
                } else if msg_type == MessageType::State as u8 {
                    let Some(state) = decode_sync_logged("state", &payload, decode_state) else {
                        continue;
                    };
                    if let Some(handler) = &state_handler {
                        handler(state);
                    } else {
                        let output = {
                            let mut guard = guest_ref.lock().unwrap_or_else(|e| e.into_inner());
                            guard.handle_state(&state);
                            guard.take_output()
                        };
                        apply_guest_output(
                            &guest_ref,
                            &transport_ref,
                            &timers_ref,
                            &rt_ref,
                            output,
                        );
                    }
                }
            }
        });

        Self {
            guest,
            transport,
            timers,
            runtime,
            rx_task,
        }
    }

    pub fn start(&self) {
        let output = {
            let mut guard = self.guest.lock().unwrap_or_else(|e| e.into_inner());
            guard.start();
            guard.take_output()
        };
        apply_guest_output(
            &self.guest,
            &self.transport,
            &self.timers,
            &self.runtime,
            output,
        );
    }

    pub fn stop(&self) {
        let output = {
            let mut guard = self.guest.lock().unwrap_or_else(|e| e.into_inner());
            guard.stop();
            guard.take_output()
        };
        apply_guest_output(
            &self.guest,
            &self.transport,
            &self.timers,
            &self.runtime,
            output,
        );
    }

    pub fn handle_state(&self, state: &StateMessage) {
        let output = {
            let mut guard = self.guest.lock().unwrap_or_else(|e| e.into_inner());
            guard.handle_state(state);
            guard.take_output()
        };
        apply_guest_output(
            &self.guest,
            &self.transport,
            &self.timers,
            &self.runtime,
            output,
        );
    }

    pub fn set_latency_offset_ns(&self, offset_ns: i64) {
        let mut guard = self.guest.lock().unwrap_or_else(|e| e.into_inner());
        guard.set_latency_offset_ns(offset_ns);
    }

    pub fn expect_advance(&self) {
        let mut guard = self.guest.lock().unwrap_or_else(|e| e.into_inner());
        guard.expect_advance();
    }

    pub fn on_restarted(&self) {
        let output = {
            let mut guard = self.guest.lock().unwrap_or_else(|e| e.into_inner());
            guard.on_restarted();
            guard.take_output()
        };
        apply_guest_output(
            &self.guest,
            &self.transport,
            &self.timers,
            &self.runtime,
            output,
        );
    }

    pub fn with_guest<R>(&self, f: impl FnOnce(&SyncGuest<C, P>) -> R) -> R {
        let guard = self.guest.lock().unwrap_or_else(|e| e.into_inner());
        f(&guard)
    }

    pub fn close(&self) {
        self.rx_task.abort();
        let mut guard = self.timers.lock().unwrap_or_else(|e| e.into_inner());
        guard.ping.stop();
        guard.control.stop();
        guard.start.stop();
        guard.wait.stop();
    }
}

impl<C: Clock + Send + Sync + 'static, P: SyncPlayer + Send + 'static> Drop
    for SyncGuestLink<C, P>
{
    fn drop(&mut self) {
        self.close();
    }
}

fn apply_guest_output<C: Clock + Send + Sync + 'static, P: SyncPlayer + Send + 'static>(
    guest: &Arc<Mutex<SyncGuest<C, P>>>,
    transport: &GroupGuestTransport,
    timers: &Arc<Mutex<GuestTimers>>,
    runtime: &Handle,
    output: Vec<GuestOutput>,
) {
    for item in output {
        match item {
            GuestOutput::Ping(ping) => {
                transport.send(MessageType::Ping as u8, &encode_ping(&ping));
            }
            GuestOutput::Phase { from, to } => {
                sync_debug(&format!("guest phase {from} -> {to}"));
            }
            GuestOutput::Track { id } => {
                sync_debug(&format!("guest load track {id}"));
            }
            GuestOutput::Timer(cmd) => {
                let mut tguard = timers.lock().unwrap_or_else(|e| e.into_inner());
                match cmd {
                    TimerCommand::Stop(timer) => tguard.slot_mut(timer).stop(),
                    TimerCommand::Start {
                        timer,
                        interval_ms,
                        single_shot,
                    } => {
                        let slot = tguard.slot_mut(timer);
                        slot.stop();
                        let generation = slot.generation;
                        let guest_ref = Arc::clone(guest);
                        let transport_ref = transport.clone();
                        let timers_ref = Arc::clone(timers);
                        let rt_ref = runtime.clone();
                        slot.handle = Some(runtime.spawn(async move {
                            let delay = Duration::from_millis(interval_ms);
                            if single_shot {
                                tokio::time::sleep(delay).await;
                                let active = {
                                    let guard =
                                        timers_ref.lock().unwrap_or_else(|e| e.into_inner());
                                    let slot = match timer {
                                        GuestTimer::Ping => &guard.ping,
                                        GuestTimer::Control => &guard.control,
                                        GuestTimer::Start => &guard.start,
                                        GuestTimer::Wait => &guard.wait,
                                    };
                                    slot.generation == generation
                                };
                                if !active {
                                    return;
                                }
                                let output = {
                                    let mut guard =
                                        guest_ref.lock().unwrap_or_else(|e| e.into_inner());
                                    guard.on_timer(timer);
                                    guard.take_output()
                                };
                                apply_guest_output(
                                    &guest_ref,
                                    &transport_ref,
                                    &timers_ref,
                                    &rt_ref,
                                    output,
                                );
                            } else {
                                let mut interval = tokio::time::interval(delay);
                                interval.set_missed_tick_behavior(
                                    tokio::time::MissedTickBehavior::Delay,
                                );
                                interval.tick().await;
                                loop {
                                    interval.tick().await;
                                    let active = {
                                        let guard =
                                            timers_ref.lock().unwrap_or_else(|e| e.into_inner());
                                        let slot = match timer {
                                            GuestTimer::Ping => &guard.ping,
                                            GuestTimer::Control => &guard.control,
                                            GuestTimer::Start => &guard.start,
                                            GuestTimer::Wait => &guard.wait,
                                        };
                                        slot.generation == generation
                                    };
                                    if !active {
                                        break;
                                    }
                                    let output = {
                                        let mut guard =
                                            guest_ref.lock().unwrap_or_else(|e| e.into_inner());
                                        guard.on_timer(timer);
                                        guard.take_output()
                                    };
                                    apply_guest_output(
                                        &guest_ref,
                                        &transport_ref,
                                        &timers_ref,
                                        &rt_ref,
                                        output,
                                    );
                                }
                            }
                        }));
                    }
                }
            }
        }
    }
}
