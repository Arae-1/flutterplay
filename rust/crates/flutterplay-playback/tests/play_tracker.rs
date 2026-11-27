// SPDX-License-Identifier: GPL-3.0-or-later

use std::cell::Cell;
use std::rc::Rc;

use flutterplay_playback::{CHECK_INTERVAL_MS, PlayTracker, PlayTrackerEvent, TrackerClock};
use flutterplay_types::Song;

#[derive(Clone)]
struct FakeClock {
    now: Rc<Cell<i64>>,
    epoch: Rc<Cell<i64>>,
}

impl FakeClock {
    fn new() -> Self {
        Self {
            now: Rc::new(Cell::new(5_000)),
            epoch: Rc::new(Cell::new(1_700_000_000_000)),
        }
    }

    fn advance(&self, ms: i64) {
        self.now.set(self.now.get() + ms);
        self.epoch.set(self.epoch.get() + ms);
    }

    fn epoch_ms(&self) -> i64 {
        self.epoch.get()
    }
}

impl TrackerClock for FakeClock {
    fn monotonic_ms(&self) -> i64 {
        self.now.get()
    }

    fn epoch_ms(&self) -> i64 {
        self.epoch.get()
    }
}

fn make_song(id: &str, duration_ms: i64) -> Song {
    Song {
        id: id.to_owned(),
        duration_ms,
        ..Song::default()
    }
}

fn started_events(events: &[PlayTrackerEvent]) -> Vec<(Song, i64)> {
    events
        .iter()
        .filter_map(|event| match event {
            PlayTrackerEvent::PlayStarted {
                song,
                started_at_ms,
            } => Some((song.clone(), *started_at_ms)),
            _ => None,
        })
        .collect()
}

