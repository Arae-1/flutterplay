// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/apierror.h"
#include "core/api/subsonicclient.h"
#include "core/library/libraryservice.h"
#include "core/offline/offlinemode.h"
#include "core/offline/writequeuestore.h"

#include <QHash>
#include <QObject>
#include <QPointer>
#include <QTimer>
#include <QVariant>

#include <functional>
#include <memory>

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
/// Plays in flight: the scrobble call has no key against a repeat (OpenSubsonic has none, and Navidrome counts each call, also with the
/// same "time"), and there is no call that lists the plays of the user. So the queue marks a row with the time (sending_since) before it
/// sends the play, and clears the mark when the call fails. When the program stops between the call and the removal of the row, the mark
/// stays. The next queue cannot know if the server took the play, and it drops the row at its start: a play that is missing is better
/// than a play that counts twice (the play count drives the weighted shuffle and the statistics of the user). A play whose call ended with
/// a failure (the connection, or the answer of the server) is sent again, as before. A direct call (online, no row) that is in flight at
/// the stop is lost in the same way. The end of the program waits a short time for the answers (see Scrobbler::shutdown).
///
/// A "now playing" ping is not a write of this kind. It is never queued.
///
/// Marks (stars and ratings): for one item and one kind of mark, only the last choice of the user counts. Online, one call for the item is
/// in flight at a time. A newer choice while a call is in flight is held, and a still newer choice replaces it. When the call
/// has an answer, the held choice goes out. The server gets the first value and the final value, in order. A refused call goes back
/// to the last value that the server confirmed, but never when the user has made a newer choice since. The queue of rows has
/// the same rule (the row of an item is replaced), so the two paths agree.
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
    /// The number of plays for which a call is in flight and the answer is not stored yet.
    int scrobblesInFlight() const
    {
        return m_scrobblesInFlight;
    }
    /// For the end of the program: stop the retries and do not begin to send a new row. A call in flight goes on.
    void closeForQuit();

    /// The write calls. The callback runs in the thread of the context. A result with a value means that the server has the write, or
    /// that the queue has it. An error means that the write is lost: the server refused it, or the store failed.
    /// "playedAtMs" is the time at which the play started.
    void scrobble(const QString &songId, qint64 playedAtMs, QObject *context, Done done);
    /// Change the star in the library cache and send it. The callback gets the star that the server has (the last one that it
    /// confirmed, or the one that the cache had before the first unconfirmed change). The callback runs once for each call.
    /// For one item, only the last change counts: see the section "Marks" above. A change that a newer change replaced gets a
    /// success result, and a failure of a call that a newer change replaced is not reported: the newer change decides.
    void setStarred(ItemKind kind, const QString &itemId, bool starred, const QString &starredAt, QObject *context, std::function<void(QString, ApiResult<Nothing>)> done);
    /// Change the rating in the library cache and send it. The callback gets the rating that the server has. The rules are the same as for setStarred().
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
    /// The number of plays in flight went to 0 (the answer and the change of the row are stored).
    void scrobblesSettled();
    /// A new queue dropped plays that an earlier run had in flight when it stopped. See the section "Plays in flight".
    void scrobblesDropped(int count);
    /// A flush ended: the queue is empty, or it stopped at a failure.
    void flushFinished();
    /// A row of the queue was dropped because the server refused it. The error has no address.
    void rowDropped(Araeplay::WriteKind kind, const Araeplay::ApiError &error);
    /// The store failed. The text is English.
    void storageFailed(const QString &message);

private:
    /// One change of a star or a rating by the user.
    struct Mark {
        quint64 seq = 0; ///< The order of the changes. A later change has a higher number.
        QString key; ///< The item and the kind of mark.
        QVariant value; ///< What the change sets: the text of the star, or the rating.
        std::function<QVariant(LibraryStore &)> read; ///< The value that the cache has.
        std::function<bool(LibraryStore &)> write; ///< Set the value in the cache.
        std::function<bool(WriteQueueStore &)> addRow; ///< Put the change in the queue.
        std::function<void(Done)> send; ///< Send the change to the server.
        std::function<void(const QVariant &, ApiResult<Nothing>)> finish; ///< The callback of the caller, with the value of the server.
        bool started = false; ///< The call went out, or the row is stored.
        bool finished = false;
    };
    using MarkPtr = std::shared_ptr<Mark>;
    /// The state of an item while a call for it is in flight. An item that is idle has no slot.
    struct Slot {
        quint64 latest = 0; ///< The number of the last change, also of a change that went to the queue.
        QVariant confirmed; ///< The value that the server has.
        MarkPtr held; ///< The change that waits for the answer of the call.
        bool rowStored = false; ///< A row for this item is in the queue of rows: a newer choice goes to the queue too.
    };
    struct MarkChange {
        QVariant previous;
        bool ok = false;
    };
    void changeMark(const MarkPtr &mark);
    void markWritten(const MarkPtr &mark, bool queued, bool takesTheSlot, const MarkChange &change);
    void sendMark(const MarkPtr &mark);
    void markAnswered(const MarkPtr &mark, const ApiResult<Nothing> &result);
    /// The call of an item has ended: send the held change, or free the slot.
    void releaseSlot(const QString &key);
    void finishMark(const MarkPtr &mark, const QVariant &confirmed, ApiResult<Nothing> result);
    static qint64 now();
    /// Run a change of the queue on the database thread. The call gives the counts afterwards.
    void runStore(std::function<bool(LibraryStore &, WriteQueueStore &)> job, std::function<void(bool)> done);
    void refreshCounts();
    void addRow(const std::function<bool(WriteQueueStore &)> &add, QObject *context, Done done);
    /// The call for a row of the queue.
    void send(const WriteRow &row, const Done &answer);
    void flushFrom(qint64 afterId);
    void finishFlush();
    void scrobbleCallBegan();
    void scrobbleCallEnded();
    /// Drop the plays that an earlier run had in flight. Runs once, in the constructor.
    void dropUnanswered();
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
    QHash<QString, Slot> m_slots;
    quint64 m_markSeq = 0;
    bool m_flushing = false;
    bool m_closing = false;
    int m_scrobblesInFlight = 0;
    int m_retryDelayMs = kRetryDelayMs;
    int m_gapMs = kGapMs;
    QTimer m_retryTimer;
};
} // namespace Araeplay
