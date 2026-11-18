// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"
#include "core/library/libraryquery.h"

#include <QList>
#include <QSqlDatabase>
#include <QString>
#include <QStringList>
#include <QVariantList>

#include <functional>
#include <optional>

namespace Araeplay
{
/// The SQLite cache of one server library. The server stays the source of truth.
///
/// The class is not thread safe. A QSqlDatabase connection belongs to the thread that opened it.
/// Use the class on one thread only. LibraryService runs it on a worker thread.
///
/// Write functions take the number of the sync as "generation". The rows keep the generation
/// of the last sync that has seen them. prune() removes the rows of older syncs.
class LibraryStore
{
public:
    LibraryStore();
    ~LibraryStore();
    LibraryStore(const LibraryStore &) = delete;
    LibraryStore &operator=(const LibraryStore &) = delete;

    /// Open or create the database file and bring the schema to the newest version.
    /// The path ":memory:" opens a database in memory. Return false on failure.
    bool open(const QString &path);
    void close();

    /// The text of the last error. Empty when the last call worked.
    QString lastError() const
    {
        return m_lastError;
    }

    /// The database connection. Other stores of the same file (OfflineStore) use it, so that one connection on one thread
    /// serves all writes. Use it only on the thread of the store. Do not call it inside a transaction of another store.
    QSqlDatabase connection() const
    {
        return database();
    }

    // Sync state.
    QString syncState(const QString &key) const;
    bool setSyncState(const QString &key, const QString &value);
    /// Raise the sync number by one and return the new number. Return 0 on failure.
    int nextGeneration();
    /// The number of the last sync that started. 0 when no sync has started.
    int currentGeneration() const;

    // Writes. Each call is one transaction.
    bool upsertArtists(const QList<Artist> &artists, int generation);
    /// Add the artists that the cache does not hold. An artist that the cache holds stays as it is, because the record may be a stub.
    bool insertMissingArtists(const QList<Artist> &artists, int generation);
    bool upsertAlbums(const QList<Album> &albums, int generation);
    bool upsertSongs(const QList<Song> &songs, int generation);
    bool replaceGenres(const QList<Genre> &genres);
    /// Store the playlists and remove the playlists that are not in the list.
    bool replacePlaylists(const QList<Playlist> &playlists);
    /// Insert or update one playlist without removing other playlists.
    bool upsertPlaylist(const Playlist &playlist);
    /// Remove a playlist and its song list from the cache.
    bool deletePlaylist(const QString &playlistId);
    bool setPlaylistSongs(const QString &playlistId, const QStringList &songIds);
    /// Mark exactly these items as starred and all other items as not starred.
    bool replaceStarred(const StarredItems &starred);
    /// Remove artists, albums, and songs that no sync since "generation" has seen.
    bool prune(int generation);
    /// Give the songs without cover art the cover art of their album.
    bool fillSongCoverArtFromAlbums();

    // The state that the user sets. Each write is one statement. An item that the cache does not hold is left alone.
    /// The star of an item as time stamp text. Empty when the item is not starred or the cache does not hold it.
    QString starredAt(ItemKind kind, const QString &id) const;
    /// Star an item with a time stamp text, or unstar it with an empty text.
    bool setStarredAt(ItemKind kind, const QString &id, const QString &starredAt);
    /// The rating of a song from 1 to 5. 0 when the song has none or the cache does not hold it.
    int songRating(const QString &id) const;
    bool setSongRating(const QString &id, int rating);
    /// Count one more play of a song.
    bool addSongPlay(const QString &id);

    // Reads.
    QVariantList fetch(const LibraryQuery &query, int offset, int limit) const;
    int count(const LibraryQuery &query) const;
    /// The songs of the cache that have one of the ids, in no fixed order. An id that the cache does not hold gives no song.
    QList<Song> songsByIds(const QStringList &ids) const;
    QStringList albumIds() const;
    /// The ids of the list that the cache has no album row for.
    QStringList missingAlbumIds(const QStringList &ids) const;
    QStringList playlistIds() const;
    std::optional<Playlist> playlistById(const QString &playlistId) const;
    QStringList playlistSongIds(const QString &playlistId) const;

private:
    bool exec(const QString &sql, const QVariantList &binds = {});
    /// Make the sort keys of all rows again when the rules of the keys changed (the number in the sync state "sort_key_version").
    bool rebuildSortKeys();
    /// Run the body in a transaction. Roll back when the body returns false.
    bool transaction(const std::function<bool()> &body);
    bool fail(const QString &message);

    QSqlDatabase database() const;

    QString m_connectionName;
    QString m_lastError;
    bool m_open = false;
};
} // namespace Araeplay
