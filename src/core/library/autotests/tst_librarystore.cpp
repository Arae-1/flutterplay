// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/librarystore.h"
#include "core/library/playqueuecopystore.h"

#include <QSqlDatabase>
#include <QSqlQuery>
#include <QTemporaryDir>
#include <QSet>
#include <QTest>

using namespace Araeplay;

namespace
{
Artist makeArtist(const QString &id, const QString &name)
{
    Artist artist;
    artist.id = id;
    artist.name = name;
    return artist;
}

Album makeAlbum(const QString &id, const QString &name, const QString &artistId = {}, int year = 2000)
{
    Album album;
    album.id = id;
    album.name = name;
    album.artistId = artistId;
    album.artistName = artistId.toUpper();
    album.year = year;
    return album;
}

Song makeSong(const QString &id, const QString &title, const QString &albumId = {}, int disc = 1, int track = 1)
{
    Song song;
    song.id = id;
    song.title = title;
    song.albumId = albumId;
    song.albumName = QStringLiteral("album ") + albumId;
    song.discNumber = disc;
    song.trackNumber = track;
    return song;
}

QStringList list(std::initializer_list<const char *> items)
{
    QStringList result;
    for (const char *item : items) {
        result.append(QString::fromLatin1(item));
    }
    return result;
}

template<typename T>
QStringList ids(const QVariantList &rows)
{
    QStringList result;
    for (const QVariant &row : rows) {
        result.append(row.value<T>().id);
    }
    return result;
}

LibraryQuery query(LibraryEntity entity, const QString &sort = {}, bool descending = false)
{
    LibraryQuery q;
    q.entity = entity;
    q.sort = SortSpec{sort, descending};
    return q;
}
} // namespace

