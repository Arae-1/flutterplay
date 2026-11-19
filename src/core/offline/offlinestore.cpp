// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/offline/offlinestore.h"

#include <QDateTime>
#include <QJsonArray>
#include <QJsonDocument>
#include <QSqlError>
#include <QSqlQuery>

#include <functional>

namespace Araeplay
{
namespace
{
const char *const kFileColumns =
    "song_id, state, remote, path, size, suffix, content_type, quality, server_size, server_suffix, server_marker, bytes_done, requested_at, "
    "finished_at, error, part_validator";

const QString kIsMember = QStringLiteral("song_id IN (SELECT song_id FROM offline_pin_member)");

qint64 now()
{
    return QDateTime::currentMSecsSinceEpoch();
}

int kindNumber(PinKind kind)
{
    return static_cast<int>(kind);
}

OfflineFile fileFromRow(const QSqlQuery &q)
{
    OfflineFile file;
    file.songId = q.value(0).toString();
    file.state = static_cast<FileState>(q.value(1).toInt());
    file.remote = static_cast<RemoteState>(q.value(2).toInt());
    file.path = q.value(3).toString();
    file.size = q.value(4).toLongLong();
    file.suffix = q.value(5).toString();
    file.contentType = q.value(6).toString();
    file.quality = q.value(7).toString();
    file.server.size = q.value(8).toLongLong();
    file.server.suffix = q.value(9).toString();
    file.server.marker = q.value(10).toString();
    file.bytesDone = q.value(11).toLongLong();
    file.requestedAt = q.value(12).toLongLong();
    file.finishedAt = q.value(13).toLongLong();
    file.error = OfflineError::fromKey(q.value(14).toString());
    file.partValidator = q.value(15).toString();
    return file;
}

const char *const kPinColumns =
    "p.kind, p.item_id, p.name, p.cover_art_id, p.pinned_at, "
    "COUNT(m.song_id), "
    "COALESCE(SUM(f.path <> ''), 0), "
    "COALESCE(SUM(f.state IN (0, 1)), 0), "
    "COALESCE(SUM(f.state = 3), 0), "
    "COALESCE(SUM(f.remote = 1), 0), "
    "COALESCE(SUM(f.remote = 2), 0), "
    "COALESCE(SUM(CASE WHEN f.path <> '' THEN f.size ELSE 0 END), 0)";

const char *const kPinFrom =
    "offline_pin p LEFT JOIN offline_pin_member m ON m.kind = p.kind AND m.item_id = p.item_id "
    "LEFT JOIN offline_file f ON f.song_id = m.song_id";

OfflinePin pinFromRow(const QSqlQuery &q)
{
    OfflinePin pin;
    pin.kind = static_cast<PinKind>(q.value(0).toInt());
    pin.itemId = q.value(1).toString();
    pin.name = q.value(2).toString();
    pin.coverArtId = q.value(3).toString();
    pin.pinnedAt = q.value(4).toLongLong();
    pin.songCount = q.value(5).toInt();
    pin.playableCount = q.value(6).toInt();
    pin.pendingCount = q.value(7).toInt();
    pin.failedCount = q.value(8).toInt();
    pin.changedCount = q.value(9).toInt();
    pin.missingCount = q.value(10).toInt();
    pin.bytes = q.value(11).toLongLong();
    return pin;
}

// A null QString is stored as NULL, but the columns do not allow NULL.
QString text(const QString &value)
{
    return value.isNull() ? QString(QLatin1String("")) : value;
}
} // namespace

OfflineStore::OfflineStore(LibraryStore &library)
    : m_library(library)
{
}

bool OfflineStore::fail(const QString &message)
{
    m_lastError = message;
    return false;
}

bool OfflineStore::exec(const QString &sql, const QVariantList &binds)
{
    QSqlQuery query(m_library.connection());
    if (!query.prepare(sql)) {
        return fail(query.lastError().text());
    }
    for (const QVariant &value : binds) {
        query.addBindValue(value);
    }
    if (!query.exec()) {
        return fail(query.lastError().text());
    }
    return true;
}

bool OfflineStore::transaction(const std::function<bool()> &body)
{
    m_lastError.clear();
    QSqlDatabase db = m_library.connection();
    if (!db.transaction()) {
        return fail(db.lastError().text());
    }
    if (!body()) {
        db.rollback();
        return false;
    }
    if (!db.commit()) {
        return fail(db.lastError().text());
    }
    return true;
}

QStringList OfflineStore::stringColumn(const QString &sql, const QVariantList &binds) const
{
    QStringList values;
    QSqlQuery query(m_library.connection());
    query.setForwardOnly(true);
    if (!query.prepare(sql)) {
        m_lastError = query.lastError().text();
        return values;
    }
    for (const QVariant &value : binds) {
        query.addBindValue(value);
    }
    if (!query.exec()) {
        m_lastError = query.lastError().text();
        return values;
    }
    while (query.next()) {
        values.append(query.value(0).toString());
    }
    return values;
}

QList<OfflineFile> OfflineStore::files(const QString &where, const QVariantList &binds, const QString &tail) const
{
    QList<OfflineFile> result;
    QSqlQuery query(m_library.connection());
    query.setForwardOnly(true);
    if (!query.prepare(QStringLiteral("SELECT %1 FROM offline_file WHERE %2 %3").arg(QLatin1String(kFileColumns), where, tail))) {
        m_lastError = query.lastError().text();
        return result;
    }
    for (const QVariant &value : binds) {
        query.addBindValue(value);
    }
    if (!query.exec()) {
        m_lastError = query.lastError().text();
        return result;
    }
    while (query.next()) {
        result.append(fileFromRow(query));
    }
    return result;
}

// Pins.

bool OfflineStore::replaceMembers(PinKind kind, const QString &itemId, const QStringList &songIds)
{
    const QVariantList key = {kindNumber(kind), itemId};
    if (!exec(QStringLiteral("DELETE FROM offline_pin_member WHERE kind = ? AND item_id = ?"), key)) {
        return false;
    }
    QSqlQuery member(m_library.connection());
    member.prepare(QStringLiteral("INSERT INTO offline_pin_member(kind, item_id, song_id, position) VALUES(?, ?, ?, ?)"));
    QSqlQuery record(m_library.connection());
    record.prepare(QStringLiteral("INSERT OR IGNORE INTO offline_file(song_id, state, remote, path, size, suffix, content_type, quality, server_size, "
                                  "server_suffix, server_marker, bytes_done, requested_at, finished_at, error) "
                                  "VALUES(?, 0, 0, '', 0, '', '', '', 0, '', '', 0, ?, 0, '')"));
    const qint64 time = now();
    QSet<QString> seen; // A playlist can hold a song twice. The pin needs the song once.
    int position = 0;
    for (const QString &songId : songIds) {
        if (songId.isEmpty() || seen.contains(songId)) {
            continue;
        }
        seen.insert(songId);
        member.bindValue(0, kindNumber(kind));
        member.bindValue(1, itemId);
        member.bindValue(2, songId);
        member.bindValue(3, position++);
        record.bindValue(0, songId);
        record.bindValue(1, time);
        if (!member.exec()) {
            return fail(member.lastError().text());
        }
        if (!record.exec()) {
            return fail(record.lastError().text());
        }
    }
    return true;
}

bool OfflineStore::pin(PinKind kind, const QString &itemId, const QString &name, const QString &coverArtId, const QStringList &songIds)
{
    if (itemId.isEmpty()) {
        return fail(QStringLiteral("A pin needs an id."));
    }
    return transaction([&]() {
        return exec(QStringLiteral("INSERT INTO offline_pin(kind, item_id, name, cover_art_id, pinned_at) VALUES(?, ?, ?, ?, ?) "
                                   "ON CONFLICT(kind, item_id) DO UPDATE SET name = excluded.name, cover_art_id = excluded.cover_art_id"),
                    {kindNumber(kind), itemId, text(name), text(coverArtId), now()})
            && replaceMembers(kind, itemId, songIds);
    });
}

bool OfflineStore::pinSong(const QString &songId, const QString &name, const QString &coverArtId)
{
    return pin(PinKind::Song, songId, name, coverArtId, {songId});
}

bool OfflineStore::setMembers(PinKind kind, const QString &itemId, const QStringList &songIds)
{
    return transaction([&]() {
        QSqlQuery query(m_library.connection());
        query.prepare(QStringLiteral("SELECT 1 FROM offline_pin WHERE kind = ? AND item_id = ?"));
        query.addBindValue(kindNumber(kind));
        query.addBindValue(itemId);
        if (!query.exec()) {
            return fail(query.lastError().text());
        }
        if (!query.next()) {
            return fail(QStringLiteral("The pin does not exist."));
        }
        return replaceMembers(kind, itemId, songIds);
    });
}

bool OfflineStore::updatePinInfo(PinKind kind, const QString &itemId, const QString &name, const QString &coverArtId)
{
    m_lastError.clear();
    QSqlQuery query(m_library.connection());
    query.prepare(QStringLiteral("UPDATE offline_pin SET name = ?, cover_art_id = ? WHERE kind = ? AND item_id = ?"));
    query.addBindValue(text(name));
    query.addBindValue(text(coverArtId));
    query.addBindValue(kindNumber(kind));
    query.addBindValue(itemId);
    if (!query.exec()) {
        return fail(query.lastError().text());
    }
    return query.numRowsAffected() > 0 || fail(QStringLiteral("The pin does not exist."));
}

bool OfflineStore::unpin(PinKind kind, const QString &itemId)
{
    return transaction([&]() {
        const QVariantList key = {kindNumber(kind), itemId};
        return exec(QStringLiteral("DELETE FROM offline_pin_member WHERE kind = ? AND item_id = ?"), key)
            && exec(QStringLiteral("DELETE FROM offline_pin WHERE kind = ? AND item_id = ?"), key);
    });
}

std::optional<OfflinePin> OfflineStore::pinById(PinKind kind, const QString &itemId) const
{
    QSqlQuery query(m_library.connection());
    query.prepare(QStringLiteral("SELECT %1 FROM %2 WHERE p.kind = ? AND p.item_id = ? GROUP BY p.kind, p.item_id").arg(QLatin1String(kPinColumns), QLatin1String(kPinFrom)));
    query.addBindValue(kindNumber(kind));
    query.addBindValue(itemId);
    if (!query.exec() || !query.next()) {
        return std::nullopt;
    }
    return pinFromRow(query);
}

QList<OfflinePin> OfflineStore::pins() const
{
    QList<OfflinePin> result;
    QSqlQuery query(m_library.connection());
    query.setForwardOnly(true);
    if (!query.exec(QStringLiteral("SELECT %1 FROM %2 GROUP BY p.kind, p.item_id ORDER BY p.name COLLATE NOCASE, p.kind, p.item_id")
                        .arg(QLatin1String(kPinColumns), QLatin1String(kPinFrom)))) {
        m_lastError = query.lastError().text();
        return result;
    }
    while (query.next()) {
        result.append(pinFromRow(query));
    }
    return result;
}

QStringList OfflineStore::memberSongIds(PinKind kind, const QString &itemId) const
{
    return stringColumn(QStringLiteral("SELECT song_id FROM offline_pin_member WHERE kind = ? AND item_id = ? ORDER BY position"), {kindNumber(kind), itemId});
}

// Needed songs.

bool OfflineStore::isNeeded(const QString &songId) const
{
    QSqlQuery query(m_library.connection());
    query.prepare(QStringLiteral("SELECT 1 FROM offline_pin_member WHERE song_id = ? LIMIT 1"));
    query.addBindValue(songId);
    return query.exec() && query.next();
}

QStringList OfflineStore::neededSongIds() const
{
    return stringColumn(QStringLiteral("SELECT DISTINCT song_id FROM offline_pin_member ORDER BY song_id"));
}

QHash<QString, OfflineStore::NeededSong> OfflineStore::neededSongs() const
{
    QHash<QString, NeededSong> songs;
    QSqlQuery query(m_library.connection());
    query.setForwardOnly(true);
    if (!query.exec(QStringLiteral("SELECT song_id, state, path <> '', error FROM offline_file WHERE %1").arg(kIsMember))) {
        m_lastError = query.lastError().text();
        return songs;
    }
    while (query.next()) {
        NeededSong song;
        song.state = static_cast<FileState>(query.value(1).toInt());
        song.hasFile = query.value(2).toBool();
        song.error = OfflineError::fromKey(query.value(3).toString());
        songs.insert(query.value(0).toString(), song);
    }
    return songs;
}

QStringList OfflineStore::neededCoverArtIds() const
{
    // The cover of a song is its cover art id, else the id of its album (see Song::coverArtKey()).
    return stringColumn(QStringLiteral(
        "SELECT cover FROM ("
        "SELECT CASE WHEN cover_art_id <> '' THEN cover_art_id WHEN album_id <> '' THEN album_id ELSE id END AS cover FROM song "
        "WHERE id IN (SELECT song_id FROM offline_pin_member) "
        "UNION SELECT cover_art_id FROM offline_pin "
        "UNION SELECT a.cover_art_id FROM album a JOIN offline_pin p ON p.kind = 1 AND p.item_id = a.id) "
        "WHERE cover <> '' ORDER BY cover"));
}

// Files.

std::optional<OfflineFile> OfflineStore::file(const QString &songId) const
{
    const QList<OfflineFile> found = files(QStringLiteral("song_id = ?"), {songId});
    return found.isEmpty() ? std::nullopt : std::optional<OfflineFile>(found.first());
}

std::optional<OfflineFile> OfflineStore::playableFile(const QString &songId) const
{
    const QList<OfflineFile> found = files(QStringLiteral("song_id = ? AND path <> '' AND %1").arg(kIsMember), {songId});
    return found.isEmpty() ? std::nullopt : std::optional<OfflineFile>(found.first());
}

QStringList OfflineStore::playableSongIds() const
{
    return stringColumn(QStringLiteral("SELECT song_id FROM offline_file WHERE path <> '' AND %1 ORDER BY song_id").arg(kIsMember));
}

QHash<QString, QString> OfflineStore::playablePaths() const
{
    QHash<QString, QString> paths;
    QSqlQuery query(m_library.connection());
    query.setForwardOnly(true);
    if (query.exec(QStringLiteral("SELECT song_id, path FROM offline_file WHERE path <> '' AND %1").arg(kIsMember))) {
        while (query.next()) {
            paths.insert(query.value(0).toString(), query.value(1).toString());
        }
    }
    return paths;
}

QSet<QString> OfflineStore::knownPaths() const
{
    const QStringList paths = stringColumn(QStringLiteral("SELECT path FROM offline_file WHERE path <> ''"));
    return QSet<QString>(paths.begin(), paths.end());
}

QList<OfflineFile> OfflineStore::filesToDownload(int limit) const
{
    return files(QStringLiteral("state = 0 AND remote <> 2 AND %1").arg(kIsMember), {}, QStringLiteral("ORDER BY requested_at, rowid LIMIT %1").arg(qMax(limit, 0)));
}

QList<OfflineFile> OfflineStore::filesToRemove() const
{
    return files(QStringLiteral("NOT (%1)").arg(kIsMember), {}, QStringLiteral("ORDER BY song_id"));
}

OfflineFileCounts OfflineStore::fileCounts() const
{
    OfflineFileCounts counts;
    QSqlQuery query(m_library.connection());
    query.setForwardOnly(true);
    // The sizes of the songs that have no file are the sizes of the library cache.
    if (!query.exec(QStringLiteral("SELECT COALESCE(SUM(f.state = 0), 0), COALESCE(SUM(f.state = 1), 0), COALESCE(SUM(f.state = 2), 0), COALESCE(SUM(f.state = 3), 0), "
                                   "COALESCE(SUM(CASE WHEN f.path <> '' THEN f.size ELSE 0 END), 0), "
                                   "COALESCE(SUM(CASE WHEN f.path = '' AND f.state <> 2 THEN COALESCE(s.size, 0) ELSE 0 END), 0) "
                                   "FROM offline_file f LEFT JOIN song s ON s.id = f.song_id WHERE f.%1")
                        .arg(kIsMember))) {
        m_lastError = query.lastError().text();
        return counts;
    }
    if (query.next()) {
        counts.queued = query.value(0).toInt();
        counts.downloading = query.value(1).toInt();
        counts.ready = query.value(2).toInt();
        counts.failed = query.value(3).toInt();
        counts.readyBytes = query.value(4).toLongLong();
        counts.pendingBytes = query.value(5).toLongLong();
    }
    return counts;
}

bool OfflineStore::markDownloading(const QString &songId)
{
    m_lastError.clear();
    return exec(QStringLiteral("UPDATE offline_file SET state = 1, bytes_done = 0, error = '' WHERE song_id = ?"), {songId});
}

bool OfflineStore::requeue(const QString &songId)
{
    m_lastError.clear();
    return exec(QStringLiteral("UPDATE offline_file SET state = 0 WHERE song_id = ? AND state = 1"), {songId});
}

bool OfflineStore::setPartValidator(const QString &songId, const QString &validator)
{
    m_lastError.clear();
    return exec(QStringLiteral("UPDATE offline_file SET part_validator = ? WHERE song_id = ?"), {text(validator), songId});
}

bool OfflineStore::setProgress(const QString &songId, qint64 bytesDone)
{
    m_lastError.clear();
    return exec(QStringLiteral("UPDATE offline_file SET bytes_done = ? WHERE song_id = ? AND state = 1"), {bytesDone, songId});
}

bool OfflineStore::markFailed(const QString &songId, const OfflineError &error)
{
    m_lastError.clear();
    return exec(QStringLiteral("UPDATE offline_file SET state = 3, error = ? WHERE song_id = ?"), {error.key(), songId});
}

bool OfflineStore::markFileLost(const QString &songId)
{
    m_lastError.clear();
    return exec(QStringLiteral("UPDATE offline_file SET state = 0, path = '', size = 0, suffix = '', content_type = '', quality = '', bytes_done = 0, "
                               "error = '', part_validator = '', requested_at = ? WHERE song_id = ? AND path <> ''"),
                {now(), songId});
}

bool OfflineStore::recordFinished(const FinishedFile &file, QString *replacedPath)
{
    return transaction([&]() {
        QSqlQuery query(m_library.connection());
        query.prepare(QStringLiteral("SELECT path FROM offline_file WHERE song_id = ?"));
        query.addBindValue(file.songId);
        if (!query.exec()) {
            return fail(query.lastError().text());
        }
        if (!query.next()) {
            return fail(QStringLiteral("The song has no record."));
        }
        const QString previous = query.value(0).toString();
        query.finish();
        if (replacedPath) {
            *replacedPath = previous != file.path ? previous : QString();
        }
        return exec(QStringLiteral("UPDATE offline_file SET state = 2, remote = CASE WHEN remote = 1 THEN 0 ELSE remote END, path = ?, size = ?, suffix = ?, "
                                   "content_type = ?, quality = ?, server_size = ?, server_suffix = ?, server_marker = ?, bytes_done = ?, "
                                   "finished_at = ?, error = '', part_validator = '' WHERE song_id = ?"),
                    {text(file.path),
                     file.size,
                     text(file.suffix),
                     text(file.contentType),
                     text(file.quality),
                     file.server.size,
                     text(file.server.suffix),
                     text(file.server.marker),
                     file.size,
                     now(),
                     file.songId});
    });
}

bool OfflineStore::markChanged(const QString &songId)
{
    m_lastError.clear();
    return exec(QStringLiteral("UPDATE offline_file SET remote = 1, state = 0, bytes_done = 0, part_validator = '' WHERE song_id = ? AND path <> '' AND remote = 0"), {songId});
}

bool OfflineStore::markMissing(const QString &songId)
{
    m_lastError.clear();
    return exec(QStringLiteral("UPDATE offline_file SET remote = 2 WHERE song_id = ?"), {songId});
}

bool OfflineStore::markPresent(const QString &songId)
{
    m_lastError.clear();
    return exec(QStringLiteral("UPDATE offline_file SET remote = 0 WHERE song_id = ? AND remote = 2"), {songId});
}

bool OfflineStore::resetInterrupted()
{
    m_lastError.clear();
    return exec(QStringLiteral("UPDATE offline_file SET state = 0, bytes_done = 0 WHERE state = 1"));
}

bool OfflineStore::retryFailed()
{
    m_lastError.clear();
    return exec(QStringLiteral("UPDATE offline_file SET state = 0, bytes_done = 0, error = '' WHERE state = 3"));
}

int OfflineStore::requeueForQuality(const QString &qualityKey)
{
    m_lastError.clear();
    QSqlQuery query(m_library.connection());
    query.prepare(QStringLiteral("UPDATE offline_file SET state = 0, bytes_done = 0 WHERE path <> '' AND quality <> ? AND remote <> 2 AND state IN (2, 3)"));
    query.addBindValue(qualityKey);
    if (!query.exec()) {
        fail(query.lastError().text());
        return -1;
    }
    return query.numRowsAffected();
}

bool OfflineStore::removeFile(const QString &songId)
{
    return transaction([&]() {
        if (isNeeded(songId)) {
            return fail(QStringLiteral("The song is still needed by a pin."));
        }
        return exec(QStringLiteral("DELETE FROM offline_file WHERE song_id = ?"), {songId}) && exec(QStringLiteral("DELETE FROM offline_lyrics WHERE song_id = ?"), {songId});
    });
}

// Lyrics.

bool OfflineStore::setLyrics(const QString &songId, const std::optional<StructuredLyrics> &lyrics, const QString &source)
{
    return transaction([&]() {
        if (!isNeeded(songId)) {
            return fail(QStringLiteral("The song is not needed by a pin."));
        }
        QJsonArray lines;
        if (lyrics) {
            for (const LyricLine &line : lyrics->lines) {
                QJsonArray row{line.startMs, line.text};
                if (!line.cues.isEmpty()) {
                    QJsonArray cues;
                    for (const LyricCue &cue : line.cues) {
                        cues.append(QJsonArray{cue.startMs, cue.endMs, cue.text});
                    }
                    row.append(cues);
                }
                lines.append(row);
            }
        }
        return exec(QStringLiteral("INSERT INTO offline_lyrics(song_id, found, source, synced, language, lines) VALUES(?, ?, ?, ?, ?, ?) "
                                   "ON CONFLICT(song_id) DO UPDATE SET found = excluded.found, source = excluded.source, synced = excluded.synced, "
                                   "language = excluded.language, lines = excluded.lines"),
                    {songId,
                     lyrics ? 1 : 0,
                     text(source),
                     lyrics && lyrics->synced ? 1 : 0,
                     lyrics ? text(lyrics->language) : QString(QLatin1String("")),
                     QString::fromUtf8(QJsonDocument(lines).toJson(QJsonDocument::Compact))});
    });
}

std::optional<OfflineLyrics> OfflineStore::lyrics(const QString &songId) const
{
    QSqlQuery query(m_library.connection());
    query.prepare(QStringLiteral("SELECT found, source, synced, language, lines FROM offline_lyrics WHERE song_id = ?"));
    query.addBindValue(songId);
    if (!query.exec() || !query.next()) {
        return std::nullopt;
    }
    OfflineLyrics result;
    result.found = query.value(0).toBool();
    result.source = query.value(1).toString();
    result.lyrics.synced = query.value(2).toBool();
    result.lyrics.language = query.value(3).toString();
    const QJsonArray lines = QJsonDocument::fromJson(query.value(4).toString().toUtf8()).array();
    for (const QJsonValue &entry : lines) {
        const QJsonArray row = entry.toArray();
        if (row.size() >= 2) {
            LyricLine line;
            line.startMs = row.at(0).toInteger();
            line.text = row.at(1).toString();
            if (row.size() >= 3 && row.at(2).isArray()) {
                const QJsonArray cues = row.at(2).toArray();
                line.cues.reserve(cues.size());
                for (const QJsonValue &cueValue : cues) {
                    const QJsonArray cueArray = cueValue.toArray();
                    if (cueArray.size() >= 3) {
                        line.cues.append({cueArray.at(0).toInteger(), cueArray.at(1).toInteger(), cueArray.at(2).toString()});
                    }
                }
            }
            result.lyrics.lines.append(std::move(line));
        }
    }
    return result;
}

QSet<QString> OfflineStore::songsWithLyrics() const
{
    const QStringList ids = stringColumn(QStringLiteral("SELECT song_id FROM offline_lyrics WHERE %1").arg(kIsMember));
    return QSet<QString>(ids.begin(), ids.end());
}

QStringList OfflineStore::songsWithoutLyrics() const
{
    return stringColumn(QStringLiteral("SELECT DISTINCT song_id FROM offline_pin_member WHERE song_id NOT IN (SELECT song_id FROM offline_lyrics) ORDER BY song_id"));
}
} // namespace Araeplay
