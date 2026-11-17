// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"
#include "core/library/librarystore.h"

#include <QJsonObject>
#include <QList>
#include <QString>
#include <QStringList>

#include <functional>

namespace Araeplay
{
/// What a row of the queue of writes does. The numbers are stored.
enum class WriteKind {
    Scrobble = 0, ///< payload: song, time (milliseconds since 1 January 1970)
    Star = 1, ///< payload: item, itemKind (the number of ItemKind)
    Unstar = 2, ///< payload: item, itemKind
    Rating = 3, ///< payload: song, rating (0 to 5)
    PlayQueue = 4, ///< payload: songs (the ids), index, position (milliseconds)
};

/// One write that waits for the server.
struct WriteRow {
    qint64 id = 0; ///< The order of the writes. A later write has a higher number.
    WriteKind kind = WriteKind::Scrobble;
    QJsonObject payload;
    qint64 createdAt = 0;
    int attempts = 0; ///< The answers of the server that refused the write.
    QString lastError; ///< The short code of the last failure. Empty when there is none.
    qint64 sendingSince = 0; ///< The time at which the queue began to send the row. 0 when the row is not in flight.
};

/// The numbers of the rows of the queue.
struct WriteCounts {
    int total = 0;
    int scrobbles = 0;

    friend bool operator==(const WriteCounts &, const WriteCounts &) = default;
};

/// The table "write_queue" of the library cache (see migration 0006). The store uses the connection of LibraryStore and so runs on the
/// thread of the LibraryService, like OfflineStore. Each call that changes rows is atomic (a savepoint), also inside a transaction
/// that the caller has open. A row is on disk when the call returns.
///
/// The rules that the rows follow when a write is added:
///  - A scrobble with the same song and the same play time as a row that waits is dropped.
///  - A star or an unstar replaces the star and unstar rows of the same item. The last choice of the user wins.
///  - A rating replaces the rating rows of the same song.
///  - A play queue replaces the play queue row. Only the last queue is kept.
///  - A play that is in flight (see markSending) when the program stops is not sent again: the server has no key against a repeat.
///  - After each add, rows older than kMaxAgeMs go, and rows above kMaxRows go too: the oldest scrobbles first.
class WriteQueueStore
{
public:
    /// The age after which a row is dropped.
    static constexpr qint64 kMaxAgeMs = 30LL * 24 * 60 * 60 * 1000;
    /// The most rows that the queue keeps.
    static constexpr int kMaxRows = 5000;

    explicit WriteQueueStore(LibraryStore &library)
        : m_library(library)
    {
    }

    /// Run the body between a savepoint and its release, so that the changes of the body are all done or none is done. A caller uses this
    /// for a change of the library cache and the row of the queue that belongs to it. The body returns false to undo its changes.
    static bool atomically(LibraryStore &library, const std::function<bool()> &body);

    /// Add a write. Return false on failure. A scrobble that is a duplicate gives true and adds nothing.
    bool addScrobble(const QString &songId, qint64 playedAtMs, qint64 nowMs);
    bool addStar(ItemKind kind, const QString &itemId, bool starred, qint64 nowMs);
    bool addRating(const QString &songId, int rating, qint64 nowMs);
    bool addPlayQueue(const QStringList &songIds, int currentIndex, qint64 positionMs, qint64 nowMs);

    /// The first rows with an id above "afterId", in order.
    QList<WriteRow> rowsAfter(qint64 afterId, int limit) const;
    bool remove(qint64 id);
    /// Mark a row as "in flight": the queue is about to send it, and no answer is known yet.
    bool markSending(qint64 id, qint64 nowMs);
    /// Remove the plays that have the mark "sending". They were in flight when an earlier run stopped, and the server may have them.
    /// Return the number of rows that went, or -1 on failure.
    int removeUnansweredScrobbles();
    /// Count one more refusal of the server and keep the code of the failure. The row is not in flight any more.
    bool recordFailure(qint64 id, const QString &code, bool refused);
    /// Remove the rows that the limits drop. Return the number of rows that went, or -1 on failure.
    int prune(qint64 nowMs, qint64 maxAgeMs = kMaxAgeMs, int maxRows = kMaxRows);
    WriteCounts counts() const;

private:
    bool insert(WriteKind kind, const QString &key, const QJsonObject &payload, qint64 nowMs, bool replaceSameKey);
    bool exec(const QString &sql, const QVariantList &binds = {}) const;

    LibraryStore &m_library;
};
} // namespace Araeplay
