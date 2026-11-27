//! An audio player that plays nothing. The application uses it when mpv cannot start, and the tests use it for the core.

use flutterplay_platform::{AudioPlayer, EqSettings, LoadRequest, PlayerCaps};

/// An audio player that ignores all calls and never reports an event.
pub struct SilentPlayer;

impl AudioPlayer for SilentPlayer {
    fn capabilities(&self) -> PlayerCaps {
        PlayerCaps::default()
    }

    fn load(&self, _req: LoadRequest) {}

    fn set_paused(&self, _paused: bool) {}

    fn seek(&self, _position_ms: u64) {}

    fn set_speed(&self, _speed: f64) {}

    fn set_volume(&self, _volume: f32) {}

    fn set_equalizer(&self, _eq: Option<EqSettings>) {}
}
