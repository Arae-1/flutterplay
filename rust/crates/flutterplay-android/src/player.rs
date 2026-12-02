// SPDX-License-Identifier: GPL-3.0-or-later
//! The audio player of the core. Kotlin implements `ForeignAudioPlayer` with Media3 (`ExoAudioPlayer`).
//! The core calls it through the `AudioPlayer` trait of `flutterplay_platform`. This module joins the two.
//! The events go the other way: Kotlin calls the methods of `PlayerEventSink`, and the sink gives them to the core.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use flutterplay_platform::{
    AudioPlayer, EngineState, EqSettings, LoadRequest, NextTrack, PlayerCaps, PlayerEvents,
    PositionSample, StreamInfo,
};

use crate::equalizer::EqSettingsView;

/// The file that plays after the current file, without a gap.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct NextTrackSpec {
    pub token: u64,
    pub url: String,
    pub replaygain_db: Option<f64>,
    /// The key of the audio cache for this stream. It is empty when the stream shall not be cached.
    pub cache_key: String,
}

/// What the player loads. An empty address stops the player.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LoadSpec {
    pub token: u64,
    pub url: String,
    pub start_paused: bool,
    pub start_position_ms: u64,
    pub replaygain_db: Option<f64>,
    pub next: Option<NextTrackSpec>,
    /// The key of the audio cache for this stream. It is empty when the stream shall not be cached (a local file, a stream that starts at an offset).
    pub cache_key: String,
    /// True when the stream is an internet radio station (may use plain HTTP on a third-party host).
    pub is_radio: bool,
}

/// The state of the audio engine that Kotlin reports.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum EngineStateView {
    Idle,
    Loading,
    Ready,
    Ended,
    /// The field has no name `message`: the Kotlin bindings would declare a second `message` in an exception.
    Error {
        reason: String,
    },
}

impl From<EngineStateView> for EngineState {
    fn from(state: EngineStateView) -> Self {
        match state {
            EngineStateView::Idle => Self::Idle,
            EngineStateView::Loading => Self::Loading,
            EngineStateView::Ready => Self::Ready,
            EngineStateView::Ended => Self::Ended,
            EngineStateView::Error { reason } => Self::Error(reason),
        }
    }
}

impl From<NextTrack> for NextTrackSpec {
    fn from(next: NextTrack) -> Self {
        Self {
            token: next.token,
            url: next.url,
            replaygain_db: next.replaygain_db,
            cache_key: next.cache_key,
        }
    }
}

impl From<LoadRequest> for LoadSpec {
    fn from(request: LoadRequest) -> Self {
        Self {
            token: request.token,
            url: request.url,
            start_paused: request.start_paused,
            start_position_ms: request.start_position_ms,
            replaygain_db: request.replaygain_db,
            next: request.next.map(NextTrackSpec::from),
            cache_key: request.cache_key,
            is_radio: false,
        }
    }
}

/// The player that Kotlin implements. The core calls these methods from a thread of its own.
/// Each method shall return at once and shall not throw. A call shall not call `PlayerEventSink` before it returns.
#[uniffi::export(with_foreign)]
pub trait ForeignAudioPlayer: Send + Sync {
    /// Give the player the sink for its events. The core calls this once, before the first `load`.
    fn attach(&self, events: Arc<PlayerEventSink>);
    fn load(&self, request: LoadSpec);
    fn set_paused(&self, paused: bool);
    fn seek(&self, position_ms: u64);
    fn set_speed(&self, speed: f64);
    fn set_pitch_correction(&self, enabled: bool);
    fn set_volume(&self, volume: f32);
    /// Change the ReplayGain of the file that plays, in dB (ANDROID_ARCHITECTURE.md, section 6.4). The gain of a file at its load comes with
    /// `LoadSpec` and `NextTrackSpec`. The core can call this with the same value more than once.
    fn set_gain(&self, gain_db: f64);
    /// Set the ten-band graphic equalizer settings, or `None` to reset.
    fn set_equalizer(&self, eq: Option<EqSettingsView>);
    /// Set the file that plays after the current file, or remove it with `None`.
    fn set_next(&self, next: Option<NextTrackSpec>);
    /// True when the player can seek to the position without a new load. The call shall not wait for the player.
    fn can_seek_to(&self, position_ms: u64) -> bool;
}

/// The sink of the events of the player. Kotlin calls it from any thread.
#[derive(uniffi::Object)]
pub struct PlayerEventSink {
    events: Arc<dyn PlayerEvents>,
}

#[uniffi::export]
impl PlayerEventSink {
    /// The position of the file that plays, with the reading of the clock at the same instant.
    pub fn position(&self, media_us: i64, clock_ns: i64) {
        self.events.position(PositionSample { media_us, clock_ns });
    }

