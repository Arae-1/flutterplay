// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/offline/writequeuestore.h"

#include <QJsonArray>
#include <QJsonDocument>
#include <QSqlQuery>

namespace Araeplay
{
namespace
{
int number(WriteKind kind)
{
    return static_cast<int>(kind);
}

} // namespace

bool WriteQueueStore::atomically(LibraryStore &library, const std::function<bool()> &body)
{
    QSqlQuery query(library.connection());
    if (!query.exec(QStringLiteral("SAVEPOINT write_queue"))) {
        return false;
    }
    if (body()) {
        return query.exec(QStringLiteral("RELEASE write_queue"));
    }
    query.exec(QStringLiteral("ROLLBACK TO write_queue"));
    query.exec(QStringLiteral("RELEASE write_queue"));
    return false;
}

bool WriteQueueStore::exec(const QString &sql, const QVariantList &binds) const
{
    QSqlQuery query(m_library.connection());
    query.prepare(sql);
    for (const QVariant &value : binds) {
        query.addBindValue(value);
    }
    return query.exec();
}

bool WriteQueueStore::insert(WriteKind kind, const QString &key, const QJsonObject &payload, qint64 nowMs, bool replaceSameKey)
{
    return atomically(m_library, [&]() {
        if (replaceSameKey) {
            // A star and an unstar of one item replace each other, so the kinds are not part of the match.
            const bool starFamily = kind == WriteKind::Star || kind == WriteKind::Unstar;
            const QString kinds = starFamily ? QStringLiteral("kind IN (1, 2)") : QStringLiteral("kind = %1").arg(number(kind));
            if (!exec(QStringLiteral("DELETE FROM write_queue WHERE %1 AND key = ?").arg(kinds), {key})) {
                return false;
            }
        } else {
            QSqlQuery query(m_library.connection());
            query.prepare(QStringLiteral("SELECT 1 FROM write_queue WHERE kind = ? AND key = ? LIMIT 1"));
            query.addBindValue(number(kind));
            query.addBindValue(key);
            if (!query.exec()) {
                return false;
            }
            if (query.next()) {
                return true; // A duplicate.
            }
        }
        const QString text = QString::fromUtf8(QJsonDocument(payload).toJson(QJsonDocument::Compact));
        return exec(QStringLiteral("INSERT INTO write_queue(kind, key, payload, created_at) VALUES(?, ?, ?, ?)"), {number(kind), key, text, nowMs});
    }) && prune(nowMs) >= 0;
}

bool WriteQueueStore::addScrobble(const QString &songId, qint64 playedAtMs, qint64 nowMs)
{
    const QJsonObject payload{{QStringLiteral("song"), songId}, {QStringLiteral("time"), playedAtMs}};
    return insert(WriteKind::Scrobble, songId + QLatin1Char('@') + QString::number(playedAtMs), payload, nowMs, false);
}

bool WriteQueueStore::addStar(ItemKind kind, const QString &itemId, bool starred, qint64 nowMs)
{
    const QJsonObject payload{{QStringLiteral("item"), itemId}, {QStringLiteral("itemKind"), static_cast<int>(kind)}};
    return insert(starred ? WriteKind::Star : WriteKind::Unstar, QString::number(static_cast<int>(kind)) + QLatin1Char(':') + itemId, payload, nowMs, true);
}

bool WriteQueueStore::addRating(const QString &songId, int rating, qint64 nowMs)
{
    const QJsonObject payload{{QStringLiteral("song"), songId}, {QStringLiteral("rating"), rating}};
    return insert(WriteKind::Rating, songId, payload, nowMs, true);
}

bool WriteQueueStore::addPlayQueue(const QStringList &songIds, int currentIndex, qint64 positionMs, qint64 nowMs)
{
    const QJsonObject payload{{QStringLiteral("songs"), QJsonArray::fromStringList(songIds)},
                              {QStringLiteral("index"), currentIndex},
                              {QStringLiteral("position"), positionMs}};
    // The key is a fixed text: a null text would be stored as NULL, which the column does not allow.
    return insert(WriteKind::PlayQueue, QStringLiteral("queue"), payload, nowMs, true);
}

QList<WriteRow> WriteQueueStore::rowsAfter(qint64 afterId, int limit) const
{
    QList<WriteRow> rows;
    QSqlQuery query(m_library.connection());
    query.setForwardOnly(true);
    query.prepare(QStringLiteral("SELECT id, kind, payload, created_at, attempts, last_error, sending_since FROM write_queue WHERE id > ? ORDER BY id LIMIT ?"));
    query.addBindValue(afterId);
    query.addBindValue(limit);
    if (!query.exec()) {
        return rows;
    }
    while (query.next()) {
        WriteRow row;
        row.id = query.value(0).toLongLong();
        row.kind = static_cast<WriteKind>(query.value(1).toInt());
        row.payload = QJsonDocument::fromJson(query.value(2).toString().toUtf8()).object();
        row.createdAt = query.value(3).toLongLong();
        row.attempts = query.value(4).toInt();
        row.lastError = query.value(5).toString();
        row.sendingSince = query.value(6).toLongLong();
        rows.append(row);
    }
    return rows;
}

bool WriteQueueStore::remove(qint64 id)
{
    return exec(QStringLiteral("DELETE FROM write_queue WHERE id = ?"), {id});
}

bool WriteQueueStore::markSending(qint64 id, qint64 nowMs)
{
    return exec(QStringLiteral("UPDATE write_queue SET sending_since = ? WHERE id = ?"), {nowMs, id});
}

int WriteQueueStore::removeUnansweredScrobbles()
{
    const int before = counts().total;
    return exec(QStringLiteral("DELETE FROM write_queue WHERE kind = 0 AND sending_since IS NOT NULL")) ? before - counts().total : -1;
}

bool WriteQueueStore::recordFailure(qint64 id, const QString &code, bool refused)
{
    return exec(QStringLiteral("UPDATE write_queue SET attempts = attempts + ?, last_error = ?, sending_since = NULL WHERE id = ?"), {refused ? 1 : 0, code, id});
}

int WriteQueueStore::prune(qint64 nowMs, qint64 maxAgeMs, int maxRows)
{
    const int before = counts().total;
    const bool ok = atomically(m_library, [&]() {
        if (!exec(QStringLiteral("DELETE FROM write_queue WHERE created_at < ?"), {nowMs - maxAgeMs})) {
            return false;
        }
        const int excess = counts().total - maxRows;
        if (excess <= 0) {
            return true;
        }
        // The oldest scrobbles go first. A queue of a few star rows and one play queue never has more than a few hundred rows,
        // but the limit holds for all kinds, so the other rows go next.
        if (!exec(QStringLiteral("DELETE FROM write_queue WHERE id IN (SELECT id FROM write_queue WHERE kind = 0 ORDER BY id LIMIT ?)"), {excess})) {
            return false;
        }
        const int left = counts().total - maxRows;
        return left <= 0 || exec(QStringLiteral("DELETE FROM write_queue WHERE id IN (SELECT id FROM write_queue ORDER BY id LIMIT ?)"), {left});
    });
    return ok ? before - counts().total : -1;
}

WriteCounts WriteQueueStore::counts() const
{
    WriteCounts counts;
    QSqlQuery query(m_library.connection());
    if (query.exec(QStringLiteral("SELECT COUNT(*), COALESCE(SUM(kind = 0), 0) FROM write_queue")) && query.next()) {
        counts.total = query.value(0).toInt();
        counts.scrobbles = query.value(1).toInt();
    }
    return counts;
}
} // namespace Araeplay
