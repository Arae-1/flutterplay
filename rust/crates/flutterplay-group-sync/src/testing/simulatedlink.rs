// SPDX-License-Identifier: GPL-3.0-or-later
//! A simulated network link between the host and one member (`simulatedlink.*` of the C++ code).

use flutterplay_group_wire::sync::{PingMessage, PongMessage, StateMessage};

use super::delayedchannel::DelayedChannel;
use super::delaymodel::DelayConfig;
use crate::clock::Clock;
use crate::syncguest::SyncGuest;
use crate::synchost::SyncHost;
use crate::syncplayer::SyncPlayer;
use crate::timer::{TimerCommand, start_command};

/// The two timers of a link: one for each direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkTimer {
    ToHost,
    ToGuest,
}

enum ToGuest {
    Pong(PongMessage),
    State(StateMessage),
}

/// A simulated network link between the host and one member, for the tests and the sync test tool.
/// The link passes the pings of the member to the host.
/// It passes the answers back, and the states of the host to the member.
/// The owner gives the pings of the member to `send_ping`.
/// The owner gives the states of the host to `send_state`.
/// The owner also runs the timers (`TimerCommand<LinkTimer>`).
pub struct SimulatedLink<C: Clock + Clone> {
    to_host: DelayedChannel<PingMessage, C>,
    to_guest: DelayedChannel<ToGuest, C>,
}

impl<C: Clock + Clone> SimulatedLink<C> {
    /// `clock` gives the times for the arrivals. `to_host` is the delay of the direction from the member to the host.
    /// `to_guest` is the delay of the direction from the host to the member.
    pub fn new(clock: C, to_host: DelayConfig, to_guest: DelayConfig) -> Self {
        Self {
            to_host: DelayedChannel::new(clock.clone(), to_host),
            to_guest: DelayedChannel::new(clock, to_guest),
        }
    }

    /// Send a ping from the member to the host.
    #[must_use]
    pub fn send_ping(&mut self, ping: PingMessage) -> Option<TimerCommand<LinkTimer>> {
        self.to_host
            .post(ping)
            .map(|ms| start_command(LinkTimer::ToHost, ms as i64, true))
    }

    /// Send a state from the host to the member.
    #[must_use]
    pub fn send_state(&mut self, state: StateMessage) -> Option<TimerCommand<LinkTimer>> {
        self.to_guest
            .post(ToGuest::State(state))
            .map(|ms| start_command(LinkTimer::ToGuest, ms as i64, true))
    }

    /// A timer of the link ended. The due messages go to the host or to the member. The result holds the timer
    /// commands for the link. The host and the member have output that the owner shall handle.
    #[must_use]
    pub fn on_timer<HC: Clock, HP: SyncPlayer, GC: Clock, GP: SyncPlayer>(
        &mut self,
        timer: LinkTimer,
        host: &SyncHost<HC, HP>,
        guest: &mut SyncGuest<GC, GP>,
    ) -> Vec<TimerCommand<LinkTimer>> {
        let mut commands = Vec::new();
        match timer {
            LinkTimer::ToHost => {
                let delivery = self.to_host.on_timer();
                for ping in delivery.due {
                    let pong = host.handle_ping(&ping);
                    if let Some(ms) = self.to_guest.post(ToGuest::Pong(pong)) {
                        commands.push(start_command(LinkTimer::ToGuest, ms as i64, true));
                    }
                }
                if let Some(ms) = delivery.arm_ms {
                    commands.push(start_command(LinkTimer::ToHost, ms as i64, true));
                }
            }
            LinkTimer::ToGuest => {
                let delivery = self.to_guest.on_timer();
                for message in delivery.due {
                    match message {
                        ToGuest::Pong(pong) => guest.handle_pong(&pong),
                        ToGuest::State(state) => guest.handle_state(&state),
                    }
                }
                if let Some(ms) = delivery.arm_ms {
                    commands.push(start_command(LinkTimer::ToGuest, ms as i64, true));
                }
            }
        }
        commands
    }
}
