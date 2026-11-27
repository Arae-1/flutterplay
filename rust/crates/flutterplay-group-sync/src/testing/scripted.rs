// SPDX-License-Identifier: GPL-3.0-or-later
//! A player that records the calls (`ScriptedPlayer` of `tst_syncguest.cpp`).

use std::cell::{Ref, RefCell, RefMut};
use std::rc::Rc;

use crate::syncplayer::SyncPlayer;

/// What the player records, and what the test sets.
pub struct ScriptedState {
    pub seekable: bool,
    pub transcoded: bool,
    pub seekable_until: Option<f64>,
    pub paused: bool,
    pub loads: Vec<String>,
    pub seeks: Vec<f64>,
    pub speeds: Vec<f64>,
    pts: Option<Rc<dyn Fn() -> Option<f64>>>,
}

impl Default for ScriptedState {
    fn default() -> Self {
        Self {
            seekable: true,
            transcoded: false,
            seekable_until: None,
            paused: false,
            loads: Vec::new(),
            seeks: Vec::new(),
            speeds: Vec::new(),
            pts: None,
        }
    }
}

impl ScriptedState {
    fn can_seek_to(&self, seconds: f64) -> bool {
        self.seekable && self.seekable_until.is_none_or(|until| seconds <= until)
    }
}

/// A player that records the calls. The test sets what it can seek to and what it reports. A clone is the same
/// player: the machine owns one clone and the test keeps the other.
#[derive(Clone, Default)]
pub struct ScriptedPlayer {
    inner: Rc<RefCell<ScriptedState>>,
}

impl ScriptedPlayer {
    pub fn state(&self) -> Ref<'_, ScriptedState> {
        self.inner.borrow()
    }

    pub fn state_mut(&self) -> RefMut<'_, ScriptedState> {
        self.inner.borrow_mut()
    }

    /// The audio position that the player reports. No value: no audio plays.
    pub fn set_pts(&self, pts: Option<f64>) {
        self.set_pts_fn(move || pts);
    }

    /// The audio position as a function, for a position that moves with the clock.
    pub fn set_pts_fn(&self, pts: impl Fn() -> Option<f64> + 'static) {
        self.inner.borrow_mut().pts = Some(Rc::new(pts));
    }
}

impl SyncPlayer for ScriptedPlayer {
    fn load(&mut self, url: &str, start_paused: bool) {
        let mut state = self.inner.borrow_mut();
        state.loads.push(url.to_owned());
        state.paused = start_paused;
    }

    fn seek(&mut self, seconds: f64) {
        self.inner.borrow_mut().seeks.push(seconds);
    }

    fn set_paused(&mut self, paused: bool) {
        self.inner.borrow_mut().paused = paused;
    }

    fn set_speed(&mut self, speed: f64) {
        self.inner.borrow_mut().speeds.push(speed);
    }

    fn audio_pts(&self) -> Option<f64> {
        // The function can read the state of the player, so the borrow ends before the call.
        let pts = self.inner.borrow().pts.clone();
        pts.and_then(|pts| pts())
    }

    fn can_seek_to(&self, seconds: f64) -> bool {
        self.inner.borrow().can_seek_to(seconds)
    }

    /// A transcoded stream starts at a whole second, at or after the position, when the player cannot seek there.
    fn reload_start(&self, seconds: f64) -> Option<f64> {
        let state = self.inner.borrow();
        (state.transcoded && seconds > 0.0 && !state.can_seek_to(seconds)).then(|| seconds.ceil())
    }
}
