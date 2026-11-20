// SPDX-License-Identifier: GPL-3.0-or-later
//! Parser for synchronised lyrics in LRC format, with word cues (enhanced LRC).
//!
//! The input is UTF-8 text. The output is plain data: `Vec`, `String`, and `i64` milliseconds.
//! The module `ffi` is the cxx bridge for C++. The types of the bridge are the types of the crate.

mod lrc;
mod plain;

pub use lrc::{LrcDocument, LrcTag, parse_lrc, parse_lrc_document};
pub use plain::split_plain_lyrics;

#[cxx::bridge(namespace = "araeplay::lyrics")]
pub mod ffi {
    /// One word cue in a line of lyrics. Start and end are in milliseconds from the start of the song.
    /// An end of 0 means that the end is not known.
    #[derive(Debug, Clone, PartialEq, Eq, Default)]
    pub struct LyricCue {
        pub start_ms: i64,
        pub end_ms: i64,
        pub text: String,
    }

    /// One line of lyrics. The start is in milliseconds from the start of the song.
    /// A line of unsynced lyrics has the start 0.
    #[derive(Debug, Clone, PartialEq, Eq, Default)]
    pub struct LyricLine {
        pub start_ms: i64,
        pub text: String,
        pub cues: Vec<LyricCue>,
    }

    extern "Rust" {
        fn parse_lrc(text: &str) -> Vec<LyricLine>;
        fn split_plain_lyrics(text: &str) -> Vec<LyricLine>;
    }
}

pub use ffi::{LyricCue, LyricLine};
