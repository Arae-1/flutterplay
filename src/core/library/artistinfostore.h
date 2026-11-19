// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/artistinfo.h"
#include "core/library/librarystore.h"

#include <QString>
#include <QStringList>

namespace Araeplay
{
/// The information about one artist, as the cache holds it. The similar artists are ids: the library cache gives the artists.
struct StoredArtistInfo {
    QString biography; ///< Plain text.
    QString lastFmUrl;
    QString musicBrainzId;
    QStringList similarIds;
    qint64 fetchedAtMs = 0; ///< Milliseconds since 1 January 1970. 0 when the cache holds nothing about the artist.

    bool isStored() const
    {
        return fetchedAtMs > 0;
    }
    QString musicBrainzUrl() const
    {
        return musicBrainzArtistUrl(musicBrainzId);
    }
    /// True when the stored answer holds nothing to show.
    bool isEmpty() const
    {
        return biography.isEmpty() && lastFmUrl.isEmpty() && musicBrainzId.isEmpty() && similarIds.isEmpty();
    }
};

/// The table "artist_info" of the library cache (see migration 0011). It holds the last answer of getArtistInfo2 for each artist, so that the page
/// of the artist shows it again, also in offline mode. The library cache is one file for each server profile.
/// The store uses the connection of LibraryStore and so runs on the thread of the LibraryService.
class ArtistInfoStore
{
public:
    explicit ArtistInfoStore(LibraryStore &library)
        : m_library(library)
    {
    }

    /// Replace the information of an artist. An answer with no content is a stored answer too: the application then does not ask again at once.
    bool save(const QString &artistId, const ArtistInfo &info, qint64 fetchedAtMs);
    /// The information of an artist. An artist that the cache has no row for gives "fetchedAtMs" 0.
    StoredArtistInfo load(const QString &artistId) const;

private:
    LibraryStore &m_library;
};
} // namespace Araeplay
