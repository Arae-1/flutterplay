// SPDX-License-Identifier: GPL-3.0-or-later
//! The deck adapter passes the live gain and the seek check to the player that it wraps.

use std::sync::Mutex;

use araeplay_platform::{AudioPlayer, EqSettings, LoadRequest, PlayerCaps};
use araeplay_playback::AudioPlayerDeck;

#[derive(Default)]
struct GainPlayer {
    gains: Mutex<Vec<f64>>,
    seekable_until_ms: u64,
}

impl AudioPlayer for GainPlayer {
    fn capabilities(&self) -> PlayerCaps {
        PlayerCaps::default()
    }
    fn load(&self, _: LoadRequest) {}
    fn set_paused(&self, _: bool) {}
    fn seek(&self, _: u64) {}
    fn set_speed(&self, _: f64) {}
    fn set_volume(&self, _: f32) {}
    fn set_equalizer(&self, _: Option<EqSettings>) {}
    fn set_gain(&self, gain_db: f64) {
        self.gains.lock().expect("lock").push(gain_db);
    }
    fn can_seek_to(&self, position_ms: u64) -> bool {
        position_ms <= self.seekable_until_ms
    }
}

/// A player that keeps the defaults of the trait.
struct PlainPlayer;

impl AudioPlayer for PlainPlayer {
    fn capabilities(&self) -> PlayerCaps {
        PlayerCaps::default()
    }
    fn load(&self, _: LoadRequest) {}
    fn set_paused(&self, _: bool) {}
    fn seek(&self, _: u64) {}
    fn set_speed(&self, _: f64) {}
    fn set_volume(&self, _: f32) {}
    fn set_equalizer(&self, _: Option<EqSettings>) {}
}

#[test]
fn the_deck_gives_the_gain_and_the_seek_check_to_the_player() {
    let deck = AudioPlayerDeck::new(GainPlayer {
        seekable_until_ms: 5_000,
        ..GainPlayer::default()
    });
    deck.set_gain(-4.5);
    deck.set_gain(2.0);
    assert_eq!(*deck.inner().gains.lock().expect("lock"), [-4.5, 2.0]);
    assert!(deck.can_seek_to(5_000));
    assert!(!deck.can_seek_to(5_001));
}

#[test]
fn a_player_with_the_defaults_can_seek_everywhere_and_ignores_the_gain() {
    let deck = AudioPlayerDeck::new(PlainPlayer);
    deck.set_gain(3.0);
    assert!(deck.can_seek_to(u64::MAX));
}
