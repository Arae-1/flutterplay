// SPDX-License-Identifier: GPL-3.0-or-later
//! Error types for playback components.

use thiserror::Error;

/// Error values that playback components return.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PlaybackError {
    /// No song has a stream address or a local file path.
    #[error("There is no song that can play.")]
    NoPlayableStream,

    /// The audio engine failed to play the song without a detailed message.
    #[error("The song cannot play.")]
    SongCannotPlay,

    /// The audio engine reported an error message.
    #[error("{0}")]
    Engine(String),

    /// A caller gave an equalizer band index outside the ten bands.
    #[error("The equalizer band index {0} is out of range.")]
    InvalidBandIndex(usize),

    /// The audio analysis metadata is missing a required field or has an invalid number.
    #[error("The audio analysis metadata is invalid: {0}")]
    InvalidAnalysisMetadata(String),
}
