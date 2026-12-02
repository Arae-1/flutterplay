// SPDX-License-Identifier: GPL-3.0-or-later
//! Find the lyrics of a song. It matches `lyricsservice.*` and `lyrics.*` of the C++ code.
//!
//! The order of the sources is:
//! (0) The local source. That is the offline cache.
//! (1) The Navidrome server. The core calls getLyricsBySongId when the server has the extension "songLyrics".
//!     Otherwise, the core calls the older getLyrics (artist and title).
//! (2) lrclib.net. The core asks lrclib.net only when the server has no lyrics and the setting `Command::SetLookupOnLrclib` is on.
//!     When the server fails (network or API error), the core does not ask lrclib.net.
//!     In offline mode, the core asks no server and does not ask lrclib.net.
//!
//! The cache keeps the results by song id. It also keeps "no lyrics". A failure (network error, offline mode) does not go into the cache.
//! So the next request tries again.
//! The cache belongs to one server. The core clears it when the server changes, and when the setting changes.
//! A lookup that ends after such a change starts again.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Weak;
use std::sync::atomic::{AtomicU64, Ordering};

use flutterplay_api::SubsonicClient;
use flutterplay_lrc::{parse_lrc, split_plain_lyrics};
use flutterplay_offline::{BoxFuture, LyricsFetchOutcome, LyricsFetcher};
use flutterplay_types::{LyricLine, StructuredLyrics};

use crate::core::{Core, ServerHandles, Shared};
use crate::lrclib::{LrclibAnswer, LrclibQuery};
use crate::types::CoreError;

/// What the lookup needs to know about a song.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LyricsRequest {
    pub song_id: String,
    pub artist: String,
    pub title: String,
    /// The album name. It can be empty. Only lrclib.net uses it.
    pub album: String,
    /// The length of the song in milliseconds. 0 means that it is not known. Only lrclib.net uses it.
    pub duration_ms: i64,
}

/// The place where the lyrics came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LyricsSource {
    /// Navidrome (getLyricsBySongId or getLyrics).
    Server,
    /// The service lrclib.net.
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

/// The answer of a lookup. "Not found" and "failed" differ.
/// A song that has no lyrics gets a final answer. The core keeps it.
/// A failed lookup (network error, offline mode) can work next time.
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

/// A bounded cache of lyrics by song id, in memory.
/// A song that has no lyrics is also an entry ("none"). So the core does not ask again.
/// The least recently used entry is removed first.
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

/// The text of the old call getLyrics. A server can give LRC text there.
fn from_text(text: &str) -> Option<Lyrics> {
    let mut lines: Vec<LyricLine> = parse_lrc(text);
    let synced = !lines.is_empty();
    if !synced {
        lines = split_plain_lyrics(text);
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
    /// Changes when the cache is cleared. A lookup that started in an older generation starts again.
    generation: AtomicU64,
    /// One read of the extensions at a time.
    extensions: tokio::sync::Mutex<()>,
}

impl LyricsState {
    pub(crate) fn new() -> Self {
        Self {
            cache: std::sync::Mutex::new(LyricsCache::new(LyricsCache::DEFAULT_CAPACITY)),
            generation: AtomicU64::new(0),
            extensions: tokio::sync::Mutex::new(()),
        }
    }

    fn cache(&self) -> std::sync::MutexGuard<'_, LyricsCache> {
        self.cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Forget all entries. The "none" entries are no longer true when lrclib.net can answer.
    pub(crate) fn clear(&self) {
        let mut cache = self.cache();
        *cache = LyricsCache::new(LyricsCache::DEFAULT_CAPACITY);
        self.generation.fetch_add(1, Ordering::SeqCst);
    }

    fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }
}

