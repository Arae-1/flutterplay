// SPDX-License-Identifier: GPL-3.0-or-later
//! The clocks of the simulation (`clock.h` of the C++ code).

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use crate::clock::Clock;

/// A clock that only changes when the test sets it. A clone shares the time with the original.
#[derive(Clone, Debug, Default)]
pub struct ManualClock {
    now_ns: Arc<AtomicI64>,
}

impl ManualClock {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_now_ns(&self, now_ns: i64) {
        self.now_ns.store(now_ns, Ordering::Relaxed);
    }

    pub fn advance_ns(&self, delta_ns: i64) {
        self.now_ns.fetch_add(delta_ns, Ordering::Relaxed);
    }
}

impl Clock for ManualClock {
    fn now_ns(&self) -> i64 {
        self.now_ns.load(Ordering::Relaxed)
    }
}

/// A clock for a simulated device. It has a start offset and a constant rate error against a base clock.
/// The sync test tool uses it to give each simulated device its own time.
#[derive(Clone, Debug)]
pub struct SkewedClock<C: Clock> {
    base: C,
    offset_ns: i64,
    rate: f64,
}

impl<C: Clock> SkewedClock<C> {
    /// `base` is the clock to follow. `offset_ns` is the value that this clock shows when the base clock shows 0.
    /// `drift_ppm` is the rate error in parts per million. A positive value is a fast clock.
    pub fn new(base: C, offset_ns: i64, drift_ppm: f64) -> Self {
        Self {
            base,
            offset_ns,
            rate: 1.0 + drift_ppm * 1e-6,
        }
    }
}

impl<C: Clock> Clock for SkewedClock<C> {
    fn now_ns(&self) -> i64 {
        self.offset_ns
            .wrapping_add((self.base.now_ns() as f64 * self.rate) as i64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // systemClockNeverGoesBack: the platform gives the system clock (the C++ `SystemClock` stays in C++ until the
    // integration). The core has no system clock.

    #[test]
    fn skewed_clock_adds_offset() {
        let base = ManualClock::new();
        let clock = SkewedClock::new(base.clone(), 5_000_000_000, 0.0);
        base.set_now_ns(1_000_000_000);
        assert_eq!(clock.now_ns(), 6_000_000_000);
    }

    #[test]
    fn skewed_clock_runs_fast_or_slow() {
        let base = ManualClock::new();
        let fast = SkewedClock::new(base.clone(), 0, 100.0);
        let slow = SkewedClock::new(base.clone(), 0, -100.0);
        base.set_now_ns(10_000_000_000);
        assert_eq!(fast.now_ns(), 10_001_000_000);
        assert_eq!(slow.now_ns(), 9_999_000_000);
    }

    #[test]
    fn manual_clock_advances() {
        let clock = ManualClock::new();
        clock.set_now_ns(10);
        clock.advance_ns(5);
        assert_eq!(clock.now_ns(), 15);
    }

    #[test]
    fn a_clone_shares_the_time() {
        let clock = ManualClock::new();
        let other = clock.clone();
        clock.set_now_ns(7);
        assert_eq!(other.now_ns(), 7);
    }
}
