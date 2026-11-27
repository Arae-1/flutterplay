// SPDX-License-Identifier: GPL-3.0-or-later
//! The lyrics of a song for the Android UI. The core finds, parses, and keeps the lyrics (`flutterplay_core::lyrics`).
//! This module only shapes the answer for Kotlin. The word cues of a line stay in the core: the screen shows whole lines.

use flutterplay_core::{Lyrics, LyricsRequest, LyricsResult};

use crate::library::SongRow;

/// One line of lyrics. A line of unsynced lyrics has the start 0.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LyricLineView {
    pub start_ms: i64,
    pub text: String,
}

/// The answer of a lyrics lookup. "Not found" and "failed" differ: a failed lookup can work at the next try.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum LyricsView {
    /// `synced` is true when each line has a start time and the lines are sorted by it.
    Found {
        synced: bool,
        lines: Vec<LyricLineView>,
    },
    /// The sources answered and have no lyrics for the song.
    NotFound,
    /// A source did not answer, or the app is offline and the device holds no lyrics of the song.
    Failed,
}

impl From<Lyrics> for LyricsView {
    fn from(lyrics: Lyrics) -> Self {
        Self::Found {
            synced: lyrics.synced,
            lines: lyrics
                .lines
                .into_iter()
                .map(|line| LyricLineView {
                    start_ms: line.start_ms,
                    text: line.text,
                })
                .collect(),
        }
    }
}

impl From<LyricsResult> for LyricsView {
    fn from(result: LyricsResult) -> Self {
        match result {
            LyricsResult::Found(lyrics) => lyrics.into(),
            LyricsResult::NotFound => Self::NotFound,
            LyricsResult::Failed => Self::Failed,
        }
    }
}

/// What the lookup needs to know about a song.
pub(crate) fn request_of(song: &SongRow) -> LyricsRequest {
    LyricsRequest {
        song_id: song.id.clone(),
        artist: song.artist_name.clone(),
        title: song.title.clone(),
        album: song.album_name.clone(),
        duration_ms: song.duration_ms,
    }
}

#[cfg(test)]
mod tests {
    use flutterplay_core::LyricsSource;
    use flutterplay_types::{LyricCue, LyricLine};

    use super::*;

    fn found(synced: bool) -> LyricsResult {
        LyricsResult::Found(Lyrics {
            synced,
            lines: vec![LyricLine {
                start_ms: 1500,
                text: "First".to_owned(),
                cues: vec![LyricCue {
                    start_ms: 1500,
                    end_ms: 1900,
                    text: "First".to_owned(),
                }],
            }],
            source: LyricsSource::Server,
        })
    }

    #[test]
    fn found_lyrics_keep_the_lines_and_drop_the_cues() {
        let LyricsView::Found { synced, lines } = LyricsView::from(found(true)) else {
            panic!("the lyrics are found");
        };
        assert!(synced);
        assert_eq!(
            lines,
            vec![LyricLineView {
                start_ms: 1500,
                text: "First".to_owned()
            }]
        );
    }

    #[test]
    fn unsynced_lyrics_are_marked_as_unsynced() {
        assert!(matches!(
            LyricsView::from(found(false)),
            LyricsView::Found { synced: false, .. }
        ));
    }

    #[test]
    fn not_found_and_failed_stay_apart() {
        assert_eq!(
            LyricsView::from(LyricsResult::NotFound),
            LyricsView::NotFound
        );
        assert_eq!(LyricsView::from(LyricsResult::Failed), LyricsView::Failed);
    }
}
