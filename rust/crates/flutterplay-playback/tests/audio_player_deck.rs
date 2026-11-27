// SPDX-License-Identifier: GPL-3.0-or-later
//! The deck adapter passes the live gain and the seek check to the player that it wraps.

use std::sync::Mutex;

use flutterplay_platform::{
    AudioPlayer, EqSettings, LoadRequest, NextTrack, PlayerCaps, StreamInfo,
};
use flutterplay_playback::{AudioPlayerDeck, DeckPlayer};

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

/// A player that records its calls. The recorded calls are stop, next file, analysis, and loads.
#[derive(Default)]
struct CallPlayer {
    calls: Mutex<Vec<String>>,
}

impl AudioPlayer for CallPlayer {
    fn capabilities(&self) -> PlayerCaps {
        PlayerCaps::default()
    }
    fn load(&self, req: LoadRequest) {
        self.calls
            .lock()
            .expect("lock")
            .push(format!("load:{}", req.url));
    }
    fn set_paused(&self, _: bool) {}
    fn seek(&self, _: u64) {}
    fn set_speed(&self, _: f64) {}
    fn set_volume(&self, _: f32) {}
    fn set_equalizer(&self, _: Option<EqSettings>) {}
    fn stop(&self) {
        self.calls.lock().expect("lock").push("stop".to_owned());
    }
    fn set_next(&self, next: Option<NextTrack>) {
        self.calls
            .lock()
            .expect("lock")
            .push(format!("next:{}", next.map_or(String::new(), |n| n.url)));
    }
    fn set_analysis_enabled(&self, enabled: bool) {
        self.calls
            .lock()
            .expect("lock")
            .push(format!("analysis:{enabled}"));
    }
    fn request_analysis(&self) {
        self.calls.lock().expect("lock").push("request".to_owned());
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

#[test]
fn the_deck_gives_stop_the_next_file_and_the_analysis_to_the_player() {
    let deck = AudioPlayerDeck::new(CallPlayer::default());
    deck.set_next(Some(NextTrack {
        token: 2,
        url: "b.flac".to_owned(),
        replaygain_db: None,
        cache_key: String::new(),
    }));
    assert!(DeckPlayer::has_next(&deck));
    deck.set_next(None);
    assert!(!DeckPlayer::has_next(&deck));
    deck.set_analysis_enabled(true);
    deck.request_analysis();
    deck.stop();
    assert_eq!(
        *deck.inner().calls.lock().expect("lock"),
        ["next:b.flac", "next:", "analysis:true", "request", "stop"]
    );
}

#[test]
fn the_deck_keeps_the_duration_and_the_stream_information_until_the_next_load() {
    let deck = AudioPlayerDeck::new(CallPlayer::default());
    let info = StreamInfo {
        codec: "flac".to_owned(),
        bit_rate: 900_000,
        sample_rate: 44_100,
        channels: 2,
    };
    deck.record_duration(Some(183_000));
    deck.record_stream_info(&info);
    assert_eq!(deck.duration_ms(), Some(183_000));
    assert_eq!(deck.stream_info(), info);
    deck.load(LoadRequest {
        url: "c.flac".to_owned(),
        ..LoadRequest::default()
    });
    assert_eq!(deck.duration_ms(), None);
    assert!(deck.stream_info().is_empty());
}

#[test]
fn the_default_stop_loads_an_empty_address() {
    struct Loads(Mutex<Vec<LoadRequest>>);
    impl AudioPlayer for Loads {
        fn capabilities(&self) -> PlayerCaps {
            PlayerCaps::default()
        }
        fn load(&self, req: LoadRequest) {
            self.0.lock().expect("lock").push(req);
        }
        fn set_paused(&self, _: bool) {}
        fn seek(&self, _: u64) {}
        fn set_speed(&self, _: f64) {}
        fn set_volume(&self, _: f32) {}
        fn set_equalizer(&self, _: Option<EqSettings>) {}
    }
    let player = Loads(Mutex::default());
    player.stop();
    let loads = player.0.lock().expect("lock");
    assert_eq!(loads.len(), 1);
    assert!(loads[0].url.is_empty());
}
