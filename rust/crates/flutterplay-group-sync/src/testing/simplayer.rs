// SPDX-License-Identifier: GPL-3.0-or-later
//! A model of the mpv player for the simulation of a whole group.
//! It replaces `MpvPlayer` (null audio output) of `tst_syncsession.cpp`, because the crate has no audio.
//! The model has the behavior that the sync logic needs:
//!
//! - `load` gives the events `loaded` and `restarted` after the load time.
//!   Before that, `audio_pts` has no value.
//!   The new file is at the position 0. It is paused when `start_paused` is true.
//! - `seek` moves the position at once. It gives `restarted` after the seek time.
//!   The audio does not run in the meantime.
//! - A playing player moves its position with the speed.
//!   The player runs on the true time (the base clock of the simulation).
//!   It does not run on a clock of a simulated device, as the audio clock of a real device does.

use std::cell::{Ref, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use super::clock::ManualClock;
use crate::clock::Clock;
use crate::syncplayer::SyncPlayer;

/// The times of the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SimPlayerConfig {
    pub load_ms: i64,
    pub seek_ms: i64,
}

impl Default for SimPlayerConfig {
    fn default() -> Self {
        Self {
            load_ms: 40,
            seek_ms: 20,
        }
    }
}

/// An event of the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerEvent {
    Loaded,
    Restarted,
}

struct SimState {
    config: SimPlayerConfig,
    clock: ManualClock,
    /// The load is not ready before this time: no audio.
    load_ready_ns: Option<i64>,
    /// The audio does not run before this time (a seek or a load is running).
    audio_from_ns: i64,
    anchor_ns: i64,
    anchor_position_s: f64,
    paused: bool,
    speed: f64,
    /// The events in the order of their times.
    events: VecDeque<(i64, PlayerEvent)>,
}

impl SimState {
    fn position_at(&self, now_ns: i64) -> f64 {
        let start = self.anchor_ns.max(self.audio_from_ns);
        if self.paused || now_ns <= start {
            return self.anchor_position_s;
        }
        self.anchor_position_s + (now_ns - start) as f64 / 1e9 * self.speed
    }

    fn reanchor(&mut self) {
        let now = self.clock.now_ns();
        self.anchor_position_s = self.position_at(now);
        self.anchor_ns = now;
    }
}

/// A model of the mpv player. A clone is the same player: the machine owns one clone, and the test or the world keeps
/// the other.
#[derive(Clone)]
pub struct SimPlayer {
    inner: Rc<RefCell<SimState>>,
}

impl SimPlayer {
    /// `clock` is the true time of the simulation.
    pub fn new(clock: ManualClock, config: SimPlayerConfig) -> Self {
        Self {
            inner: Rc::new(RefCell::new(SimState {
                config,
                clock,
                load_ready_ns: None,
                audio_from_ns: 0,
                anchor_ns: 0,
                anchor_position_s: 0.0,
                paused: true,
                speed: 1.0,
                events: VecDeque::new(),
            })),
        }
    }

    /// The speed that is set (`MpvPlayer::speed`).
    pub fn speed(&self) -> f64 {
        self.inner.borrow().speed
    }

    /// True when the player is paused (`PlaybackState::Paused` of `MpvPlayer`).
    pub fn is_paused(&self) -> bool {
        self.inner.borrow().paused
    }

    /// The time of the next event, if any.
    pub fn next_event_ns(&self) -> Option<i64> {
        self.inner.borrow().events.front().map(|(at, _)| *at)
    }

    /// Take the next event that is due at or before `limit_ns`.
    pub fn pop_event(&self, limit_ns: i64) -> Option<(i64, PlayerEvent)> {
        let mut state = self.inner.borrow_mut();
        if state.events.front().is_some_and(|(at, _)| *at <= limit_ns) {
            return state.events.pop_front();
        }
        None
    }

