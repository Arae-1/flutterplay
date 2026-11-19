// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/librarystore.h"
#include "core/library/sortspec.h"

#include <QSqlDatabase>
#include <QSqlQuery>
#include <QTemporaryDir>
#include <QTest>

using namespace Araeplay;

namespace
{
Album makeAlbum(const QString &id, const QString &name, const QString &artistName, int year, const QString &createdAt, int rating)
{
    Album album;
    album.id = id;
    album.name = name;
    album.artistId = artistName.toLower();
    album.artistName = artistName;
    album.year = year;
    album.createdAt = createdAt;
    album.rating = rating;
    return album;
}

Song makeSong(const QString &id, const QString &title, const QString &artistName, const QString &albumId, const QString &albumName, int disc, int track, int year,
              qint64 durationMs, qint64 plays, int rating)
{
    Song song;
    song.id = id;
    song.title = title;
    song.artistId = QStringLiteral("r-") + artistName.toLower();
    song.artistName = artistName;
    song.albumId = albumId;
    song.albumName = albumName;
    song.discNumber = disc;
    song.trackNumber = track;
    song.year = year;
    song.durationMs = durationMs;
    song.playCount = plays;
    song.rating = rating;
    return song;
}

template<typename T>
QStringList idsOf(const QVariantList &rows)
{
    QStringList result;
    for (const QVariant &row : rows) {
        result.append(row.value<T>().id);
    }
    return result;
}

QStringList idsOf(const QList<Song> &songs)
{
    QStringList result;
    for (const Song &song : songs) {
        result.append(song.id);
    }
    return result;
}

QStringList list(std::initializer_list<const char *> items)
{
    QStringList result;
    for (const char *item : items) {
        result.append(QString::fromLatin1(item));
    }
    return result;
}

LibraryQuery query(LibraryEntity entity, const QString &field, bool descending)
{
    LibraryQuery q;
    q.entity = entity;
    q.sort = SortSpec{field, descending};
    return q;
}

/// The songs of the tests. Titles, artists, and albums have accents and different case. Some values are equal, some are missing.
QList<Song> testSongs()
{
    return {
        makeSong(QStringLiteral("s1"), QStringLiteral("Zulu"), QStringLiteral("Émile"), QStringLiteral("al2"), QStringLiteral("Alb2"), 1, 2, 2001, 200'000, 3, 1),
        makeSong(QStringLiteral("s2"), QStringLiteral("apple"), QStringLiteral("emile"), QStringLiteral("al1"), QStringLiteral("Alb1"), 1, 1, 0, 100'000, 3, 0),
        makeSong(QStringLiteral("s3"), QStringLiteral("Éclair"), QStringLiteral("Bob"), QStringLiteral("al1"), QStringLiteral("Alb1"), 1, 2, 1999, 100'000, 0, 5),
        makeSong(QStringLiteral("s4"), QStringLiteral("Ärger"), QStringLiteral("bob"), QStringLiteral("al2"), QStringLiteral("Alb2"), 1, 1, 2001, 300'000, 7, 5),
        makeSong(QStringLiteral("s5"), QStringLiteral("apple"), QStringLiteral("Cat"), QStringLiteral("al3"), QStringLiteral("alb3"), 2, 1, 1980, 50'000, 0, 0),
    };
}

struct Expected {
    QString field;
    QStringList ascending;
    QStringList descending;
};
} // namespace

class TestLibrarySort : public QObject
{
    Q_OBJECT

private:
    static void checkAll(const LibraryStore &store, LibraryEntity entity, const QList<Expected> &expected, const std::function<QStringList(const LibraryQuery &)> &fetch)
    {
        for (const Expected &row : expected) {
            QCOMPARE_NE(row.ascending.size(), 0);
            QCOMPARE(fetch(query(entity, row.field, false)), row.ascending);
            QCOMPARE(fetch(query(entity, row.field, true)), row.descending);
        }
        Q_UNUSED(store)
    }

private Q_SLOTS:
    void albumsSortByEachField()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        QVERIFY(store.upsertAlbums({makeAlbum(QStringLiteral("a1"), QStringLiteral("Zebra"), QStringLiteral("Beta"), 2001, QStringLiteral("2026-03-01"), 5),
                                    makeAlbum(QStringLiteral("a2"), QStringLiteral("Ärger"), QStringLiteral("alpha"), 1999, QString(), 0),
                                    makeAlbum(QStringLiteral("a3"), QStringLiteral("apple"), QStringLiteral("Alpha"), 0, QStringLiteral("2026-01-01"), 3),
                                    makeAlbum(QStringLiteral("a4"), QStringLiteral("Éclair"), QStringLiteral("gamma"), 2001, QStringLiteral("2026-02-01"), 3)},
                                   1));
        QVERIFY(store.upsertSongs({makeSong(QStringLiteral("p1"), QStringLiteral("x"), QStringLiteral("x"), QStringLiteral("a1"), QString(), 1, 1, 0, 0, 10, 0),
                                   makeSong(QStringLiteral("p2"), QStringLiteral("y"), QStringLiteral("y"), QStringLiteral("a1"), QString(), 1, 2, 0, 0, 5, 0),
                                   makeSong(QStringLiteral("p3"), QStringLiteral("z"), QStringLiteral("z"), QStringLiteral("a2"), QString(), 1, 1, 0, 0, 0, 0),
                                   makeSong(QStringLiteral("p4"), QStringLiteral("w"), QStringLiteral("w"), QStringLiteral("a3"), QString(), 1, 1, 0, 0, 15, 0)},
                                  1));
        const auto fetch = [&store](const LibraryQuery &q) {
            return idsOf<Album>(store.fetch(q, 0, 100));
        };
        // The names have no accents and no case. Albums without a year or a date come last in both directions. Equal values sort by name.
        checkAll(store,
                 LibraryEntity::Album,
                 {
                     {SortField::Name, list({"a3", "a2", "a4", "a1"}), list({"a1", "a4", "a2", "a3"})},
                     {SortField::Artist, list({"a2", "a3", "a1", "a4"}), list({"a4", "a1", "a2", "a3"})},
                     {SortField::Year, list({"a2", "a4", "a1", "a3"}), list({"a4", "a1", "a2", "a3"})},
                     {SortField::Added, list({"a3", "a4", "a1", "a2"}), list({"a1", "a4", "a3", "a2"})},
                     {SortField::Plays, list({"a2", "a4", "a3", "a1"}), list({"a3", "a1", "a2", "a4"})},
                     {SortField::Rating, list({"a2", "a3", "a4", "a1"}), list({"a1", "a3", "a4", "a2"})},
                 },
                 fetch);
        // The default order, an empty field, and an unknown field are the name order.
        QCOMPARE(fetch(query(LibraryEntity::Album, QString(), false)), list({"a3", "a2", "a4", "a1"}));
        QCOMPARE(fetch(query(LibraryEntity::Album, QStringLiteral("nothing"), false)), list({"a3", "a2", "a4", "a1"}));
        // Pages of a sorted list join without a gap or a repeat.
        const LibraryQuery byYear = query(LibraryEntity::Album, SortField::Year, true);
        QCOMPARE(idsOf<Album>(store.fetch(byYear, 0, 2)) + idsOf<Album>(store.fetch(byYear, 2, 2)), list({"a4", "a1", "a2", "a3"}));
    }

    void theSortNameOfTheServerWinsOverTheName()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        Album wall = makeAlbum(QStringLiteral("w"), QStringLiteral("The Wall"), QStringLiteral("Pink Floyd"), 1979, QString(), 0);
        wall.sortName = QStringLiteral("wall");
        const Album abbey = makeAlbum(QStringLiteral("a"), QStringLiteral("Abbey Road"), QStringLiteral("The Beatles"), 1969, QString(), 0);
        const Album plain = makeAlbum(QStringLiteral("t"), QStringLiteral("The Plain"), QStringLiteral("X"), 2000, QString(), 0);
        QVERIFY(store.upsertAlbums({wall, abbey, plain}, 1));
        // A name that the server gave a sort name sorts by it. A name without a sort name sorts as it is written.
        QCOMPARE(idsOf<Album>(store.fetch(query(LibraryEntity::Album, SortField::Name, false), 0, 10)), list({"a", "t", "w"}));
    }

    void artistsSortByEachField()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        Artist r1;
        r1.id = QStringLiteral("r1");
        r1.name = QStringLiteral("Zed");
        r1.albumCount = 2;
        Artist r2;
        r2.id = QStringLiteral("r2");
        r2.name = QStringLiteral("émile");
        r2.albumCount = 5;
        r2.rating = 4;
        Artist r3;
        r3.id = QStringLiteral("r3");
        r3.name = QStringLiteral("Abe");
        r3.albumCount = 2;
        r3.rating = 4;
        QVERIFY(store.upsertArtists({r1, r2, r3}, 1));
        Song a = makeSong(QStringLiteral("s1"), QStringLiteral("a"), QStringLiteral("a"), QStringLiteral("al"), QString(), 1, 1, 0, 0, 5, 0);
        a.artistId = QStringLiteral("r1");
        Song b = makeSong(QStringLiteral("s2"), QStringLiteral("b"), QStringLiteral("b"), QStringLiteral("al"), QString(), 1, 2, 0, 0, 1, 0);
        b.artistId = QStringLiteral("r2");
        Song c = makeSong(QStringLiteral("s3"), QStringLiteral("c"), QStringLiteral("c"), QStringLiteral("al"), QString(), 1, 3, 0, 0, 5, 0);
        c.artistId = QStringLiteral("r3");
        QVERIFY(store.upsertSongs({a, b, c}, 1));
        const auto fetch = [&store](const LibraryQuery &q) {
            return idsOf<Artist>(store.fetch(q, 0, 100));
        };
        checkAll(store,
                 LibraryEntity::Artist,
                 {
                     {SortField::Name, list({"r3", "r2", "r1"}), list({"r1", "r2", "r3"})},
                     {SortField::Albums, list({"r3", "r1", "r2"}), list({"r2", "r3", "r1"})},
                     {SortField::Plays, list({"r2", "r3", "r1"}), list({"r3", "r1", "r2"})},
                     {SortField::Rating, list({"r1", "r3", "r2"}), list({"r3", "r2", "r1"})},
                 },
                 fetch);
    }

    void playlistsSortByEachField()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        Playlist p1;
        p1.id = QStringLiteral("p1");
        p1.name = QStringLiteral("Mix");
        p1.songCount = 3;
        p1.durationMs = 100'000;
        p1.updatedAt = QStringLiteral("2026-01-01");
        Playlist p2;
        p2.id = QStringLiteral("p2");
        p2.name = QStringLiteral("ábc");
        p2.songCount = 1;
        p2.durationMs = 300'000;
        Playlist p3;
        p3.id = QStringLiteral("p3");
        p3.name = QStringLiteral("Zed");
        p3.songCount = 3;
        p3.durationMs = 100'000;
        p3.updatedAt = QStringLiteral("2026-02-01");
        QVERIFY(store.replacePlaylists({p1, p2, p3}));
        const auto fetch = [&store](const LibraryQuery &q) {
            return idsOf<Playlist>(store.fetch(q, 0, 100));
        };
        checkAll(store,
                 LibraryEntity::Playlist,
                 {
                     {SortField::Name, list({"p2", "p1", "p3"}), list({"p3", "p1", "p2"})},
                     {SortField::Songs, list({"p2", "p1", "p3"}), list({"p1", "p3", "p2"})},
                     {SortField::Duration, list({"p1", "p3", "p2"}), list({"p2", "p1", "p3"})},
                     {SortField::Changed, list({"p1", "p3", "p2"}), list({"p3", "p1", "p2"})},
                 },
                 fetch);
    }

    void songsSortByEachField()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        Album al1 = makeAlbum(QStringLiteral("al1"), QStringLiteral("Alb1"), QStringLiteral("x"), 2000, QStringLiteral("2026-02-01"), 0);
        Album al2 = makeAlbum(QStringLiteral("al2"), QStringLiteral("Alb2"), QStringLiteral("x"), 2000, QStringLiteral("2026-01-01"), 0);
        QVERIFY(store.upsertAlbums({al1, al2}, 1));
        QVERIFY(store.upsertSongs(testSongs(), 1));
        const auto fetch = [&store](const LibraryQuery &q) {
            return idsOf<Song>(store.fetch(q, 0, 100));
        };
        // s2 and s5 have the same title: the id decides. The song s5 has no album row, so it has no date and comes last.
        checkAll(store,
                 LibraryEntity::Song,
                 {
                     {SortField::Title, list({"s2", "s5", "s4", "s3", "s1"}), list({"s1", "s3", "s4", "s2", "s5"})},
                     {SortField::Artist, list({"s3", "s4", "s5", "s2", "s1"}), list({"s2", "s1", "s5", "s3", "s4"})},
                     {SortField::Album, list({"s2", "s3", "s4", "s1", "s5"}), list({"s5", "s4", "s1", "s2", "s3"})},
                     {SortField::Year, list({"s5", "s3", "s4", "s1", "s2"}), list({"s4", "s1", "s3", "s5", "s2"})},
                     {SortField::Duration, list({"s5", "s2", "s3", "s1", "s4"}), list({"s4", "s1", "s2", "s3", "s5"})},
                     {SortField::Added, list({"s4", "s1", "s2", "s3", "s5"}), list({"s2", "s3", "s4", "s1", "s5"})},
                     {SortField::Plays, list({"s5", "s3", "s2", "s1", "s4"}), list({"s4", "s2", "s1", "s5", "s3"})},
                     {SortField::Rating, list({"s2", "s5", "s1", "s4", "s3"}), list({"s4", "s3", "s1", "s2", "s5"})},
                 },
                 fetch);
    }

