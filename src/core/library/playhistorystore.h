// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"
#include "core/library/librarystore.h"
#include "core/library/sortspec.h"

#include <QList>

namespace Araeplay
{
/// One play in the history.
struct PlayHistoryEntry {
    qint64 id = 0; ///< The number of the entry. A later play has a higher number.
    qint64 playedAtMs = 0; ///< The time at which the play started, in milliseconds since 1 January 1970.
    /// The copy of the song: the id, the title, the album, the artist, the length, the year, and the cover art id. The other fields are empty.
    Song song;
};

/// The table "play_history" of the library cache (see migration 0012). It holds the plays that counted: the rule is the one of the scrobbles
/// (PlayTracker), and the application writes one row when a play counts. The row has a copy of the fields that the list shows, so the list
/// does not depend on the library: a song that the server removed stays in the history, and the history shows in offline mode.
/// The table keeps the newest kMaxEntries plays. The library cache is one file for each server profile, so the history belongs to one profile.
/// The store uses the connection of LibraryStore and so runs on the thread of the LibraryService.
class PlayHistoryStore
{
public:
    /// The most plays that the table keeps. An older play goes away when a new one comes.
    static constexpr int kMaxEntries = 5000;

    explicit PlayHistoryStore(LibraryStore &library)
        : m_library(library)
    {
    }

    /// Add a play and remove the plays above the limit. Both steps are one transaction. Return false on failure.
    bool add(const Song &song, qint64 playedAtMs);
    /// All plays in an order. The fields are "time" (the default and the answer for an unknown field), "title", "artist", "album", "year", and
    /// "duration". Plays that are equal in the field come in the order of the newest first.
    QList<PlayHistoryEntry> entries(const SortSpec &sort) const;
    int count() const;
    /// Remove all plays. Return false on failure.
    bool clear();

private:
    LibraryStore &m_library;
};
} // namespace Araeplay
