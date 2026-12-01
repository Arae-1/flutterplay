//! The rules of the library model (the list of albums, artists, songs, genres, or playlists of a page). It is the Rust port of the
//! rules of the C++ class `LibraryModel` (`src/core/library/librarymodel.cpp`) that need no Qt. The Qt object is in the crate
//! `flutterplay_desktop` (module `library_model`).

use flutterplay_store::LibraryEntity;
use flutterplay_types::{Album, Artist, Genre, Playlist, Song};

use crate::fields::{
    FIRST_ROLE, FieldValue, album_fields, artist_fields, genre_fields, playlist_fields, roles_of,
    song_fields,
};

/// The number of rows for each request.
pub const PAGE_SIZE: i32 = 100;

/// The entity of a list. A name that is not an entity gives an album, as in C++.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entity {
    Album,
    Artist,
    Song,
    Genre,
    Playlist,
}

impl Entity {
    /// The entity of a name: "album", "artist", "song", "genre", or "playlist". Any other name gives an album.
    pub fn from_name(name: &str) -> Self {
        match name {
            "artist" => Self::Artist,
            "song" => Self::Song,
            "genre" => Self::Genre,
            "playlist" => Self::Playlist,
            _ => Self::Album,
        }
    }

    /// The name of the entity, as the page uses it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Album => "album",
            Self::Artist => "artist",
            Self::Song => "song",
            Self::Genre => "genre",
            Self::Playlist => "playlist",
        }
    }

    /// The entity of the store.
    pub fn store(self) -> LibraryEntity {
        match self {
            Self::Album => LibraryEntity::Album,
            Self::Artist => LibraryEntity::Artist,
            Self::Song => LibraryEntity::Song,
            Self::Genre => LibraryEntity::Genre,
            Self::Playlist => LibraryEntity::Playlist,
        }
    }

    /// The roles of a row, in the order of the properties of the record. The role number is `FIRST_ROLE` plus the index.
    pub fn roles(self) -> &'static [&'static str] {
        roles_of(self.name()).unwrap_or(&[])
    }

    /// The role number of a role name. `None` for a name that is not a role of the entity.
    pub fn role_of(self, name: &str) -> Option<i32> {
        self.roles()
            .iter()
            .position(|role| *role == name)
            .map(|index| FIRST_ROLE + index as i32)
    }

    /// The role name of a role number. `None` for a number that is not a role of the entity.
    pub fn role_name(self, role: i32) -> Option<&'static str> {
        let index = role - FIRST_ROLE;
        if index < 0 {
            return None;
        }
        self.roles().get(index as usize).copied()
    }
}

/// One row of the model: a record of the library.
#[derive(Debug, Clone, PartialEq)]
pub enum Record {
    Album(Album),
    Artist(Artist),
    Song(Song),
    Genre(Genre),
    Playlist(Playlist),
}

impl Record {
    /// The text that tells two rows apart: the id, or the name when the record has no id (a genre). The model compares these texts
    /// when the library changes.
    pub fn identity(&self) -> &str {
        match self {
            Self::Album(album) => &album.id,
            Self::Artist(artist) => &artist.id,
            Self::Song(song) => &song.id,
            Self::Playlist(playlist) => &playlist.id,
            Self::Genre(genre) => &genre.name,
        }
    }

    /// The value of a role of the record. `None` for a name that is not a field of the record.
    pub fn value(&self, role: &str) -> Option<FieldValue<'_>> {
        let fields = match self {
            Self::Album(album) => album_fields(album),
            Self::Artist(artist) => artist_fields(artist),
            Self::Song(song) => song_fields(song),
            Self::Genre(genre) => genre_fields(genre),
            Self::Playlist(playlist) => playlist_fields(playlist),
        };
        fields
            .into_iter()
            .find(|(name, _)| *name == role)
            .map(|(_, value)| value)
    }
}

/// True when the two lists have the same rows in the same order (the same identities). Only the data of the rows can differ then.
pub fn same_rows(old: &[Record], new: &[Record]) -> bool {
    old.len() == new.len()
        && old
            .iter()
            .zip(new)
            .all(|(a, b)| a.identity() == b.identity())
}

/// True when a refresh can update the loaded rows in place with `dataChanged` instead of resetting the model.
/// When the total count changed (for example, new items were added past the loaded page), the model must reset so Qt views
/// re-check `canFetchMore()`.
pub fn can_update_in_place(
    old_rows: &[Record],
    old_total: i32,
    new_rows: &[Record],
    new_total: i32,
) -> bool {
    old_total == new_total && same_rows(old_rows, new_rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: &str) -> Record {
        Record::Song(Song {
            id: id.to_string(),
            ..Song::default()
        })
    }

    #[test]
    fn an_unknown_name_is_an_album() {
        assert_eq!(Entity::from_name("nonsense"), Entity::Album);
        assert_eq!(Entity::from_name("song"), Entity::Song);
        assert_eq!(Entity::Genre.name(), "genre");
    }

    #[test]
    fn roles_have_the_numbers_of_the_contract() {
        assert_eq!(Entity::Album.role_of("name"), Some(257));
        assert_eq!(Entity::Album.role_of("artistId"), Some(259));
        assert_eq!(Entity::Song.role_of("title"), Some(257));
        assert_eq!(Entity::Genre.role_of("name"), Some(256));
        assert_eq!(Entity::Album.role_of("title"), None);
        assert_eq!(Entity::Album.role_name(257), Some("name"));
        assert_eq!(Entity::Album.role_name(256 + 14), None);
        assert_eq!(Entity::Album.role_name(255), None);
    }

    #[test]
    fn a_genre_is_told_apart_by_its_name() {
        let genre = Record::Genre(Genre {
            name: "Rock".to_string(),
            ..Genre::default()
        });
        assert_eq!(genre.identity(), "Rock");
    }

    #[test]
    fn same_rows_compares_identities_in_order() {
        assert!(same_rows(&[song("a"), song("b")], &[song("a"), song("b")]));
        assert!(!same_rows(&[song("a"), song("b")], &[song("b"), song("a")]));
        assert!(!same_rows(&[song("a")], &[song("a"), song("b")]));
        assert!(same_rows(&[], &[]));
    }

    #[test]
    fn can_update_in_place_requires_matching_total_count() {
        let rows = [song("a"), song("b")];
        assert!(can_update_in_place(&rows, 2, &rows, 2));
        // New items added past the loaded page keep the first page's identities identical,
        // but the total count changed so the model must reset for Qt views to re-check canFetchMore().
        assert!(!can_update_in_place(&rows, 2, &rows, 5));
        assert!(!can_update_in_place(&rows, -1, &rows, 2));
        assert!(!can_update_in_place(&[song("a")], 2, &[song("b")], 2));
    }
}
