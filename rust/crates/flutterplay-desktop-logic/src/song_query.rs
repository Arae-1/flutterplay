//! The query of the songs of a list that a page shows. It is the Rust port of `songQueryFromList` (`src/core/library/libraryquery.cpp`).
//!
//! The page gives the keys of the list: "albumId", "artistId", "genre", "playlistId", "starredOnly", and "sort". The conversion from the
//! QML values to these typed values is in the desktop crate. A missing key gives the empty value of its type, as in C++.

use flutterplay_store::{LibraryEntity, LibraryQuery, SortSpec};

/// The value of "sort": a sort order, or the text of a field (the order is ascending then).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SortValue {
    Spec(SortSpec),
    Text(String),
}

/// The keys of a list. A key that the list does not have is empty (the text "", false, or the default order).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListKeys {
    pub album_id: String,
    pub artist_id: String,
    pub genre: String,
    pub playlist_id: String,
    pub starred_only: bool,
    pub sort: Option<SortValue>,
}

/// The query of the songs of a list. `playable_only` is true in the offline mode.
pub fn song_query_from_list(list: &ListKeys, playable_only: bool) -> LibraryQuery {
    let sort = match &list.sort {
        Some(SortValue::Spec(spec)) => spec.clone(),
        Some(SortValue::Text(field)) => SortSpec::new(field.clone(), false),
        None => SortSpec::default(),
    };
    LibraryQuery {
        entity: LibraryEntity::Song,
        sort,
        album_id: list.album_id.clone(),
        artist_id: list.artist_id.clone(),
        genre: list.genre.clone(),
        playlist_id: list.playlist_id.clone(),
        starred_only: list.starred_only,
        playable_only,
        ..LibraryQuery::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys() -> ListKeys {
        ListKeys {
            album_id: "a1".to_string(),
            artist_id: "r1".to_string(),
            genre: "Rock".to_string(),
            playlist_id: "p1".to_string(),
            starred_only: true,
            sort: Some(SortValue::Text("title".to_string())),
        }
    }

    #[test]
    fn the_query_of_a_list_takes_the_keys_of_the_page() {
        let online = song_query_from_list(&keys(), false);
        assert_eq!(online.entity, LibraryEntity::Song);
        assert_eq!(online.album_id, "a1");
        assert_eq!(online.artist_id, "r1");
        assert_eq!(online.genre, "Rock");
        assert_eq!(online.playlist_id, "p1");
        assert!(online.starred_only);
        assert_eq!(online.sort, SortSpec::new("title", false));
        assert!(!online.playable_only);
    }

    #[test]
    fn the_offline_query_differs_only_in_playable_only() {
        let online = song_query_from_list(&keys(), false);
        let offline = song_query_from_list(&keys(), true);
        let mut expected = online.clone();
        expected.playable_only = true;
        assert_eq!(offline, expected);
    }

    #[test]
    fn an_empty_list_gives_the_default_song_query() {
        let query = song_query_from_list(&ListKeys::default(), false);
        let mut expected = LibraryQuery::for_entity(LibraryEntity::Song);
        expected.sort = SortSpec::default();
        assert_eq!(query, expected);
    }

    #[test]
    fn a_sort_spec_keeps_its_direction() {
        let list = ListKeys {
            sort: Some(SortValue::Spec(SortSpec::new("year", true))),
            ..ListKeys::default()
        };
        assert_eq!(
            song_query_from_list(&list, false).sort,
            SortSpec::new("year", true)
        );
    }
}
