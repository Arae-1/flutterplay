// SPDX-License-Identifier: GPL-3.0-or-later
//! Parser for synchronised lyrics in LRC format, with word cues (enhanced LRC).
//!
//! The input is UTF-8 text. The output is plain data: `Vec`, `String`, and `i64` milliseconds.
//! The lines and the cues are the types of `flutterplay_types`. The cxx bridge for C++ is the crate `flutterplay_lyrics`.

mod lrc;
mod plain;

pub use flutterplay_types::{LyricCue, LyricLine};
pub use lrc::{LrcDocument, LrcTag, parse_lrc, parse_lrc_document};
pub use plain::split_plain_lyrics;