/// Ask the server. `None` means "failed".
async fn ask_server(server: &ServerHandles, request: &LyricsRequest) -> Option<Option<Lyrics>> {
    if server.offline.as_ref().is_none_or(|mode| mode.is_offline()) {
        return None;
    }
    let client: &Arc<SubsonicClient> = &server.subsonic;
    // The extensions are read once for each client. A read that fails leaves the flag unset.
    // The lookup then goes on with the plain capabilities. It probably fails with the same network error.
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

/// The lyrics that the offline cache holds for a song. `None` means the cache has no record of the song.
async fn ask_local_source(server: &ServerHandles, song_id: &str) -> Option<Option<Lyrics>> {
    match server.downloads.as_ref()?.look_up_lyrics(song_id).await? {
        LyricsFetchOutcome::Found { lyrics, source } => Some(Some(Lyrics {
            synced: lyrics.synced,
            lines: lyrics.lines,
            source: if source == "lrclib" {
                LyricsSource::Lrclib
            } else {
                LyricsSource::Server
            },
        })),
        LyricsFetchOutcome::NotFound => Some(None),
        // The local source gives no failure. The server is the next source.
        LyricsFetchOutcome::Failed => None,
    }
}

/// Ask lrclib.net. `None` means "failed".
async fn ask_lrclib(server: &ServerHandles, request: &LyricsRequest) -> Option<Option<Lyrics>> {
    let client = server.lrclib.as_ref()?;
    let query = LrclibQuery {
        artist: &request.artist,
        title: &request.title,
        album: &request.album,
        duration_ms: request.duration_ms,
    };
    match client.get(&query).await {
        LrclibAnswer::Found(lyrics) => Some(Some(lyrics)),
        LrclibAnswer::NotFound => Some(None),
        LrclibAnswer::Failed => None,
    }
}

/// The sources, in order. `None` means "failed".
async fn ask_sources(
    shared: &Shared,
    server: &ServerHandles,
    request: &LyricsRequest,
) -> Option<Option<Lyrics>> {
    if let Some(local) = ask_local_source(server, &request.song_id).await {
        return Some(local);
    }
    let answer = ask_server(server, request).await?;
    // The setting is read when the server has answered.
    if answer.is_none() && shared.lookup_on_lrclib() && !shared.private_mode() {
        return ask_lrclib(server, request).await;
    }
    Some(answer)
}

/// Find the lyrics of a song for the server that is set up. The answer comes from the cache when the core has it.
pub(crate) async fn find_lyrics(shared: &Shared, request: &LyricsRequest) -> LyricsResult {
    loop {
        let Some(server) = shared.get() else {
            return LyricsResult::Failed;
        };
        let generation = server.lyrics.generation();
        let cached = server.lyrics.cache().lookup(&request.song_id);
        let answer = match cached {
            Some(answer) => Some(answer),
            None => ask_sources(shared, &server, request).await,
        };
        // The server or the setting changed during the lookup: the answer means nothing now. Start again.
        let current = shared
            .get()
            .is_some_and(|current| Arc::ptr_eq(&current, &server));
        if !current || server.lyrics.generation() != generation {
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

impl Core {
    /// Find the lyrics of a song. The answer comes from the cache when the core has it.
    ///
    /// # Errors
    /// Return an error only when the task of the query ends without an answer.
    pub async fn lyrics(&self, request: LyricsRequest) -> Result<LyricsResult, CoreError> {
        let shared = self.shared_handle();
        self.on_runtime(async move { Ok(find_lyrics(&shared, &request).await) })
            .await
    }
}

/// Give the lyrics lookup of the core to the downloader of the offline files. The downloader stores the lyrics with the songs.
/// The struct holds a weak reference. The downloader lives as long as the core.
pub(crate) struct OfflineLyricsFetcher {
    shared: Weak<Shared>,
}

impl OfflineLyricsFetcher {
    pub(crate) fn new(shared: Weak<Shared>) -> Self {
        Self { shared }
    }
}

impl LyricsFetcher for OfflineLyricsFetcher {
    fn fetch(&self, request: flutterplay_offline::LyricsRequest) -> BoxFuture<LyricsFetchOutcome> {
        let shared = self.shared.clone();
        Box::pin(async move {
            let Some(shared) = shared.upgrade() else {
                return LyricsFetchOutcome::Failed;
            };
            let request = LyricsRequest {
                song_id: request.song_id,
                artist: request.artist,
                title: request.title,
                album: request.album,
                duration_ms: request.duration_ms,
            };
            match find_lyrics(&shared, &request).await {
                LyricsResult::Found(lyrics) => LyricsFetchOutcome::Found {
                    source: match lyrics.source {
                        LyricsSource::Lrclib => "lrclib",
                        LyricsSource::Server => "server",
                    }
                    .to_owned(),
                    lyrics: StructuredLyrics {
                        synced: lyrics.synced,
                        lines: lyrics.lines,
                        ..StructuredLyrics::default()
                    },
                },
                LyricsResult::NotFound => LyricsFetchOutcome::NotFound,
                LyricsResult::Failed => LyricsFetchOutcome::Failed,
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flutterplay_types::LyricCue;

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
