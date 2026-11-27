// SPDX-License-Identifier: GPL-3.0-or-later
//! Shuffle order functions (`shuffle.*` of the C++ code).

use std::collections::HashMap;

use flutterplay_types::Song;
use rand::Rng;

use crate::playbackmodes::ShuffleStyle;

/// Compute the weight of a song for the weighted shuffle. It is always more than zero.
///
/// A rating from 1 to 5 and a star raise the weight.
/// Each play lowers the weight with a logarithm,
/// so that a song with a long history does not vanish.
pub fn shuffle_weight(song: &Song) -> f64 {
    let liked =
        1.0 + f64::from(song.rating.clamp(0, 5)) + if song.is_starred() { 1.0 } else { 0.0 };
    let history = 1.0 + (1.0 + song.play_count.max(0) as f64).log2();
    liked / history
}

/// Put the songs in a random order.
///
/// The result holds each index of `songs` once. The first index of the result is the first song to play.
/// The style selects how the order is random.
/// For [`ShuffleStyle::ByAlbum`], the songs of an album play in the order of disc and track.
/// Songs without an album id each form an album of their own.
pub fn shuffled_order<R: Rng + ?Sized>(
    songs: &[Song],
    style: ShuffleStyle,
    rng: &mut R,
) -> Vec<usize> {
    match style {
        ShuffleStyle::ByAlbum => album_order(songs, rng),
        ShuffleStyle::Weighted => weighted_order(songs, rng),
        ShuffleStyle::Random => random_order(songs.len(), rng),
    }
}

fn random_order<R: Rng + ?Sized>(count: usize, rng: &mut R) -> Vec<usize> {
    let mut order: Vec<usize> = (0..count).collect();
    // Fisher-Yates shuffle.
    for i in (1..count).rev() {
        let j = rng.random_range(0..=i);
        order.swap(i, j);
    }
    order
}

fn album_order<R: Rng + ?Sized>(songs: &[Song], rng: &mut R) -> Vec<usize> {
    // Group albums in the order of their first song. An empty album id gives each song its own group.
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut group_of_album: HashMap<&str, usize> = HashMap::new();
    for (i, song) in songs.iter().enumerate() {
        if song.album_id.is_empty() {
            groups.push(vec![i]);
        } else if let Some(&group_idx) = group_of_album.get(song.album_id.as_str()) {
            groups[group_idx].push(i);
        } else {
            let group_idx = groups.len();
            group_of_album.insert(song.album_id.as_str(), group_idx);
            groups.push(vec![i]);
        }
    }

    let mut order = Vec::with_capacity(songs.len());
    for group_idx in random_order(groups.len(), rng) {
        let members = &mut groups[group_idx];
        members.sort_by_key(|&idx| (songs[idx].disc_number, songs[idx].track_number));
        order.extend_from_slice(members);
    }
    order
}

fn weighted_order<R: Rng + ?Sized>(songs: &[Song], rng: &mut R) -> Vec<usize> {
    // Weighted sampling without replacement (Efraimidis and Spirakis). The key ln(u) / weight
    // with u in (0, 1] sorts the songs. Each song comes first in proportion to its weight.
    let mut keys: Vec<(f64, usize)> = Vec::with_capacity(songs.len());
    for (i, song) in songs.iter().enumerate() {
        let u = 1.0 - rng.random::<f64>();
        keys.push((u.ln() / shuffle_weight(song), i));
    }
    keys.sort_by(|a, b| b.0.total_cmp(&a.0));
    keys.into_iter().map(|(_, idx)| idx).collect()
}
