//! The rule of the links of a song: the artist id and the album id that the links of the user interface use. It is the Rust port of the
//! rule of the C++ class `SongLinks` (`src/ui/glue/songlinks.cpp`). The Qt object is in the crate `flutterplay_desktop` (module
//! `song_links`).
//!
//! A song that has both ids gives them at once. A song that lacks an id gets the id of an earlier answer, when the answer exists. A
//! song without an answer asks the core once. A radio station has no links.

/// The ids of the links and whether the object must ask the core for the song.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Links {
    pub artist_id: String,
    pub album_id: String,
    /// True when the ids are not known and no answer exists. The object asks the core once for the song.
    pub ask: bool,
}

/// The links of the current song. `answer` is the earlier answer for the song id, as (artist id, album id); `None` when the object has
/// not asked for the song yet.
pub fn links_of(
    has_song: bool,
    radio: bool,
    artist_id: &str,
    album_id: &str,
    answer: Option<(&str, &str)>,
) -> Links {
    if !has_song {
        return Links {
            artist_id: String::new(),
            album_id: String::new(),
            ask: false,
        };
    }
    let mut links = Links {
        artist_id: artist_id.to_owned(),
        album_id: album_id.to_owned(),
        ask: false,
    };
    if radio || (!links.artist_id.is_empty() && !links.album_id.is_empty()) {
        return links;
    }
    match answer {
        Some((artist, album)) => {
            if links.artist_id.is_empty() {
                links.artist_id = artist.to_owned();
            }
            if links.album_id.is_empty() {
                links.album_id = album.to_owned();
            }
        }
        None => links.ask = true,
    }
    links
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_song_with_both_ids_needs_no_answer() {
        let links = links_of(true, false, "ar1", "al1", None);
        assert_eq!(
            (links.artist_id.as_str(), links.album_id.as_str(), links.ask),
            ("ar1", "al1", false)
        );
    }

    #[test]
    fn a_song_without_ids_asks_once_and_takes_the_answer() {
        let asking = links_of(true, false, "", "", None);
        assert!(asking.ask);
        let answered = links_of(true, false, "", "", Some(("ar0", "al0")));
        assert_eq!(
            (
                answered.artist_id.as_str(),
                answered.album_id.as_str(),
                answered.ask
            ),
            ("ar0", "al0", false)
        );
    }

    #[test]
    fn an_answer_fills_only_the_ids_that_are_missing() {
        let links = links_of(true, false, "ar9", "", Some(("ar0", "al0")));
        assert_eq!(
            (links.artist_id.as_str(), links.album_id.as_str()),
            ("ar9", "al0")
        );
    }

    #[test]
    fn a_radio_station_and_no_song_have_no_links_and_no_request() {
        let radio = links_of(true, true, "", "", None);
        assert!(!radio.ask && radio.artist_id.is_empty());
        let none = links_of(false, false, "ar1", "al1", None);
        assert!(!none.ask && none.artist_id.is_empty() && none.album_id.is_empty());
    }
}
