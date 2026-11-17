// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/playqueuecopystore.h"

#include <QHash>
#include <QJsonArray>
#include <QJsonDocument>
#include <QSqlQuery>

namespace Araeplay
{
bool PlayQueueCopyStore::save(const PlayQueueCopy &copy)
{
    QSqlQuery query(m_library.connection());
    if (copy.isEmpty()) {
        return query.exec(QStringLiteral("DELETE FROM play_queue_copy"));
    }
    query.prepare(QStringLiteral("INSERT OR REPLACE INTO play_queue_copy(id, song_ids, current_index, position_ms, saved_at) VALUES(1, ?, ?, ?, ?)"));
    query.addBindValue(QString::fromUtf8(QJsonDocument(QJsonArray::fromStringList(copy.songIds)).toJson(QJsonDocument::Compact)));
    query.addBindValue(copy.currentIndex);
    query.addBindValue(copy.positionMs);
    query.addBindValue(copy.savedAtMs);
    return query.exec();
}

PlayQueueCopy PlayQueueCopyStore::load() const
{
    PlayQueueCopy copy;
    QSqlQuery query(m_library.connection());
    query.setForwardOnly(true);
    if (!query.exec(QStringLiteral("SELECT song_ids, current_index, position_ms, saved_at FROM play_queue_copy WHERE id = 1")) || !query.next()) {
        return copy;
    }
    const QJsonDocument document = QJsonDocument::fromJson(query.value(0).toString().toUtf8());
    if (!document.isArray()) {
        return copy;
    }
    for (const QJsonValue &id : document.array()) {
        if (!id.isString() || id.toString().isEmpty()) {
            return PlayQueueCopy();
        }
        copy.songIds.append(id.toString());
    }
    copy.currentIndex = query.value(1).toInt();
    copy.positionMs = qMax<qint64>(0, query.value(2).toLongLong());
    copy.savedAtMs = query.value(3).toLongLong();
    return copy;
}

ServerPlayQueue PlayQueueCopyStore::toQueue(const PlayQueueCopy &copy, const QList<Song> &known)
{
    QHash<QString, Song> byId;
    for (const Song &song : known) {
        byId.insert(song.id, song);
    }
    ServerPlayQueue queue;
    // The index of the first kept song at or after the current index. It stays -1 when no song is kept after it.
    int next = -1;
    bool currentKept = false;
    for (int i = 0; i < copy.songIds.size(); ++i) {
        const auto it = byId.constFind(copy.songIds.at(i));
        if (it == byId.cend()) {
            continue;
        }
        if (i >= copy.currentIndex && next < 0) {
            next = int(queue.songs.size());
            currentKept = i == copy.currentIndex;
        }
        queue.songs.append(it.value());
    }
    if (queue.songs.isEmpty()) {
        return queue;
    }
    // Without a kept song at or after the current one, the last kept song is the current song.
    queue.currentIndex = next >= 0 ? next : int(queue.songs.size()) - 1;
    queue.positionMs = currentKept ? copy.positionMs : 0;
    return queue;
}
} // namespace Araeplay
