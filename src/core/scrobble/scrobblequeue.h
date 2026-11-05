// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/apierror.h"
#include "core/api/subsonicclient.h"
#include "core/scrobble/scrobblestore.h"

#include <QObject>
#include <QTimer>

namespace Araeplay
{
/// Sends the plays of one server profile to the server, in order, and keeps each play until the server has taken it.
///
/// A play first goes into the store and then to the server. So a play is not lost when the program ends or crashes at any
/// moment: at the next start, flush() sends what is left. The queue sends one play at a time and removes it after the
/// server has answered with success. A play is never sent twice in one run. When the program ends after the server took a
/// play and before the row is removed, the play is sent once more at the next start. The API has no way to prevent that.
///
/// A failure of the network, of the connection, of the login, or any other error of the server keeps the play and the
/// queue waits before it tries again. The wait starts at the initial delay, doubles after each failure, and stops
/// at the maximum. A new play and flush() try at once. The only error that removes a play is "data not found" (code 70):
/// the song is not on the server, and it never will be.
///
/// The store and the client must outlive the queue.
class ScrobbleQueue : public QObject
{
    Q_OBJECT

public:
    static constexpr int kInitialRetryMs = 30'000;
    static constexpr int kMaxRetryMs = 10 * 60 * 1000;
    /// The server code for "data not found".
    static constexpr int kNotFoundCode = 70;

    ScrobbleQueue(ScrobbleStore *store, SubsonicClient *client, const QString &profileId, QObject *parent = nullptr);

    /// Set the wait before a new try. For tests.
    void setRetryDelays(int initialMs, int maxMs);

    /// Store a play and start to send. Return false when the play could not be stored.
    bool enqueue(const QString &songId, qint64 playedAtMs);
    /// Send the plays that wait. Nothing happens while a play is on its way.
    void flush();

    int pendingCount() const
    {
        return m_store->count(m_profileId);
    }
    bool isSending() const
    {
        return m_sending;
    }
    /// True while the queue waits to try again after a failure.
    bool isWaiting() const
    {
        return m_retryTimer.isActive();
    }

Q_SIGNALS:
    /// The server took a play. The play is gone from the store.
    void submitted(const QString &songId, qint64 playedAtMs);
    /// The server refused a play for good, and the play is gone from the store.
    void discarded(const QString &songId, qint64 playedAtMs, const ApiError &error);
    /// The store failed. The queue stops until the next start, because it could send a play twice if it went on.
    void storageFailed(const QString &message);
    void pendingChanged();

private:
    void sendNext();
    void scheduleRetry();
    /// Remove a play after the server has answered. Return false and stop when the store fails.
    bool finish(const PendingScrobble &play);

    ScrobbleStore *m_store;
    SubsonicClient *m_client;
    QString m_profileId;
    bool m_sending = false;
    bool m_failed = false; ///< The store failed. Nothing is sent any more.
    int m_initialRetryMs = kInitialRetryMs;
    int m_maxRetryMs = kMaxRetryMs;
    int m_retryMs = kInitialRetryMs;
    QTimer m_retryTimer;
};
} // namespace Araeplay
