// SPDX-License-Identifier: GPL-3.0-or-later
//! Fills the songs of the play queue that have no data of the library.
//!
//! A song of a group has the id, the title, the artist, the album, and the length. It has no artist id, no album id, and no
//! ReplayGain values. The device reads them for itself, from its own library and its own account. The filler asks for them when
//! the queue gets songs, and writes the answers into the entries. The texts and the length of the entry stay as they came.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use flutterplay_api::SubsonicClient;
use flutterplay_queue::PlayQueue;
use flutterplay_types::Song;

use crate::library::LibraryDb;
use crate::queries::fetch_songs;
use crate::types::SongDetails;

/// The song `known` with the texts and the length of `bare`, where `bare` has them.
pub(crate) fn filled(bare: &Song, known: &Song) -> Song {
    let mut result = known.clone();
    // The group gave these values. Every device shows the same ones.
    if !bare.title.is_empty() {
        result.title = bare.title.clone();
    }
    if !bare.artist_name.is_empty() {
        result.artist_name = bare.artist_name.clone();
    }
    if !bare.album_name.is_empty() {
        result.album_name = bare.album_name.clone();
    }
    if bare.duration_ms > 0 {
        result.duration_ms = bare.duration_ms;
    }
    if !bare.cover_art_id.is_empty() {
        result.cover_art_id = bare.cover_art_id.clone();
    }
    result
}

/// The bare song ids of the queue, each once, in the order of the rows.
pub(crate) fn bare_song_ids(queue: &PlayQueue) -> Vec<String> {
    let mut seen = HashSet::new();
    queue
        .entries()
        .iter()
        .filter(|entry| entry.song.is_bare() && seen.insert(entry.song.id.clone()))
        .map(|entry| entry.song.id.clone())
        .collect()
}

/// The result of `QueueFiller::begin`.
#[derive(Default)]
pub(crate) struct Begin {
    /// The ids that the caller looks up now.
    pub(crate) requested: Vec<String>,
    /// The ids that nobody gave before. Their fill ends without a lookup.
    pub(crate) missing: Vec<String>,
}

/// The bookkeeping of the lookups: the ids that wait for an answer, and the ids that nobody could give.
#[derive(Default)]
pub(crate) struct QueueFiller {
    pending: HashSet<String>,
    /// The ids that nobody gave. They are not looked up again until `reset`.
    missing: HashSet<String>,
}

impl QueueFiller {
    /// Forget the missing ids and the pending ids. Call this when the server changes.
    pub(crate) fn reset(&mut self) {
        self.pending.clear();
        self.missing.clear();
    }

    /// Sort the ids for a lookup. An id that needs a lookup becomes pending and goes to `requested`. An id that nobody gave goes to
    /// `missing`. It needs no lookup, but its fill ends now. An id that already waits goes to neither list.
    pub(crate) fn begin(&mut self, ids: Vec<String>) -> Begin {
        let mut begin = Begin::default();
        for id in ids {
            if self.missing.contains(&id) {
                begin.missing.push(id);
            } else if self.pending.insert(id.clone()) {
                begin.requested.push(id);
            }
        }
        begin
    }

    /// The lookup of `requested` has ended. The found songs are not kept: the caller writes them into the queue.
    pub(crate) fn end(&mut self, requested: &[String], details: &SongDetails) {
        for id in requested {
            self.pending.remove(id);
        }
        self.missing.extend(details.missing.iter().cloned());
    }
}

/// Return the songs of the ids in `wanted`. The library cache answers first. The server answers for the ids that the cache lacks.
/// A cache that fails gives no cached song. So the server answers for all ids. An id that nobody gives is missing.
pub(crate) async fn lookup_songs(
    library: Option<Arc<LibraryDb>>,
    subsonic: Arc<SubsonicClient>,
    wanted: Vec<String>,
) -> SongDetails {
    let mut known: HashMap<String, Song> = HashMap::new();
    if let Some(library) = library {
        let request = wanted.clone();
        if let Ok(songs) = library.run(move |store| store.songs_by_ids(&request)).await {
            known = songs
                .into_iter()
                .map(|song| (song.id.clone(), song))
                .collect();
        }
    }
    let asked: Vec<String> = wanted
        .iter()
        .filter(|id| !known.contains_key(*id))
        .cloned()
        .collect();
    for (id, song) in fetch_songs(&subsonic, asked).await {
        if let Some(song) = song {
            known.insert(id, song);
        }
    }
    let mut details = SongDetails::default();
    for id in wanted {
        match known.remove(&id) {
            Some(song) => details.found.push(song),
            None => details.missing.push(id),
        }
    }
    details
}
