// SPDX-License-Identifier: GPL-3.0-or-later
//! Audio stream metadata (`streaminfo.h` of the C++ code).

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
