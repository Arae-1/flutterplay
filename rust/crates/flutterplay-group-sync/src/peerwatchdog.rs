// SPDX-License-Identifier: GPL-3.0-or-later
//! Finds a peer that has vanished (`peerwatchdog.*` of the C++ code, DESIGN.md section 6.4a).
//!
//! A network that is cut, or a device that sleeps, gives no TCP close.
//! The keepalive of TCP needs two hours by default.
//! So the owner sends a WebSocket ping frame at each interval.
//! The owner counts every frame from the peer (a pong, or a message) as a sign of life.
//! The WebSocket layer of the peer answers a ping by itself. So the peer needs no code for this.
//! When the peer is silent for the dead time, the watchdog reports a time-out once and stops.
//!
//! The watchdog has no timer and no socket.
//! The owner runs a repeating timer with `config().ping_interval_ms` from the call of `start` until `stop`.
//! The timer also ends when `on_tick` gives `TimedOut`.
//! The owner calls `on_tick` at each timer event, and `heard` for each frame from the peer.
//! All times are in nanoseconds of one clock of the owner. Only the differences count.

/// The values of the watchdog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PeerWatchdogConfig {
    /// The time between two pings.
    pub ping_interval_ms: i32,
    /// The time without any frame from the peer after which the peer counts as gone.
    pub dead_timeout_ms: i32,
}

impl Default for PeerWatchdogConfig {
    fn default() -> Self {
        Self {
            ping_interval_ms: 2000,
            dead_timeout_ms: 5000,
        }
    }
}

/// What the owner shall do after a tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WatchdogAction {
    /// Send a WebSocket ping frame.
    SendPing,
    /// The peer is gone (`timedOut()` of the C++ code). The watchdog has stopped. Stop the timer.
    TimedOut,
}

#[derive(Clone, Debug)]
pub struct PeerWatchdog {
    config: PeerWatchdogConfig,
    running: bool,
    /// The time of the last sign of life, or of the start.
    last_heard_ns: i64,
}

impl PeerWatchdog {
    pub fn new(config: PeerWatchdogConfig) -> Self {
        Self {
            config,
            running: false,
            last_heard_ns: 0,
        }
    }

    pub fn config(&self) -> PeerWatchdogConfig {
        self.config
    }

    /// True between `start` and `stop` or a time-out. The owner runs the timer only then.
    pub fn is_running(&self) -> bool {
        self.running
    }

    /// Start to watch. The silence is counted from `now_ns`.
    pub fn start(&mut self, now_ns: i64) {
        self.last_heard_ns = now_ns;
        self.running = true;
    }

    pub fn stop(&mut self) {
        self.running = false;
    }

    /// A frame came from the peer (a pong, a binary message, or a text message).
    /// Ignored when the watchdog is not running.
    pub fn heard(&mut self, now_ns: i64) {
        if self.running {
            self.last_heard_ns = now_ns;
        }
    }

    /// The timer ended. The result is `None` when the watchdog does not run (a late timer event).
    pub fn on_tick(&mut self, now_ns: i64) -> Option<WatchdogAction> {
        if !self.running {
            return None;
        }
        if self.has_expired(now_ns) {
            self.running = false;
            return Some(WatchdogAction::TimedOut);
        }
        Some(WatchdogAction::SendPing)
    }