class TestLibraryStore : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void opensInMemoryAndStartsEmpty()
    {
        LibraryStore store;
        QVERIFY2(store.open(QStringLiteral(":memory:")), qPrintable(store.lastError()));
        for (auto entity : {LibraryEntity::Album, LibraryEntity::Artist, LibraryEntity::Song, LibraryEntity::Genre, LibraryEntity::Playlist}) {
            QCOMPARE(store.count(query(entity)), 0);
            QVERIFY(store.fetch(query(entity), 0, 10).isEmpty());
        }
    }

    void fileSurvivesReopen()
    {
        QTemporaryDir directory;
        const QString path = directory.filePath(QStringLiteral("library.sqlite"));
        {
            LibraryStore store;
            QVERIFY(store.open(path));
            QVERIFY2(store.upsertAlbums({makeAlbum(QStringLiteral("a1"), QStringLiteral("One"))}, 1), qPrintable(store.lastError()));
            QVERIFY(store.setSyncState(QStringLiteral("last_scan"), QStringLiteral("T")));
        }
        LibraryStore store;
        QVERIFY(store.open(path));
        QCOMPARE(store.count(query(LibraryEntity::Album)), 1);
        QCOMPARE(store.syncState(QStringLiteral("last_scan")), QStringLiteral("T"));
        QCOMPARE(store.syncState(QStringLiteral("missing")), QString());
    }

    void databaseOfANewerVersionIsRefused()
    {
        QTemporaryDir directory;
        const QString path = directory.filePath(QStringLiteral("library.sqlite"));
        {
            LibraryStore store;
            QVERIFY(store.open(path));
        }
        {
            QSqlDatabase db = QSqlDatabase::addDatabase(QStringLiteral("QSQLITE"), QStringLiteral("test-version"));
            db.setDatabaseName(path);
            QVERIFY(db.open());
            QVERIFY(QSqlQuery(db).exec(QStringLiteral("PRAGMA user_version = 99")));
            db.close();
        }
        QSqlDatabase::removeDatabase(QStringLiteral("test-version"));

        LibraryStore store;
        QVERIFY(!store.open(path));
        QVERIFY(!store.lastError().isEmpty());
    }

    void generationsCountUp()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        QCOMPARE(store.nextGeneration(), 1);
        QCOMPARE(store.nextGeneration(), 2);
    }

    void upsertUpdatesExistingRows()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        QVERIFY(store.upsertAlbums({makeAlbum(QStringLiteral("a1"), QStringLiteral("Old"))}, 1));
        QVERIFY(store.upsertAlbums({makeAlbum(QStringLiteral("a1"), QStringLiteral("New"))}, 2));
        const QVariantList rows = store.fetch(query(LibraryEntity::Album), 0, 10);
        QCOMPARE(rows.size(), 1);
        QCOMPARE(rows.first().value<Album>().name, QStringLiteral("New"));
    }

    void updateTimeOfASongIsStoredAndAnAnswerWithoutItKeepsTheValue()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        Song song = makeSong(QStringLiteral("s1"), QStringLiteral("One"));
        song.updatedAt = QStringLiteral("2026-01-02T03:04:05Z");
        QVERIFY(store.upsertSongs({song}, 1));
        QCOMPARE(store.songsByIds({QStringLiteral("s1")}).first().updatedAt, QStringLiteral("2026-01-02T03:04:05Z"));

        // An OpenSubsonic answer does not know the time. It does not erase the value.
        song.updatedAt.clear();
        song.title = QStringLiteral("Two");
        QVERIFY(store.upsertSongs({song}, 2));
        const Song kept = store.songsByIds({QStringLiteral("s1")}).first();
        QCOMPARE(kept.title, QStringLiteral("Two"));
        QCOMPARE(kept.updatedAt, QStringLiteral("2026-01-02T03:04:05Z"));

        song.updatedAt = QStringLiteral("2026-06-06T00:00:00Z");
        QVERIFY(store.upsertSongs({song}, 3));
        QCOMPARE(store.songsByIds({QStringLiteral("s1")}).first().updatedAt, QStringLiteral("2026-06-06T00:00:00Z"));
    }

    void migrationToVersionFourMakesTheNextSyncReadAllSongs()
    {
        QTemporaryDir directory;
        const QString path = directory.filePath(QStringLiteral("library.sqlite"));
        {
            // A cache of schema version 3: no column updated_at, and a last scan time that lets a sync skip the content.
            LibraryStore store;
            QVERIFY(store.open(path));
            QVERIFY(store.upsertSongs({makeSong(QStringLiteral("s1"), QStringLiteral("One"))}, 1));
            QVERIFY(store.setSyncState(QStringLiteral("last_scan"), QStringLiteral("T")));
            QVERIFY(store.setSyncState(QStringLiteral("content_complete"), QStringLiteral("1")));
            QSqlDatabase db = store.connection();
            QVERIFY(QSqlQuery(db).exec(QStringLiteral("ALTER TABLE song DROP COLUMN updated_at")));
            QVERIFY(QSqlQuery(db).exec(QStringLiteral("ALTER TABLE offline_file DROP COLUMN part_validator")));
            QVERIFY(QSqlQuery(db).exec(QStringLiteral("ALTER TABLE song DROP COLUMN artist_key")));
            QVERIFY(QSqlQuery(db).exec(QStringLiteral("ALTER TABLE song DROP COLUMN album_key")));
            QVERIFY(QSqlQuery(db).exec(QStringLiteral("ALTER TABLE album DROP COLUMN artist_key")));
            QVERIFY(QSqlQuery(db).exec(QStringLiteral("DROP TABLE write_queue")));
            QVERIFY(QSqlQuery(db).exec(QStringLiteral("DROP TABLE play_queue_copy")));
            QVERIFY(QSqlQuery(db).exec(QStringLiteral("DROP TABLE home_list")));
            QVERIFY(QSqlQuery(db).exec(QStringLiteral("DROP TABLE home_list_state")));
            QVERIFY(QSqlQuery(db).exec(QStringLiteral("DROP TABLE artist_info")));
            QVERIFY(QSqlQuery(db).exec(QStringLiteral("DROP TABLE play_history")));
            QVERIFY(QSqlQuery(db).exec(QStringLiteral("PRAGMA user_version = 3")));
        }
        LibraryStore store;
        QVERIFY2(store.open(path), qPrintable(store.lastError()));
        QCOMPARE(store.syncState(QStringLiteral("last_scan")), QString());
        // The songs stay, and the new column is empty.
        const QList<Song> songs = store.songsByIds({QStringLiteral("s1")});
        QCOMPARE(songs.size(), 1);
        QVERIFY(songs.first().updatedAt.isEmpty());
        // The table of the local play queue exists after the migration.
        QVERIFY(PlayQueueCopyStore(store).save(PlayQueueCopy{{QStringLiteral("s1")}, 0, 5, 1}));
        QCOMPARE(PlayQueueCopyStore(store).load().songIds, QStringList{QStringLiteral("s1")});
        // The scan time is reset once: the next migration run does not touch a new value.
        QVERIFY(store.setSyncState(QStringLiteral("last_scan"), QStringLiteral("U")));
        store.close();
        LibraryStore again;
        QVERIFY(again.open(path));
        QCOMPARE(again.syncState(QStringLiteral("last_scan")), QStringLiteral("U"));
    }

    void missingArtistsAreAddedAndKnownArtistsStayAsTheyAre()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        QCOMPARE(store.currentGeneration(), 0);
        QCOMPARE(store.nextGeneration(), 1);
        QCOMPARE(store.currentGeneration(), 1);
        Artist known = makeArtist(QStringLiteral("a1"), QStringLiteral("Real name"));
        known.albumCount = 7;
        QVERIFY(store.upsertArtists({known}, 1));
        QVERIFY(store.insertMissingArtists({makeArtist(QStringLiteral("a1"), QStringLiteral("Stub")), makeArtist(QStringLiteral("a2"), QStringLiteral("New"))}, 1));
        const QVariantList rows = store.fetch(query(LibraryEntity::Artist), 0, 10);
        QCOMPARE(rows.size(), 2);
        for (const QVariant &row : rows) {
            const Artist artist = row.value<Artist>();
            if (artist.id == QLatin1String("a1")) {
                QCOMPARE(artist.name, QStringLiteral("Real name"));
                QCOMPARE(artist.albumCount, 7);
            } else {
                QCOMPARE(artist.name, QStringLiteral("New"));
            }
        }
    }

    void songsByIdsGivesTheKnownSongs()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        QList<Song> songs;
        for (int i = 0; i < 1200; ++i) {
            songs.append(makeSong(QStringLiteral("s%1").arg(i), QStringLiteral("T%1").arg(i)));
        }
        QVERIFY(store.upsertSongs(songs, 1));
        QStringList ids{QStringLiteral("s0"), QStringLiteral("nope"), QStringLiteral("s1199"), QStringLiteral("s600"), QStringLiteral("s600")};
        const QList<Song> found = store.songsByIds(ids);
        QSet<QString> foundIds;
        for (const Song &song : found) {
            foundIds.insert(song.id);
        }
        QCOMPARE(foundIds, QSet<QString>({QStringLiteral("s0"), QStringLiteral("s600"), QStringLiteral("s1199")}));
        QVERIFY(store.songsByIds({}).isEmpty());
        // More ids than one statement holds.
        QStringList many;
        for (int i = 0; i < 1200; ++i) {
            many.append(QStringLiteral("s%1").arg(i));
        }
        QCOMPARE(store.songsByIds(many).size(), 1200);
        // An id with SQL characters is only a value.
        QVERIFY(store.songsByIds({QStringLiteral("x') OR ('1'='1")}).isEmpty());
    }

    void albumSortOrders()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        Album b = makeAlbum(QStringLiteral("b"), QStringLiteral("beta"), QStringLiteral("z"), 2010);
        b.createdAt = QStringLiteral("2026-01-01");
        Album a = makeAlbum(QStringLiteral("a"), QStringLiteral("Alpha"), QStringLiteral("y"), 1990);
        a.createdAt = QStringLiteral("2026-03-01");
        Album c = makeAlbum(QStringLiteral("c"), QStringLiteral("Gamma"), QStringLiteral("x"), 2020);
        c.createdAt = QStringLiteral("2026-02-01");
        c.sortName = QStringLiteral("aaa gamma"); // The sort name wins over the name.
        QVERIFY(store.upsertAlbums({b, a, c}, 1));

        QCOMPARE(ids<Album>(store.fetch(query(LibraryEntity::Album), 0, 10)), list({"c", "a", "b"}));
        QCOMPARE(ids<Album>(store.fetch(query(LibraryEntity::Album, QStringLiteral("year"), true), 0, 10)), list({"c", "b", "a"}));
        QCOMPARE(ids<Album>(store.fetch(query(LibraryEntity::Album, QStringLiteral("added"), true), 0, 10)), list({"a", "c", "b"}));
        QCOMPARE(ids<Album>(store.fetch(query(LibraryEntity::Album, QStringLiteral("artist")), 0, 10)), list({"c", "a", "b"}));
        QCOMPARE(ids<Album>(store.fetch(query(LibraryEntity::Album, QStringLiteral("unknown")), 0, 10)), list({"c", "a", "b"}));
    }

    void albumFilters()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        Album a = makeAlbum(QStringLiteral("a"), QStringLiteral("A"), QStringLiteral("ar1"));
        a.genre = QStringLiteral("Pop");
        a.starredAt = QStringLiteral("T");
        Album b = makeAlbum(QStringLiteral("b"), QStringLiteral("B"), QStringLiteral("ar2"));
        b.genre = QStringLiteral("Rock");
        QVERIFY(store.upsertAlbums({a, b}, 1));

        LibraryQuery q = query(LibraryEntity::Album);
        q.artistId = QStringLiteral("ar2");
        QCOMPARE(ids<Album>(store.fetch(q, 0, 10)), list({"b"}));
        q = query(LibraryEntity::Album);
        q.genre = QStringLiteral("Pop");
        QCOMPARE(ids<Album>(store.fetch(q, 0, 10)), list({"a"}));
        q = query(LibraryEntity::Album);
        q.starredOnly = true;
        QCOMPARE(ids<Album>(store.fetch(q, 0, 10)), list({"a"}));
        QCOMPARE(store.count(q), 1);
    }

    void genreFilterIgnoresCase()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        Album a = makeAlbum(QStringLiteral("a"), QStringLiteral("A"));
        a.genre = QStringLiteral("electronic");
        Album b = makeAlbum(QStringLiteral("b"), QStringLiteral("B"));
        b.genre = QStringLiteral("Electronic");
        Album none = makeAlbum(QStringLiteral("n"), QStringLiteral("N"));
        QVERIFY(store.upsertAlbums({a, b, none}, 1));
        Song s = makeSong(QStringLiteral("s1"), QStringLiteral("S1"), QStringLiteral("a"));
        s.genre = QStringLiteral("IDM");
        Song t = makeSong(QStringLiteral("s2"), QStringLiteral("S2"), QStringLiteral("a"));
        t.genre = QStringLiteral("Idm");
        Song empty = makeSong(QStringLiteral("s3"), QStringLiteral("S3"), QStringLiteral("a"));
        empty.genre = QString();
        QVERIFY(store.upsertSongs({s, t, empty}, 1));

        LibraryQuery q = query(LibraryEntity::Album);
        q.genre = QStringLiteral("Electronic");
        QCOMPARE(ids<Album>(store.fetch(q, 0, 10)), list({"a", "b"}));
        QCOMPARE(store.count(q), 2);
        q = query(LibraryEntity::Song);
        q.genre = QStringLiteral("Idm");
        QCOMPARE(ids<Song>(store.fetch(q, 0, 10)), list({"s1", "s2"}));
        QCOMPARE(store.count(q), 2);
    }

    void filterValuesAreNotInterpretedAsSql()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        Album a = makeAlbum(QStringLiteral("a"), QStringLiteral("A"));
        a.genre = QStringLiteral("Rock' OR '1'='1");
        QVERIFY(store.upsertAlbums({a, makeAlbum(QStringLiteral("b"), QStringLiteral("B"))}, 1));
        LibraryQuery q = query(LibraryEntity::Album);
        q.genre = QStringLiteral("x' OR '1'='1");
        QVERIFY(store.fetch(q, 0, 10).isEmpty());
        q.genre = a.genre;
        QCOMPARE(store.count(q), 1);
    }

    void songOrderInAlbum()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        QVERIFY(store.upsertSongs({makeSong(QStringLiteral("s3"), QStringLiteral("A"), QStringLiteral("al"), 2, 1),
                                   makeSong(QStringLiteral("s2"), QStringLiteral("B"), QStringLiteral("al"), 1, 2),
                                   makeSong(QStringLiteral("s1"), QStringLiteral("C"), QStringLiteral("al"), 1, 1),
                                   makeSong(QStringLiteral("x"), QStringLiteral("D"), QStringLiteral("other"))},
                                  1));
        LibraryQuery q = query(LibraryEntity::Song);
        q.albumId = QStringLiteral("al");
        QCOMPARE(ids<Song>(store.fetch(q, 0, 10)), list({"s1", "s2", "s3"}));
        QCOMPARE(store.count(q), 3);
        q.sort = SortSpec{QStringLiteral("title"), false};
        QCOMPARE(ids<Song>(store.fetch(q, 0, 10)), list({"s3", "s2", "s1"}));
    }

    void songRandomOrderHoldsEverySongOnce()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        QList<Song> songs;
        QStringList expected;
        for (int i = 0; i < 30; ++i) {
            const QString id = QStringLiteral("s%1").arg(i, 2, 10, QLatin1Char('0'));
            songs.append(makeSong(id, id, QStringLiteral("al")));
            expected.append(id);
        }
        QVERIFY(store.upsertSongs(songs, 1));
        const LibraryQuery q = query(LibraryEntity::Song, QStringLiteral("random"));
        QStringList first = ids<Song>(store.fetch(q, 0, 100));
        QCOMPARE(first.size(), 30);
        // The chance that two random orders of 30 songs are both the sorted order is nearly zero.
        QStringList second = ids<Song>(store.fetch(q, 0, 100));
        QVERIFY(first != expected || second != expected);
        first.sort();
        QCOMPARE(first, expected);
        QCOMPARE(ids<Song>(store.fetch(q, 0, 5)).size(), 5);
    }

    void songFieldsRoundTrip()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        Song song = makeSong(QStringLiteral("s1"), QStringLiteral("Title"), QStringLiteral("al"), 2, 5);
        song.artistId = QStringLiteral("ar");
        song.artistName = QStringLiteral("Artist");
        song.durationMs = 185'000;
        song.year = 1999;
        song.genre = QStringLiteral("Pop");
        song.suffix = QStringLiteral("flac");
        song.bitRate = 900;
        song.size = 5'000'000'000LL;
        song.path = QStringLiteral("a/b.flac");
        song.coverArtId = QStringLiteral("mf-s1");
        song.starredAt = QStringLiteral("T");
        song.rating = 4;
        song.playCount = 9;
        song.replayGainTrackGain = -6.5;
        QVERIFY(store.upsertSongs({song}, 1));

        const Song loaded = store.fetch(query(LibraryEntity::Song), 0, 1).first().value<Song>();
        QCOMPARE(loaded.title, song.title);
        QCOMPARE(loaded.artistName, song.artistName);
        QCOMPARE(loaded.discNumber, 2);
        QCOMPARE(loaded.trackNumber, 5);
        QCOMPARE(loaded.durationMs, song.durationMs);
        QCOMPARE(loaded.size, song.size);
        QCOMPARE(loaded.coverArtId, song.coverArtId);
        QVERIFY(loaded.isStarred());
        QCOMPARE(loaded.rating, 4);
        QCOMPARE(loaded.playCount, 9);
        QCOMPARE(loaded.replayGainTrackGain, -6.5);
        QVERIFY(qIsNaN(loaded.replayGainAlbumGain));
    }

    void pagingOfTenThousandSongs()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        constexpr int kSongs = 10'000;
        constexpr int kBatch = 500;
        for (int start = 0; start < kSongs; start += kBatch) {
            QList<Song> batch;
            for (int i = start; i < start + kBatch; ++i) {
                // The title has the same text for ten songs, so the order depends on the tie breaker.
                batch.append(makeSong(QStringLiteral("id%1").arg(i, 5, 10, QLatin1Char('0')), QStringLiteral("Title %1").arg(i / 10), QStringLiteral("al%1").arg(i / 12)));
            }
            QVERIFY(store.upsertSongs(batch, 1));
        }
        const LibraryQuery q = query(LibraryEntity::Song);
        QCOMPARE(store.count(q), kSongs);

        QSet<QString> seen;
        constexpr int kPage = 100;
        for (int offset = 0; offset < kSongs; offset += kPage) {
            const QVariantList page = store.fetch(q, offset, kPage);
            QCOMPARE(page.size(), kPage);
            for (const QString &id : ids<Song>(page)) {
                QVERIFY2(!seen.contains(id), qPrintable(id));
                seen.insert(id);
            }
        }
        QCOMPARE(seen.size(), kSongs);
        QVERIFY(store.fetch(q, kSongs, kPage).isEmpty());
        QCOMPARE(store.fetch(q, kSongs - 30, kPage).size(), 30);
    }

    void pruneRemovesRowsOfOlderSyncs()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        QVERIFY(store.upsertArtists({makeArtist(QStringLiteral("ar1"), QStringLiteral("One")), makeArtist(QStringLiteral("ar2"), QStringLiteral("Two"))}, 1));
        QVERIFY(store.upsertAlbums({makeAlbum(QStringLiteral("a1"), QStringLiteral("One")), makeAlbum(QStringLiteral("a2"), QStringLiteral("Two"))}, 1));
        QVERIFY(store.upsertSongs({makeSong(QStringLiteral("s1"), QStringLiteral("One")), makeSong(QStringLiteral("s2"), QStringLiteral("Two"))}, 1));

        QVERIFY(store.upsertArtists({makeArtist(QStringLiteral("ar1"), QStringLiteral("One"))}, 2));
        QVERIFY(store.upsertAlbums({makeAlbum(QStringLiteral("a2"), QStringLiteral("Two"))}, 2));
        QVERIFY(store.upsertSongs({makeSong(QStringLiteral("s1"), QStringLiteral("One"))}, 2));
        QVERIFY(store.prune(2));

        QCOMPARE(ids<Artist>(store.fetch(query(LibraryEntity::Artist), 0, 10)), list({"ar1"}));
        QCOMPARE(ids<Album>(store.fetch(query(LibraryEntity::Album), 0, 10)), list({"a2"}));
        QCOMPARE(ids<Song>(store.fetch(query(LibraryEntity::Song), 0, 10)), list({"s1"}));
    }

    void artistQueryWithAnIdGivesOnlyThatArtist()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        QVERIFY(store.upsertArtists({makeArtist(QStringLiteral("ar1"), QStringLiteral("One")), makeArtist(QStringLiteral("ar2"), QStringLiteral("Two"))}, 1));

        LibraryQuery q = query(LibraryEntity::Artist);
        q.artistId = QStringLiteral("ar2");
        QCOMPARE(ids<Artist>(store.fetch(q, 0, 10)), list({"ar2"}));
        QCOMPARE(store.count(q), 1);
        q.artistId = QStringLiteral("unknown");
        QVERIFY(store.fetch(q, 0, 10).isEmpty());
    }

    void replaceStarredSetsAndClears()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        Album a1 = makeAlbum(QStringLiteral("a1"), QStringLiteral("One"));
        a1.starredAt = QStringLiteral("old");
        QVERIFY(store.upsertAlbums({a1, makeAlbum(QStringLiteral("a2"), QStringLiteral("Two"))}, 1));
        QVERIFY(store.upsertSongs({makeSong(QStringLiteral("s1"), QStringLiteral("One"))}, 1));
        QVERIFY(store.upsertArtists({makeArtist(QStringLiteral("ar1"), QStringLiteral("One"))}, 1));

        StarredItems starred;
        starred.albums.append(makeAlbum(QStringLiteral("a2"), QStringLiteral("Two")));
        starred.songs.append(makeSong(QStringLiteral("s1"), QStringLiteral("One")));
        QVERIFY(store.replaceStarred(starred));

        LibraryQuery q = query(LibraryEntity::Album);
        q.starredOnly = true;
        QCOMPARE(ids<Album>(store.fetch(q, 0, 10)), list({"a2"}));
        q = query(LibraryEntity::Song);
        q.starredOnly = true;
        QCOMPARE(store.count(q), 1);
        q = query(LibraryEntity::Artist);
        q.starredOnly = true;
        QCOMPARE(store.count(q), 0);
    }

    void genresAreReplaced()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        Genre pop;
        pop.name = QStringLiteral("Pop");
        pop.songCount = 5;
        Genre ambient;
        ambient.name = QStringLiteral("ambient");
        QVERIFY(store.replaceGenres({pop, ambient}));
        QVERIFY(store.replaceGenres({pop}));
        const QVariantList rows = store.fetch(query(LibraryEntity::Genre), 0, 10);
        QCOMPARE(rows.size(), 1);
        QCOMPARE(rows.first().value<Genre>().songCount, 5);
    }

    void playlistKeepsOrderAndDuplicates()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        QVERIFY(store.upsertSongs({makeSong(QStringLiteral("s1"), QStringLiteral("A")), makeSong(QStringLiteral("s2"), QStringLiteral("B"))}, 1));
        Playlist playlist;
        playlist.id = QStringLiteral("p1");
        playlist.name = QStringLiteral("Mix");
        QVERIFY(store.replacePlaylists({playlist}));
        QVERIFY(store.setPlaylistSongs(QStringLiteral("p1"), {QStringLiteral("s2"), QStringLiteral("s1"), QStringLiteral("s2")}));

        LibraryQuery q = query(LibraryEntity::Song);
        q.playlistId = QStringLiteral("p1");
        QCOMPARE(ids<Song>(store.fetch(q, 0, 10)), list({"s2", "s1", "s2"}));
        QCOMPARE(store.count(q), 3);

        QVERIFY(store.setPlaylistSongs(QStringLiteral("p1"), {QStringLiteral("s1")}));
        QCOMPARE(ids<Song>(store.fetch(q, 0, 10)), list({"s1"}));
    }

    void playlistCrudAndOwnerFilters()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        Song s1 = makeSong(QStringLiteral("s1"), QStringLiteral("A"));
        s1.durationMs = 120'000;
        Song s2 = makeSong(QStringLiteral("s2"), QStringLiteral("B"));
        s2.durationMs = 180'000;
        QVERIFY(store.upsertSongs({s1, s2}, 1));

        Playlist own;
        own.id = QStringLiteral("p1");
        own.name = QStringLiteral("Mine");
        own.owner = QStringLiteral("ann");

        Playlist noOwner;
        noOwner.id = QStringLiteral("p2");
        noOwner.name = QStringLiteral("Local");
        noOwner.owner = QString();

        Playlist shared;
        shared.id = QStringLiteral("p3");
        shared.name = QStringLiteral("Shared");
        shared.owner = QStringLiteral("bob");
        shared.isPublic = true;

        QVERIFY(store.upsertPlaylist(own));
        QVERIFY(store.upsertPlaylist(noOwner));
        QVERIFY(store.upsertPlaylist(shared));

        QVERIFY(store.setPlaylistSongs(QStringLiteral("p1"), {QStringLiteral("s1"), QStringLiteral("s2"), QStringLiteral("s1")}));
        QCOMPARE(store.playlistSongIds(QStringLiteral("p1")), list({"s1", "s2", "s1"}));

        const std::optional<Playlist> loaded = store.playlistById(QStringLiteral("p1"));
        QVERIFY(loaded.has_value());
        QCOMPARE(loaded->name, QStringLiteral("Mine"));
        QCOMPARE(loaded->songCount, 3);
        QCOMPARE(loaded->durationMs, 420'000);
        QVERIFY(!store.playlistById(QStringLiteral("missing")).has_value());

        LibraryQuery ownQuery = query(LibraryEntity::Playlist);
        ownQuery.playlistOwner = QStringLiteral("ann");
        ownQuery.sharedPlaylistsOnly = false;
        QCOMPARE(ids<Playlist>(store.fetch(ownQuery, 0, 10)), list({"p2", "p1"}));
        QCOMPARE(store.count(ownQuery), 2);

        LibraryQuery sharedQuery = query(LibraryEntity::Playlist);
        sharedQuery.playlistOwner = QStringLiteral("ann");
        sharedQuery.sharedPlaylistsOnly = true;
        QCOMPARE(ids<Playlist>(store.fetch(sharedQuery, 0, 10)), list({"p3"}));
        QCOMPARE(store.count(sharedQuery), 1);

        QVERIFY(store.deletePlaylist(QStringLiteral("p1")));
        QVERIFY(!store.playlistById(QStringLiteral("p1")).has_value());
        QVERIFY(store.playlistSongIds(QStringLiteral("p1")).isEmpty());
    }

    void replacePlaylistsRemovesMissingPlaylistsAndTheirSongs()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        Playlist one;
        one.id = QStringLiteral("p1");
        one.name = QStringLiteral("One");
        Playlist two;
        two.id = QStringLiteral("p2");
        two.name = QStringLiteral("Two");
        QVERIFY(store.replacePlaylists({one, two}));
        QVERIFY(store.setPlaylistSongs(QStringLiteral("p1"), {QStringLiteral("s1")}));
        QVERIFY(store.setPlaylistSongs(QStringLiteral("p2"), {QStringLiteral("s1")}));

        two.name = QStringLiteral("Renamed");
        QVERIFY(store.replacePlaylists({two}));
        QCOMPARE(store.playlistIds(), list({"p2"}));
        QCOMPARE(store.fetch(query(LibraryEntity::Playlist), 0, 10).first().value<Playlist>().name, QStringLiteral("Renamed"));

        // The songs of the kept playlist stay. The songs of the removed playlist go.
        LibraryQuery q = query(LibraryEntity::Song);
        q.playlistId = QStringLiteral("p2");
        QVERIFY(store.upsertSongs({makeSong(QStringLiteral("s1"), QStringLiteral("A"))}, 1));
        QCOMPARE(store.count(q), 1);
        q.playlistId = QStringLiteral("p1");
        QCOMPARE(store.count(q), 0);
    }

    void starsAndRatingsAreSetAndRead()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        QVERIFY(store.upsertArtists({makeArtist(QStringLiteral("ar"), QStringLiteral("Artist"))}, 1));
        QVERIFY(store.upsertAlbums({makeAlbum(QStringLiteral("al"), QStringLiteral("Album"), QStringLiteral("ar"))}, 1));
        QVERIFY(store.upsertSongs({makeSong(QStringLiteral("s1"), QStringLiteral("One"), QStringLiteral("al"))}, 1));

        QCOMPARE(store.starredAt(ItemKind::Song, QStringLiteral("s1")), QString());
        QVERIFY(store.setStarredAt(ItemKind::Song, QStringLiteral("s1"), QStringLiteral("2026-11-05T10:00:00Z")));
        QVERIFY(store.setStarredAt(ItemKind::Album, QStringLiteral("al"), QStringLiteral("2026-11-05T10:00:01Z")));
        QVERIFY(store.setStarredAt(ItemKind::Artist, QStringLiteral("ar"), QStringLiteral("2026-11-05T10:00:02Z")));
        QCOMPARE(store.starredAt(ItemKind::Song, QStringLiteral("s1")), QStringLiteral("2026-11-05T10:00:00Z"));
        QCOMPARE(store.starredAt(ItemKind::Album, QStringLiteral("al")), QStringLiteral("2026-11-05T10:00:01Z"));
        QCOMPARE(store.starredAt(ItemKind::Artist, QStringLiteral("ar")), QStringLiteral("2026-11-05T10:00:02Z"));
        // The lists of starred items see the change.
        LibraryQuery starred = query(LibraryEntity::Song);
        starred.starredOnly = true;
        QCOMPARE(ids<Song>(store.fetch(starred, 0, 10)), list({"s1"}));
        QVERIFY(store.setStarredAt(ItemKind::Song, QStringLiteral("s1"), QString()));
        QVERIFY(store.fetch(starred, 0, 10).isEmpty());

        QCOMPARE(store.songRating(QStringLiteral("s1")), 0);
        QVERIFY(store.setSongRating(QStringLiteral("s1"), 4));
        QCOMPARE(store.songRating(QStringLiteral("s1")), 4);
        QCOMPARE(store.fetch(query(LibraryEntity::Song), 0, 10).first().value<Song>().rating, 4);
        QVERIFY(store.setSongRating(QStringLiteral("s1"), 9));
        QCOMPARE(store.songRating(QStringLiteral("s1")), 5);
    }

    void aSongThatTheCacheDoesNotHoldIsLeftAlone()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        QVERIFY(store.setStarredAt(ItemKind::Song, QStringLiteral("none"), QStringLiteral("x")));
        QVERIFY(store.setSongRating(QStringLiteral("none"), 3));
        QVERIFY(store.addSongPlay(QStringLiteral("none")));
        QCOMPARE(store.starredAt(ItemKind::Song, QStringLiteral("none")), QString());
        QCOMPARE(store.songRating(QStringLiteral("none")), 0);
        QCOMPARE(store.count(query(LibraryEntity::Song)), 0);
    }

    void aPlayRaisesThePlayCount()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        Song song = makeSong(QStringLiteral("s1"), QStringLiteral("One"));
        song.playCount = 5;
        QVERIFY(store.upsertSongs({song, makeSong(QStringLiteral("s2"), QStringLiteral("Two"))}, 1));
        QVERIFY(store.addSongPlay(QStringLiteral("s1")));
        QVERIFY(store.addSongPlay(QStringLiteral("s1")));
        QVERIFY(store.addSongPlay(QStringLiteral("s2")));
        QHash<QString, qint64> counts;
        for (const QVariant &row : store.fetch(query(LibraryEntity::Song), 0, 10)) {
            counts.insert(row.value<Song>().id, row.value<Song>().playCount);
        }
        QCOMPARE(counts.value(QStringLiteral("s1")), qint64(7));
        QCOMPARE(counts.value(QStringLiteral("s2")), qint64(1));
    }

    void songCoverArtComesFromTheAlbum()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        Album album = makeAlbum(QStringLiteral("al"), QStringLiteral("Album"));
        album.coverArtId = QStringLiteral("al-al");
        QVERIFY(store.upsertAlbums({album}, 1));
        Song own = makeSong(QStringLiteral("s1"), QStringLiteral("A"), QStringLiteral("al"));
        own.coverArtId = QStringLiteral("mf-s1");
        QVERIFY(store.upsertSongs({own, makeSong(QStringLiteral("s2"), QStringLiteral("B"), QStringLiteral("al")), makeSong(QStringLiteral("s3"), QStringLiteral("C"))}, 1));
        QVERIFY(store.fillSongCoverArtFromAlbums());

        QHash<QString, QString> cover;
        for (const QVariant &row : store.fetch(query(LibraryEntity::Song), 0, 10)) {
            cover.insert(row.value<Song>().id, row.value<Song>().coverArtId);
        }
        QCOMPARE(cover.value(QStringLiteral("s1")), QStringLiteral("mf-s1"));
        QCOMPARE(cover.value(QStringLiteral("s2")), QStringLiteral("al-al"));
        QCOMPARE(cover.value(QStringLiteral("s3")), QString());
    }
};

QTEST_MAIN(TestLibraryStore)
#include "tst_librarystore.moc"
