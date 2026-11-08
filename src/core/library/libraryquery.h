// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QString>

namespace Araeplay
{
/// The kind of item that a library list shows.
enum class LibraryEntity {
    Album,
    Artist,
    Song,
    Genre,
    Playlist,
};

/// A description of a list in the library cache.
/// The filters combine with AND. A filter that does not apply to the entity is ignored.
struct LibraryQuery {
    LibraryEntity entity = LibraryEntity::Album;

    /// Sort order. An unknown name selects the default order of the entity.
    /// Album: "name", "artist", "year", "newest". Song: "title", "album", "random". Others: "name".
    /// The order "random" is new for each fetch. A list of songs that it makes cannot be read in pages.
    /// The songs of a playlist always keep the order of the playlist.
    QString sort;

    QString albumId; ///< Songs of this album.
    QString artistId; ///< Albums or songs of this artist.
    QString genre; ///< Albums or songs of this genre.
    QString playlistId; ///< Songs of this playlist.
    QString playlistOwner; ///< Playlists of this owner, or of another owner when sharedPlaylistsOnly is true.
    bool sharedPlaylistsOnly = false; ///< Only playlists of another owner when playlistOwner is set.
    bool starredOnly = false; ///< Only starred artists, albums, or songs.

    friend bool operator==(const LibraryQuery &, const LibraryQuery &) = default;
};
} // namespace Araeplay
