// SPDX-License-Identifier: GPL-3.0-or-later
//! One member in virtual time, with a scripted player and a host that answers each ping at once (the `Rig` of
//! `tst_syncguest.cpp`).

use flutterplay_group_wire::sync::{PongMessage, StateMessage};

use super::clock::ManualClock;
use super::scripted::ScriptedPlayer;
use super::timers::VirtualTimers;
use crate::clock::Clock;
use crate::syncguest::{GuestOutput, GuestTimer, SyncGuest, SyncGuestConfig};

/// A member whose clock estimate settles at once (the host has the same clock and answers without a delay).
/// The time stands still until the test calls `wait` or `try_until`.
pub struct GuestRig {
    pub clock: ManualClock,
    pub player: ScriptedPlayer,
    pub guest: SyncGuest<ManualClock, ScriptedPlayer>,
    timers: VirtualTimers<GuestTimer>,
}

/// The time of the clock at the start. A system clock has a late time too.
const START_NS: i64 = 1_000_000_000_000;

impl GuestRig {
    /// Make the member and start its clock sync.
    pub fn new(config: SyncGuestConfig) -> Self {
        let clock = ManualClock::new();
        clock.set_now_ns(START_NS);
        let player = ScriptedPlayer::default();
        let guest = SyncGuest::new(clock.clone(), player.clone(), config);
        let mut rig = Self {
            clock,
            player,
            guest,
            timers: VirtualTimers::new(),
        };
        rig.guest.start();
        rig.drain();
        rig
    }

    pub fn handle_state(&mut self, state: &StateMessage) {
        self.guest.handle_state(state);
        self.drain();
    }

    /// The player gives the event `restarted`.
    pub fn restarted(&mut self) {
        self.guest.on_restarted();
        self.drain();
    }

    pub fn take_output(&mut self) {
        self.drain();
    }

    /// Let `duration_ms` of virtual time pass (`QTest::qWait`).
    pub fn wait(&mut self, duration_ms: i64) {
        let end = self.clock.now_ns() + duration_ms * 1_000_000;
        while let Some((timer, deadline)) = self.timers.pop_due(end) {
            self.clock.set_now_ns(deadline.max(self.clock.now_ns()));
            self.guest.on_timer(timer);
            self.drain();
        }
        self.clock.set_now_ns(end);
    }

    /// Let virtual time pass until the condition is true, in steps of 50 ms, for at most `timeout_ms`
    /// (`QTRY_VERIFY_WITH_TIMEOUT`). The result tells whether the condition became true.
    pub fn try_until(&mut self, timeout_ms: i64, condition: impl Fn(&GuestRig) -> bool) -> bool {
        let mut passed = 0;
        loop {
            if condition(self) {
                return true;
            }
            if passed >= timeout_ms {
                return false;
            }
            self.wait(50);
            passed += 50;
        }
    }

    /// Handle the output of the member. A ping gets its answer at once (the times of the host are the time of the
    /// ping).
    fn drain(&mut self) {
        loop {
            let output = self.guest.take_output();
            if output.is_empty() {
                return;
            }
            for item in output {
                match item {
                    GuestOutput::Ping(ping) => self.guest.handle_pong(&PongMessage {
                        t1: ping.t1,
                        t2: ping.t1,
                        t3: ping.t1,
                    }),
                    GuestOutput::Phase { .. } | GuestOutput::Track { .. } => {}
                    GuestOutput::Timer(command) => {
                        self.timers
                            .apply(self.clock.now_ns(), |timer| timer, command)
                    }
                }
            }
        }
    }
}