fn counted_events(events: &[PlayTrackerEvent]) -> Vec<(Song, i64)> {
    events
        .iter()
        .filter_map(|event| match event {
            PlayTrackerEvent::PlayCounted {
                song,
                started_at_ms,
            } => Some((song.clone(), *started_at_ms)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_play_starts_when_the_audio_runs() {
    let clock = FakeClock::new();
    let mut tracker = PlayTracker::new(clock.clone());
    tracker.begin(make_song("a", 200_000));
    assert!(tracker.has_play());
    clock.advance(1500);
    assert!(started_events(&tracker.take_events()).is_empty());
    tracker.set_running(true);
    let events = tracker.take_events();
    let started = started_events(&events);
    assert_eq!(started.len(), 1);
    assert_eq!(started[0].0.id, "a");
    assert_eq!(started[0].1, clock.epoch_ms());
}

#[test]
fn a_play_that_starts_while_audio_runs_starts_at_once() {
    let clock = FakeClock::new();
    let mut tracker = PlayTracker::new(clock.clone());
    tracker.set_running(true);
    let _ = tracker.take_events();
    tracker.begin(make_song("a", 200_000));
    let events = tracker.take_events();
    let started = started_events(&events);
    assert_eq!(started.len(), 1);
    assert_eq!(started[0].1, clock.epoch_ms());
}

#[test]
fn a_song_that_never_runs_sends_nothing() {
    let clock = FakeClock::new();
    let mut tracker = PlayTracker::new(clock.clone());
    tracker.begin(make_song("a", 200_000));
    clock.advance(500_000);
    tracker.end();
    let events = tracker.take_events();
    assert!(started_events(&events).is_empty());
    assert!(counted_events(&events).is_empty());
}

#[test]
fn a_play_at_double_speed_counts_at_half_of_the_song_in_half_the_wall_time() {
    let clock = FakeClock::new();
    let mut tracker = PlayTracker::new(clock.clone());
    tracker.set_speed(2.0);
    tracker.set_running(true);
    tracker.begin(make_song("a", 100_000));
    let _ = tracker.take_events();
    clock.advance(24_999);
    tracker.check();
    assert!(counted_events(&tracker.take_events()).is_empty());
    assert_eq!(tracker.played_ms(), 49_998);
    clock.advance(1);
    tracker.check();
    assert_eq!(counted_events(&tracker.take_events()).len(), 1);
}

#[test]
fn a_play_at_half_speed_needs_double_the_wall_time() {
    let clock = FakeClock::new();
    let mut tracker = PlayTracker::new(clock.clone());
    tracker.set_speed(0.5);
    tracker.set_running(true);
    tracker.begin(make_song("a", 100_000));
    let _ = tracker.take_events();
    clock.advance(99_998);
    tracker.check();
    assert!(counted_events(&tracker.take_events()).is_empty());
    clock.advance(1);
    tracker.check();
    assert_eq!(counted_events(&tracker.take_events()).len(), 1);
}

#[test]
fn a_speed_change_counts_the_earlier_part_with_the_old_speed() {
    let clock = FakeClock::new();
    let mut tracker = PlayTracker::new(clock.clone());
    tracker.set_running(true);
    tracker.begin(make_song("a", 100_000));
    clock.advance(10_000);
    tracker.set_speed(3.0);
    clock.advance(10_000);
    assert_eq!(tracker.played_ms(), 40_000);
    tracker.set_speed(0.5);
    clock.advance(10_000);
    assert_eq!(tracker.played_ms(), 45_000);
}

#[test]
fn a_pause_at_any_speed_adds_nothing() {
    let clock = FakeClock::new();
    let mut tracker = PlayTracker::new(clock.clone());
    tracker.set_speed(4.0);
    tracker.set_running(true);
    tracker.begin(make_song("a", 100_000));
    clock.advance(1_000);
    tracker.set_running(false);
    clock.advance(60_000);
    assert_eq!(tracker.played_ms(), 4_000);
}

#[test]
fn a_song_with_the_speed_of_the_play_counts_once_at_any_speed() {
    for speed in [0.25, 1.0, 1.7, 4.0] {
        let clock = FakeClock::new();
        let mut tracker = PlayTracker::new(clock.clone());
        tracker.set_speed(speed);
        tracker.set_running(true);
        tracker.begin(make_song("a", 100_000));
        let _ = tracker.take_events();
        let wall_for_half = (50_000.0 / speed) as i64 + 1;
        clock.advance(wall_for_half - 10);
        tracker.check();
        assert!(counted_events(&tracker.take_events()).is_empty());
        clock.advance(10);
        tracker.check();
        assert_eq!(counted_events(&tracker.take_events()).len(), 1);
        tracker.end();
    }
}

#[test]
fn a_play_counts_at_half_of_the_song() {
    let clock = FakeClock::new();
    let mut tracker = PlayTracker::new(clock.clone());
    tracker.set_running(true);
    tracker.begin(make_song("a", 100_000));
    let _ = tracker.take_events();
    let started_at = clock.epoch_ms();
    clock.advance(49_999);
    tracker.check();
    assert!(counted_events(&tracker.take_events()).is_empty());
    clock.advance(1);
    tracker.check();
    let events = tracker.take_events();
    let counted = counted_events(&events);
    assert_eq!(counted.len(), 1);
    assert_eq!(counted[0].1, started_at);
    clock.advance(50_000);
    tracker.check();
    tracker.end();
    assert!(counted_events(&tracker.take_events()).is_empty());
}

#[test]
fn a_long_song_counts_at_four_minutes() {
    let clock = FakeClock::new();
    let mut tracker = PlayTracker::new(clock.clone());
    tracker.set_running(true);
    tracker.begin(make_song("a", 20 * 60 * 1000));
    let _ = tracker.take_events();
    clock.advance(239_999);
    tracker.check();
    assert!(counted_events(&tracker.take_events()).is_empty());
    clock.advance(1);
    tracker.check();
    assert_eq!(counted_events(&tracker.take_events()).len(), 1);
}

#[test]
fn a_short_song_never_counts() {
    let clock = FakeClock::new();
    let mut tracker = PlayTracker::new(clock.clone());
    tracker.set_running(true);
    tracker.begin(make_song("a", 30_000));
    clock.advance(30_000);
    tracker.end();
    assert!(counted_events(&tracker.take_events()).is_empty());

    tracker.begin(make_song("b", 0));
    clock.advance(600_000);
    tracker.end();
    assert!(counted_events(&tracker.take_events()).is_empty());
}

#[test]
fn a_pause_adds_no_time() {
    let clock = FakeClock::new();
    let mut tracker = PlayTracker::new(clock.clone());
    tracker.set_running(true);
    tracker.begin(make_song("a", 100_000));
    let _ = tracker.take_events();
    clock.advance(30_000);
    tracker.set_running(false);
    assert_eq!(tracker.played_ms(), 30_000);
    clock.advance(3_600_000);
    tracker.check();
    assert!(counted_events(&tracker.take_events()).is_empty());
    tracker.set_running(true);
    clock.advance(19_999);
    tracker.check();
    assert!(counted_events(&tracker.take_events()).is_empty());
    clock.advance(1);
    tracker.check();
    assert_eq!(counted_events(&tracker.take_events()).len(), 1);
}

#[test]
fn the_end_of_the_play_checks_the_time() {
    let clock = FakeClock::new();
    let mut tracker = PlayTracker::new(clock.clone());
    tracker.set_running(true);
    tracker.begin(make_song("a", 100_000));
    let _ = tracker.take_events();
    clock.advance(60_000);
    tracker.end();
    assert_eq!(counted_events(&tracker.take_events()).len(), 1);
    assert!(!tracker.has_play());
}

#[test]
fn the_stop_of_the_audio_checks_the_time() {
    let clock = FakeClock::new();
    let mut tracker = PlayTracker::new(clock.clone());
    tracker.set_running(true);
    tracker.begin(make_song("a", 100_000));
    let _ = tracker.take_events();
    clock.advance(60_000);
    tracker.set_running(false);
    assert_eq!(counted_events(&tracker.take_events()).len(), 1);
}

#[test]
fn a_new_play_ends_the_open_play() {
    let clock = FakeClock::new();
    let mut tracker = PlayTracker::new(clock.clone());
    tracker.set_running(true);
    tracker.begin(make_song("a", 100_000));
    let _ = tracker.take_events();
    clock.advance(100_000);
    tracker.begin(make_song("b", 100_000));
    let events = tracker.take_events();
    let counted = counted_events(&events);
    let started = started_events(&events);
    assert_eq!(counted.len(), 1);
    assert_eq!(counted[0].0.id, "a");
    assert_eq!(started.len(), 1);
    assert_eq!(started[0].0.id, "b");
    assert_eq!(tracker.played_ms(), 0);
    clock.advance(10_000);
    assert_eq!(tracker.played_ms(), 10_000);
}

#[test]
fn the_same_song_again_is_a_new_play() {
    let clock = FakeClock::new();
    let mut tracker = PlayTracker::new(clock.clone());
    tracker.set_running(true);
    let mut all_events = Vec::new();
    for _ in 0..3 {
        tracker.begin(make_song("a", 100_000));
        all_events.extend(tracker.take_events());
        clock.advance(100_000);
    }
    tracker.end();
    all_events.extend(tracker.take_events());
    let started = started_events(&all_events);
    let counted = counted_events(&all_events);
    assert_eq!(started.len(), 3);
    assert_eq!(counted.len(), 3);
    assert_eq!(started[1].1 - started[0].1, 100_000);
    assert_eq!(counted[2].1 - counted[0].1, 200_000);
}

#[test]
fn an_early_end_does_not_count() {
    let clock = FakeClock::new();
    let mut tracker = PlayTracker::new(clock.clone());
    tracker.set_running(true);
    tracker.begin(make_song("a", 100_000));
    let _ = tracker.take_events();
    clock.advance(49_000);
    tracker.end();
    assert!(counted_events(&tracker.take_events()).is_empty());
}

#[test]
fn a_song_without_an_id_is_no_play() {
    let clock = FakeClock::new();
    let mut tracker = PlayTracker::new(clock);
    tracker.set_running(true);
    tracker.begin(Song::default());
    assert!(!tracker.has_play());
    assert!(started_events(&tracker.take_events()).is_empty());
}

#[test]
fn the_timer_checks_on_its_own() {
    let clock = FakeClock::new();
    let mut tracker = PlayTracker::new(clock.clone());
    tracker.set_running(true);
    tracker.begin(make_song("a", 100_000));
    let events = tracker.take_events();
    assert!(events.contains(&PlayTrackerEvent::StartCheckTimer {
        interval_ms: CHECK_INTERVAL_MS
    }));
    assert!(tracker.is_timer_running());
    clock.advance(50_000);
    tracker.check();
    let events = tracker.take_events();
    assert_eq!(counted_events(&events).len(), 1);
    assert!(events.contains(&PlayTrackerEvent::StopCheckTimer));
    assert!(!tracker.is_timer_running());
}
