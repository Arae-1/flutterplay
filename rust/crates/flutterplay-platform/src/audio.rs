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
    /// The key of the audio cache for this stream. See `LoadRequest::cache_key`.
    pub cache_key: String,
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
    /// The key under which a player that has an audio cache stores the bytes of this stream.
    /// The address of a stream holds a new login salt on each request, so it cannot be the key.
    /// The key is empty when the player shall not cache the stream: a local file, a stream that
    /// starts at an offset, a radio station, or a stream of a group.
    pub cache_key: String,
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

/// Band levels, peak bounds, and stereo RMS levels measured from one block of audio.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnalysisFrame {
    pub band_db: [f32; Self::BANDS],
    pub minimum: f32,
    pub maximum: f32,
    pub left_db: f32,
    pub right_db: f32,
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
            left_db: Self::SILENCE_DB,
            right_db: Self::SILENCE_DB,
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

/// What the player knows about the audio stream that plays now.
///
/// A value of `0` or an empty string means "not known".
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StreamInfo {
    /// Short name of the audio codec, for example `"opus"`, `"flac"`, or `"mp3"`.
    pub codec: String,
    /// Bit rate of the audio packets in bits per second.
    pub bit_rate: i32,
    /// Sample rate in hertz.
    pub sample_rate: i32,
    /// Number of audio channels.
    pub channels: i32,
}

impl StreamInfo {
    /// Return `true` when all fields have their unknown default value.
    pub fn is_empty(&self) -> bool {
        self.codec.is_empty() && self.bit_rate == 0 && self.sample_rate == 0 && self.channels == 0
    }

    /// Return the bit rate in kilobits per second, rounded.
    ///
    /// Return `0` when the bit rate is not known.
    pub fn bit_rate_kbps(&self) -> i32 {
        (self.bit_rate + 500) / 1000
    }
}

/// An available audio output device.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AudioDeviceInfo {
    pub name: String,
    pub description: String,
}

/// Current audio output device and mode settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioOutputSettings {
    pub device: String,
    pub exclusive: bool,
    pub gapless: bool,
}

impl Default for AudioOutputSettings {
    fn default() -> Self {
        Self {
            device: String::new(),
            exclusive: false,
            gapless: true,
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

    /// Switch the pitch correction on or off. On: the pitch stays the same when the speed changes. Off: the pitch follows the
    /// speed. The default does nothing.
    fn set_pitch_correction(&self, _enabled: bool) {}

    /// Stop the playback and drop the file and the next file. The player then reports `EngineState::Idle`. The default loads an
    /// empty address, which stops a player that follows the rule of `load`.
    fn stop(&self) {
        self.load(LoadRequest {
            start_paused: true,
            ..LoadRequest::default()
        });
    }

    /// Set the file that plays without a gap after the file that plays now, or remove it with `None`. The call replaces an
    /// earlier next file. A load with `LoadRequest::next` sets the next file as well. The player reports the start of the
    /// next file with `PlayerEvents::track_changed`. A player that cannot play without a gap keeps the default, which does
    /// nothing.
    fn set_next(&self, _next: Option<NextTrack>) {}

    /// Add the measurement filter of the analysis to the filter chain, or take it out. The levels come with
    /// `PlayerEvents::levels` after `request_analysis`. The default does nothing.
    fn set_analysis_enabled(&self, _enabled: bool) {}

    /// Ask for the newest levels. A request while the last request has no answer is ignored. The default does nothing.
    fn request_analysis(&self) {}

    /// True when the player can seek to the position now, without a new load. A stream that cannot seek gives false: the core
    /// then loads a stream that starts at the position (a transcoded stream). The default is true.
    fn can_seek_to(&self, _position_ms: u64) -> bool {
        true
    }

    /// Return the audio output devices known to the engine.
    fn list_audio_devices(&self) -> Vec<AudioDeviceInfo> {
        Vec::new()
    }

    /// Return the active audio output device and mode settings.
    fn audio_output_settings(&self) -> AudioOutputSettings {
        AudioOutputSettings::default()
    }

    /// Select an audio output device by engine-specific name (empty selects the default device).
    fn set_audio_device(&self, _device: &str) {}

    /// Enable or disable exclusive audio output mode.
    fn set_audio_exclusive(&self, _enabled: bool) {}

    /// Enable or disable gapless audio playback.
    fn set_gapless_audio(&self, _enabled: bool) {}
}

/// Sink that receives events pushed from the platform audio engine.
pub trait PlayerEvents: Send + Sync {
    fn position(&self, sample: PositionSample);
    fn state(&self, state: EngineState);
    fn track_changed(&self, token: u64);
    fn levels(&self, frame: AnalysisFrame);

    /// The duration of the file that plays changed. `None` means that the duration is not known. The default does nothing.
    fn duration(&self, _duration_ms: Option<i64>) {}

    /// A value of the stream information changed. The default does nothing.
    fn stream_info(&self, _info: StreamInfo) {}
}
