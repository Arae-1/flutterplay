// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/scrobble/scrobblequeue.h"

#include <algorithm>

namespace Araeplay
{
ScrobbleQueue::ScrobbleQueue(ScrobbleStore *store, SubsonicClient *client, const QString &profileId, QObject *parent)
    : QObject(parent)
    , m_store(store)
    , m_client(client)
    , m_profileId(profileId)
{
    m_retryTimer.setSingleShot(true);
    connect(&m_retryTimer, &QTimer::timeout, this, &ScrobbleQueue::flush);
}

void ScrobbleQueue::setRetryDelays(int initialMs, int maxMs)
{
    m_initialRetryMs = initialMs;
    m_maxRetryMs = std::max(initialMs, maxMs);
    m_retryMs = m_initialRetryMs;
}

bool ScrobbleQueue::enqueue(const QString &songId, qint64 playedAtMs)
{
    if (m_failed) {
        return false;
    }
    if (m_store->add(m_profileId, songId, playedAtMs) == 0) {
        m_failed = true;
        Q_EMIT storageFailed(m_store->lastError());
        return false;
    }
    Q_EMIT pendingChanged();
    flush();
    return true;
}

void ScrobbleQueue::flush()
{
    if (m_sending || m_failed) {
        return;
    }
    m_retryTimer.stop();
    sendNext();
}

void ScrobbleQueue::sendNext()
{
    const QList<PendingScrobble> next = m_store->pending(m_profileId, 1);
    if (next.isEmpty()) {
        m_retryMs = m_initialRetryMs;
        return;
    }
    const PendingScrobble play = next.first();
    m_sending = true;
    m_client->scrobble(play.songId, play.playedAtMs, true, this, [this, play](ApiResult<Nothing> result) {
        m_sending = false;
        if (result.ok()) {
            m_retryMs = m_initialRetryMs;
            const bool removed = finish(play);
            // The server took the play, also when the store failed afterwards.
            Q_EMIT submitted(play.songId, play.playedAtMs);
            if (removed) {
                sendNext();
            }
            return;
        }
        const ApiError &error = result.error();
        if (error.kind == ApiError::Kind::Server && error.code == kNotFoundCode) {
            if (finish(play)) {
                Q_EMIT discarded(play.songId, play.playedAtMs, error);
                sendNext();
            }
            return;
        }
        scheduleRetry();
    });
}

bool ScrobbleQueue::finish(const PendingScrobble &play)
{
    if (!m_store->remove(play.id)) {
        m_failed = true;
        Q_EMIT storageFailed(m_store->lastError());
        return false;
    }
    Q_EMIT pendingChanged();
    return true;
}

void ScrobbleQueue::scheduleRetry()
{
    m_retryTimer.start(m_retryMs);
    m_retryMs = std::min(m_retryMs * 2, m_maxRetryMs);
}
} // namespace Araeplay