    pub fn state(&self, state: EngineStateView) {
        self.events.state(state.into());
    }

    /// The file with this token began to play without a gap.
    pub fn track_changed(&self, token: u64) {
        self.events.track_changed(token);
    }

    /// The duration of the file that plays. `None` means that it is not known.
    pub fn duration(&self, duration_ms: Option<i64>) {
        self.events.duration(duration_ms);
    }

    /// What the player knows about the stream. A value of 0 or an empty text means "not known".
    pub fn stream_info(&self, codec: String, bit_rate: i32, sample_rate: i32, channels: i32) {
        self.events.stream_info(StreamInfo {
            codec,
            bit_rate,
            sample_rate,
            channels,
        });
    }
}

/// Gives the player of Kotlin to the core.
pub(crate) struct AudioBridge {
    player: Arc<dyn ForeignAudioPlayer>,
    radio_urls: Arc<Mutex<HashSet<String>>>,
}

impl AudioBridge {
    /// Attach the sink of the core to the player of Kotlin, and return the player for the core.
    #[cfg(test)]
    pub(crate) fn attach(
        player: Arc<dyn ForeignAudioPlayer>,
        events: Arc<dyn PlayerEvents>,
    ) -> Arc<dyn AudioPlayer> {
        Self::attach_with_radio_urls(player, events, Arc::default())
    }

    pub(crate) fn attach_with_radio_urls(
        player: Arc<dyn ForeignAudioPlayer>,
        events: Arc<dyn PlayerEvents>,
        radio_urls: Arc<Mutex<HashSet<String>>>,
    ) -> Arc<dyn AudioPlayer> {
        player.attach(Arc::new(PlayerEventSink { events }));
        Arc::new(Self { player, radio_urls })
    }
}

