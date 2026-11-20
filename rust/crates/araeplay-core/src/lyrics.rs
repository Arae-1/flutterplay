// SPDX-License-Identifier: GPL-3.0-or-later
//! Find the lyrics of a song (`lyricsservice.*` and `lyrics.*` of the C++ code).
//!
//! Order: the Navidrome server. The call getLyricsBySongId is used when the server has the extension "songLyrics", else the older
//! call getLyrics (artist and title). The sources lrclib.net and the offline cache are not ported yet.
//!
//! The cache keeps the results by song id, also "no lyrics". A failure (network error, offline mode) is not cached, so the next
//! request tries again. The cache belongs to one server: it is gone when the server changes. A lookup that ends after a change
//! of the server starts again for the new server.

use std::collections::HashMap;
use std::sync::Arc;

use araeplay_api::SubsonicClient;
use araeplay_lyrics::{parse_lrc, split_plain_lyrics};
use araeplay_types::{LyricCue, LyricLine, StructuredLyrics};

use crate::core::{Core, ServerHandles};
use crate::types::CoreError;

/// What the lookup needs to know about a song.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LyricsRequest {
    pub song_id: String,
    pub artist: String,
    pub title: String,
}

/// The place where the lyrics came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LyricsSource {
    /// Navidrome (getLyricsBySongId or getLyrics).
    Server,
    /// The service lrclib.net. The core does not use it yet.
    Lrclib,
}

/// The lyrics of one song.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lyrics {
    /// True when each line has a start time. The lines are sorted by start. Unsynced lines all have the start 0.
    pub synced: bool,
    pub lines: Vec<LyricLine>,
    pub source: LyricsSource,
}

impl Lyrics {
    /// True when the lyrics are synced and at least one line holds word cues.
    pub fn has_word_timing(&self) -> bool {
        self.synced && self.lines.iter().any(|line| !line.cues.is_empty())
    }
}

/// The answer of a lookup. "Not found" and "failed" differ: a song that has no lyrics is a final answer (the core keeps it), and a
/// failed lookup (network error, offline mode) may work next time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LyricsResult {
    Found(Lyrics),
    /// The sources answered and have no lyrics for the song.
    NotFound,
    /// A source did not answer, or answered with an error.
    Failed,
}

/// The index of the line that is current at a position: the last line that starts at or before the position.
/// `None` when the position is before the first line, or when there are no lines. The lines must be sorted by start.
pub fn current_line_index(lines: &[LyricLine], position_ms: i64) -> Option<usize> {
    lines
        .partition_point(|line| line.start_ms <= position_ms)
        .checked_sub(1)
}

/// A bounded cache of lyrics by song id, in memory. A song that has no lyrics is also an entry ("none"), so the core does not ask
/// again. The least recently used entry goes out first.
pub(crate) struct LyricsCache {
    capacity: usize,
    entries: HashMap<String, Option<Lyrics>>,
    /// From the oldest to the newest.
    order: Vec<String>,
}

impl LyricsCache {
    pub(crate) const DEFAULT_CAPACITY: usize = 50;

    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            entries: HashMap::new(),
            order: Vec::new(),
        }
    }

    /// `Some` when the cache has an entry for the song: the lyrics, or `None` for "none". The entry becomes the newest.
    pub(crate) fn lookup(&mut self, song_id: &str) -> Option<Option<Lyrics>> {
        let found = self.entries.get(song_id)?.clone();
        self.touch(song_id);
        Some(found)
    }

    pub(crate) fn insert(&mut self, song_id: &str, lyrics: Option<Lyrics>) {
        self.entries.insert(song_id.to_owned(), lyrics);
        self.touch(song_id);
        while self.entries.len() > self.capacity {
            let oldest = self.order.remove(0);
            self.entries.remove(&oldest);
        }
    }

    fn touch(&mut self, song_id: &str) {
        self.order.retain(|id| id != song_id);
        self.order.push(song_id.to_owned());
    }
}

