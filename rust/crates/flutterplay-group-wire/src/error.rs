// SPDX-License-Identifier: GPL-3.0-or-later
//! The error of a decoder. The text of `Display` is the text that the C++ code writes to the log.

use std::fmt;

/// The first field that was wrong. The texts are the texts of the C++ reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// A text is longer than the limit of its field.
    TextTooLong,
    /// A flag byte is neither 0 nor 1.
    BadFlag,
    /// The name of the group has characters that the sanitizer removes.
    GroupName,
    /// The length of a song is outside the limits.
    SongLength,
    /// A list is longer than the limit.
    ListTooLong,
    /// A value is outside the range of its kind.
    EnumRange,
}

impl Reason {
    fn text(self) -> &'static str {
        match self {
            Self::TextTooLong => "a text is longer than the limit",
            Self::BadFlag => "a flag is neither 0 nor 1",
            Self::GroupName => "the name of the group has characters that are not allowed",
            Self::SongLength => "the length of a song is outside the limits",
            Self::ListTooLong => "a list is longer than the limit",
            Self::EnumRange => "a value is outside the range of its kind",
        }
    }
}

/// Why a payload cannot be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// A field is wrong. `position` is the byte position of the stream when the check failed.
    Field {
        reason: Reason,
        position: usize,
        size: usize,
    },
    /// The data ends in the middle of a field, or a text has an odd byte count.
    Truncated { size: usize },
    /// All fields were read, and bytes are left.
    TrailingBytes { count: usize },
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Field {
                reason,
                position,
                size,
            } => write!(f, "{} (at byte {position} of {size})", reason.text()),
            Self::Truncated { size } => write!(f, "the data ends too early ({size} bytes)"),
            Self::TrailingBytes { count } => {
                write!(f, "{count} bytes are left after the last field")
            }
        }
    }
}

impl std::error::Error for DecodeError {}