impl AudioPlayer for AudioBridge {
    /// The capabilities of ANDROID_ARCHITECTURE.md, section 5.2.
    fn capabilities(&self) -> PlayerCaps {
        PlayerCaps {
            equalizer: true,
            analysis: false,
            replaygain: true,
            crossfade: true,
            gapless: true,
            exact_position: false,
            speed_steps: 0.01,
        }
    }
    fn load(&self, request: LoadRequest) {
        let mut spec = LoadSpec::from(request);
        spec.is_radio = self
            .radio_urls
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .contains(&spec.url);
        self.player.load(spec);
    }
    fn set_paused(&self, paused: bool) {
        self.player.set_paused(paused);
    }
    fn seek(&self, position_ms: u64) {
        self.player.seek(position_ms);
    }
    fn set_speed(&self, speed: f64) {
        self.player.set_speed(speed);
    }
    fn set_pitch_correction(&self, enabled: bool) {
        self.player.set_pitch_correction(enabled);
    }
    fn set_volume(&self, volume: f32) {
        self.player.set_volume(volume);
    }
    fn set_gain(&self, gain_db: f64) {
        self.player.set_gain(gain_db);
    }
    fn set_equalizer(&self, eq: Option<EqSettings>) {
        self.player.set_equalizer(eq.as_ref().map(EqSettingsView::from));
    }
    fn set_next(&self, next: Option<NextTrack>) {
        self.player.set_next(next.map(NextTrackSpec::from));
    }
    fn can_seek_to(&self, position_ms: u64) -> bool {
        self.player.can_seek_to(position_ms)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// Records the calls of the core.
    #[derive(Default)]
    struct FakePlayer {
        calls: Mutex<Vec<String>>,
        sink: Mutex<Option<Arc<PlayerEventSink>>>,
    }

    impl FakePlayer {
        fn note(&self, text: impl Into<String>) {
            self.calls.lock().expect("lock").push(text.into());
        }
    }

    impl ForeignAudioPlayer for FakePlayer {
        fn attach(&self, events: Arc<PlayerEventSink>) {
            *self.sink.lock().expect("lock") = Some(events);
        }
        fn load(&self, request: LoadSpec) {
            self.note(format!(
                "load {} {} {} gain={:?} next={:?} key={}",
                request.token,
                request.url,
                request.start_paused,
                request.replaygain_db,
                request.next.map(|next| next.token),
                request.cache_key
            ));
        }
        fn set_paused(&self, paused: bool) {
            self.note(format!("paused {paused}"));
        }
        fn seek(&self, position_ms: u64) {
            self.note(format!("seek {position_ms}"));
        }
        fn set_speed(&self, speed: f64) {
            self.note(format!("speed {speed}"));
        }
        fn set_pitch_correction(&self, enabled: bool) {
            self.note(format!("pitch {enabled}"));
        }
        fn set_volume(&self, volume: f32) {
            self.note(format!("volume {volume}"));
        }
        fn set_gain(&self, gain_db: f64) {
            self.note(format!("gain {gain_db}"));
        }
        fn set_equalizer(&self, eq: Option<EqSettingsView>) {
            self.note(format!(
                "eq {:?}",
                eq.map(|e| (e.enabled, e.auto_headroom, e.preamp_db))
            ));
        }
        fn set_next(&self, next: Option<NextTrackSpec>) {
            self.note(format!(
                "next {:?}",
                next.map(|next| (next.token, next.replaygain_db, next.cache_key))
            ));
        }
        fn can_seek_to(&self, position_ms: u64) -> bool {
            position_ms < 1000
        }
    }

    /// Records the events that reach the core.
    #[derive(Default)]
    struct Events(Mutex<Vec<String>>);

    impl PlayerEvents for Events {
        fn position(&self, sample: PositionSample) {
            self.0
                .lock()
                .expect("lock")
                .push(format!("position {} {}", sample.media_us, sample.clock_ns));
        }
        fn state(&self, state: EngineState) {
            self.0
                .lock()
                .expect("lock")
                .push(format!("state {state:?}"));
        }
        fn track_changed(&self, token: u64) {
            self.0.lock().expect("lock").push(format!("track {token}"));
        }
        fn levels(&self, _frame: flutterplay_platform::AnalysisFrame) {}
        fn duration(&self, duration_ms: Option<i64>) {
            self.0
                .lock()
                .expect("lock")
                .push(format!("duration {duration_ms:?}"));
        }
        fn stream_info(&self, info: StreamInfo) {
            self.0
                .lock()
                .expect("lock")
                .push(format!("info {} {}", info.codec, info.bit_rate));
        }
    }

    #[test]
    fn the_calls_of_the_core_reach_the_player_of_kotlin() {
        let fake = Arc::new(FakePlayer::default());
        let events = Arc::new(Events::default());
        let player = AudioBridge::attach(fake.clone(), events);
        assert!(!player.capabilities().exact_position);
        assert!(player.capabilities().gapless);
        assert!(player.capabilities().replaygain);
        assert!(player.capabilities().equalizer);
        assert!(player.capabilities().crossfade);
        player.load(LoadRequest {
            token: 7,
            url: "http://example/a".to_owned(),
            start_paused: true,
            cache_key: "p/a/0-".to_owned(),
            replaygain_db: Some(-4.5),
            next: Some(NextTrack {
                token: 8,
                url: "http://example/b".to_owned(),
                replaygain_db: Some(1.25),
                cache_key: "p/b/0-".to_owned(),
            }),
            ..LoadRequest::default()
        });
        player.set_paused(false);
        player.seek(1500);
        player.set_next(Some(NextTrack {
            token: 9,
            url: "http://example/c".to_owned(),
            replaygain_db: Some(-2.0),
            cache_key: "p/c/0-".to_owned(),
        }));
        player.set_gain(-6.0);
        player.set_equalizer(Some(EqSettings {
            enabled: true,
            auto_headroom: false,
            preamp_db: -1.5,
            gains_db: [0.0; 10],
        }));
        player.set_next(None);
        player.stop();
        assert_eq!(
            *fake.calls.lock().expect("lock"),
            vec![
                "load 7 http://example/a true gain=Some(-4.5) next=Some(8) key=p/a/0-",
                "paused false",
                "seek 1500",
                "next Some((9, Some(-2.0), \"p/c/0-\"))",
                "gain -6",
                "eq Some((true, false, -1.5))",
                "next None",
                "load 0  true gain=None next=None key=",
            ]
        );
        assert!(player.can_seek_to(10));
        assert!(!player.can_seek_to(5000));
    }

    #[test]
    fn the_events_of_kotlin_reach_the_core() {
        let fake = Arc::new(FakePlayer::default());
        let events = Arc::new(Events::default());
        let _player = AudioBridge::attach(fake.clone(), events.clone());
        let sink = fake.sink.lock().expect("lock").clone().expect("a sink");
        sink.state(EngineStateView::Loading);
        sink.position(250_000, 99);
        sink.track_changed(8);
        sink.duration(Some(61_000));
        sink.stream_info("flac".to_owned(), 900_000, 44_100, 2);
        sink.state(EngineStateView::Error {
            reason: "no".to_owned(),
        });
        assert_eq!(
            *events.0.lock().expect("lock"),
            vec![
                "state Loading",
                "position 250000 99",
                "track 8",
                "duration Some(61000)",
                "info flac 900000",
                "state Error(\"no\")",
            ]
        );
    }
}