fn structured_score(set: &StructuredLyrics) -> i32 {
    let is_main = set.kind.is_empty() || set.kind == "main";
    let has_cues = set.lines.iter().any(|line| !line.cues.is_empty());
    if set.synced {
        if is_main {
            return if has_cues { 4 } else { 3 };
        }
        return 2;
    }
    i32::from(is_main)
}

/// The best set of the structured lyrics: synced main with word cues, synced main, other synced non-translation, then unsynced.
fn choose_structured(sets: &[StructuredLyrics]) -> Option<Lyrics> {
    let mut best: Option<(&StructuredLyrics, i32)> = None;
    for set in sets {
        if set.lines.is_empty() || set.kind == "translation" {
            continue;
        }
        let score = structured_score(set);
        if best.is_none_or(|(_, best_score)| score > best_score) {
            best = Some((set, score));
        }
    }
    best.map(|(set, _)| Lyrics {
        synced: set.synced,
        lines: set.lines.clone(),
        source: LyricsSource::Server,
    })
}

fn line_of(line: araeplay_lyrics::LyricLine) -> LyricLine {
    LyricLine {
        start_ms: line.start_ms,
        text: line.text,
        cues: line
            .cues
            .into_iter()
            .map(|cue| LyricCue {
                start_ms: cue.start_ms,
                end_ms: cue.end_ms,
                text: cue.text,
            })
            .collect(),
    }
}

/// The text of the old call getLyrics. A server can give LRC text there.
fn from_text(text: &str) -> Option<Lyrics> {
    let mut lines: Vec<LyricLine> = parse_lrc(text).into_iter().map(line_of).collect();
    let synced = !lines.is_empty();
    if !synced {
        lines = split_plain_lyrics(text).into_iter().map(line_of).collect();
    }
    (!lines.is_empty()).then_some(Lyrics {
        synced,
        lines,
        source: LyricsSource::Server,
    })
}

/// What the lyrics lookup keeps for one server.
pub(crate) struct LyricsState {
    cache: std::sync::Mutex<LyricsCache>,
    /// One read of the extensions at a time.
    extensions: tokio::sync::Mutex<()>,
}

impl LyricsState {
    pub(crate) fn new() -> Self {
        Self {
            cache: std::sync::Mutex::new(LyricsCache::new(LyricsCache::DEFAULT_CAPACITY)),
            extensions: tokio::sync::Mutex::new(()),
        }
    }

    fn cache(&self) -> std::sync::MutexGuard<'_, LyricsCache> {
        self.cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Ask the server. `None` means "failed".
async fn ask_server(server: &ServerHandles, request: &LyricsRequest) -> Option<Option<Lyrics>> {
    if server.offline.as_ref().is_none_or(|mode| mode.is_offline()) {
        return None;
    }
    let client: &Arc<SubsonicClient> = &server.subsonic;
    // The extensions are read once for the client. A read that fails leaves the flag unset. The lookup then goes on with the plain
    // capabilities and probably fails with the same network error.
    {
        let _reading = server.lyrics.extensions.lock().await;
        if !client.capabilities_detected() {
            client.detect_capabilities().await;
        }
    }
    if client.capabilities().song_lyrics {
        let sets = client.get_lyrics_by_song_id(&request.song_id).await.ok()?;
        Some(choose_structured(&sets))
    } else {
        let text = client
            .get_lyrics(&request.artist, &request.title)
            .await
            .ok()?;
        Some(from_text(&text))
    }
}

impl Core {
    /// Find the lyrics of a song. The answer comes from the cache when the core has it.
    ///
    /// # Errors
    /// Returns an error only when the task of the query ends without an answer.
    pub async fn lyrics(&self, request: LyricsRequest) -> Result<LyricsResult, CoreError> {
        let core = self.clone();
        self.on_runtime(async move { Ok(core.find_lyrics(&request).await) })
            .await
    }

