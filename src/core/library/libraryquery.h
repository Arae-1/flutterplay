// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/library/sortspec.h"

#include <QMap>
#include <QString>
#include <QVariant>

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

    /// Sort order. An empty or unknown field selects the default order of the entity: the name, and for songs the order of the
    /// album (an album is set), the order of the playlist (a playlist is set), or the title. The fields are in sortspec.h.
    /// The field "random" (songs only) is new for each fetch. A list of songs that it makes cannot be read in pages.
    SortSpec sort;

    QString albumId; ///< Songs of this album.
    QString artistId; ///< Albums or songs of this artist. For the entity Artist: only the artist with this id.
    QString genre; ///< Albums or songs of this genre.
    QString playlistId; ///< Songs of this playlist.
    QString playlistOwner; ///< Playlists of this owner, or of another owner when sharedPlaylistsOnly is true.
    bool sharedPlaylistsOnly = false; ///< Only playlists of another owner when playlistOwner is set.
    bool starredOnly = false; ///< Only starred artists, albums, or songs.

    /// Only what is ready offline (the offline mode). A song is ready when a pin needs it and its file is on the disk. An album, an artist,
    /// a playlist, and a genre are in the list when at least one of their songs is ready. The counts of these items (song_count, duration_ms,
    /// album_count) are the counts of the ready songs, so the list shows what can play. The songs of an album or a playlist are the ready ones.
    /// The filter combines with all others (favorites, genre, search text).
    bool playableOnly = false;

    /// Only items whose name holds this text, without regard to the case (for ASCII letters). Album: name and artist name. Artist: name.
    /// Song: title, artist name, and album name. Playlist and genre: name. Empty means no filter. The offline mode uses it for the search.
    QString text;

    friend bool operator==(const LibraryQuery &, const LibraryQuery &) = default;
};

/// The query for the songs of a list that a page shows. "list" has the keys of the page: albumId, artistId, genre, playlistId,
/// starredOnly, and sort. The value of "sort" is a SortSpec or the text of a field. Give "playableOnly" true in the offline mode, so the page and the songs that go to the queue are the same.
LibraryQuery songQueryFromList(const QVariantMap &list, bool playableOnly);
} // namespace Araeplay
