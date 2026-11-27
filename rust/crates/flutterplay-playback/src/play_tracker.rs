// SPDX-License-Identifier: GPL-3.0-or-later
//! Track playback time for scrobbling. The file matches `playtracker.*` of the C++ code.

use std::time::{Instant, SystemTime, UNIX_EPOCH};

use flutterplay_types::Song;

use crate::scrobble_rule::is_scrobble_due;

/// Interval in milliseconds between periodic scrobble checks while audio runs.
pub const CHECK_INTERVAL_MS: u64 = 1000;

/// Source of monotonic time and wall-clock time for [`PlayTracker`].
pub trait TrackerClock {
    /// Return monotonic elapsed milliseconds from a fixed origin.
    fn monotonic_ms(&self) -> i64;
    /// Return current UTC wall-clock time in milliseconds since 1 January 1970.
    fn epoch_ms(&self) -> i64;
}

/// The system clock. It uses `Instant` and `SystemTime`.
#[derive(Debug, Clone)]
pub struct SystemTrackerClock {
    origin: Instant,
}

impl Default for SystemTrackerClock {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemTrackerClock {
    /// Create a clock. Its origin is the current instant.
    pub fn new() -> Self {
        Self {
            origin: Instant::now(),
        }
    }
}

impl TrackerClock for SystemTrackerClock {
    fn monotonic_ms(&self) -> i64 {
        self.origin.elapsed().as_millis() as i64
    }

    fn epoch_ms(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_millis() as i64)
    }
}

/// Events and timer commands. [`PlayTracker`] emits them.
#[derive(Debug, Clone, PartialEq)]
pub enum PlayTrackerEvent {
    /// The audio of a play starts for the first time.
    PlayStarted { song: Song, started_at_ms: i64 },
    /// The play lasts long enough to count as a scrobble.
    PlayCounted { song: Song, started_at_ms: i64 },
    /// Start or keep running the repeating check timer.
    StartCheckTimer { interval_ms: u64 },
    /// Stop the repeating check timer.
    StopCheckTimer,
}

#[derive(Debug, Clone)]
struct Play {
    song: Song,
    started: bool,
    counted: bool,
    started_at_ms: i64,
    ran_ms: f64,
    run_since_ms: i64,
}

/// Count the played song time and emit scrobble events.
///
/// The tracker does no I/O. The caller runs the check timer.
/// The caller starts it with [`PlayTrackerEvent::StartCheckTimer`] and stops it with [`PlayTrackerEvent::StopCheckTimer`].
/// The caller calls [`PlayTracker::check`] on each tick.
#[derive(Debug)]
pub struct PlayTracker<C: TrackerClock> {
    clock: C,
    play: Option<Play>,
    running: bool,
    speed: f64,
    timer_running: bool,
    events: Vec<PlayTrackerEvent>,
}

impl PlayTracker<SystemTrackerClock> {
    /// Create a tracker. It uses the system clock.
    pub fn system() -> Self {
        Self::new(SystemTrackerClock::new())
    }
}

impl<C: TrackerClock> PlayTracker<C> {
    /// Create a tracker. It uses `clock`.
    pub fn new(clock: C) -> Self {
        Self {
            clock,
            play: None,
            running: false,
            speed: 1.0,
            timer_running: false,
            events: Vec::new(),
        }
    }

    /// Return a reference to the clock.
    pub fn clock(&self) -> &C {
        &self.clock
    }

    /// Return a mutable reference to the clock.
    pub fn clock_mut(&mut self) -> &mut C {
        &mut self.clock
    }

    /// Take all events that the tracker emitted since the last call.
    pub fn take_events(&mut self) -> Vec<PlayTrackerEvent> {
        std::mem::take(&mut self.events)
    }

    /// Return `true` while the check timer is active.
    pub fn is_timer_running(&self) -> bool {
        self.timer_running
    }

    /// Return `true` when a play is currently open.
    pub fn has_play(&self) -> bool {
        self.play.is_some()
    }

