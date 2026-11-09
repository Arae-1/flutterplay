// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QList>
#include <QString>

namespace Araeplay
{
/// A play that waits for the server.
struct PendingScrobble {
    qint64 id = 0; ///< The number of the row. A later play has a higher number.
    QString songId;
    qint64 playedAtMs = 0; ///< The time at which the play started, in milliseconds since 1 January 1970.
};

/// The plays that the server has not accepted yet, in the application database (app.sqlite).
///
/// Older versions kept the plays that wait for the server here. Now the queue of writes (WriteQueue) in the library cache keeps them.
/// The class stays so that the application can move the plays of an older version into that queue.
///
/// Each play is one row. A row stays until the owner removes it, so a play is not lost when the program ends or
/// crashes. The class opens its own connection to the file, next to the connection of the profile store. Both bring the
/// schema to the newest version. A write is one statement and is on disk when the call returns.
///
/// The class is not thread safe. Use it on one thread.
class ScrobbleStore
{
public:
    ScrobbleStore();
    ~ScrobbleStore();
    ScrobbleStore(const ScrobbleStore &) = delete;
    ScrobbleStore &operator=(const ScrobbleStore &) = delete;

    /// Open or create the database file and bring the schema to the newest version.
    /// The path ":memory:" opens a database in memory. Return false on failure.
    bool open(const QString &path);
    void close();

    /// The text of the last error. Empty when the last call worked.
    QString lastError() const
    {
        return m_lastError;
    }

    /// Store a play for a profile. Return the number of the row, or 0 on failure.
    qint64 add(const QString &profileId, const QString &songId, qint64 playedAtMs);
    /// The plays of a profile in the order in which they were stored. At most "limit" plays.
    QList<PendingScrobble> pending(const QString &profileId, int limit) const;
    int count(const QString &profileId) const;
    /// Remove a play after the server has taken it.
    bool remove(qint64 id);

private:
    QString m_connectionName;
    QString m_lastError;
    bool m_open = false;
};
} // namespace Araeplay
