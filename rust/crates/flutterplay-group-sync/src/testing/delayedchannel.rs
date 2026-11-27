// SPDX-License-Identifier: GPL-3.0-or-later
//! One direction of a simulated network link (`delayedchannel.*` of the C++ code).

use std::collections::VecDeque;

use super::delaymodel::{DelayConfig, DelayModel};
use crate::clock::Clock;

struct Pending<T> {
    arrival_ns: i64,
    item: T,
}

/// What a timer event of the channel gives.
#[derive(Debug, PartialEq, Eq)]
pub struct Delivery<T> {
    /// The items that are due, in the order of the posts.
    pub due: Vec<T>,
    /// The timer shall start (a single shot) with this time in ms, because items are still pending.
    pub arm_ms: Option<u64>,
}

/// One direction of a simulated network link. A call to `post` holds the item for the modelled delay.
/// The owner runs a single-shot timer. `post` and `on_timer` say when it shall start.
/// At each timer event, the owner calls `on_timer` and handles the due items.
/// The timer has a resolution of 1 ms. So the real delay differs from the model by up to 1 ms.
pub struct DelayedChannel<T, C: Clock> {
    clock: C,
    model: DelayModel,
    pending: VecDeque<Pending<T>>,
}

impl<T, C: Clock> DelayedChannel<T, C> {
    /// `clock` gives the times for the arrivals.
    pub fn new(clock: C, config: DelayConfig) -> Self {
        Self {
            clock,
            model: DelayModel::new(config),
            pending: VecDeque::new(),
        }
    }

    /// Hold `item`. The result says when the timer shall start: only the first pending item starts it.
    #[must_use]
    pub fn post(&mut self, item: T) -> Option<u64> {
        let arrival_ns = self.model.arrival_time_ns(self.clock.now_ns());
        self.pending.push_back(Pending { arrival_ns, item });
        if self.pending.len() == 1 {
            return self.arm();
        }
        None
    }

    /// The timer ended. Take all items that are due. The timer has a resolution of 1 ms, so an item can be due early
    /// by less than 1 ms.
    #[must_use]
    pub fn on_timer(&mut self) -> Delivery<T> {
        let mut due = Vec::new();
        while self
            .pending
            .front()
            .is_some_and(|front| front.arrival_ns - self.clock.now_ns() < 1_000_000)
        {
            if let Some(pending) = self.pending.pop_front() {
                due.push(pending.item);
            }
        }
        let arm_ms = if self.pending.is_empty() {
            None
        } else {
            self.arm()
        };
        Delivery { due, arm_ms }
    }

    fn arm(&self) -> Option<u64> {
        let front = self.pending.front()?;
        let wait_ns = (front.arrival_ns - self.clock.now_ns()).max(0);
        Some(((wait_ns + 500_000) / 1_000_000) as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::clock::ManualClock;
    use crate::testing::timers::VirtualTimers;

    const MS: i64 = 1_000_000;

    /// A channel with its timer in virtual time. The time goes forward in steps of 1 ms.
    struct Rig {
        clock: ManualClock,
        channel: DelayedChannel<usize, ManualClock>,
        timers: VirtualTimers<()>,
        received: Vec<(usize, i64)>,
    }

    impl Rig {
        fn new(config: DelayConfig) -> Self {
            let clock = ManualClock::new();
            // The clock starts at a late time, as a system clock does.
            clock.set_now_ns(5_000 * MS);
            Self {
                channel: DelayedChannel::new(clock.clone(), config),
                clock,
                timers: VirtualTimers::new(),
                received: Vec::new(),
            }
        }

        fn post(&mut self, item: usize) {
            if let Some(ms) = self.channel.post(item) {
                self.timers.start(self.clock.now_ns(), (), ms, true);
            }
        }

        fn run_for(&mut self, duration_ms: i64) {
            let end = self.clock.now_ns() + duration_ms * MS;
            while let Some((_, deadline)) = self.timers.pop_due(end) {
                self.clock.set_now_ns(deadline.max(self.clock.now_ns()));
                let delivery = self.channel.on_timer();
                for item in delivery.due {
                    self.received.push((item, self.clock.now_ns()));
                }
                if let Some(ms) = delivery.arm_ms {
                    self.timers.start(self.clock.now_ns(), (), ms, true);
                }
            }
            self.clock.set_now_ns(end);
        }
    }

    #[test]
    fn delivers_after_the_delay() {
        let mut rig = Rig::new(DelayConfig {
            delay_ns: 30 * MS,
            jitter_ns: 0,
            seed: 1,
        });
        let sent = rig.clock.now_ns();
        rig.post(0);
        assert!(rig.received.is_empty());
        rig.run_for(2000);
        assert_eq!(rig.received.len(), 1);
        let delay = rig.received[0].1 - sent;
        assert!((29 * MS..45 * MS).contains(&delay), "{delay}");
    }

    #[test]
    fn keeps_the_order_with_jitter() {
        let mut rig = Rig::new(DelayConfig {
            delay_ns: MS,
            jitter_ns: 30 * MS,
            seed: 5,
        });
        for i in 0..30 {
            rig.post(i);
        }
        rig.run_for(5000);
        assert_eq!(rig.received.len(), 30);
        for (i, (item, _)) in rig.received.iter().enumerate() {
            assert_eq!(*item, i);
        }
    }

    #[test]
    fn delivery_may_post_again() {
        let mut rig = Rig::new(DelayConfig {
            delay_ns: 5 * MS,
            jitter_ns: 0,
            seed: 1,
        });
        rig.post(1);
        // The owner posts the second item when the first item is delivered.
        let end = rig.clock.now_ns() + 2000 * MS;
        let mut log = Vec::new();
        while let Some((_, deadline)) = rig.timers.pop_due(end) {
            rig.clock.set_now_ns(deadline.max(rig.clock.now_ns()));
            let delivery = rig.channel.on_timer();
            for item in delivery.due {
                log.push(item);
                if item == 1 {
                    rig.post(2);
                }
            }
            if let Some(ms) = delivery.arm_ms {
                rig.timers.start(rig.clock.now_ns(), (), ms, true);
            }
        }
        assert_eq!(log, [1, 2]);
    }
}
