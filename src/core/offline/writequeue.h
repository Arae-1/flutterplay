// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/apierror.h"
#include "core/api/subsonicclient.h"
#include "core/library/libraryservice.h"
#include "core/offline/offlinemode.h"
#include "core/offline/writequeuestore.h"

#include <QObject>
#include <QPointer>
#include <QTimer>

#include <functional>

namespace Araeplay
{
/// The one place through which the writes of the user to the server go: scrobbles, stars, ratings, and the saved play queue.
///
/// Online, a write goes to the server at once, as before. A write goes into the queue (a table of the library cache, see
/// WriteQueueStore) when the application is offline, or when the request fails with a connection failure. A scrobble also stays
/// in the queue when the server fails in another way than with an answer of the API (for example a gateway error), because a play
/// is worth a new try. The queue is sent when the application is online again (flush()): in order, one request at a time, with
/// a gap between two requests. The queue stops at the first failure of the connection and keeps the rest. A row goes away when the
/// server took it, when the server says that the song or item is not there (code 70), after kMaxAttempts refusals, and when a limit of
/// the store drops it (age, number of rows).
///
/// A "now playing" ping is not a write of this kind. It is never queued.
///
/// The change of a star or a rating in the library cache and its row in the queue are one step (one savepoint of the database), so the
/// cache and the queue never disagree after a crash.
///
/// The object belongs to one server. The library, the client, and the mode must outlive it.
class WriteQueue : public QObject
{
    Q_OBJECT
    /// The number of writes that wait for the server. For the user interface.
    Q_PROPERTY(int pendingCount READ pendingCount NOTIFY pendingChanged)

public:
    using Done = std::function<void(ApiResult<Nothing>)>;

    /// The refusals of the server (an API error) after which a row goes away.
    static constexpr int kMaxAttempts = 3;
    /// The wait before the queue tries again after a failure of the connection while the application is online.
    static constexpr int kRetryDelayMs = 60'000;
    /// The gap between two requests of a flush.
    static constexpr int kGapMs = 100;
    /// The API error "data not found". The row can never work.
    static constexpr int kNotFoundCode = 70;

    WriteQueue(LibraryService *library, SubsonicClient *client, OfflineMode *mode, QObject *parent = nullptr);

    /// For tests: the wait after a failure and the gap between two requests.
    void setTimings(int retryDelayMs, int gapMs);

    /// The writes that wait. The numbers are current after the database has answered.
    int pendingCount() const
    {
        return m_counts.total;
    }
    int pendingScrobbleCount() const
    {
        return m_counts.scrobbles;
    }
    bool isFlushing() const
    {
        return m_flushing;
    }

    /// The write calls. The callback runs in the thread of the context. A result with a value means that the server has the write, or
    /// that the queue has it. An error means that the write is lost: the server refused it, or the store failed.
    /// "playedAtMs" is the time at which the play started.
    void scrobble(const QString &songId, qint64 playedAtMs, QObject *context, Done done);
    /// Change the star in the library cache and send it. The callback gets the star that the cache had before.
    void setStarred(ItemKind kind, const QString &itemId, bool starred, const QString &starredAt, QObject *context, std::function<void(QString, ApiResult<Nothing>)> done);
    /// Change the rating in the library cache and send it. The callback gets the rating that the cache had before.
    void setRating(const QString &songId, int rating, QObject *context, std::function<void(int, ApiResult<Nothing>)> done);
    /// Store the play queue on the server, or keep the last one until the server is there.
    void savePlayQueue(const QStringList &songIds, int currentIndex, qint64 positionMs, QObject *context, Done done);

    /// Add plays from an older store. A play that is in the queue already is not added twice. The callback tells if all plays are stored.
    struct Play {
        QString songId;
        qint64 playedAtMs = 0;
    };
    void adoptScrobbles(const QList<Play> &plays, QObject *context, std::function<void(bool)> done);

    /// Send the queue now. Nothing happens while the application is offline or a flush runs.
    void flush();

Q_SIGNALS:
    /// The numbers of pendingCount() or pendingScrobbleCount() changed.
    void pendingChanged();
    /// The server took a play, from the queue or at once.
    void scrobbleSubmitted(const QString &songId, qint64 playedAtMs);
    /// A flush ended: the queue is empty, or it stopped at a failure.
    void flushFinished();
    /// A row of the queue was dropped because the server refused it. The error has no address.
    void rowDropped(Araeplay::WriteKind kind, const Araeplay::ApiError &error);
    /// The store failed. The text is English.
    void storageFailed(const QString &message);

private:
    struct StarChange {
        QString previous;
        bool stored = false;
        bool ok = false;
    };
    static qint64 now();
    /// Run a change of the queue on the database thread. The call gives the counts afterwards.
    void runStore(std::function<bool(LibraryStore &, WriteQueueStore &)> job, std::function<void(bool)> done);
    void refreshCounts();
    void addRow(const std::function<bool(WriteQueueStore &)> &add, QObject *context, Done done);
    /// The call for a row of the queue.
    void send(const WriteRow &row, const Done &answer);
    void flushFrom(qint64 afterId);
    void finishFlush();
    void scheduleRetry();
    void handleRowResult(const WriteRow &row, const ApiResult<Nothing> &result);
    static QString codeOf(const ApiError &error);
    bool queueNow() const
    {
        return m_mode->isOffline();
    }

    LibraryService *m_library;
    SubsonicClient *m_client;
    OfflineMode *m_mode;
    WriteCounts m_counts;
    bool m_flushing = false;
    int m_retryDelayMs = kRetryDelayMs;
    int m_gapMs = kGapMs;
    QTimer m_retryTimer;
};
} // namespace Araeplay
