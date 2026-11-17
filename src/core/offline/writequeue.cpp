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
    dropUnanswered();
    refreshCounts();
}

void WriteQueue::dropUnanswered()
{
    // The job runs before any flush: the database thread does its jobs in order.
    m_library->run<int>(
        [](LibraryStore &store) {
            return WriteQueueStore(store).removeUnansweredScrobbles();
        },
        this,
        [this](int dropped) {
            if (dropped != 0) {
                refreshCounts();
            }
            if (dropped > 0) {
                Q_EMIT scrobblesDropped(dropped);
            }
        });
}

void WriteQueue::closeForQuit()
{
    m_closing = true;
    m_retryTimer.stop();
}

void WriteQueue::scrobbleCallBegan()
{
    ++m_scrobblesInFlight;
}

void WriteQueue::scrobbleCallEnded()
{
    if (--m_scrobblesInFlight == 0) {
        Q_EMIT scrobblesSettled();
    }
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
    if (!m_mode->isOffline() && !m_closing) {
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
    scrobbleCallBegan();
    m_client->scrobble(songId, playedAtMs, true, this, [this, songId, playedAtMs, context = QPointer<QObject>(context), store, done = std::move(done)](ApiResult<Nothing> result) {
        if (result.ok()) {
            scrobbleCallEnded();
            Q_EMIT scrobbleSubmitted(songId, playedAtMs);
            callBack(context, done, std::move(result));
            return;
        }
        // An answer of the API is final. Every other failure keeps the play for a new try.
        if (result.error().kind == ApiError::Kind::Server) {
            scrobbleCallEnded();
            callBack(context, done, std::move(result));
            return;
        }
        store([this, done, context](ApiResult<Nothing> stored) {
            if (stored.ok()) {
                scheduleRetry();
            }
            scrobbleCallEnded();
            callBack(context, done, std::move(stored));
        });
    });
}

void WriteQueue::setStarred(ItemKind kind, const QString &itemId, bool starred, const QString &starredAt, QObject *context,
                            std::function<void(QString, ApiResult<Nothing>)> done)
{
    auto mark = std::make_shared<Mark>();
    mark->key = QStringLiteral("star:%1:%2").arg(static_cast<int>(kind)).arg(itemId);
    mark->value = starredAt;
    mark->read = [kind, itemId](LibraryStore &store) {
        return QVariant(store.starredAt(kind, itemId));
    };
    mark->write = [kind, itemId, starredAt](LibraryStore &store) {
        return store.setStarredAt(kind, itemId, starredAt);
    };
    mark->addRow = [kind, itemId, starred](WriteQueueStore &queue) {
        return queue.addStar(kind, itemId, starred, now());
    };
    mark->send = [this, kind, itemId, starred](Done answer) {
        m_client->setStarred(kind, itemId, starred, this, std::move(answer));
    };
    mark->finish = [context = QPointer<QObject>(context), done = std::move(done)](const QVariant &confirmed, ApiResult<Nothing> result) {
        callBack(context, done, confirmed.toString(), std::move(result));
    };
    changeMark(mark);
}

void WriteQueue::setRating(const QString &songId, int rating, QObject *context, std::function<void(int, ApiResult<Nothing>)> done)
{
    auto mark = std::make_shared<Mark>();
    mark->key = QStringLiteral("rating:%1").arg(songId);
    mark->value = rating;
    mark->read = [songId](LibraryStore &store) {
        return QVariant(store.songRating(songId));
    };
    mark->write = [songId, rating](LibraryStore &store) {
        return store.setSongRating(songId, rating);
    };
    mark->addRow = [songId, rating](WriteQueueStore &queue) {
        return queue.addRating(songId, rating, now());
    };
    mark->send = [this, songId, rating](Done answer) {
        m_client->setRating(songId, rating, this, std::move(answer));
    };
    mark->finish = [context = QPointer<QObject>(context), done = std::move(done)](const QVariant &confirmed, ApiResult<Nothing> result) {
        callBack(context, done, confirmed.toInt(), std::move(result));
    };
    changeMark(mark);
}

// Marks. All the state of the slots is used on the thread of this object only. The database thread runs the "read", "write", and "addRow" functions.

void WriteQueue::changeMark(const MarkPtr &mark)
{
    mark->seq = ++m_markSeq;
    const bool queued = queueNow();
    MarkPtr replaced;
    bool takesTheSlot = false;
    auto slot = m_slots.find(mark->key);
    if (slot != m_slots.end()) {
        // A call for this item is in flight. This change is the newest, and a change that waited is out of date.
        slot->latest = mark->seq;
        replaced = std::move(slot->held);
        slot->held.reset();
        if (!queued) {
            slot->held = mark;
        }
    } else if (!queued) {
        Slot &fresh = m_slots[mark->key];
        fresh.latest = mark->seq;
        takesTheSlot = true;
    }
    if (replaced) {
        finishMark(replaced, m_slots.value(mark->key).confirmed, ApiResult<Nothing>(Nothing()));
    }
    // The cache has the value of the user at once, also when the call waits. The row of the queue goes with it when the application is offline.
    m_library->run<MarkChange>(
        [mark, queued](LibraryStore &store) {
            MarkChange change;
            change.previous = mark->read(store);
            WriteQueueStore queue(store);
            change.ok = WriteQueueStore::atomically(store, [&]() {
                return mark->write(store) && (!queued || mark->addRow(queue));
            });
            return change;
        },
        this,
        [this, mark, queued, takesTheSlot](MarkChange change) {
            markWritten(mark, queued, takesTheSlot, change);
        });
}

void WriteQueue::markWritten(const MarkPtr &mark, bool queued, bool takesTheSlot, const MarkChange &change)
{
    m_library->notifyChanged();
    if (!change.ok) {
        // The change never took effect. A change that went out already is not undone here.
        if (mark->started) {
            return;
        }
        auto slot = m_slots.find(mark->key);
        if (slot != m_slots.end() && slot->held == mark) {
            slot->held.reset();
        }
        finishMark(mark, slot != m_slots.end() ? slot->confirmed : change.previous, ApiResult<Nothing>(ApiError{ApiError::Kind::Storage, QStringLiteral("The library cache cannot be written."), 0}));
        if (takesTheSlot) {
            releaseSlot(mark->key);
        }
        return;
    }
    if (queued) {
        mark->started = true;
        refreshCounts();
        finishMark(mark, change.previous, ApiResult<Nothing>(Nothing()));
        return;
    }
    if (takesTheSlot) {
        // The cache had the value of the server before this change: no change of this item was in flight.
        m_slots[mark->key].confirmed = change.previous;
        sendMark(mark);
    }
}

void WriteQueue::sendMark(const MarkPtr &mark)
{
    mark->started = true;
    mark->send([this, mark](ApiResult<Nothing> result) {
        markAnswered(mark, result);
    });
}

void WriteQueue::markAnswered(const MarkPtr &mark, const ApiResult<Nothing> &result)
{
    const QString key = mark->key;
    Slot &slot = m_slots[key];
    // A newer change exists: it waits, or it is in the queue of rows. It decides what the item shows and what the server gets.
    const bool newer = slot.latest != mark->seq;
    if (result.ok()) {
        slot.confirmed = mark->value;
    }
    const QVariant confirmed = slot.confirmed;
    const bool keepForLater = !result.ok() && (result.error().isConnectionFailure() || result.error().kind == ApiError::Kind::Offline);
    if (!keepForLater || newer) {
        finishMark(mark, confirmed, newer && !result.ok() ? ApiResult<Nothing>(Nothing()) : result);
        releaseSlot(key);
        return;
    }
    addRow(mark->addRow, this, [this, mark, key, confirmed](ApiResult<Nothing> stored) {
        if (stored.ok()) {
            // The row is the older choice if a newer one came while the row was stored. The newer one then goes to the queue too.
            m_slots[key].rowStored = true;
            scheduleRetry();
        }
        finishMark(mark, confirmed, std::move(stored));
        releaseSlot(key);
    });
}

void WriteQueue::releaseSlot(const QString &key)
{
    auto slot = m_slots.find(key);
    if (slot == m_slots.end()) {
        return;
    }
    const MarkPtr next = std::move(slot->held);
    slot->held.reset();
    if (!next) {
        m_slots.erase(slot);
        return;
    }
    if (queueNow() || slot->rowStored) {
        // A row for this item waits, or the application is offline: the newer choice replaces the row, and the flush sends it.
        next->started = true;
        const QVariant confirmed = slot->confirmed;
        addRow(next->addRow, this, [this, next, key, confirmed](ApiResult<Nothing> stored) {
            if (stored.ok()) {
                scheduleRetry();
            }
            finishMark(next, confirmed, std::move(stored));
            releaseSlot(key);
        });
        return;
    }
    sendMark(next);
}

void WriteQueue::finishMark(const MarkPtr &mark, const QVariant &confirmed, ApiResult<Nothing> result)
{
    if (!mark->finished) {
        mark->finished = true;
        mark->finish(confirmed, std::move(result));
    }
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
    if (m_mode->isOffline() || m_closing) {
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
            const auto sendRow = [this, row]() {
                send(row, [this, row](ApiResult<Nothing> result) {
                    handleRowResult(row, result);
                });
            };
            if (row.kind != WriteKind::Scrobble) {
                // The server takes the same star, rating, or play queue twice without harm.
                sendRow();
                return;
            }
            // The mark is on disk before the call goes out. See the section "Plays in flight".
            scrobbleCallBegan();
            m_library->run<bool>(
                [id = row.id](LibraryStore &store) {
                    return WriteQueueStore(store).markSending(id, now());
                },
                this,
                [this, row, sendRow](bool marked) {
                    if (!marked) {
                        // Without the mark the queue cannot promise to send the play once. It keeps the row and stops.
                        scrobbleCallEnded();
                        Q_EMIT storageFailed(QStringLiteral("The queue of writes cannot be stored."));
                        finishFlush();
                        return;
                    }
                    sendRow();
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
            if (row.kind == WriteKind::Scrobble) {
                scrobbleCallEnded();
            }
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
