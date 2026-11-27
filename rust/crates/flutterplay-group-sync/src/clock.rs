// SPDX-License-Identifier: GPL-3.0-or-later
//! A source of time in nanoseconds (`clock.h` of the C++ code).

use std::sync::Arc;

/// A source of time in nanoseconds. Only the difference between two values has a meaning.
///
/// The platform gives the real clock. On desktop it is `CLOCK_MONOTONIC_RAW`. On Android it is the clock of the audio timestamps.
/// The core does not read a system clock. The simulation tools have `ManualClock` and `SkewedClock` (module `testing`).
pub trait Clock {
    fn now_ns(&self) -> i64;
}

impl<C: Clock + ?Sized> Clock for &C {
    fn now_ns(&self) -> i64 {
        (**self).now_ns()
    }
}

impl<C: Clock + ?Sized> Clock for Box<C> {
    fn now_ns(&self) -> i64 {
        (**self).now_ns()
    }
}

impl<C: Clock + ?Sized> Clock for Arc<C> {
    fn now_ns(&self) -> i64 {
        (**self).now_ns()
    }
}