    async fn find_lyrics(&self, request: &LyricsRequest) -> LyricsResult {
        loop {
            let Some(server) = self.current_server() else {
                return LyricsResult::Failed;
            };
            let cached = server.lyrics.cache().lookup(&request.song_id);
            let answer = match cached {
                Some(answer) => Some(answer),
                None => ask_server(&server, request).await,
            };
            // The server changed during the lookup: the answer means nothing to the new server. Start again.
            if !self
                .current_server()
                .is_some_and(|current| Arc::ptr_eq(&current, &server))
            {
                continue;
            }
            return match answer {
                None => LyricsResult::Failed,
                Some(lyrics) => {
                    server
                        .lyrics
                        .cache()
                        .insert(&request.song_id, lyrics.clone());
                    lyrics.map_or(LyricsResult::NotFound, LyricsResult::Found)
                }
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lyrics(text: &str) -> Lyrics {
        Lyrics {
            synced: false,
            lines: vec![LyricLine {
                start_ms: 0,
                text: text.to_owned(),
                cues: Vec::new(),
            }],
            source: LyricsSource::Server,
        }
    }

    fn line(start_ms: i64) -> LyricLine {
        LyricLine {
            start_ms,
            ..LyricLine::default()
        }
    }

    #[test]
    fn the_current_line_is_the_last_line_that_started() {
        let lines = [line(1000), line(2000), line(2000), line(5000)];
        assert_eq!(current_line_index(&lines, 0), None);
        assert_eq!(current_line_index(&lines, 999), None);
        assert_eq!(current_line_index(&lines, 1000), Some(0));
        assert_eq!(current_line_index(&lines, 2000), Some(2));
        assert_eq!(current_line_index(&lines, 9999), Some(3));
        assert_eq!(current_line_index(&[], 100), None);
    }

    #[test]
    fn the_cache_keeps_none_and_drops_the_oldest_entry() {
        let mut cache = LyricsCache::new(2);
        assert_eq!(cache.lookup("a"), None);
        cache.insert("a", Some(lyrics("a")));
        cache.insert("b", None);
        // A lookup makes "a" the newest entry, so "b" goes out first.
        assert_eq!(cache.lookup("a"), Some(Some(lyrics("a"))));
        cache.insert("c", Some(lyrics("c")));
        assert_eq!(cache.lookup("b"), None);
        assert_eq!(cache.lookup("a"), Some(Some(lyrics("a"))));
        cache.insert("d", None);
        assert_eq!(cache.lookup("d"), Some(None));
    }

    fn set(synced: bool, kind: &str, cues: bool) -> StructuredLyrics {
        StructuredLyrics {
            synced,
            kind: kind.to_owned(),
            lines: vec![LyricLine {
                start_ms: 0,
                text: format!("{synced} {kind} {cues}"),
                cues: if cues {
                    vec![LyricCue::default()]
                } else {
                    Vec::new()
                },
            }],
            ..StructuredLyrics::default()
        }
    }

    #[test]
    fn the_best_structured_set_wins_and_a_translation_never() {
        let sets = [
            set(false, "main", false),
            set(true, "translation", false),
            set(true, "main", false),
            set(true, "main", true),
            set(true, "", false),
        ];
        let best = choose_structured(&sets).expect("lyrics");
        assert!(best.synced && best.has_word_timing());
        let only_translation = [set(true, "translation", false)];
        assert_eq!(choose_structured(&only_translation), None);
        let empty = StructuredLyrics {
            synced: true,
            ..StructuredLyrics::default()
        };
        assert_eq!(choose_structured(&[empty]), None);
        assert_eq!(choose_structured(&[]), None);
    }

    #[test]
    fn a_text_is_synced_when_it_holds_lrc_lines_else_plain() {
        let synced = from_text("[00:01.00]one\n[00:02.50]two").expect("lyrics");
        assert!(synced.synced);
        assert_eq!(synced.lines.len(), 2);
        assert_eq!(
            (synced.lines[1].start_ms, synced.lines[1].text.as_str()),
            (2500, "two")
        );
        let plain = from_text("one\ntwo").expect("lyrics");
        assert!(!plain.synced);
        assert_eq!(plain.lines.len(), 2);
        assert_eq!(from_text(""), None);
    }
}