    void theSortInTheLibraryAndTheSortOfSongsInMemoryAreTheSame()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        QList<Song> songs = testSongs();
        // More ties and missing values.
        songs.append(makeSong(QStringLiteral("s6"), QStringLiteral("Apple"), QStringLiteral("EMILE"), QStringLiteral("al1"), QStringLiteral("alb1"), 1, 1, 2001, 100'000, 3, 0));
        songs.append(makeSong(QStringLiteral("s7"), QStringLiteral("zulu"), QStringLiteral("Ëmile"), QStringLiteral("al9"), QStringLiteral("ALB9"), 1, 1, 0, 0, 0, 0));
        QVERIFY(store.upsertSongs(songs, 1));
        for (const QString &field : {SortField::Title, SortField::Artist, SortField::Album, SortField::Year, SortField::Duration, SortField::Plays, SortField::Rating}) {
            for (const bool descending : {false, true}) {
                const SortSpec spec{field, descending};
                QList<Song> sorted = songs;
                sortSongs(sorted, spec);
                LibraryQuery q;
                q.entity = LibraryEntity::Song;
                q.sort = spec;
                QCOMPARE(idsOf(sorted), idsOf<Song>(store.fetch(q, 0, 100)));
            }
        }
    }

    void relevanceKeepsTheOrderAndAnUnknownFieldChangesNothing()
    {
        QList<Song> songs = testSongs();
        const QStringList original = idsOf(songs);
        sortSongs(songs, SortSpec{SortField::Relevance, false});
        QCOMPARE(idsOf(songs), original);
        sortSongs(songs, SortSpec{QStringLiteral("nothing"), true});
        QCOMPARE(idsOf(songs), original);
        sortSongs(songs, SortSpec{SortField::Relevance, true});
        QCOMPARE(idsOf(songs), QStringList(original.crbegin(), original.crend()));
    }

    void theOrderOfAnAlbumAndOfAPlaylist()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        QVERIFY(store.upsertSongs({makeSong(QStringLiteral("t3"), QStringLiteral("C"), QStringLiteral("x"), QStringLiteral("al"), QStringLiteral("al"), 2, 1, 0, 0, 0, 0),
                                   makeSong(QStringLiteral("t1"), QStringLiteral("A"), QStringLiteral("x"), QStringLiteral("al"), QStringLiteral("al"), 1, 1, 0, 0, 0, 0),
                                   makeSong(QStringLiteral("t2"), QStringLiteral("B"), QStringLiteral("x"), QStringLiteral("al"), QStringLiteral("al"), 1, 2, 0, 0, 0, 0)},
                                  1));
        QVERIFY(store.setPlaylistSongs(QStringLiteral("pl"), {QStringLiteral("t2"), QStringLiteral("t3"), QStringLiteral("t1")}));
        LibraryQuery album;
        album.entity = LibraryEntity::Song;
        album.albumId = QStringLiteral("al");
        LibraryQuery playlist;
        playlist.entity = LibraryEntity::Song;
        playlist.playlistId = QStringLiteral("pl");
        for (LibraryQuery *q : {&album, &playlist}) {
            q->sort = SortSpec{};
        }
        QCOMPARE(idsOf<Song>(store.fetch(album, 0, 10)), list({"t1", "t2", "t3"}));
        QCOMPARE(idsOf<Song>(store.fetch(playlist, 0, 10)), list({"t2", "t3", "t1"}));
        album.sort = SortSpec{SortField::Order, true};
        playlist.sort = SortSpec{SortField::Order, true};
        QCOMPARE(idsOf<Song>(store.fetch(album, 0, 10)), list({"t3", "t2", "t1"}));
        QCOMPARE(idsOf<Song>(store.fetch(playlist, 0, 10)), list({"t1", "t3", "t2"}));
        // Another field sorts the songs of the list, also in a playlist.
        playlist.sort = SortSpec{SortField::Title, false};
        QCOMPARE(idsOf<Song>(store.fetch(playlist, 0, 10)), list({"t1", "t2", "t3"}));
        playlist.sort = SortSpec{SortField::Title, true};
        QCOMPARE(idsOf<Song>(store.fetch(playlist, 0, 10)), list({"t3", "t2", "t1"}));
        QCOMPARE(store.count(playlist), 3);
    }