    /// Return the song time in milliseconds played so far for the open play.
    ///
    /// Return `0` when no play is open.
    pub fn played_ms(&self) -> i64 {
        let Some(play) = self.play.as_ref() else {
            return 0;
        };
        let current = if self.running && play.started {
            (self.clock.monotonic_ms() - play.run_since_ms) as f64 * self.speed
        } else {
            0.0
        };
        (play.ran_ms + current).round() as i64
    }

    /// Begin a play of `song`.
    ///
    /// Close any open play first. Ignore songs without an id and internet radio items.
    pub fn begin(&mut self, song: Song) {
        self.end();
        if song.id.is_empty() || song.is_radio() {
            return;
        }
        self.play = Some(Play {
            song,
            started: false,
            counted: false,
            started_at_ms: 0,
            ran_ms: 0.0,
            run_since_ms: 0,
        });
        if self.running {
            let now = self.clock.monotonic_ms();
            self.start_run(now);
        }
    }

    /// Record whether audio runs now. The time comes from the clock.
    pub fn set_running(&mut self, running: bool) {
        let now = self.clock.monotonic_ms();
        self.set_running_at(running, now);
    }

    /// Record whether audio runs, from the time `now_ms` on.
    /// A caller that knows the time of the request uses this function.
    /// A late answer then does not move the time of the change.
    pub fn set_running_at(&mut self, running: bool, now_ms: i64) {
        if self.running == running {
            return;
        }
        if self.play.is_some() && !running {
            self.close_run(now_ms);
        }
        self.running = running;
        if self.play.is_some() && running {
            self.start_run(now_ms);
        } else if self.play.is_some() {
            self.check();
        }
    }

    /// Set the playback speed multiplier.
    pub fn set_speed(&mut self, speed: f64) {
        if speed == self.speed || speed <= 0.0 || !speed.is_finite() {
            return;
        }
        if let Some(play) = self.play.as_mut()
            && play.started
            && self.running
        {
            let now = self.clock.monotonic_ms();
            play.ran_ms += (now - play.run_since_ms) as f64 * self.speed;
            play.run_since_ms = now;
        }
        self.speed = speed;
        self.check();
    }

    /// Check whether the open play has reached the scrobble threshold.
    pub fn check(&mut self) {
        let Some(play) = self.play.as_ref() else {
            return;
        };
        if play.counted || !play.started {
            return;
        }
        let played = self.played_ms();
        let duration_ms = play.song.duration_ms;
        if is_scrobble_due(played, duration_ms) {
            let play = self.play.as_mut().expect("play is present");
            play.counted = true;
            let song = play.song.clone();
            let started_at_ms = play.started_at_ms;
            self.stop_timer();
            self.events.push(PlayTrackerEvent::PlayCounted {
                song,
                started_at_ms,
            });
        }
    }

    /// End the open play. Do nothing when no play is open.
    pub fn end(&mut self) {
        if self.play.is_none() {
            return;
        }
        let now = self.clock.monotonic_ms();
        self.close_run(now);
        self.check();
        self.play = None;
    }

    fn start_run(&mut self, now: i64) {
        let epoch = self.clock.epoch_ms();
        let play = self.play.as_mut().expect("play is present");
        play.run_since_ms = now;
        if !play.started {
            play.started = true;
            play.started_at_ms = epoch;
            self.events.push(PlayTrackerEvent::PlayStarted {
                song: play.song.clone(),
                started_at_ms: epoch,
            });
        }
        if !play.counted {
            self.start_timer();
        }
    }

    fn close_run(&mut self, now: i64) {
        self.stop_timer();
        if let Some(play) = self.play.as_mut()
            && play.started
            && self.running
        {
            play.ran_ms += (now - play.run_since_ms) as f64 * self.speed;
            play.run_since_ms = now;
        }
    }

    fn start_timer(&mut self) {
        if !self.timer_running {
            self.timer_running = true;
            self.events.push(PlayTrackerEvent::StartCheckTimer {
                interval_ms: CHECK_INTERVAL_MS,
            });
        }
    }

    fn stop_timer(&mut self) {
        if self.timer_running {
            self.timer_running = false;
            self.events.push(PlayTrackerEvent::StopCheckTimer);
        }
    }
}
