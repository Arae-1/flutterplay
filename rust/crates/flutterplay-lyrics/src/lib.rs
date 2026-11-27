// SPDX-License-Identifier: GPL-3.0-or-later
//! The cxx bridge of the LRC parser for C++. The parser is in the crate `flutterplay_lrc`.
//! A shared struct of a bridge must be defined in the bridge, so the types here convert to and from the types of the parser.

// Links the crate that gives all cxx bridges the same build of cxx. See its Cargo.toml.
use flutterplay_cxx_unify as _;

#[cxx::bridge(namespace = "flutterplay::lyrics")]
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

impl From<flutterplay_lrc::LyricCue> for LyricCue {
    fn from(cue: flutterplay_lrc::LyricCue) -> Self {
        Self {
            start_ms: cue.start_ms,
            end_ms: cue.end_ms,
            text: cue.text,
        }
    }
}

impl From<flutterplay_lrc::LyricLine> for LyricLine {
    fn from(line: flutterplay_lrc::LyricLine) -> Self {
        Self {
            start_ms: line.start_ms,
            text: line.text,
            cues: line.cues.into_iter().map(Into::into).collect(),
        }
    }
}

fn parse_lrc(text: &str) -> Vec<LyricLine> {
    flutterplay_lrc::parse_lrc(text)
        .into_iter()
        .map(Into::into)
        .collect()
}

fn split_plain_lyrics(text: &str) -> Vec<LyricLine> {
    flutterplay_lrc::split_plain_lyrics(text)
        .into_iter()
        .map(Into::into)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bridge_gives_the_lines_and_the_cues_of_the_parser() {
        let lines = parse_lrc("[00:01.00]<00:01.00>one <00:01.50>two");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].start_ms, 1000);
        assert_eq!(lines[0].cues.len(), 2);
        assert_eq!(lines[0].cues[1].start_ms, 1500);
        assert_eq!(split_plain_lyrics("a\nb").len(), 2);
    }
}
