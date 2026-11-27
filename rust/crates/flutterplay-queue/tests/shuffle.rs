// SPDX-License-Identifier: GPL-3.0-or-later
//! Port of `tst_shuffle.cpp`.

use std::collections::HashSet;

use flutterplay_queue::{ShuffleStyle, shuffle_weight, shuffled_order};
use flutterplay_types::Song;
use rand::SeedableRng;
use rand::rngs::StdRng;

fn make_song(id: &str, album_id: &str, disc: i32, track: i32) -> Song {
    Song {
        id: id.to_owned(),
        album_id: album_id.to_owned(),
        disc_number: disc,
        track_number: track,
        ..Song::default()
    }
}

/// The list holds three albums. Each album has three songs.
/// The songs of the albums are mixed in the list.
fn albums() -> Vec<Song> {
    let mut songs = Vec::new();
    for track in (1..=3).rev() {
        for album in ["x", "y", "z"] {
            songs.push(make_song(&format!("{album}{track}"), album, 1, track));
        }
    }
    songs
}

#[test]
fn every_style_gives_a_permutation() {
    for style in [
        ShuffleStyle::Random,
        ShuffleStyle::ByAlbum,
        ShuffleStyle::Weighted,
    ] {
        let mut rng = StdRng::seed_from_u64(5);
        let songs = albums();
        let order = shuffled_order(&songs, style, &mut rng);
        assert_eq!(order.len(), songs.len());
        let unique: HashSet<usize> = order.iter().copied().collect();
        assert_eq!(unique.len(), songs.len());
        assert!(shuffled_order(&[], style, &mut rng).is_empty());
        assert_eq!(shuffled_order(&songs[..1], style, &mut rng), vec![0]);
    }
}

#[test]
fn random_order_follows_the_seed() {
    let songs = albums();
    let mut first = StdRng::seed_from_u64(9);
    let mut second = StdRng::seed_from_u64(9);
    let order = shuffled_order(&songs, ShuffleStyle::Random, &mut first);
    assert_eq!(
        shuffled_order(&songs, ShuffleStyle::Random, &mut second),
        order
    );
    let identity: Vec<usize> = (0..songs.len()).collect();
    assert_ne!(order, identity);
}

#[test]
fn album_order_keeps_albums_together_in_track_order() {
    let songs = albums();
    let mut first_albums = HashSet::new();
    for seed in 1..=30 {
        let mut rng = StdRng::seed_from_u64(seed);
        let order = shuffled_order(&songs, ShuffleStyle::ByAlbum, &mut rng);
        let ids: Vec<&str> = order.iter().map(|&idx| songs[idx].id.as_str()).collect();
        for block in 0..3 {
            let album = &ids[block * 3][..1];
            assert_eq!(
                &ids[block * 3..block * 3 + 3],
                &[
                    format!("{album}1").as_str(),
                    format!("{album}2").as_str(),
                    format!("{album}3").as_str(),
                ]
            );
        }
        first_albums.insert(ids[0][..1].to_owned());
    }
    // The album order is random. Every album comes first in some run.
    assert_eq!(first_albums.len(), 3);
}

#[test]
fn album_order_sorts_by_disc_then_track() {
    let songs = vec![
        make_song("d2t1", "a", 2, 1),
        make_song("d1t2", "a", 1, 2),
        make_song("d1t1", "a", 1, 1),
    ];
    let mut rng = StdRng::seed_from_u64(1);
    let order = shuffled_order(&songs, ShuffleStyle::ByAlbum, &mut rng);
    assert_eq!(order, vec![2, 1, 0]);
}

#[test]
fn songs_without_album_are_separate_groups() {
    let songs: Vec<Song> = (0..6)
        .map(|i| make_song(&i.to_string(), "", 0, 0))
        .collect();
    let mut orders = HashSet::new();
    for seed in 1..=20 {
        let mut rng = StdRng::seed_from_u64(seed);
        orders.insert(shuffled_order(&songs, ShuffleStyle::ByAlbum, &mut rng));
    }
    // Each song is a group of its own. Therefore the orders differ.
    // One group would give only one order.
    assert!(orders.len() > 1);
}

#[test]
fn weight_rises_with_rating_and_star_and_falls_with_plays() {
    let plain = Song::default();
    let rated = Song {
        rating: 5,
        ..Song::default()
    };
    let starred = Song {
        starred_at: String::from("2026-01-01T00:00:00Z"),
        ..Song::default()
    };
    let played = Song {
        play_count: 50,
        ..Song::default()
    };
    assert!(shuffle_weight(&plain) > 0.0);
    assert!(shuffle_weight(&rated) > shuffle_weight(&plain));
    assert!(shuffle_weight(&starred) > shuffle_weight(&plain));
    assert!(shuffle_weight(&played) < shuffle_weight(&plain));
    assert!(shuffle_weight(&played) > 0.0);

    // Bad data does not give a weight of zero or less.
    let bad = Song {
        rating: -3,
        play_count: -10,
        ..Song::default()
    };
    assert!(shuffle_weight(&bad) > 0.0);
}

#[test]
fn weighted_order_prefers_liked_songs_with_few_plays() {
    let mut liked = make_song("liked", "a", 1, 1);
    liked.rating = 5;
    liked.starred_at = String::from("2026-01-01T00:00:00Z");
    let mut worn = make_song("worn", "a", 1, 2);
    worn.play_count = 200;
    let songs = vec![worn, liked];
    let mut rng = StdRng::seed_from_u64(11);
    let mut liked_first = 0;
    const RUNS: usize = 1000;
    for _ in 0..RUNS {
        if shuffled_order(&songs, ShuffleStyle::Weighted, &mut rng)[0] == 1 {
            liked_first += 1;
        }
    }
    assert!(
        liked_first > RUNS * 9 / 10,
        "liked_first was {liked_first} out of {RUNS}"
    );
    // A song that is not liked can still come first sometimes.
    assert!(liked_first < RUNS);
}
