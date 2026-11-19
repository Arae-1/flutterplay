// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"
#include "core/library/librarystore.h"

#include <QList>
#include <QString>

namespace Araeplay
{
/// The last album list of one type, as the server gave it.
struct HomeList {
    QList<Album> albums;
    qint64 fetchedAtMs = 0; ///< Milliseconds since 1 January 1970. 0 when the cache holds no list of this type.

    bool isStored() const
    {
        return fetchedAtMs > 0;
    }
};

/// The tables "home_list" and "home_list_state" of the library cache (see migration 0010). They hold the album lists of the Home page
/// (the types "recent", "frequent", "newest", and "random" of getAlbumList2), so that the page shows them again in offline mode.
/// The library cache is one file for each server profile, so the lists belong to one profile.
/// The store uses the connection of LibraryStore and so runs on the thread of the LibraryService.
class HomeListStore
{
public:
    explicit HomeListStore(LibraryStore &library)
        : m_library(library)
    {
    }

    /// Replace the list of a type. An empty list is a list that the server gave and that has no album. Return false on failure.
    bool save(const QString &kind, const QList<Album> &albums, qint64 fetchedAtMs);
    /// The list of a type. A list that the cache does not hold has no albums and "fetchedAtMs" 0.
    HomeList load(const QString &kind) const;

private:
    LibraryStore &m_library;
};
} // namespace Araeplay
