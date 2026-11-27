//! The rules of the marks of `Annotations` (the stars and the ratings that the user sets on items). It is the Rust port of the rules of the
//! C++ class `Annotations` (`src/ui/glue/annotations.cpp`) that need no Qt.
//!
//! A mark takes effect at once. The object applies it to the search results (`MarkApplied`). The core writes the library cache and the
//! play queue, and it puts the earlier value back when the server refuses the call (`MarkFailure::previous`).

use flutterplay_core::{Mark, MarkChange, MarkFailure};
use flutterplay_types::{ItemKind, SearchResults};

/// A mark that the object applied to its items, or a mark that the core put back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarkApplied {
    /// A song, an album, or an artist has this star text. An empty text removes the star.
    Starred {
        kind: ItemKind,
        id: String,
        starred_at: String,
    },
    /// A song has this rating. The rating is from 0 to 5.
    Rating { id: String, rating: i32 },
}

/// The mark that puts back the earlier value of a refused mark.
pub fn reverted(failure: &MarkFailure) -> MarkApplied {
    match &failure.previous {
        Mark::Star(starred_at) => MarkApplied::Starred {
            kind: failure.kind,
            id: failure.item_id.clone(),
            starred_at: starred_at.clone(),
        },
        Mark::Rating(rating) => MarkApplied::Rating {
            id: failure.item_id.clone(),
            rating: *rating,
        },
    }
}

/// The rating that the object applies and sends: the range is from 0 to 5 (C++ `qBound`).
pub fn bounded_rating(rating: i32) -> i32 {
    rating.clamp(0, 5)
}

/// Apply a mark to the search results. Returns true when a value changed, so the caller sends one change signal.
pub fn apply_to_results(results: &mut SearchResults, mark: &MarkApplied) -> bool {
    match mark {
        MarkApplied::Starred {
            kind,
            id,
            starred_at,
        } => match kind {
            ItemKind::Song => set_starred(&mut results.songs, id, starred_at, |s| {
                (&mut s.id, &mut s.starred_at)
            }),
            ItemKind::Album => set_starred(&mut results.albums, id, starred_at, |a| {
                (&mut a.id, &mut a.starred_at)
            }),
            ItemKind::Artist => set_starred(&mut results.artists, id, starred_at, |a| {
                (&mut a.id, &mut a.starred_at)
            }),
        },
        MarkApplied::Rating { id, rating } => {
            let mut changed = false;
            for song in results.songs.iter_mut().filter(|song| &song.id == id) {
                if song.rating != *rating {
                    song.rating = *rating;
                    changed = true;
                }
            }
            changed
        }
    }
}

/// The items with the id get the star text. Returns true when one of them changed.
fn set_starred<T>(
    items: &mut [T],
    id: &str,
    starred_at: &str,
    fields: impl Fn(&mut T) -> (&mut String, &mut String),
) -> bool {
    let mut changed = false;
    for item in items.iter_mut() {
        let (item_id, item_starred_at) = fields(item);
        if item_id == id && item_starred_at != starred_at {
            *item_starred_at = starred_at.to_owned();
            changed = true;
        }
    }
    changed
}

/// The kind of the mark change, for the text of the failure.
pub fn is_starring(change: MarkChange) -> Option<bool> {
    match change {
        MarkChange::Star => Some(true),
        MarkChange::Unstar => Some(false),
        MarkChange::Rating => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flutterplay_types::{Album, Artist, Song};

    fn song(id: &str, starred_at: &str, rating: i32) -> Song {
        Song {
            id: id.to_owned(),
            starred_at: starred_at.to_owned(),
            rating,
            ..Song::default()
        }
    }

    #[test]
    fn a_star_changes_the_songs_albums_and_artists_with_the_id() {
        let mut results = SearchResults {
            songs: vec![song("s1", "", 0), song("s2", "", 0)],
            albums: vec![Album {
                id: "s1".to_owned(),
                ..Album::default()
            }],
            artists: vec![Artist {
                id: "s1".to_owned(),
                ..Artist::default()
            }],
        };
        let star = MarkApplied::Starred {
            kind: ItemKind::Song,
            id: "s1".to_owned(),
            starred_at: "t".to_owned(),
        };
        assert!(apply_to_results(&mut results, &star));
        assert_eq!(results.songs[0].starred_at, "t");
        assert_eq!(results.songs[1].starred_at, "");
        // The same value again changes nothing.
        assert!(!apply_to_results(&mut results, &star));
        let album = MarkApplied::Starred {
            kind: ItemKind::Album,
            id: "s1".to_owned(),
            starred_at: "t".to_owned(),
        };
        assert!(apply_to_results(&mut results, &album));
        assert_eq!(results.albums[0].starred_at, "t");
        assert_eq!(results.artists[0].starred_at, "");
    }

    #[test]
    fn a_rating_changes_only_the_songs_with_the_id() {
        let mut results = SearchResults {
            songs: vec![song("s1", "", 1), song("s2", "", 1)],
            ..SearchResults::default()
        };
        let rating = MarkApplied::Rating {
            id: "s1".to_owned(),
            rating: 5,
        };
        assert!(apply_to_results(&mut results, &rating));
        assert_eq!(results.songs[0].rating, 5);
        assert_eq!(results.songs[1].rating, 1);
        assert!(!apply_to_results(&mut results, &rating));
    }

    #[test]
    fn a_refused_mark_gives_the_earlier_value() {
        let failure = MarkFailure {
            change: MarkChange::Unstar,
            kind: ItemKind::Song,
            item_id: "s1".to_owned(),
            error: flutterplay_core::CoreError::new(flutterplay_core::ErrorCode::NoServer, "x"),
            previous: Mark::Star("when".to_owned()),
        };
        assert_eq!(
            reverted(&failure),
            MarkApplied::Starred {
                kind: ItemKind::Song,
                id: "s1".to_owned(),
                starred_at: "when".to_owned(),
            }
        );
        let rating = MarkFailure {
            change: MarkChange::Rating,
            previous: Mark::Rating(2),
            ..failure
        };
        assert_eq!(
            reverted(&rating),
            MarkApplied::Rating {
                id: "s1".to_owned(),
                rating: 2,
            }
        );
    }

    #[test]
    fn a_rating_is_bounded_and_a_star_change_has_its_direction() {
        assert_eq!(bounded_rating(-3), 0);
        assert_eq!(bounded_rating(9), 5);
        assert_eq!(is_starring(MarkChange::Star), Some(true));
        assert_eq!(is_starring(MarkChange::Unstar), Some(false));
        assert_eq!(is_starring(MarkChange::Rating), None);
    }
}
