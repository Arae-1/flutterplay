// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/playhistorystore.h"

#include <QSqlDatabase>
#include <QSqlQuery>

namespace Araeplay
{
namespace
{
// A null QString is stored as NULL. The columns for text do not allow NULL, so bind a QString as a value that is never null.
QString text(const QString &value)
{
    return value.isNull() ? QString(QLatin1String("")) : value;
}

/// The ORDER BY of a sort order. The tie order is the same for all fields: the newest play first.
QString orderOf(const SortSpec &sort)
{
    const QString direction = QLatin1String(sort.descending ? " DESC" : " ASC");
    const QString &field = sort.field;
    if (field == SortField::Title) {
        return QStringLiteral("title_key%1, id DESC").arg(direction);
    }
    if (field == SortField::Artist) {
        return QStringLiteral("artist_key%1, album_key, title_key, id DESC").arg(direction);
    }
    if (field == SortField::Album) {
        return QStringLiteral("album_key%1, title_key, id DESC").arg(direction);
    }
    if (field == SortField::Year) {
        // A song with no year comes last in both directions.
        return QStringLiteral("(year = 0), year%1, title_key, id DESC").arg(direction);
    }
    if (field == SortField::Duration) {
        return QStringLiteral("duration_ms%1, title_key, id DESC").arg(direction);
    }
    // The time, and an unknown field: the newest play first for the descending order.
    return QStringLiteral("played_at%1, id%1").arg(direction);
}
} // namespace

bool PlayHistoryStore::add(const Song &song, qint64 playedAtMs)
{
    QSqlDatabase database = m_library.connection();
    if (!database.transaction()) {
        return false;
    }
    bool ok = false;
    {
        QSqlQuery insert(database);
        insert.prepare(QStringLiteral("INSERT INTO play_history(played_at, song_id, title, album_id, album_name, artist_id, artist_name, duration_ms, year, "
                                      "cover_art_id, title_key, artist_key, album_key) VALUES(?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"));
        insert.addBindValue(playedAtMs);
        insert.addBindValue(text(song.id));
        insert.addBindValue(text(song.title));
        insert.addBindValue(text(song.albumId));
        insert.addBindValue(text(song.albumName));
        insert.addBindValue(text(song.artistId));
        insert.addBindValue(text(song.artistName));
        insert.addBindValue(song.durationMs);
        insert.addBindValue(song.year);
        insert.addBindValue(text(song.coverArtId));
        insert.addBindValue(text(sortText(song.title)));
        insert.addBindValue(text(sortText(song.artistName)));
        insert.addBindValue(text(sortText(song.albumName)));
        ok = insert.exec();
    }
    if (ok) {
        // The rows above the limit are the oldest ones: the numbers grow with the plays.
        QSqlQuery trim(database);
        trim.prepare(QStringLiteral("DELETE FROM play_history WHERE id <= (SELECT id FROM play_history ORDER BY id DESC LIMIT 1 OFFSET ?)"));
        trim.addBindValue(kMaxEntries);
        ok = trim.exec();
    }
    if (!ok) {
        database.rollback();
        return false;
    }
    return database.commit();
}

QList<PlayHistoryEntry> PlayHistoryStore::entries(const SortSpec &sort) const
{
    QList<PlayHistoryEntry> entries;
    QSqlQuery query(m_library.connection());
    query.setForwardOnly(true);
    if (!query.exec(QStringLiteral("SELECT id, played_at, song_id, title, album_id, album_name, artist_id, artist_name, duration_ms, year, cover_art_id "
                                   "FROM play_history ORDER BY ")
                    + orderOf(sort))) {
        return entries;
    }
    while (query.next()) {
        PlayHistoryEntry entry;
        entry.id = query.value(0).toLongLong();
        entry.playedAtMs = query.value(1).toLongLong();
        entry.song.id = query.value(2).toString();
        entry.song.title = query.value(3).toString();
        entry.song.albumId = query.value(4).toString();
        entry.song.albumName = query.value(5).toString();
        entry.song.artistId = query.value(6).toString();
        entry.song.artistName = query.value(7).toString();
        entry.song.durationMs = query.value(8).toLongLong();
        entry.song.year = query.value(9).toInt();
        entry.song.coverArtId = query.value(10).toString();
        entries.append(entry);
    }
    return entries;
}

int PlayHistoryStore::count() const
{
    QSqlQuery query(m_library.connection());
    return query.exec(QStringLiteral("SELECT COUNT(*) FROM play_history")) && query.next() ? query.value(0).toInt() : 0;
}

bool PlayHistoryStore::clear()
{
    QSqlQuery query(m_library.connection());
    return query.exec(QStringLiteral("DELETE FROM play_history"));
}
} // namespace Araeplay
