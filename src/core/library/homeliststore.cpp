// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/homeliststore.h"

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
} // namespace

bool HomeListStore::save(const QString &kind, const QList<Album> &albums, qint64 fetchedAtMs)
{
    QSqlDatabase database = m_library.connection();
    if (!database.transaction()) {
        return false;
    }
    bool ok = true;
    {
        QSqlQuery remove(database);
        remove.prepare(QStringLiteral("DELETE FROM home_list WHERE kind = ?"));
        remove.addBindValue(kind);
        ok = remove.exec();
    }
    if (ok && !albums.isEmpty()) {
        QSqlQuery insert(database);
        insert.prepare(QStringLiteral("INSERT INTO home_list(kind, position, id, name, artist_id, artist_name, year, genre, song_count, duration_ms, "
                                      "cover_art_id, starred_at, rating) VALUES(?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"));
        for (int position = 0; ok && position < albums.size(); ++position) {
            const Album &album = albums.at(position);
            insert.bindValue(0, kind);
            insert.bindValue(1, position);
            insert.bindValue(2, text(album.id));
            insert.bindValue(3, text(album.name));
            insert.bindValue(4, text(album.artistId));
            insert.bindValue(5, text(album.artistName));
            insert.bindValue(6, album.year);
            insert.bindValue(7, text(album.genre));
            insert.bindValue(8, album.songCount);
            insert.bindValue(9, album.durationMs);
            insert.bindValue(10, text(album.coverArtId));
            insert.bindValue(11, text(album.starredAt));
            insert.bindValue(12, album.rating);
            ok = insert.exec();
        }
    }
    if (ok) {
        QSqlQuery state(database);
        state.prepare(QStringLiteral("INSERT OR REPLACE INTO home_list_state(kind, fetched_at) VALUES(?, ?)"));
        state.addBindValue(kind);
        state.addBindValue(fetchedAtMs);
        ok = state.exec();
    }
    if (!ok) {
        database.rollback();
        return false;
    }
    return database.commit();
}

HomeList HomeListStore::load(const QString &kind) const
{
    HomeList list;
    QSqlQuery state(m_library.connection());
    state.prepare(QStringLiteral("SELECT fetched_at FROM home_list_state WHERE kind = ?"));
    state.addBindValue(kind);
    if (!state.exec() || !state.next()) {
        return list;
    }
    list.fetchedAtMs = state.value(0).toLongLong();
    state.finish();

    QSqlQuery query(m_library.connection());
    query.setForwardOnly(true);
    query.prepare(QStringLiteral("SELECT id, name, artist_id, artist_name, year, genre, song_count, duration_ms, cover_art_id, starred_at, rating "
                                 "FROM home_list WHERE kind = ? ORDER BY position"));
    query.addBindValue(kind);
    if (!query.exec()) {
        return HomeList();
    }
    while (query.next()) {
        Album album;
        album.id = query.value(0).toString();
        album.name = query.value(1).toString();
        album.artistId = query.value(2).toString();
        album.artistName = query.value(3).toString();
        album.year = query.value(4).toInt();
        album.genre = query.value(5).toString();
        album.songCount = query.value(6).toInt();
        album.durationMs = query.value(7).toLongLong();
        album.coverArtId = query.value(8).toString();
        album.starredAt = query.value(9).toString();
        album.rating = query.value(10).toInt();
        list.albums.append(album);
    }
    return list;
}
} // namespace Araeplay
