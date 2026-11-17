// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"
#include "core/library/librarystore.h"

#include <QList>
#include <QString>
#include <QStringList>

namespace Araeplay
{
/// The last play queue of the user, as the application stored it on this computer.
struct PlayQueueCopy {
    QStringList songIds;
    int currentIndex = -1; ///< -1 when the queue is empty.
    qint64 positionMs = 0; ///< The position in the current song.
    qint64 savedAtMs = 0; ///< Milliseconds since 1 January 1970. 0 when nothing is stored.

    bool isEmpty() const
    {
        return songIds.isEmpty();
    }
};

/// The table "play_queue_copy" of the library cache (see migration 0007). It holds the last play queue, so that the application can
/// restore it when the server cannot be read. The library cache is one file for each server profile, so the copy belongs to one profile.
/// The store uses the connection of LibraryStore and so runs on the thread of the LibraryService.
class PlayQueueCopyStore
{
public:
    explicit PlayQueueCopyStore(LibraryStore &library)
        : m_library(library)
    {
    }

    /// Replace the copy. An empty queue removes the copy. Return false on failure.
    bool save(const PlayQueueCopy &copy);
    /// The copy, or an empty copy when nothing is stored or the row is not valid.
    PlayQueueCopy load() const;

    /// Make the queue to restore from a copy and the songs of the library cache. A song id that "known" does not hold is left out, and
    /// the same song twice stays twice. The current index points to the same song as before. When that song is left out, it points to the next
    /// song that is kept, and the position is 0. The result is empty when no song is kept.
    static ServerPlayQueue toQueue(const PlayQueueCopy &copy, const QList<Song> &known);

private:
    LibraryStore &m_library;
};
} // namespace Araeplay
