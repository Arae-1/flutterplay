// SPDX-License-Identifier: GPL-3.0-or-later
use std::collections::VecDeque;

/// A sliding window: at most `count` events in `window_ms` milliseconds. Discord lets a client update its activity 5 times in 20 seconds.
/// The type has no clock. The caller gives the time of each call.
#[derive(Debug, Clone)]
pub struct RateLimiter {
    count: usize,
    window_ms: i64,
    times: VecDeque<i64>,
}

impl RateLimiter {
    pub fn new(count: usize, window_ms: i64) -> Self {
        Self {
            count,
            window_ms,
            times: VecDeque::new(),
        }
    }

    /// The time in milliseconds until the next event is allowed. 0 when it is allowed now.
    pub fn wait_ms(&mut self, now_ms: i64) -> i64 {
        self.prune(now_ms);
        if self.times.len() < self.count {
            return 0;
        }
        match self
            .times
            .len()
            .checked_sub(self.count)
            .and_then(|index| self.times.get(index))
        {
            Some(time) => time + self.window_ms - now_ms,
            None => 0,
        }
    }

    pub fn record(&mut self, now_ms: i64) {
        self.prune(now_ms);
        self.times.push_back(now_ms);
    }

    fn prune(&mut self, now_ms: i64) {
        while self
            .times
            .front()
            .is_some_and(|first| first + self.window_ms <= now_ms)
        {
            self.times.pop_front();
        }
    }
}
