// SPDX-License-Identifier: GPL-3.0-or-later
//! Audio player trait, audio event sink, and audio plain types.

/// Capabilities that the platform audio engine supports.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlayerCaps {
    pub equalizer: bool,
    pub analysis: bool,
    pub replaygain: bool,
    pub crossfade: bool,
    pub gapless: bool,
    pub exact_position: bool,
    /// Smallest supported speed step.
    pub speed_steps: f64,
}

/// Optional next track data for gapless playback.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NextTrack {
    pub token: u64,
    pub url: String,
    pub replaygain_db: Option<f64>,
}

/// Parameters for loading a track into the audio player.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LoadRequest {
    pub token: u64,
    pub url: String,
    pub start_paused: bool,
    pub start_position_ms: u64,
    pub replaygain_db: Option<f64>,
    pub next: Option<NextTrack>,
}

/// A media position paired with the platform clock reading at the same instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PositionSample {
    pub media_us: i64,
    pub clock_ns: i64,
}

/// State of the platform audio engine.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum EngineState {
    #[default]
    Idle,
    Loading,
    Ready,
    Ended,
    Error(String),
}

/// Band levels and peak bounds measured from one block of audio.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnalysisFrame {
    pub band_db: [f32; Self::BANDS],
    pub minimum: f32,
    pub maximum: f32,
}

impl AnalysisFrame {
    /// Number of frequency bands in one frame.
    pub const BANDS: usize = 32;
    /// Centre frequency of the lowest band in hertz.
    pub const LOW_HZ: f64 = 40.0;
    /// Centre frequency of the highest band in hertz.
    pub const HIGH_HZ: f64 = 16000.0;
    /// Level in decibels that represents silence.
    pub const SILENCE_DB: f32 = -120.0;

    /// Return a frame with silence in all bands and zero peak bounds.
    pub const fn silent() -> Self {
        Self {
            band_db: [Self::SILENCE_DB; Self::BANDS],
            minimum: 0.0,
            maximum: 0.0,
        }
    }
}

impl Default for AnalysisFrame {
    fn default() -> Self {
        Self::silent()
    }
}

/// Settings for the ten-band graphic equalizer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EqSettings {
    pub enabled: bool,
    pub auto_headroom: bool,
    pub preamp_db: f64,
    pub gains_db: [f64; Self::BANDS],
}

impl EqSettings {
    /// Number of equalizer bands.
    pub const BANDS: usize = 10;
    /// Minimum band gain in decibels.
    pub const MIN_GAIN_DB: f64 = -12.0;
    /// Maximum band gain in decibels.
    pub const MAX_GAIN_DB: f64 = 12.0;
    /// Minimum preamp gain in decibels.
    pub const MIN_PREAMP_DB: f64 = -12.0;
    /// Maximum preamp gain in decibels.
    pub const MAX_PREAMP_DB: f64 = 12.0;
    /// Centre frequencies of the ten bands in hertz.
    pub const FREQUENCIES_HZ: [f64; Self::BANDS] = [
        31.25, 62.5, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
    ];
}

impl Default for EqSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            auto_headroom: true,
            preamp_db: 0.0,
            gains_db: [0.0; Self::BANDS],
        }
    }
}

/// Platform audio playback engine.
pub trait AudioPlayer: Send + Sync {
    fn capabilities(&self) -> PlayerCaps;
    fn load(&self, req: LoadRequest);
    fn set_paused(&self, paused: bool);
    fn seek(&self, position_ms: u64);
    fn set_speed(&self, speed: f64);
    fn set_volume(&self, volume: f32);
    fn set_equalizer(&self, eq: Option<EqSettings>);

    /// Change the ReplayGain of the file that plays, in dB. The gain of a file comes with `LoadRequest::replaygain_db`.
    /// The core can call this with the same value more than once: the player shall skip a value that it has already. A player
    /// that cannot change the gain of a file that plays keeps the default, which does nothing. The new gain then applies at the
    /// next load.
    fn set_gain(&self, _gain_db: f64) {}

    /// True when the player can seek to the position now, without a new load. A stream that cannot seek gives false: the core
    /// then loads a stream that starts at the position (a transcoded stream). The default is true.
    fn can_seek_to(&self, _position_ms: u64) -> bool {
        true
    }
}

/// Sink that receives events pushed from the platform audio engine.
pub trait PlayerEvents: Send + Sync {
    fn position(&self, sample: PositionSample);
    fn state(&self, state: EngineState);
    fn track_changed(&self, token: u64);
    fn levels(&self, frame: AnalysisFrame);
}