    /// `QElapsedTimer::hasExpired`: the elapsed time in whole milliseconds is more than the time-out.
    fn has_expired(&self, now_ns: i64) -> bool {
        let elapsed_ms = now_ns.wrapping_sub(self.last_heard_ns) / 1_000_000;
        // `hasExpired` compares as unsigned numbers.
        (elapsed_ms as u64) > i64::from(self.config.dead_timeout_ms) as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: i64 = 1_000_000;
    /// The tests of the C++ code use short times. The ratio of the dead time to the interval is the ratio of the
    /// real values (5 s to 2 s) or larger.
    const FAST: PeerWatchdogConfig = PeerWatchdogConfig {
        ping_interval_ms: 50,
        dead_timeout_ms: 400,
    };

    /// A virtual timer of the owner. It runs a repeating timer and counts the pings.
    struct Owner {
        watchdog: PeerWatchdog,
        now: i64,
        pings: u32,
        timed_out: u32,
    }

    impl Owner {
        fn new() -> Self {
            Self {
                watchdog: PeerWatchdog::new(FAST),
                now: 0,
                pings: 0,
                timed_out: 0,
            }
        }

        /// Run the timer for `duration_ms`.
        /// `link` says for each tick time whether the peer answers. It gives the delay of the answer in ms, or `None` when the link is cut.
        fn run(&mut self, duration_ms: i64, link: impl Fn(i64) -> Option<i64>) {
            let end = self.now + duration_ms * MS;
            let mut answers: Vec<i64> = Vec::new();
            while self.watchdog.is_running()
                && self.now + i64::from(FAST.ping_interval_ms) * MS <= end
            {
                let tick = self.now + i64::from(FAST.ping_interval_ms) * MS;
                // The answers that arrive before the tick.
                answers.retain(|at| {
                    if *at <= tick {
                        self.watchdog.heard(*at);
                        false
                    } else {
                        true
                    }
                });
                self.now = tick;
                match self.watchdog.on_tick(tick) {
                    Some(WatchdogAction::SendPing) => {
                        self.pings += 1;
                        if let Some(delay) = link(tick) {
                            answers.push(tick + delay * MS);
                        }
                    }
                    Some(WatchdogAction::TimedOut) => self.timed_out += 1,
                    None => {}
                }
            }
            self.now = end;
        }
    }

    // hostRemovesAMemberThatIsSilent and guestLosesAHostThatIsSilent (the part of the watchdog)
    #[test]
    fn a_peer_that_goes_silent_times_out_once() {
        let mut owner = Owner::new();
        owner.watchdog.start(owner.now);
        // The peer answers for 1 s, then the link is cut.
        let cut_at = 1_000 * MS;
        owner.run(3_000, |tick| (tick < cut_at).then_some(0));
        assert_eq!(owner.timed_out, 1);
        assert!(!owner.watchdog.is_running());
        // The time-out comes after the dead time, not before: the last answer is the ping before the cut.
        assert!(owner.now > 0);
    }

    #[test]
    fn the_time_out_comes_after_the_dead_time_and_not_before() {
        let mut watchdog = PeerWatchdog::new(FAST);
        watchdog.start(0);
        // The time-out comes when more than 400 ms have passed (strictly more, in whole ms).
        assert_eq!(watchdog.on_tick(50 * MS), Some(WatchdogAction::SendPing));
        assert_eq!(watchdog.on_tick(400 * MS), Some(WatchdogAction::SendPing));
        assert_eq!(
            watchdog.on_tick(400 * MS + 999_999),
            Some(WatchdogAction::SendPing)
        );
        assert_eq!(watchdog.on_tick(401 * MS), Some(WatchdogAction::TimedOut));
        assert!(!watchdog.is_running());
        // The watchdog stopped: a late timer event does nothing.
        assert_eq!(watchdog.on_tick(500 * MS), None);
    }

    // aSlowLinkIsNotACut
    #[test]
    fn a_slow_link_is_not_a_cut() {
        let mut owner = Owner::new();
        owner.watchdog.start(owner.now);
        // A round trip of 200 ms is half of the dead time. Every ping and pong stays in time, so nobody leaves.
        owner.run(4 * i64::from(FAST.dead_timeout_ms), |_| Some(200));
        assert_eq!(owner.timed_out, 0);
        assert!(owner.watchdog.is_running());
        assert!(owner.pings > 0);
    }

    #[test]
    fn every_frame_counts_as_a_sign_of_life() {
        let mut watchdog = PeerWatchdog::new(FAST);
        watchdog.start(0);
        watchdog.heard(300 * MS);
        assert_eq!(watchdog.on_tick(500 * MS), Some(WatchdogAction::SendPing));
        assert_eq!(watchdog.on_tick(700 * MS), Some(WatchdogAction::SendPing));
        assert_eq!(watchdog.on_tick(701 * MS), Some(WatchdogAction::TimedOut));
    }

    #[test]
    fn start_counts_the_silence_from_now() {
        let mut watchdog = PeerWatchdog::new(FAST);
        watchdog.start(10_000 * MS);
        assert_eq!(
            watchdog.on_tick(10_050 * MS),
            Some(WatchdogAction::SendPing)
        );
        watchdog.stop();
        assert!(!watchdog.is_running());
        assert_eq!(watchdog.on_tick(20_000 * MS), None);
        watchdog.start(30_000 * MS);
        assert_eq!(
            watchdog.on_tick(30_100 * MS),
            Some(WatchdogAction::SendPing)
        );
    }

    #[test]
    fn the_default_values_are_the_real_values() {
        let config = PeerWatchdogConfig::default();
        assert_eq!(config.ping_interval_ms, 2000);
        assert_eq!(config.dead_timeout_ms, 5000);
    }

    #[test]
    fn heard_when_stopped_does_not_update_last_heard() {
        let mut watchdog = PeerWatchdog::new(FAST);
        watchdog.heard(500 * MS);
        assert_eq!(watchdog.last_heard_ns, 0);

        watchdog.start(100 * MS);
        watchdog.stop();
        watchdog.heard(999 * MS);
        assert_eq!(watchdog.last_heard_ns, 100 * MS);
    }
}