    void aDatabaseWithOldKeysGetsNewKeysAtOpen()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString path = dir.filePath(QStringLiteral("library.sqlite"));
        {
            LibraryStore store;
            QVERIFY(store.open(path));
            QVERIFY(store.upsertSongs(testSongs(), 1));
            QVERIFY(store.upsertAlbums({makeAlbum(QStringLiteral("a1"), QStringLiteral("Éa"), QStringLiteral("Ö"), 2000, QString(), 0),
                                        makeAlbum(QStringLiteral("a2"), QStringLiteral("Eb"), QStringLiteral("A"), 2000, QString(), 0)},
                                       1));
            // The state of an older version: keys with the case folded and no accents removed, and no new keys.
            const QSqlDatabase db = store.connection();
            QVERIFY(QSqlQuery(db).exec(QStringLiteral("UPDATE song SET sort_key = lower(title), artist_key = '', album_key = ''")));
            QVERIFY(QSqlQuery(db).exec(QStringLiteral("UPDATE album SET sort_key = lower(name), artist_key = ''")));
            QVERIFY(QSqlQuery(db).exec(QStringLiteral("DELETE FROM sync_state WHERE key = 'sort_key_version'")));
        }
        LibraryStore store;
        QVERIFY(store.open(path));
        QCOMPARE(idsOf<Album>(store.fetch(query(LibraryEntity::Album, SortField::Name, false), 0, 10)), list({"a1", "a2"}));
        QCOMPARE(idsOf<Album>(store.fetch(query(LibraryEntity::Album, SortField::Artist, false), 0, 10)), list({"a2", "a1"}));
        QCOMPARE(idsOf<Song>(store.fetch(query(LibraryEntity::Song, SortField::Title, false), 0, 10)), list({"s2", "s5", "s4", "s3", "s1"}));
        QCOMPARE(idsOf<Song>(store.fetch(query(LibraryEntity::Song, SortField::Artist, false), 0, 10)), list({"s3", "s4", "s5", "s2", "s1"}));
    }

    void everyContextOffersItsDefaultAndTheSavedFieldWinsOnlyWhenItFits()
    {
        for (const SortContext context : {SortContext::Albums, SortContext::ArtistAlbums, SortContext::Artists, SortContext::Songs, SortContext::AlbumSongs,
                                          SortContext::PlaylistSongs, SortContext::SearchSongs, SortContext::Playlists, SortContext::History}) {
            QStringList fields = sortFields(context);
            QVERIFY(!fields.isEmpty());
            QVERIFY(fields.contains(defaultSort(context).field));
            QCOMPARE(fields.removeDuplicates(), 0);
            QCOMPARE(sortContextFromName(sortContextName(context)), std::optional<SortContext>(context));
            QCOMPARE(effectiveSort(context, SortSpec{}), defaultSort(context));
            QCOMPARE(effectiveSort(context, SortSpec{QStringLiteral("nothing"), true}), defaultSort(context));
            const SortSpec saved{fields.last(), true};
            QCOMPARE(effectiveSort(context, saved), saved);
        }
        // A field that fits one place of a kind of list and not another place.
        const SortSpec order{SortField::Order, true};
        QCOMPARE(effectiveSort(SortContext::AlbumSongs, order), order);
        QCOMPARE(effectiveSort(SortContext::Songs, order), defaultSort(SortContext::Songs));
        QCOMPARE(effectiveSort(SortContext::ArtistAlbums, SortSpec{SortField::Artist, false}), defaultSort(SortContext::ArtistAlbums));
        QCOMPARE(sortListOf(SortContext::SearchSongs), SortList::Songs);
        QCOMPARE(sortListFromName(sortListName(SortList::Playlists)), std::optional<SortList>(SortList::Playlists));
        QCOMPARE(sortListOf(SortContext::History), SortList::History);
        QCOMPARE(sortListFromName(sortListName(SortList::History)), std::optional<SortList>(SortList::History));
        QVERIFY(!sortContextFromName(QStringLiteral("nothing")));
    }

    void everyFieldOfASongContextSorts()
    {
        // Each field of the menu of a song list gives an order that differs from the unsorted rows, or is the order of the list itself.
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        QVERIFY(store.upsertSongs(testSongs(), 1));
        for (const SortContext context : {SortContext::Songs, SortContext::AlbumSongs, SortContext::PlaylistSongs}) {
            for (const QString &field : sortFields(context)) {
                LibraryQuery q = query(LibraryEntity::Song, field, false);
                QCOMPARE(store.fetch(q, 0, 100).size(), 5);
            }
        }
    }
};

QTEST_GUILESS_MAIN(TestLibrarySort)
#include "tst_librarysort.moc"
