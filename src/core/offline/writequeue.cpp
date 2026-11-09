// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/offline/writequeue.h"

#include <QDateTime>
#include <QJsonArray>

namespace Araeplay
{
namespace
{
/// The callback of a caller runs only when its context still exists.
template<typename Callback, typename... Args>
void callBack(const QPointer<QObject> &context, const Callback &callback, Args &&...args)
{
    if (context) {
        callback(std::forward<Args>(args)...);
    }
}
} // namespace

WriteQueue::WriteQueue(LibraryService *library, SubsonicClient *client, OfflineMode *mode, QObject *parent)
    : QObject(parent)
    , m_library(library)
    , m_client(client)
    , m_mode(mode)
{
    m_retryTimer.setSingleShot(true);
    connect(&m_retryTimer, &QTimer::timeout, this, &WriteQueue::flush);
    refreshCounts();
}

void WriteQueue::setTimings(int retryDelayMs, int gapMs)
{
    m_retryDelayMs = retryDelayMs;
    m_gapMs = gapMs;
}

qint64 WriteQueue::now()
{
    return QDateTime::currentMSecsSinceEpoch();
}

QString WriteQueue::codeOf(const ApiError &error)
{
    switch (error.kind) {
    case ApiError::Kind::Network:
        return QStringLiteral("network");
    case ApiError::Kind::Offline:
        return QStringLiteral("offline");
    case ApiError::Kind::Auth:
        return QStringLiteral("auth");
    case ApiError::Kind::Http:
        return QStringLiteral("http:%1").arg(error.code);
    case ApiError::Kind::Server:
        return QStringLiteral("server:%1").arg(error.code);
    case ApiError::Kind::Parse:
        return QStringLiteral("parse");
    default:
        return QStringLiteral("other");
    }
}

void WriteQueue::runStore(std::function<bool(LibraryStore &, WriteQueueStore &)> job, std::function<void(bool)> done)
{
    m_library->run<bool>(
        [job = std::move(job)](LibraryStore &store) {
            WriteQueueStore queue(store);
            return job(store, queue);
        },
        this,
        [this, done = std::move(done)](bool ok) {
            if (!ok) {
                Q_EMIT storageFailed(QStringLiteral("The queue of writes cannot be stored."));
            }
            refreshCounts();
            done(ok);
        });
}

void WriteQueue::refreshCounts()
{
    m_library->run<WriteCounts>(
        [](LibraryStore &store) {
            return WriteQueueStore(store).counts();
        },
        this,
        [this](WriteCounts counts) {
            if (counts != m_counts) {
                m_counts = counts;
                Q_EMIT pendingChanged();
            }
        });
}

void WriteQueue::addRow(const std::function<bool(WriteQueueStore &)> &add, QObject *context, Done done)
{
    runStore(
        [add](LibraryStore &, WriteQueueStore &queue) {
            return add(queue);
        },
        [context = QPointer<QObject>(context), done = std::move(done)](bool ok) {
            callBack(context, done, ok ? ApiResult<Nothing>(Nothing()) : ApiResult<Nothing>(ApiError{ApiError::Kind::Storage, QStringLiteral("The queue of writes cannot be stored."), 0}));
        });
}

void WriteQueue::scheduleRetry()
{
    // While the application is offline, the end of the offline state starts the flush.
    if (!m_mode->isOffline()) {
        m_retryTimer.start(m_retryDelayMs);
    }
}

void WriteQueue::scrobble(const QString &songId, qint64 playedAtMs, QObject *context, Done done)
{
    const auto store = [this, songId, playedAtMs, context, done](Done answer) {
        addRow(
            [songId, playedAtMs](WriteQueueStore &queue) {
                return queue.addScrobble(songId, playedAtMs, now());
            },
            context,
            std::move(answer));
    };
    if (queueNow()) {
        store(std::move(done));
        return;
    }
    m_client->scrobble(songId, playedAtMs, true, this, [this, songId, playedAtMs, context = QPointer<QObject>(context), store, done = std::move(done)](ApiResult<Nothing> result) {
        if (result.ok()) {
            Q_EMIT scrobbleSubmitted(songId, playedAtMs);
            callBack(context, done, std::move(result));
            return;
        }
        // An answer of the API is final. Every other failure keeps the play for a new try.
        if (result.error().kind == ApiError::Kind::Server) {
            callBack(context, done, std::move(result));
            return;
        }
        store([this, done, context](ApiResult<Nothing> stored) {
            if (stored.ok()) {
                scheduleRetry();
            }
            callBack(context, done, std::move(stored));
        });
    });
}

void WriteQueue::setStarred(ItemKind kind, const QString &itemId, bool starred, const QString &starredAt, QObject *context,
                            std::function<void(QString, ApiResult<Nothing>)> done)
{
    const bool queued = queueNow();
    // The cache and the row are one step. The job reads the earlier star in the same step, so that a refused call can put it back.
    m_library->run<StarChange>(
        [=](LibraryStore &store) {
            StarChange change;
            change.previous = store.starredAt(kind, itemId);
            WriteQueueStore queue(store);
            change.ok = WriteQueueStore::atomically(store, [&]() {
                return store.setStarredAt(kind, itemId, starredAt) && (!queued || queue.addStar(kind, itemId, starred, now()));
            });
            change.stored = queued && change.ok;
            return change;
        },
        this,
        [this, kind, itemId, starred, context = QPointer<QObject>(context), done = std::move(done)](StarChange change) {
            m_library->notifyChanged();
            if (!change.ok) {
                callBack(context, done, change.previous, ApiResult<Nothing>(ApiError{ApiError::Kind::Storage, QStringLiteral("The library cache cannot be written."), 0}));
                return;
            }
            if (change.stored) {
                refreshCounts();
                callBack(context, done, change.previous, ApiResult<Nothing>(Nothing()));
                return;
            }
            m_client->setStarred(kind, itemId, starred, this, [this, kind, itemId, starred, context, previous = change.previous, done](ApiResult<Nothing> result) {
                if (result.ok() || !result.error().isConnectionFailure()) {
                    callBack(context, done, previous, std::move(result));
                    return;
                }
                addRow(
                    [kind, itemId, starred](WriteQueueStore &queue) {
                        return queue.addStar(kind, itemId, starred, now());
                    },
                    this,
                    [this, context, previous, done](ApiResult<Nothing> stored) {
                        if (stored.ok()) {
                            scheduleRetry();
                        }
                        callBack(context, done, previous, std::move(stored));
                    });
            });
        });
}

void WriteQueue::setRating(const QString &songId, int rating, QObject *context, std::function<void(int, ApiResult<Nothing>)> done)
{
    struct RatingChange {
        int previous = 0;
        bool ok = false;
    };
    const bool queued = queueNow();
    m_library->run<RatingChange>(
        [=](LibraryStore &store) {
            RatingChange change;
            change.previous = store.songRating(songId);
            WriteQueueStore queue(store);
            change.ok = WriteQueueStore::atomically(store, [&]() {
                return store.setSongRating(songId, rating) && (!queued || queue.addRating(songId, rating, now()));
            });
            return change;
        },
        this,
        [this, songId, rating, queued, context = QPointer<QObject>(context), done = std::move(done)](RatingChange change) {
            m_library->notifyChanged();
            if (!change.ok) {
                callBack(context, done, change.previous, ApiResult<Nothing>(ApiError{ApiError::Kind::Storage, QStringLiteral("The library cache cannot be written."), 0}));
                return;
            }
            if (queued) {
                refreshCounts();
                callBack(context, done, change.previous, ApiResult<Nothing>(Nothing()));
                return;
            }
            m_client->setRating(songId, rating, this, [this, songId, rating, context, previous = change.previous, done](ApiResult<Nothing> result) {
                if (result.ok() || !result.error().isConnectionFailure()) {
                    callBack(context, done, previous, std::move(result));
                    return;
                }
                addRow(
                    [songId, rating](WriteQueueStore &queue) {
                        return queue.addRating(songId, rating, now());
                    },
                    this,
                    [this, context, previous, done](ApiResult<Nothing> stored) {
                        if (stored.ok()) {
                            scheduleRetry();
                        }
                        callBack(context, done, previous, std::move(stored));
                    });
            });
        });
}

void WriteQueue::savePlayQueue(const QStringList &songIds, int currentIndex, qint64 positionMs, QObject *context, Done done)
{
    const auto store = [this, songIds, currentIndex, positionMs, context](Done answer) {
        addRow(
            [=](WriteQueueStore &queue) {
                return queue.addPlayQueue(songIds, currentIndex, positionMs, now());
            },
            context,
            std::move(answer));
    };
    if (queueNow()) {
        store(std::move(done));
        return;
    }
    m_client->savePlayQueue(songIds, currentIndex, positionMs, this, [this, store, context = QPointer<QObject>(context), done = std::move(done)](ApiResult<Nothing> result) {
        if (result.ok() || !result.error().isConnectionFailure()) {
            callBack(context, done, std::move(result));
            return;
        }
        store([this, done, context](ApiResult<Nothing> stored) {
            if (stored.ok()) {
                scheduleRetry();
            }
            callBack(context, done, std::move(stored));
        });
    });
}

void WriteQueue::adoptScrobbles(const QList<Play> &plays, QObject *context, std::function<void(bool)> done)
{
    runStore(
        [plays](LibraryStore &, WriteQueueStore &queue) {
            for (const Play &play : plays) {
                if (!queue.addScrobble(play.songId, play.playedAtMs, now())) {
                    return false;
                }
            }
            return true;
        },
        [context = QPointer<QObject>(context), done = std::move(done)](bool ok) {
            callBack(context, done, ok);
        });
}

// The flush.

void WriteQueue::flush()
{
    if (m_flushing || m_mode->isOffline()) {
        return;
    }
    m_retryTimer.stop();
    m_flushing = true;
    flushFrom(0);
}

void WriteQueue::finishFlush()
{
    m_flushing = false;
    refreshCounts();
    Q_EMIT flushFinished();
}

void WriteQueue::flushFrom(qint64 afterId)
{
    if (m_mode->isOffline()) {
        finishFlush();
        return;
    }
    m_library->run<QList<WriteRow>>(
        [afterId](LibraryStore &store) {
            WriteQueueStore queue(store);
            queue.prune(now());
            return queue.rowsAfter(afterId, 1);
        },
        this,
        [this](QList<WriteRow> rows) {
            if (rows.isEmpty()) {
                finishFlush();
                return;
            }
            const WriteRow row = rows.first();
            send(row, [this, row](ApiResult<Nothing> result) {
                handleRowResult(row, result);
            });
        });
}

void WriteQueue::send(const WriteRow &row, const Done &answer)
{
    const QJsonObject &payload = row.payload;
    switch (row.kind) {
    case WriteKind::Scrobble:
        m_client->scrobble(payload.value(QStringLiteral("song")).toString(), static_cast<qint64>(payload.value(QStringLiteral("time")).toDouble()), true, this, answer);
        break;
    case WriteKind::Star:
    case WriteKind::Unstar:
        m_client->setStarred(static_cast<ItemKind>(payload.value(QStringLiteral("itemKind")).toInt()), payload.value(QStringLiteral("item")).toString(),
                             row.kind == WriteKind::Star, this, answer);
        break;
    case WriteKind::Rating:
        m_client->setRating(payload.value(QStringLiteral("song")).toString(), payload.value(QStringLiteral("rating")).toInt(), this, answer);
        break;
    case WriteKind::PlayQueue: {
        QStringList ids;
        for (const QJsonValue &id : payload.value(QStringLiteral("songs")).toArray()) {
            ids.append(id.toString());
        }
        m_client->savePlayQueue(ids, payload.value(QStringLiteral("index")).toInt(), static_cast<qint64>(payload.value(QStringLiteral("position")).toDouble()), this, answer);
        break;
    }
    }
}

void WriteQueue::handleRowResult(const WriteRow &row, const ApiResult<Nothing> &result)
{
    // What happens to the row: it goes, or it stays and the flush goes on with the next row, or it stays and the flush stops.
    enum class Fate { Remove, KeepAndGoOn, KeepAndStop };
    Fate fate = Fate::Remove;
    QString code;
    bool refused = false;
    if (!result.ok()) {
        const ApiError &error = result.error();
        code = codeOf(error);
        if (error.kind == ApiError::Kind::Server) {
            // The server answered. Not found is final. Another refusal gets a few tries in all.
            refused = true;
            fate = error.code == kNotFoundCode || row.attempts + 1 >= kMaxAttempts ? Fate::Remove : Fate::KeepAndGoOn;
            if (fate == Fate::Remove) {
                Q_EMIT rowDropped(row.kind, error);
            }
        } else {
            fate = Fate::KeepAndStop;
        }
    }
    runStore(
        [row, fate, code, refused](LibraryStore &, WriteQueueStore &queue) {
            if (fate == Fate::Remove) {
                return queue.remove(row.id);
            }
            return queue.recordFailure(row.id, code, refused);
        },
        [this, row, result, fate](bool stored) {
            if (result.ok() && row.kind == WriteKind::Scrobble) {
                Q_EMIT scrobbleSubmitted(row.payload.value(QStringLiteral("song")).toString(), static_cast<qint64>(row.payload.value(QStringLiteral("time")).toDouble()));
            }
            if (fate == Fate::KeepAndStop || !stored) {
                finishFlush();
                if (fate == Fate::KeepAndStop && result.error().kind != ApiError::Kind::Offline) {
                    scheduleRetry();
                }
                return;
            }
            QTimer::singleShot(m_gapMs, this, [this, id = row.id]() {
                flushFrom(id);
            });
        });
}
} // namespace Araeplay
