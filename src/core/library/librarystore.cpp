// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/librarystore.h"

#include "core/library/sortspec.h"
#include "core/library/sqlmigrations.h"

#include <QSqlError>
#include <QSet>
#include <QSqlQuery>
#include <QUuid>

#include <functional>

namespace Araeplay
{
namespace
{
const QString kMigrationDirectory = QStringLiteral(":/araeplay/library/migrations");

const char *const kArtistColumns = "id, name, sort_name, album_count, cover_art_id, starred_at, rating";
const char *const kAlbumColumns = "id, name, sort_name, artist_id, artist_name, year, genre, song_count, duration_ms, cover_art_id, created_at, starred_at, rating";
const char *const kSongColumns =
    "id, album_id, album_name, artist_id, artist_name, title, track_no, disc_no, duration_ms, year, genre, suffix, bitrate, size, path, "
    "cover_art_id, starred_at, rating, play_count, rg_track_gain, rg_album_gain, rg_track_peak, rg_album_peak, updated_at";
const char *const kGenreColumns = "name, song_count, album_count";
const char *const kPlaylistColumns = "id, name, owner, public, song_count, duration_ms, updated_at, cover_art_id";

// A null QString is stored as NULL. The columns for text do not allow NULL, so bind a QString as a value that is never null.
QString text(const QString &value)
{
    return value.isNull() ? QString(QLatin1String("")) : value;
}

/// The text of the column sort_key of a name. The sort name of the server wins when it is set (Navidrome puts the articles at the end there).
QString sortKey(const QString &sortName, const QString &name)
{
    return text(sortText(sortName.isEmpty() ? name : sortName));
}

/// The text of the order columns artist_key, album_key, and the other columns that only hold a name.
QString nameKey(const QString &name)
{
    return text(sortText(name));
}

/// The direction word of SQL for a sort order.
QString direction(const SortSpec &sort)
{
    return QLatin1String(sort.descending ? " DESC" : " ASC");
}

/// The sum of the plays of the songs for a column of the song table: "album_id" or "artist_id".
QString playsOf(const QString &songColumn, const QString &owner)
{
    return QStringLiteral("(SELECT COALESCE(SUM(play_count), 0) FROM song WHERE song.%1 = %2.id)").arg(songColumn, owner);
}

QString albumOrder(const SortSpec &sort)
{
    const QString d = direction(sort);
    const QString &f = sort.field;
    if (f == SortField::Artist) {
        return QStringLiteral("artist_key%1, (year = 0), year, sort_key, id").arg(d);
    }
    if (f == SortField::Year) {
        return QStringLiteral("(year = 0), year%1, sort_key, id").arg(d);
    }
    if (f == SortField::Added) {
        return QStringLiteral("(created_at = ''), created_at%1, sort_key, id").arg(d);
    }
    if (f == SortField::Plays) {
        return QStringLiteral("%1%2, sort_key, id").arg(playsOf(QStringLiteral("album_id"), QStringLiteral("album")), d);
    }
    if (f == SortField::Rating) {
        return QStringLiteral("rating%1, sort_key, id").arg(d);
    }
    return QStringLiteral("sort_key%1, id").arg(d);
}

QString artistOrder(const SortSpec &sort)
{
    const QString d = direction(sort);
    const QString &f = sort.field;
    if (f == SortField::Albums) {
        return QStringLiteral("album_count%1, sort_key, id").arg(d);
    }
    if (f == SortField::Plays) {
        return QStringLiteral("%1%2, sort_key, id").arg(playsOf(QStringLiteral("artist_id"), QStringLiteral("artist")), d);
    }
    if (f == SortField::Rating) {
        return QStringLiteral("rating%1, sort_key, id").arg(d);
    }
    return QStringLiteral("sort_key%1, id").arg(d);
}

QString playlistOrder(const SortSpec &sort)
{
    const QString d = direction(sort);
    const QString &f = sort.field;
    if (f == SortField::Songs) {
        return QStringLiteral("song_count%1, sort_key, id").arg(d);
    }
    if (f == SortField::Duration) {
        return QStringLiteral("duration_ms%1, sort_key, id").arg(d);
    }
    if (f == SortField::Changed) {
        return QStringLiteral("(updated_at = ''), updated_at%1, sort_key, id").arg(d);
    }
    return QStringLiteral("sort_key%1, id").arg(d);
}

/// The order of the songs. "inAlbum" and "inPlaylist" tell what the field "order" means. A list of all songs has no order of its own: it uses the title.
QString songOrder(const LibraryQuery &query)
{
    const SortSpec &sort = query.sort;
    const QString d = direction(sort);
    const QString &f = sort.field;
    // The date of a song is the date of its album.
    const QString added = QStringLiteral("COALESCE((SELECT created_at FROM album WHERE album.id = song.album_id), '')");
    const bool inPlaylist = !query.playlistId.isEmpty();
    const bool inAlbum = !query.albumId.isEmpty();
    if (f == SortField::Random) {
        return QStringLiteral("RANDOM()");
    }
    if (f == SortField::Artist) {
        return QStringLiteral("artist_key%1, album_key, album_id, disc_no, track_no, sort_key, id").arg(d);
    }
    if (f == SortField::Album) {
        return QStringLiteral("album_key%1, album_id, disc_no, track_no, id").arg(d);
    }
    if (f == SortField::Year) {
        return QStringLiteral("(year = 0), year%1, sort_key, id").arg(d);
    }
    if (f == SortField::Duration) {
        return QStringLiteral("duration_ms%1, sort_key, id").arg(d);
    }
    if (f == SortField::Added) {
        return QStringLiteral("(%1 = ''), %1%2, album_id, disc_no, track_no, id").arg(added, d);
    }
    if (f == SortField::Plays) {
        return QStringLiteral("play_count%1, sort_key, id").arg(d);
    }
    if (f == SortField::Rating) {
        return QStringLiteral("rating%1, sort_key, id").arg(d);
    }
    if (f == SortField::Title) {
        return QStringLiteral("sort_key%1, id").arg(d);
    }
    // The order of the list itself: an empty or unknown field, and "order".
    if (inPlaylist) {
        return QStringLiteral("playlist_song.position%1").arg(d);
    }
    if (inAlbum) {
        return QStringLiteral("disc_no%1, track_no%1, id").arg(d);
    }
    return QStringLiteral("sort_key%1, id").arg(d);
}

QVariant nullableDouble(double value)
{
    return qIsNaN(value) ? QVariant(QMetaType::fromType<double>()) : QVariant(value);
}

double doubleOrNaN(const QVariant &value)
{
    return value.isNull() ? qQNaN() : value.toDouble();
}

Artist artistFromRow(const QSqlQuery &q)
{
    Artist artist;
    artist.id = q.value(0).toString();
    artist.name = q.value(1).toString();
    artist.sortName = q.value(2).toString();
    artist.albumCount = q.value(3).toInt();
    artist.coverArtId = q.value(4).toString();
    artist.starredAt = q.value(5).toString();
    artist.rating = q.value(6).toInt();
    return artist;
}

Album albumFromRow(const QSqlQuery &q)
{
    Album album;
    album.id = q.value(0).toString();
    album.name = q.value(1).toString();
    album.sortName = q.value(2).toString();
    album.artistId = q.value(3).toString();
    album.artistName = q.value(4).toString();
    album.year = q.value(5).toInt();
    album.genre = q.value(6).toString();
    album.songCount = q.value(7).toInt();
    album.durationMs = q.value(8).toLongLong();
    album.coverArtId = q.value(9).toString();
    album.createdAt = q.value(10).toString();
    album.starredAt = q.value(11).toString();
    album.rating = q.value(12).toInt();
    return album;
}

Song songFromRow(const QSqlQuery &q)
{
    Song song;
    song.id = q.value(0).toString();
    song.albumId = q.value(1).toString();
    song.albumName = q.value(2).toString();
    song.artistId = q.value(3).toString();
    song.artistName = q.value(4).toString();
    song.title = q.value(5).toString();
    song.trackNumber = q.value(6).toInt();
    song.discNumber = q.value(7).toInt();
    song.durationMs = q.value(8).toLongLong();
    song.year = q.value(9).toInt();
    song.genre = q.value(10).toString();
    song.suffix = q.value(11).toString();
    song.bitRate = q.value(12).toInt();
    song.size = q.value(13).toLongLong();
    song.path = q.value(14).toString();
    song.coverArtId = q.value(15).toString();
    song.starredAt = q.value(16).toString();
    song.rating = q.value(17).toInt();
    song.playCount = q.value(18).toLongLong();
    song.replayGainTrackGain = doubleOrNaN(q.value(19));
    song.replayGainAlbumGain = doubleOrNaN(q.value(20));
    song.replayGainTrackPeak = doubleOrNaN(q.value(21));
    song.replayGainAlbumPeak = doubleOrNaN(q.value(22));
    song.updatedAt = q.value(23).toString();
    return song;
}

Genre genreFromRow(const QSqlQuery &q)
{
    Genre genre;
    genre.name = q.value(0).toString();
    genre.songCount = q.value(1).toInt();
    genre.albumCount = q.value(2).toInt();
    return genre;
}

Playlist playlistFromRow(const QSqlQuery &q)
{
    Playlist playlist;
    playlist.id = q.value(0).toString();
    playlist.name = q.value(1).toString();
    playlist.owner = q.value(2).toString();
    playlist.isPublic = q.value(3).toBool();
    playlist.songCount = q.value(4).toInt();
    playlist.durationMs = q.value(5).toLongLong();
    playlist.updatedAt = q.value(6).toString();
    playlist.coverArtId = q.value(7).toString();
    return playlist;
}

/// The ids of the songs that are ready offline: the file is on the disk and a pin needs the song (the rule of OfflineStore::playableSongIds()).
/// The subselect does not depend on the outer query, so SQLite reads it once.
const char *const kReadySongs =
    "(SELECT song_id FROM offline_file WHERE path <> '' AND song_id IN (SELECT song_id FROM offline_pin_member))";

/// The text for a LIKE filter: the characters that LIKE treats in a special way are escaped, with the backslash as escape character.
QString likePattern(const QString &text)
{
    QString escaped = text;
    escaped.replace(QLatin1Char('\\'), QStringLiteral("\\\\")).replace(QLatin1Char('%'), QStringLiteral("\\%")).replace(QLatin1Char('_'), QStringLiteral("\\_"));
    return QLatin1Char('%') + escaped + QLatin1Char('%');
}

/// The parts of a SELECT statement for a query. Every value goes through a bound parameter.
struct SelectParts {
    QString columns;
    QString from;
    QStringList where;
    QVariantList binds;
    QString orderBy;
};

void addFilter(SelectParts &parts, const QString &column, const QString &value)
{
    if (!value.isEmpty()) {
        parts.where.append(column + QStringLiteral(" = ?"));
        parts.binds.append(value);
    }
}

/// The server writes a genre in different cases, for example "Electronic" and "electronic". Compare without case.
void addGenreFilter(SelectParts &parts, const QString &value)
{
    if (!value.isEmpty()) {
        parts.where.append(QStringLiteral("genre = ? COLLATE NOCASE"));
        parts.binds.append(value);
    }
}

/// Add a filter that matches when one of the columns holds the text of the query.
void addTextFilter(SelectParts &parts, const QString &text, const QStringList &columns)
{
    if (text.isEmpty()) {
        return;
    }
    QStringList conditions;
    for (const QString &column : columns) {
        conditions.append(column + QStringLiteral(" LIKE ? ESCAPE '\\'"));
        parts.binds.append(likePattern(text));
    }
    parts.where.append(QLatin1Char('(') + conditions.join(QStringLiteral(" OR ")) + QLatin1Char(')'));
}

SelectParts selectParts(const LibraryQuery &query)
{
    const QString ready = QLatin1String(kReadySongs);
    SelectParts parts;
    switch (query.entity) {
    case LibraryEntity::Album:
        parts.columns = QLatin1String(kAlbumColumns);
        parts.from = QStringLiteral("album");
        addFilter(parts, QStringLiteral("artist_id"), query.artistId);
        addGenreFilter(parts, query.genre);
        if (query.starredOnly) {
            parts.where.append(QStringLiteral("starred_at <> ''"));
        }
        addTextFilter(parts, query.text, {QStringLiteral("name"), QStringLiteral("artist_name")});
        if (query.playableOnly) {
            parts.where.append(QStringLiteral("EXISTS (SELECT 1 FROM song WHERE song.album_id = album.id AND song.id IN %1)").arg(ready));
            // The numbers of the album are the numbers of its ready songs.
            parts.columns.replace(QStringLiteral(" song_count,"), QStringLiteral(" (SELECT COUNT(*) FROM song WHERE song.album_id = album.id AND song.id IN %1) AS song_count,").arg(ready));
            parts.columns.replace(QStringLiteral(" duration_ms,"),
                                  QStringLiteral(" (SELECT COALESCE(SUM(duration_ms), 0) FROM song WHERE song.album_id = album.id AND song.id IN %1) AS duration_ms,").arg(ready));
        }
        parts.orderBy = albumOrder(query.sort);
        break;
    case LibraryEntity::Artist:
        parts.columns = QLatin1String(kArtistColumns);
        parts.from = QStringLiteral("artist");
        addFilter(parts, QStringLiteral("id"), query.artistId);
        if (query.starredOnly) {
            parts.where.append(QStringLiteral("starred_at <> ''"));
        }
        addTextFilter(parts, query.text, {QStringLiteral("name")});
        if (query.playableOnly) {
            // An artist is there with its own songs and with the songs of its albums (a compilation has other artists on its songs).
            const QString albums = QStringLiteral("SELECT 1 FROM album WHERE album.artist_id = artist.id AND EXISTS (SELECT 1 FROM song WHERE song.album_id = album.id AND song.id IN %1)").arg(ready);
            parts.where.append(QStringLiteral("(EXISTS (SELECT 1 FROM song WHERE song.artist_id = artist.id AND song.id IN %1) OR EXISTS (%2))").arg(ready, albums));
            parts.columns.replace(QStringLiteral(" album_count,"), QStringLiteral(" (SELECT COUNT(*) FROM (%1)) AS album_count,").arg(albums));
        }
        parts.orderBy = artistOrder(query.sort);
        break;
    case LibraryEntity::Song:
        parts.columns = QLatin1String(kSongColumns);
        parts.from = QStringLiteral("song");
        addFilter(parts, QStringLiteral("album_id"), query.albumId);
        addFilter(parts, QStringLiteral("artist_id"), query.artistId);
        addGenreFilter(parts, query.genre);
        if (query.starredOnly) {
            parts.where.append(QStringLiteral("starred_at <> ''"));
        }
        addTextFilter(parts, query.text, {QStringLiteral("title"), QStringLiteral("artist_name"), QStringLiteral("album_name")});
        if (query.playableOnly) {
            parts.where.append(QStringLiteral("song.id IN %1").arg(ready));
        }
        if (!query.playlistId.isEmpty()) {
            parts.from = QStringLiteral("playlist_song JOIN song ON song.id = playlist_song.song_id");
            addFilter(parts, QStringLiteral("playlist_song.playlist_id"), query.playlistId);
        }
        parts.orderBy = songOrder(query);
        break;
    case LibraryEntity::Genre:
        parts.columns = QLatin1String(kGenreColumns);
        parts.from = QStringLiteral("genre");
        addTextFilter(parts, query.text, {QStringLiteral("name")});
        if (query.playableOnly) {
            const QString songs = QStringLiteral("FROM song WHERE song.genre = genre.name COLLATE NOCASE AND song.id IN %1").arg(ready);
            parts.where.append(QStringLiteral("EXISTS (SELECT 1 %1)").arg(songs));
            parts.columns.replace(QStringLiteral(" song_count,"), QStringLiteral(" (SELECT COUNT(*) %1) AS song_count,").arg(songs));
            parts.columns.replace(QStringLiteral(" album_count"), QStringLiteral(" (SELECT COUNT(DISTINCT song.album_id) %1) AS album_count").arg(songs));
        }
        parts.orderBy = QStringLiteral("sort_key, name");
        break;
    case LibraryEntity::Playlist:
        parts.columns = QLatin1String(kPlaylistColumns);
        parts.from = QStringLiteral("playlist");
        if (!query.playlistOwner.isEmpty()) {
            if (query.sharedPlaylistsOnly) {
                parts.where.append(QStringLiteral("owner <> '' AND owner <> ?"));
            } else {
                parts.where.append(QStringLiteral("(owner = ? OR owner = '')"));
            }
            parts.binds.append(query.playlistOwner);
        }
        addTextFilter(parts, query.text, {QStringLiteral("name")});
        if (query.playableOnly) {
            const QString entries = QStringLiteral("FROM playlist_song WHERE playlist_song.playlist_id = playlist.id AND playlist_song.song_id IN %1").arg(ready);
            parts.where.append(QStringLiteral("EXISTS (SELECT 1 %1)").arg(entries));
            parts.columns.replace(QStringLiteral(" song_count,"), QStringLiteral(" (SELECT COUNT(*) %1) AS song_count,").arg(entries));
            parts.columns.replace(QStringLiteral(" duration_ms,"),
                                  QStringLiteral(" (SELECT COALESCE(SUM(song.duration_ms), 0) FROM playlist_song JOIN song ON song.id = playlist_song.song_id "
                                                 "WHERE playlist_song.playlist_id = playlist.id AND song.id IN %1) AS duration_ms,").arg(ready));
        }
        parts.orderBy = playlistOrder(query.sort);
        break;
    }
    return parts;
}

QString whereClause(const SelectParts &parts)
{
    return parts.where.isEmpty() ? QString() : QStringLiteral(" WHERE ") + parts.where.join(QStringLiteral(" AND "));
}

/// The table of the cache for a kind of item.
const char *tableOf(ItemKind kind)
{
    switch (kind) {
    case ItemKind::Song:
        return "song";
    case ItemKind::Album:
        return "album";
    case ItemKind::Artist:
        return "artist";
    }
    return "song";
}
} // namespace

LibraryStore::LibraryStore()
    : m_connectionName(QStringLiteral("araeplay-library-") + QUuid::createUuid().toString(QUuid::WithoutBraces))
{
}

LibraryStore::~LibraryStore()
{
    close();
}

QSqlDatabase LibraryStore::database() const
{
    return QSqlDatabase::database(m_connectionName, false);
}

bool LibraryStore::fail(const QString &message)
{
    m_lastError = message;
    return false;
}

bool LibraryStore::open(const QString &path)
{
    close();
    m_lastError.clear();

    QSqlDatabase db = QSqlDatabase::addDatabase(QStringLiteral("QSQLITE"), m_connectionName);
    db.setDatabaseName(path);
    if (!db.open()) {
        const QString message = db.lastError().text();
        db = QSqlDatabase();
        QSqlDatabase::removeDatabase(m_connectionName);
        return fail(message);
    }
    m_open = true;

    // WAL gives fast writes and lets other connections read during a write.
    // The pragma returns a row, so run it as a query. A database in memory ignores it.
    if (!exec(QStringLiteral("PRAGMA journal_mode = WAL")) || !exec(QStringLiteral("PRAGMA synchronous = NORMAL"))) {
        close();
        return false;
    }
    QString migrationError;
    if (!applyMigrations(database(), kMigrationDirectory, &migrationError)) {
        close();
        return fail(migrationError);
    }
    if (!rebuildSortKeys()) {
        close();
        return false;
    }
    return true;
}

bool LibraryStore::rebuildSortKeys()
{
    // The number grows when the rules of sortText() or the columns change.
    static const QString kVersion = QStringLiteral("2");
    static const QString kState = QStringLiteral("sort_key_version");
    if (syncState(kState) == kVersion) {
        return true;
    }
    // Read the names first. Then write the keys in one transaction.
    struct Update {
        QString sql;
        QVariantList binds;
    };
    QList<Update> updates;
    const auto collect = [&](const QString &select, const std::function<Update(const QSqlQuery &)> &make) {
        QSqlQuery q(database());
        q.setForwardOnly(true);
        if (!q.exec(select)) {
            return fail(q.lastError().text());
        }
        while (q.next()) {
            updates.append(make(q));
        }
        return true;
    };
    const bool collected =
        collect(QStringLiteral("SELECT id, name, sort_name, artist_name FROM album"),
                [](const QSqlQuery &q) {
                    return Update{QStringLiteral("UPDATE album SET sort_key = ?, artist_key = ? WHERE id = ?"),
                                  {sortKey(q.value(2).toString(), q.value(1).toString()), nameKey(q.value(3).toString()), q.value(0)}};
                })
        && collect(QStringLiteral("SELECT id, name, sort_name FROM artist"),
                   [](const QSqlQuery &q) {
                       return Update{QStringLiteral("UPDATE artist SET sort_key = ? WHERE id = ?"), {sortKey(q.value(2).toString(), q.value(1).toString()), q.value(0)}};
                   })
        && collect(QStringLiteral("SELECT id, title, album_name, artist_name FROM song"),
                   [](const QSqlQuery &q) {
                       return Update{QStringLiteral("UPDATE song SET sort_key = ?, album_key = ?, artist_key = ? WHERE id = ?"),
                                     {nameKey(q.value(1).toString()), nameKey(q.value(2).toString()), nameKey(q.value(3).toString()), q.value(0)}};
                   })
        && collect(QStringLiteral("SELECT name FROM genre"),
                   [](const QSqlQuery &q) {
                       return Update{QStringLiteral("UPDATE genre SET sort_key = ? WHERE name = ?"), {nameKey(q.value(0).toString()), q.value(0)}};
                   })
        && collect(QStringLiteral("SELECT id, name FROM playlist"), [](const QSqlQuery &q) {
               return Update{QStringLiteral("UPDATE playlist SET sort_key = ? WHERE id = ?"), {nameKey(q.value(1).toString()), q.value(0)}};
           });
    if (!collected) {
        return false;
    }
    return transaction([&]() {
        for (const Update &update : updates) {
            if (!exec(update.sql, update.binds)) {
                return false;
            }
        }
        return setSyncState(kState, kVersion);
    });
}

void LibraryStore::close()
{
    if (!m_open) {
        return;
    }
    m_open = false;
    {
        QSqlDatabase db = database();
        db.close();
    }
    QSqlDatabase::removeDatabase(m_connectionName);
}

bool LibraryStore::exec(const QString &sql, const QVariantList &binds)
{
    QSqlQuery query(database());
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

QString LibraryStore::syncState(const QString &key) const
{
    QSqlQuery query(database());
    query.prepare(QStringLiteral("SELECT value FROM sync_state WHERE key = ?"));
    query.addBindValue(key);
    return query.exec() && query.next() ? query.value(0).toString() : QString();
}

bool LibraryStore::setSyncState(const QString &key, const QString &value)
{
    return exec(QStringLiteral("INSERT INTO sync_state(key, value) VALUES(?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value"), {text(key), text(value)});
}

int LibraryStore::nextGeneration()
{
    const int generation = syncState(QStringLiteral("generation")).toInt() + 1;
    return setSyncState(QStringLiteral("generation"), QString::number(generation)) ? generation : 0;
}

int LibraryStore::currentGeneration() const
{
    return syncState(QStringLiteral("generation")).toInt();
}

bool LibraryStore::transaction(const std::function<bool()> &body)
{
    QSqlDatabase db = database();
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

bool LibraryStore::upsertArtists(const QList<Artist> &artists, int generation)
{
    return transaction([&]() {
        QSqlQuery query(database());
        query.prepare(QStringLiteral(
            "INSERT INTO artist(id, name, sort_name, sort_key, album_count, cover_art_id, starred_at, rating, seen) VALUES(?, ?, ?, ?, ?, ?, ?, ?, ?) "
            "ON CONFLICT(id) DO UPDATE SET name = excluded.name, sort_name = excluded.sort_name, sort_key = excluded.sort_key, "
            "album_count = excluded.album_count, cover_art_id = excluded.cover_art_id, starred_at = excluded.starred_at, "
            "rating = excluded.rating, seen = excluded.seen"));
        for (const Artist &artist : artists) {
            int column = 0;
            query.bindValue(column++, text(artist.id));
            query.bindValue(column++, text(artist.name));
            query.bindValue(column++, text(artist.sortName));
            query.bindValue(column++, sortKey(artist.sortName, artist.name));
            query.bindValue(column++, artist.albumCount);
            query.bindValue(column++, text(artist.coverArtId));
            query.bindValue(column++, text(artist.starredAt));
            query.bindValue(column++, artist.rating);
            query.bindValue(column++, generation);
            if (!query.exec()) {
                return fail(query.lastError().text());
            }
        }
        return true;
    });
}

bool LibraryStore::insertMissingArtists(const QList<Artist> &artists, int generation)
{
    return transaction([&]() {
        QSqlQuery query(database());
        query.prepare(QStringLiteral(
            "INSERT OR IGNORE INTO artist(id, name, sort_name, sort_key, album_count, cover_art_id, starred_at, rating, seen) VALUES(?, ?, ?, ?, ?, ?, ?, ?, ?)"));
        for (const Artist &artist : artists) {
            int column = 0;
            query.bindValue(column++, text(artist.id));
            query.bindValue(column++, text(artist.name));
            query.bindValue(column++, text(artist.sortName));
            query.bindValue(column++, sortKey(artist.sortName, artist.name));
            query.bindValue(column++, artist.albumCount);
            query.bindValue(column++, text(artist.coverArtId));
            query.bindValue(column++, text(artist.starredAt));
            query.bindValue(column++, artist.rating);
            query.bindValue(column++, generation);
            if (!query.exec()) {
                return fail(query.lastError().text());
            }
        }
        return true;
    });
}

bool LibraryStore::upsertAlbums(const QList<Album> &albums, int generation)
{
    return transaction([&]() {
        QSqlQuery query(database());
        query.prepare(QStringLiteral(
            "INSERT INTO album(id, name, sort_name, sort_key, artist_id, artist_name, artist_key, year, genre, song_count, duration_ms, cover_art_id, "
            "created_at, starred_at, rating, seen) VALUES(?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) "
            "ON CONFLICT(id) DO UPDATE SET name = excluded.name, sort_name = excluded.sort_name, sort_key = excluded.sort_key, "
            "artist_id = excluded.artist_id, artist_name = excluded.artist_name, artist_key = excluded.artist_key, year = excluded.year, genre = excluded.genre, "
            "song_count = excluded.song_count, duration_ms = excluded.duration_ms, cover_art_id = excluded.cover_art_id, "
            "created_at = excluded.created_at, starred_at = excluded.starred_at, rating = excluded.rating, seen = excluded.seen"));
        for (const Album &album : albums) {
            int column = 0;
            query.bindValue(column++, text(album.id));
            query.bindValue(column++, text(album.name));
            query.bindValue(column++, text(album.sortName));
            query.bindValue(column++, sortKey(album.sortName, album.name));
            query.bindValue(column++, text(album.artistId));
            query.bindValue(column++, text(album.artistName));
            query.bindValue(column++, nameKey(album.artistName));
            query.bindValue(column++, album.year);
            query.bindValue(column++, text(album.genre));
            query.bindValue(column++, album.songCount);
            query.bindValue(column++, album.durationMs);
            query.bindValue(column++, text(album.coverArtId));
            query.bindValue(column++, text(album.createdAt));
            query.bindValue(column++, text(album.starredAt));
            query.bindValue(column++, album.rating);
            query.bindValue(column++, generation);
            if (!query.exec()) {
                return fail(query.lastError().text());
            }
        }
        return true;
    });
}

bool LibraryStore::upsertSongs(const QList<Song> &songs, int generation)
{
    return transaction([&]() {
        QSqlQuery query(database());
        query.prepare(QStringLiteral(
            "INSERT INTO song(id, album_id, album_name, album_key, artist_id, artist_name, artist_key, title, sort_key, track_no, disc_no, duration_ms, year, genre, "
            "suffix, bitrate, size, path, cover_art_id, starred_at, rating, play_count, rg_track_gain, rg_album_gain, rg_track_peak, "
            "rg_album_peak, updated_at, seen) VALUES(?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) "
            "ON CONFLICT(id) DO UPDATE SET album_id = excluded.album_id, album_name = excluded.album_name, album_key = excluded.album_key, "
            "artist_id = excluded.artist_id, artist_name = excluded.artist_name, artist_key = excluded.artist_key, title = excluded.title, sort_key = excluded.sort_key, track_no = excluded.track_no, "
            "disc_no = excluded.disc_no, duration_ms = excluded.duration_ms, year = excluded.year, genre = excluded.genre, "
            "suffix = excluded.suffix, bitrate = excluded.bitrate, size = excluded.size, path = excluded.path, "
            "cover_art_id = excluded.cover_art_id, starred_at = excluded.starred_at, rating = excluded.rating, "
            "play_count = excluded.play_count, rg_track_gain = excluded.rg_track_gain, rg_album_gain = excluded.rg_album_gain, "
            "rg_track_peak = excluded.rg_track_peak, rg_album_peak = excluded.rg_album_peak, "
            // An answer without the update time (OpenSubsonic) does not know it. It does not erase a value that the native API gave.
            "updated_at = CASE WHEN excluded.updated_at = '' THEN song.updated_at ELSE excluded.updated_at END, seen = excluded.seen"));
        for (const Song &song : songs) {
            int column = 0;
            query.bindValue(column++, text(song.id));
            query.bindValue(column++, text(song.albumId));
            query.bindValue(column++, text(song.albumName));
            query.bindValue(column++, nameKey(song.albumName));
            query.bindValue(column++, text(song.artistId));
            query.bindValue(column++, text(song.artistName));
            query.bindValue(column++, nameKey(song.artistName));
            query.bindValue(column++, text(song.title));
            query.bindValue(column++, nameKey(song.title));
            query.bindValue(column++, song.trackNumber);
            query.bindValue(column++, song.discNumber);
            query.bindValue(column++, song.durationMs);
            query.bindValue(column++, song.year);
            query.bindValue(column++, text(song.genre));
            query.bindValue(column++, text(song.suffix));
            query.bindValue(column++, song.bitRate);
            query.bindValue(column++, song.size);
            query.bindValue(column++, text(song.path));
            query.bindValue(column++, text(song.coverArtId));
            query.bindValue(column++, text(song.starredAt));
            query.bindValue(column++, song.rating);
            query.bindValue(column++, song.playCount);
            query.bindValue(column++, nullableDouble(song.replayGainTrackGain));
            query.bindValue(column++, nullableDouble(song.replayGainAlbumGain));
            query.bindValue(column++, nullableDouble(song.replayGainTrackPeak));
            query.bindValue(column++, nullableDouble(song.replayGainAlbumPeak));
            query.bindValue(column++, text(song.updatedAt));
            query.bindValue(column++, generation);
            if (!query.exec()) {
                return fail(query.lastError().text());
            }
        }
        return true;
    });
}

bool LibraryStore::replaceGenres(const QList<Genre> &genres)
{
    return transaction([&]() {
        if (!exec(QStringLiteral("DELETE FROM genre"))) {
            return false;
        }
        QSqlQuery query(database());
        query.prepare(QStringLiteral("INSERT OR REPLACE INTO genre(name, sort_key, song_count, album_count) VALUES(?, ?, ?, ?)"));
        for (const Genre &genre : genres) {
            int column = 0;
            query.bindValue(column++, text(genre.name));
            query.bindValue(column++, nameKey(genre.name));
            query.bindValue(column++, genre.songCount);
            query.bindValue(column++, genre.albumCount);
            if (!query.exec()) {
                return fail(query.lastError().text());
            }
        }
        return true;
    });
}

bool LibraryStore::replacePlaylists(const QList<Playlist> &playlists)
{
    return transaction([&]() {
        QSet<QString> keep;
        for (const Playlist &playlist : playlists) {
            keep.insert(playlist.id);
        }
        for (const QString &id : playlistIds()) {
            if (!keep.contains(id)
                && (!exec(QStringLiteral("DELETE FROM playlist WHERE id = ?"), {id}) || !exec(QStringLiteral("DELETE FROM playlist_song WHERE playlist_id = ?"), {id}))) {
                return false;
            }
        }
        QSqlQuery query(database());
        query.prepare(QStringLiteral(
            "INSERT INTO playlist(id, name, sort_key, owner, public, song_count, duration_ms, updated_at, cover_art_id) VALUES(?, ?, ?, ?, ?, ?, ?, ?, ?) "
            "ON CONFLICT(id) DO UPDATE SET name = excluded.name, sort_key = excluded.sort_key, owner = excluded.owner, public = excluded.public, "
            "song_count = excluded.song_count, duration_ms = excluded.duration_ms, updated_at = excluded.updated_at, cover_art_id = excluded.cover_art_id"));
        for (const Playlist &playlist : playlists) {
            int column = 0;
            query.bindValue(column++, text(playlist.id));
            query.bindValue(column++, text(playlist.name));
            query.bindValue(column++, nameKey(playlist.name));
            query.bindValue(column++, text(playlist.owner));
            query.bindValue(column++, playlist.isPublic ? 1 : 0);
            query.bindValue(column++, playlist.songCount);
            query.bindValue(column++, playlist.durationMs);
            query.bindValue(column++, text(playlist.updatedAt));
            query.bindValue(column++, text(playlist.coverArtId));
            if (!query.exec()) {
                return fail(query.lastError().text());
            }
        }
        return true;
    });
}

bool LibraryStore::upsertPlaylist(const Playlist &playlist)
{
    return exec(QStringLiteral(
                    "INSERT INTO playlist(id, name, sort_key, owner, public, song_count, duration_ms, updated_at, cover_art_id) VALUES(?, ?, ?, ?, ?, ?, ?, ?, ?) "
                    "ON CONFLICT(id) DO UPDATE SET name = excluded.name, sort_key = excluded.sort_key, owner = excluded.owner, public = excluded.public, "
                    "song_count = excluded.song_count, duration_ms = excluded.duration_ms, updated_at = excluded.updated_at, cover_art_id = excluded.cover_art_id"),
                {text(playlist.id),
                 text(playlist.name),
                 nameKey(playlist.name),
                 text(playlist.owner),
                 playlist.isPublic ? 1 : 0,
                 playlist.songCount,
                 playlist.durationMs,
                 text(playlist.updatedAt),
                 text(playlist.coverArtId)});
}

bool LibraryStore::deletePlaylist(const QString &playlistId)
{
    return transaction([&]() {
        return exec(QStringLiteral("DELETE FROM playlist_song WHERE playlist_id = ?"), {text(playlistId)})
            && exec(QStringLiteral("DELETE FROM playlist WHERE id = ?"), {text(playlistId)});
    });
}

bool LibraryStore::setPlaylistSongs(const QString &playlistId, const QStringList &songIds)
{
    return transaction([&]() {
        if (!exec(QStringLiteral("DELETE FROM playlist_song WHERE playlist_id = ?"), {playlistId})) {
            return false;
        }
        QSqlQuery query(database());
        query.prepare(QStringLiteral("INSERT INTO playlist_song(playlist_id, position, song_id) VALUES(?, ?, ?)"));
        int position = 0;
        for (const QString &songId : songIds) {
            query.bindValue(0, text(playlistId));
            query.bindValue(1, position++);
            query.bindValue(2, text(songId));
            if (!query.exec()) {
                return fail(query.lastError().text());
            }
        }
        return exec(QStringLiteral(
                        "UPDATE playlist SET song_count = ?, duration_ms = COALESCE(("
                        "SELECT SUM(song.duration_ms) FROM playlist_song JOIN song ON song.id = playlist_song.song_id WHERE playlist_song.playlist_id = ?"
                        "), 0) WHERE id = ?"),
                    {static_cast<int>(songIds.size()), text(playlistId), text(playlistId)});
    });
}

bool LibraryStore::replaceStarred(const StarredItems &starred)
{
    const auto mark = [this](const QString &table, const auto &items) {
        if (!exec(QStringLiteral("UPDATE %1 SET starred_at = ''").arg(table))) {
            return false;
        }
        QSqlQuery query(database());
        query.prepare(QStringLiteral("UPDATE %1 SET starred_at = ? WHERE id = ?").arg(table));
        for (const auto &item : items) {
            // A server that gives no time stamp still marks the item as starred.
            query.bindValue(0, text(item.starredAt.isEmpty() ? QStringLiteral("1") : item.starredAt));
            query.bindValue(1, text(item.id));
            if (!query.exec()) {
                return fail(query.lastError().text());
            }
        }
        return true;
    };
    return transaction([&]() {
        return mark(QStringLiteral("artist"), starred.artists) && mark(QStringLiteral("album"), starred.albums)
            && mark(QStringLiteral("song"), starred.songs);
    });
}

QString LibraryStore::starredAt(ItemKind kind, const QString &id) const
{
    QSqlQuery query(database());
    query.prepare(QStringLiteral("SELECT starred_at FROM %1 WHERE id = ?").arg(QLatin1String(tableOf(kind))));
    query.addBindValue(id);
    return query.exec() && query.next() ? query.value(0).toString() : QString();
}

bool LibraryStore::setStarredAt(ItemKind kind, const QString &id, const QString &starredAt)
{
    return exec(QStringLiteral("UPDATE %1 SET starred_at = ? WHERE id = ?").arg(QLatin1String(tableOf(kind))), {text(starredAt), text(id)});
}

int LibraryStore::songRating(const QString &id) const
{
    QSqlQuery query(database());
    query.prepare(QStringLiteral("SELECT rating FROM song WHERE id = ?"));
    query.addBindValue(id);
    return query.exec() && query.next() ? query.value(0).toInt() : 0;
}

bool LibraryStore::setSongRating(const QString &id, int rating)
{
    return exec(QStringLiteral("UPDATE song SET rating = ? WHERE id = ?"), {qBound(0, rating, 5), text(id)});
}

bool LibraryStore::addSongPlay(const QString &id)
{
    return exec(QStringLiteral("UPDATE song SET play_count = play_count + 1 WHERE id = ?"), {text(id)});
}

bool LibraryStore::prune(int generation)
{
    // The offline cache needs some rows: the songs that a pin needs, the albums and artists of these songs, and the pinned albums.
    // These rows stay, also when the server does not list them any more.
    static const QString neededSongs = QStringLiteral("SELECT song_id FROM offline_pin_member");
    static const QString neededAlbums = QStringLiteral("SELECT album_id FROM song WHERE id IN (%1) UNION SELECT item_id FROM offline_pin WHERE kind = 1").arg(neededSongs);
    static const QString neededArtists =
        QStringLiteral("SELECT artist_id FROM song WHERE id IN (%1) UNION SELECT artist_id FROM album WHERE id IN (%2)").arg(neededSongs, neededAlbums);
    return transaction([&]() {
        return exec(QStringLiteral("DELETE FROM song WHERE seen < ? AND id NOT IN (%1)").arg(neededSongs), {generation})
            && exec(QStringLiteral("DELETE FROM album WHERE seen < ? AND id NOT IN (%1)").arg(neededAlbums), {generation})
            && exec(QStringLiteral("DELETE FROM artist WHERE seen < ? AND id NOT IN (%1)").arg(neededArtists), {generation});
    });
}

bool LibraryStore::fillSongCoverArtFromAlbums()
{
    return exec(QStringLiteral("UPDATE song SET cover_art_id = (SELECT cover_art_id FROM album WHERE album.id = song.album_id) "
                               "WHERE cover_art_id = '' AND album_id <> ''"));
}

QVariantList LibraryStore::fetch(const LibraryQuery &query, int offset, int limit) const
{
    const SelectParts parts = selectParts(query);
    const QString sql = QStringLiteral("SELECT %1 FROM %2%3 ORDER BY %4 LIMIT ? OFFSET ?").arg(parts.columns, parts.from, whereClause(parts), parts.orderBy);

    QSqlQuery q(database());
    q.setForwardOnly(true);
    q.prepare(sql);
    for (const QVariant &value : parts.binds) {
        q.addBindValue(value);
    }
    q.addBindValue(limit);
    q.addBindValue(offset);

    QVariantList rows;
    if (!q.exec()) {
        return rows;
    }
    while (q.next()) {
        switch (query.entity) {
        case LibraryEntity::Album:
            rows.append(QVariant::fromValue(albumFromRow(q)));
            break;
        case LibraryEntity::Artist:
            rows.append(QVariant::fromValue(artistFromRow(q)));
            break;
        case LibraryEntity::Song:
            rows.append(QVariant::fromValue(songFromRow(q)));
            break;
        case LibraryEntity::Genre:
            rows.append(QVariant::fromValue(genreFromRow(q)));
            break;
        case LibraryEntity::Playlist:
            rows.append(QVariant::fromValue(playlistFromRow(q)));
            break;
        }
    }
    return rows;
}

int LibraryStore::count(const LibraryQuery &query) const
{
    const SelectParts parts = selectParts(query);
    QSqlQuery q(database());
    q.prepare(QStringLiteral("SELECT COUNT(*) FROM %1%2").arg(parts.from, whereClause(parts)));
    for (const QVariant &value : parts.binds) {
        q.addBindValue(value);
    }
    return q.exec() && q.next() ? q.value(0).toInt() : 0;
}

QList<Song> LibraryStore::songsByIds(const QStringList &ids) const
{
    // SQLite allows a limited number of bound values in one statement.
    constexpr qsizetype kChunk = 500;
    QList<Song> songs;
    for (qsizetype start = 0; start < ids.size(); start += kChunk) {
        const QStringList chunk = ids.mid(start, kChunk);
        const QString marks = QStringList(chunk.size(), QStringLiteral("?")).join(QLatin1Char(','));
        QSqlQuery q(database());
        q.setForwardOnly(true);
        q.prepare(QStringLiteral("SELECT %1 FROM song WHERE id IN (%2)").arg(QLatin1String(kSongColumns), marks));
        for (const QString &id : chunk) {
            q.addBindValue(id);
        }
        if (!q.exec()) {
            continue;
        }
        while (q.next()) {
            songs.append(songFromRow(q));
        }
    }
    return songs;
}

QStringList LibraryStore::missingAlbumIds(const QStringList &ids) const
{
    constexpr qsizetype kChunk = 500;
    QSet<QString> missing(ids.begin(), ids.end());
    for (qsizetype start = 0; start < ids.size(); start += kChunk) {
        const QStringList chunk = ids.mid(start, kChunk);
        const QString marks = QStringList(chunk.size(), QStringLiteral("?")).join(QLatin1Char(','));
        QSqlQuery q(database());
        q.setForwardOnly(true);
        q.prepare(QStringLiteral("SELECT id FROM album WHERE id IN (%1)").arg(marks));
        for (const QString &id : chunk) {
            q.addBindValue(id);
        }
        if (!q.exec()) {
            continue;
        }
        while (q.next()) {
            missing.remove(q.value(0).toString());
        }
    }
    return QStringList(missing.begin(), missing.end());
}

QStringList LibraryStore::albumIds() const
{
    QStringList ids;
    QSqlQuery q(database());
    if (q.exec(QStringLiteral("SELECT id FROM album ORDER BY id"))) {
        while (q.next()) {
            ids.append(q.value(0).toString());
        }
    }
    return ids;
}

QStringList LibraryStore::playlistIds() const
{
    QStringList ids;
    QSqlQuery q(database());
    if (q.exec(QStringLiteral("SELECT id FROM playlist ORDER BY id"))) {
        while (q.next()) {
            ids.append(q.value(0).toString());
        }
    }
    return ids;
}

std::optional<Playlist> LibraryStore::playlistById(const QString &playlistId) const
{
    QSqlQuery q(database());
    q.prepare(QStringLiteral("SELECT %1 FROM playlist WHERE id = ?").arg(QLatin1String(kPlaylistColumns)));
    q.addBindValue(playlistId);
    if (q.exec() && q.next()) {
        return playlistFromRow(q);
    }
    return std::nullopt;
}

QStringList LibraryStore::playlistSongIds(const QString &playlistId) const
{
    QStringList ids;
    QSqlQuery q(database());
    q.prepare(QStringLiteral("SELECT song_id FROM playlist_song WHERE playlist_id = ? ORDER BY position"));
    q.addBindValue(playlistId);
    if (q.exec()) {
        while (q.next()) {
            ids.append(q.value(0).toString());
        }
    }
    return ids;
}
} // namespace Araeplay