    /// The events that the player has not given yet.
    pub fn pending_events(&self) -> Ref<'_, VecDeque<(i64, PlayerEvent)>> {
        Ref::map(self.inner.borrow(), |state| &state.events)
    }
}

impl SyncPlayer for SimPlayer {
    fn load(&mut self, _url: &str, start_paused: bool) {
        let mut state = self.inner.borrow_mut();
        let now = state.clock.now_ns();
        let ready = now + state.config.load_ms * 1_000_000;
        state.load_ready_ns = Some(ready);
        state.audio_from_ns = ready;
        state.anchor_ns = now;
        state.anchor_position_s = 0.0;
        state.paused = start_paused;
        // The old file gives no event any more.
        state.events.clear();
        state.events.push_back((ready, PlayerEvent::Loaded));
        state.events.push_back((ready, PlayerEvent::Restarted));
    }

    fn seek(&mut self, seconds: f64) {
        let mut state = self.inner.borrow_mut();
        let now = state.clock.now_ns();
        let ready = now + state.config.seek_ms * 1_000_000;
        state.anchor_position_s = seconds;
        state.anchor_ns = now;
        state.audio_from_ns = ready;
        state.events.push_back((ready, PlayerEvent::Restarted));
    }

    fn set_paused(&mut self, paused: bool) {
        let mut state = self.inner.borrow_mut();
        state.reanchor();
        state.paused = paused;
    }

    fn set_speed(&mut self, speed: f64) {
        let mut state = self.inner.borrow_mut();
        state.reanchor();
        state.speed = speed;
    }

    fn audio_pts(&self) -> Option<f64> {
        let state = self.inner.borrow();
        let now = state.clock.now_ns();
        match state.load_ready_ns {
            Some(ready) if now >= ready => Some(state.position_at(now)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: i64 = 1_000_000;

    fn player() -> (SimPlayer, ManualClock) {
        let clock = ManualClock::new();
        clock.set_now_ns(1_000_000 * MS);
        (
            SimPlayer::new(clock.clone(), SimPlayerConfig::default()),
            clock,
        )
    }

    #[test]
    fn a_load_gives_the_events_and_a_position_after_the_load_time() {
        let (mut player, clock) = player();
        assert_eq!(player.audio_pts(), None);
        player.load("url", true);
        assert_eq!(player.audio_pts(), None);
        clock.advance_ns(40 * MS);
        assert_eq!(player.audio_pts(), Some(0.0));
        assert_eq!(
            player.pop_event(clock.now_ns()).map(|e| e.1),
            Some(PlayerEvent::Loaded)
        );
        assert_eq!(
            player.pop_event(clock.now_ns()).map(|e| e.1),
            Some(PlayerEvent::Restarted)
        );
        assert_eq!(player.pop_event(clock.now_ns()), None);
        assert!(player.is_paused());
    }

    #[test]
    fn a_playing_player_moves_with_the_speed() {
        let (mut player, clock) = player();
        player.load("url", true);
        clock.advance_ns(40 * MS);
        player.set_paused(false);
        player.set_speed(2.0);
        clock.advance_ns(1_000 * MS);
        assert!((player.audio_pts().unwrap() - 2.0).abs() < 1e-9);
        player.set_paused(true);
        clock.advance_ns(1_000 * MS);
        assert!((player.audio_pts().unwrap() - 2.0).abs() < 1e-9);
    }

    #[test]
    fn a_seek_moves_the_position_and_the_audio_starts_after_the_seek_time() {
        let (mut player, clock) = player();
        player.load("url", false);
        clock.advance_ns(40 * MS);
        player.seek(30.0);
        assert_eq!(player.audio_pts(), Some(30.0));
        clock.advance_ns(20 * MS);
        assert_eq!(player.audio_pts(), Some(30.0));
        clock.advance_ns(500 * MS);
        assert!((player.audio_pts().unwrap() - 30.5).abs() < 1e-9);
    }
}
