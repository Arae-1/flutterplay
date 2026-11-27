// SPDX-License-Identifier: GPL-3.0-or-later
//! Description of a filtered and sorted query on the library cache.

use crate::sort::SortSpec;

/// The kind of item that a library list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LibraryEntity {
    #[default]
    Album,
    Artist,
    Song,
    Genre,
    Playlist,
}

/// A description of a list in the library cache.
/// Filters combine with AND. A filter that does not apply to the entity has no effect.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LibraryQuery {
    pub entity: LibraryEntity,
    /// Sort order. An empty or unknown field selects the default order of the entity.
    pub sort: SortSpec,
    /// Songs of this album.
    pub album_id: String,
    /// Albums or songs of this artist, or only this artist when entity is `Artist`.
    pub artist_id: String,
    /// Albums or songs of this genre.
    pub genre: String,
    /// Songs of this playlist.
    pub playlist_id: String,
    /// Playlists of this owner, or of another owner when `shared_playlists_only` is true.
    pub playlist_owner: String,
    /// Only playlists of another owner when `playlist_owner` is set.
    pub shared_playlists_only: bool,
    /// Only starred artists, albums, or songs.
    pub starred_only: bool,
    /// Only items that have ready offline songs.
    pub playable_only: bool,
    /// Case-insensitive ASCII substring match on entity name fields.
    pub text: String,
}

impl LibraryQuery {
    /// Create a default query for an entity.
    pub fn for_entity(entity: LibraryEntity) -> Self {
        Self {
            entity,
            ..Self::default()
        }
    }

    /// Create a query for an entity with a sort field and direction.
    pub fn sorted(entity: LibraryEntity, field: impl Into<String>, descending: bool) -> Self {
        Self {
            entity,
            sort: SortSpec::new(field, descending),
            ..Self::default()
        }
    }
}
