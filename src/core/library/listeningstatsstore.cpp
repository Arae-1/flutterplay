// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/listeningstatsstore.h"

#include <QDate>
#include <QDateTime>
#include <QHash>
#include <QMap>
#include <QSqlDatabase>
#include <QSqlQuery>

namespace Araeplay
{
namespace
{
constexpr int kMaxFilledDays = 400;

/// Build a WHERE clause for played_at bounds and bind the parameter values in order.
QString timeFilter(qint64 sinceMs, qint64 untilMs, const QString &extraCondition, QVariantList &binds)
{
    QStringList clauses;
    if (!extraCondition.isEmpty()) {
        clauses.append(extraCondition);
    }
    if (sinceMs > 0) {
        clauses.append(QStringLiteral("played_at >= ?"));
        binds.append(sinceMs);
    }
    if (untilMs > 0) {
        clauses.append(QStringLiteral("played_at <= ?"));
        binds.append(untilMs);
    }
    return clauses.isEmpty() ? QString() : QStringLiteral(" WHERE ") + clauses.join(QStringLiteral(" AND "));
}

/// Bind all parameters in order on a prepared query.
void bindAll(QSqlQuery &query, const QVariantList &binds)
{
    for (const QVariant &value : binds) {
        query.addBindValue(value);
    }
}
} // namespace

ListeningSummary ListeningStatsStore::summary(qint64 sinceMs, qint64 untilMs) const
{
    ListeningSummary result;
    QVariantList binds;
    const QString filter = timeFilter(sinceMs, untilMs, {}, binds);

    QSqlQuery query(m_library.connection());
    query.setForwardOnly(true);
    query.prepare(
        QStringLiteral("SELECT COUNT(*), COALESCE(SUM(MAX(0, duration_ms)), 0), "
                       "COUNT(DISTINCT NULLIF(CASE WHEN song_id <> '' THEN song_id ELSE title END, '')), "
                       "COUNT(DISTINCT NULLIF(CASE WHEN album_id <> '' THEN album_id ELSE album_name END, '')), "
                       "COUNT(DISTINCT NULLIF(CASE WHEN artist_id <> '' THEN artist_id ELSE artist_name END, '')) "
                       "FROM play_history")
        + filter);
    bindAll(query, binds);
    if (!query.exec() || !query.next()) {
        return result;
    }
    result.totalPlays = query.value(0).toInt();
    result.totalDurationMs = query.value(1).toLongLong();
    result.uniqueSongs = query.value(2).toInt();
    result.uniqueAlbums = query.value(3).toInt();
    result.uniqueArtists = query.value(4).toInt();
    return result;
}

QList<TopArtistStat> ListeningStatsStore::topArtists(qint64 sinceMs, int limit, qint64 untilMs) const
{
    QList<TopArtistStat> items;
    if (limit <= 0) {
        return items;
    }
    QVariantList binds;
    const QString filter = timeFilter(sinceMs, untilMs, QStringLiteral("(artist_id <> '' OR artist_name <> '')"), binds);
    binds.append(limit);

    QSqlQuery query(m_library.connection());
    query.setForwardOnly(true);
    query.prepare(
        QStringLiteral("SELECT artist_id, artist_name, COUNT(*) AS play_count, "
                       "COALESCE(SUM(MAX(0, duration_ms)), 0) AS total_duration_ms, MAX(id) "
                       "FROM play_history")
        + filter
        + QStringLiteral(" GROUP BY CASE WHEN artist_id <> '' THEN artist_id ELSE artist_name END "
                         "ORDER BY play_count DESC, total_duration_ms DESC, artist_name COLLATE NOCASE ASC "
                         "LIMIT ?"));
    bindAll(query, binds);
    if (!query.exec()) {
        return items;
    }
    while (query.next()) {
        TopArtistStat stat;
        stat.artistId = query.value(0).toString();
        stat.artistName = query.value(1).toString();
        stat.playCount = query.value(2).toInt();
        stat.totalDurationMs = query.value(3).toLongLong();
        items.append(stat);
    }
    return items;
}

QList<TopAlbumStat> ListeningStatsStore::topAlbums(qint64 sinceMs, int limit, qint64 untilMs) const
{
    QList<TopAlbumStat> items;
    if (limit <= 0) {
        return items;
    }
    QVariantList binds;
    const QString filter = timeFilter(sinceMs, untilMs, QStringLiteral("(album_id <> '' OR album_name <> '')"), binds);
    binds.append(limit);

    QSqlQuery query(m_library.connection());
    query.setForwardOnly(true);
    query.prepare(
        QStringLiteral("SELECT album_id, album_name, artist_id, artist_name, cover_art_id, "
                       "COUNT(*) AS play_count, COALESCE(SUM(MAX(0, duration_ms)), 0) AS total_duration_ms, MAX(id) "
                       "FROM play_history")
        + filter
        + QStringLiteral(" GROUP BY CASE WHEN album_id <> '' THEN album_id ELSE album_name END "
                         "ORDER BY play_count DESC, total_duration_ms DESC, album_name COLLATE NOCASE ASC "
                         "LIMIT ?"));
    bindAll(query, binds);
    if (!query.exec()) {
        return items;
    }
    while (query.next()) {
        TopAlbumStat stat;
        stat.albumId = query.value(0).toString();
        stat.albumName = query.value(1).toString();
        stat.artistId = query.value(2).toString();
        stat.artistName = query.value(3).toString();
        stat.coverArtId = query.value(4).toString();
        stat.playCount = query.value(5).toInt();
        stat.totalDurationMs = query.value(6).toLongLong();
        items.append(stat);
    }
    return items;
}

QList<TopSongStat> ListeningStatsStore::topSongs(qint64 sinceMs, int limit, qint64 untilMs) const
{
    QList<TopSongStat> items;
    if (limit <= 0) {
        return items;
    }
    QVariantList binds;
    const QString filter = timeFilter(sinceMs, untilMs, QStringLiteral("(song_id <> '' OR title <> '')"), binds);
    binds.append(limit);

    QSqlQuery query(m_library.connection());
    query.setForwardOnly(true);
    query.prepare(
        QStringLiteral("SELECT song_id, title, album_id, album_name, artist_id, artist_name, cover_art_id, duration_ms, "
                       "COUNT(*) AS play_count, COALESCE(SUM(MAX(0, duration_ms)), 0) AS total_duration_ms, MAX(id) "
                       "FROM play_history")
        + filter
        + QStringLiteral(" GROUP BY CASE WHEN song_id <> '' THEN song_id ELSE title END "
                         "ORDER BY play_count DESC, total_duration_ms DESC, title COLLATE NOCASE ASC "
                         "LIMIT ?"));
    bindAll(query, binds);
    if (!query.exec()) {
        return items;
    }

    QStringList ids;
    while (query.next()) {
        TopSongStat stat;
        stat.songId = query.value(0).toString();
        stat.title = query.value(1).toString();
        stat.albumId = query.value(2).toString();
        stat.albumName = query.value(3).toString();
        stat.artistId = query.value(4).toString();
        stat.artistName = query.value(5).toString();
        stat.coverArtId = query.value(6).toString();
        stat.durationMs = query.value(7).toLongLong();
        stat.playCount = query.value(8).toInt();

        stat.song.id = stat.songId;
        stat.song.title = stat.title;
        stat.song.albumId = stat.albumId;
        stat.song.albumName = stat.albumName;
        stat.song.artistId = stat.artistId;
        stat.song.artistName = stat.artistName;
        stat.song.coverArtId = stat.coverArtId;
        stat.song.durationMs = stat.durationMs;

        if (!stat.songId.isEmpty()) {
            ids.append(stat.songId);
        }
        items.append(stat);
    }

    if (!ids.isEmpty()) {
        ids.removeDuplicates();
        QHash<QString, Song> known;
        for (const Song &song : m_library.songsByIds(ids)) {
            known.insert(song.id, song);
        }
        for (TopSongStat &stat : items) {
            const auto it = known.constFind(stat.songId);
            if (it != known.cend()) {
                stat.song = *it;
                stat.title = it->title;
                stat.albumId = it->albumId;
                stat.albumName = it->albumName;
                stat.artistId = it->artistId;
                stat.artistName = it->artistName;
                stat.coverArtId = it->coverArtId;
                stat.durationMs = it->durationMs;
            }
        }
    }
    return items;
}

QList<DailyPlayCount> ListeningStatsStore::dailyPlays(qint64 sinceMs, qint64 nowMs) const
{
    QVariantList binds;
    const QString filter = timeFilter(sinceMs, nowMs, {}, binds);

    QSqlQuery query(m_library.connection());
    query.setForwardOnly(true);
    query.prepare(QStringLiteral("SELECT played_at FROM play_history") + filter + QStringLiteral(" ORDER BY played_at ASC"));
    bindAll(query, binds);

    QMap<QDate, int> counts;
    if (!query.exec()) {
        return {};
    }
    while (query.next()) {
        const QDate day = QDateTime::fromMSecsSinceEpoch(query.value(0).toLongLong()).date();
        if (day.isValid()) {
            counts[day] += 1;
        }
    }

    QList<DailyPlayCount> result;
    if (sinceMs > 0 && nowMs >= sinceMs) {
        const QDate startDate = QDateTime::fromMSecsSinceEpoch(sinceMs).date();
        const QDate endDate = QDateTime::fromMSecsSinceEpoch(nowMs).date();
        if (startDate.isValid() && endDate.isValid() && startDate <= endDate && startDate.daysTo(endDate) <= kMaxFilledDays) {
            result.reserve(int(startDate.daysTo(endDate)) + 1);
            for (QDate day = startDate; day <= endDate; day = day.addDays(1)) {
                result.append({day.toString(Qt::ISODate), counts.value(day, 0)});
            }
            return result;
        }
    }

    result.reserve(counts.size());
    for (auto it = counts.cbegin(); it != counts.cend(); ++it) {
        result.append({it.key().toString(Qt::ISODate), it.value()});
    }
    return result;
}

ListeningStatsReport ListeningStatsStore::report(qint64 sinceMs, qint64 nowMs, int limit) const
{
    ListeningStatsReport result;
    result.summary = summary(sinceMs, nowMs);
    result.topArtists = topArtists(sinceMs, limit, nowMs);
    result.topAlbums = topAlbums(sinceMs, limit, nowMs);
    result.topSongs = topSongs(sinceMs, limit, nowMs);
    result.dailyPlays = dailyPlays(sinceMs, nowMs);
    return result;
}
} // namespace Araeplay
