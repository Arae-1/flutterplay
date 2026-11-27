// SPDX-License-Identifier: GPL-3.0-or-later
//! The queue that "play similar" makes from the answer of the server.

use std::collections::HashSet;

use flutterplay_types::Song;

/// The number of similar songs that the request asks the server for.
pub(crate) const SIMILAR_SONG_COUNT: i32 = 50;

/// The songs of the new queue. The seed comes first, then the answer of the server. A song id is in the queue once.
/// Return `None` when the answer has no song that is not the seed. The queue then stays as it is.
pub(crate) fn similar_queue(seed: Option<Box<Song>>, answer: Vec<Song>) -> Option<Vec<Song>> {
    let mut ids = HashSet::new();
    let mut songs = Vec::new();
    if let Some(seed) = seed {
        ids.insert(seed.id.clone());
        songs.push(*seed);
    }
    let seed_count = songs.len();
    for song in answer {
        if ids.insert(song.id.clone()) {
            songs.push(song);
        }
    }
    (songs.len() > seed_count).then_some(songs)
}
