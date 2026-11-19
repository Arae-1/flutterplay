// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/artistinfostore.h"

#include <QJsonArray>
#include <QJsonDocument>
#include <QSqlQuery>

namespace Araeplay
{
bool ArtistInfoStore::save(const QString &artistId, const ArtistInfo &info, qint64 fetchedAtMs)
{
    QJsonArray ids;
    for (const Artist &artist : info.similarArtists) {
        ids.append(artist.id);
    }
    QSqlQuery query(m_library.connection());
    query.prepare(QStringLiteral("INSERT OR REPLACE INTO artist_info(artist_id, biography, last_fm_url, musicbrainz_id, similar_ids, fetched_at) "
                                 "VALUES(?, ?, ?, ?, ?, ?)"));
    // A null QString is stored as NULL. The columns do not allow NULL, so bind a QString that is never null.
    const auto text = [](const QString &value) {
        return value.isNull() ? QString(QLatin1String("")) : value;
    };
    query.addBindValue(artistId);
    query.addBindValue(text(info.biography));
    query.addBindValue(text(info.lastFmUrl));
    query.addBindValue(text(info.musicBrainzId));
    query.addBindValue(QString::fromUtf8(QJsonDocument(ids).toJson(QJsonDocument::Compact)));
    query.addBindValue(fetchedAtMs);
    return query.exec();
}

StoredArtistInfo ArtistInfoStore::load(const QString &artistId) const
{
    StoredArtistInfo stored;
    QSqlQuery query(m_library.connection());
    query.setForwardOnly(true);
    query.prepare(QStringLiteral("SELECT biography, last_fm_url, musicbrainz_id, similar_ids, fetched_at FROM artist_info WHERE artist_id = ?"));
    query.addBindValue(artistId);
    if (!query.exec() || !query.next()) {
        return stored;
    }
    const QJsonDocument document = QJsonDocument::fromJson(query.value(3).toString().toUtf8());
    if (!document.isArray()) {
        return stored;
    }
    for (const QJsonValue &id : document.array()) {
        if (!id.isString() || id.toString().isEmpty()) {
            return StoredArtistInfo();
        }
        stored.similarIds.append(id.toString());
    }
    stored.biography = query.value(0).toString();
    stored.lastFmUrl = query.value(1).toString();
    stored.musicBrainzId = query.value(2).toString();
    stored.fetchedAtMs = query.value(4).toLongLong();
    return stored;
}
} // namespace Araeplay
