// SPDX-License-Identifier: GPL-3.0-or-later
//! Playback state, equalizer, ReplayGain, audio analysis, visualiser helpers, and scrobble tracking.
//! The crate also has the sleep timer and the playback controller.
//!
//! The crate is pure Rust. It has no Qt, KDE, or C dependency.

pub mod audio_analysis;
pub mod bar_levels;
pub mod equalizer;
pub mod error;
pub mod log_redaction;
pub mod play_tracker;
pub mod playback_controller;
pub mod playback_state;
pub mod replaygain;
pub mod scrobble_rule;
pub mod sleep_timer;
pub mod stream_info;
pub mod waveform_history;

pub use audio_analysis::{
    AnalysisFrame, AnalysisFrameExt, AnalysisMetadata, analysis_filter_label, analysis_filter_spec,
    analysis_property, band_frequency, parse_analysis,
};
pub use bar_levels::{
    BarLevels, BarLevelsConfig, Symmetry, apply_symmetry, demo_frame, resample_bands,
};
pub use equalizer::{
    EqSettings, EqualizerPreset, EqualizerSettings, EqualizerSettingsExt, VALUES,
    built_in_equalizer_presets,
};
pub use error::PlaybackError;
pub use log_redaction::redact_url_queries;
pub use play_tracker::{
    CHECK_INTERVAL_MS, PlayTracker, PlayTrackerEvent, SystemTrackerClock, TrackerClock,
};
pub use playback_controller::{
    AudioPlayerDeck, CacheKeyProvider, ControllerEvent, ControllerTimerCommand, DeckId, DeckPlayer,
    EndReason, EngineEvent, LocalFileProvider, MonotonicClock, PlaybackController, SeekUrlProvider,
    StreamUrlProvider, TransportDelegate,
};
pub use playback_state::{PlaybackState, derive_playback_state};
pub use replaygain::{ReplayGainMode, ReplayGainSettings};
pub use scrobble_rule::{
    MAXIMUM_SCROBBLE_THRESHOLD_MS, MINIMUM_SCROBBLE_DURATION_MS, is_scrobble_due,
};
pub use sleep_timer::{SleepTimer, SleepTimerMode, SleepTimerOutput, SleepTimerStatus};
pub use stream_info::StreamInfo;
pub use waveform_history::{WaveformColumn, WaveformHistory};
