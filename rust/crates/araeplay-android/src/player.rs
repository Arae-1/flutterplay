// SPDX-License-Identifier: GPL-3.0-or-later
//! The audio player of the core until milestone A5. It plays nothing. `ExoAudioPlayer` (Media3) replaces it.

use araeplay_platform::{AudioPlayer, EqSettings, LoadRequest, PlayerCaps};

/// The capabilities of ANDROID_ARCHITECTURE.md, section 5.2.
pub(crate) struct SilentPlayer;

impl AudioPlayer for SilentPlayer {
    fn capabilities(&self) -> PlayerCaps {
        PlayerCaps {
            equalizer: false,
            analysis: false,
            replaygain: false,
            crossfade: false,
            gapless: true,
            exact_position: false,
            speed_steps: 0.01,
        }
    }
    fn load(&self, _request: LoadRequest) {}
    fn set_paused(&self, _paused: bool) {}
    fn seek(&self, _position_ms: u64) {}
    fn set_speed(&self, _speed: f64) {}
    fn set_volume(&self, _volume: f32) {}
    fn set_equalizer(&self, _eq: Option<EqSettings>) {}
}
