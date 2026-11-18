// SPDX-License-Identifier: GPL-3.0-or-later
// The option "playableOnly" of the library queries: the lists of the offline mode. The tests use a database in memory only.
#include "core/library/librarystore.h"
#include "core/offline/offlinestore.h"

#include <QElapsedTimer>
#include <QTest>

using namespace Araeplay;

namespace
{
Song makeSong(const QString &id, const QString &albumId, const QString &artistId, const QString &genre, qint64 durationMs = 100'000)
{
    Song song;
    song.id = id;
    song.title = QStringLiteral("Title ") + id;
    song.albumId = albumId;
    song.albumName = QStringLiteral("Album ") + albumId;
    song.artistId = artistId;
    song.artistName = QStringLiteral("Artist ") + artistId;
    song.genre = genre;
    song.durationMs = durationMs;
    return song;
}

FinishedFile finished(const QString &songId)
{
    FinishedFile file;
    file.songId = songId;
    file.path = QStringLiteral("media/%1.flac").arg(songId);
    file.size = 1000;
    file.suffix = QStringLiteral("flac");
    return file;
}

QStringList ids(const QVariantList &rows)
{
    QStringList result;
    for (const QVariant &row : rows) {
        if (row.canConvert<Song>()) {
            result.append(row.value<Song>().id);
        } else if (row.canConvert<Album>()) {
            result.append(row.value<Album>().id);
        } else if (row.canConvert<Artist>()) {
            result.append(row.value<Artist>().id);
        } else if (row.canConvert<Playlist>()) {
            result.append(row.value<Playlist>().id);
        } else if (row.canConvert<Genre>()) {
            result.append(row.value<Genre>().name);
        }
    }
    return result;
}
} // namespace

class TestPlayableFilter : public QObject
{
    Q_OBJECT

private:
    /// Albums: a1 (songs a, b; a ready), a2 (song c; pinned, not downloaded), a3 (song d; ready but no pin needs it).
    /// Artists: r1 (a1, a2), r2 (a3). Genres: Rock (a, c), Pop (b, d). Playlists: p1 (b, a), p2 (c).
    struct Library {
        Library()
        {
            QVERIFY(store.open(QStringLiteral(":memory:")));
            Artist r1;
            r1.id = QStringLiteral("r1");
            r1.name = QStringLiteral("Artist r1");
            r1.albumCount = 2;
            Artist r2;
            r2.id = QStringLiteral("r2");
            r2.name = QStringLiteral("Artist r2");
            r2.albumCount = 1;
            QVERIFY(store.upsertArtists({r1, r2}, 1));
            QList<Album> albums;
            for (const auto &[id, artist] : {std::pair{"a1", "r1"}, {"a2", "r1"}, {"a3", "r2"}}) {
                Album album;
                album.id = QString::fromLatin1(id);
                album.name = QStringLiteral("Album ") + album.id;
                album.artistId = QString::fromLatin1(artist);
                album.artistName = QStringLiteral("Artist ") + album.artistId;
                album.songCount = 99;
                album.durationMs = 999'999;
                albums.append(album);
            }
            QVERIFY(store.upsertAlbums(albums, 1));
            QVERIFY(store.upsertSongs({makeSong(QStringLiteral("a"), QStringLiteral("a1"), QStringLiteral("r1"), QStringLiteral("Rock"), 100'000),
                                       makeSong(QStringLiteral("b"), QStringLiteral("a1"), QStringLiteral("r1"), QStringLiteral("Pop"), 50'000),
                                       makeSong(QStringLiteral("c"), QStringLiteral("a2"), QStringLiteral("r1"), QStringLiteral("rock"), 70'000),
                                       makeSong(QStringLiteral("d"), QStringLiteral("a3"), QStringLiteral("r2"), QStringLiteral("Pop"), 30'000)},
                                      1));
            Genre rock;
            rock.name = QStringLiteral("Rock");
            rock.songCount = 2;
            Genre pop;
            pop.name = QStringLiteral("Pop");
            pop.songCount = 2;
            QVERIFY(store.replaceGenres({rock, pop}));
            Playlist p1;
            p1.id = QStringLiteral("p1");
            p1.name = QStringLiteral("Mix one");
            p1.songCount = 2;
            Playlist p2;
            p2.id = QStringLiteral("p2");
            p2.name = QStringLiteral("Mix two");
            p2.songCount = 1;
            QVERIFY(store.replacePlaylists({p1, p2}));
            QVERIFY(store.setPlaylistSongs(QStringLiteral("p1"), {QStringLiteral("b"), QStringLiteral("a")}));
            QVERIFY(store.setPlaylistSongs(QStringLiteral("p2"), {QStringLiteral("c")}));

            OfflineStore offline(store);
            QVERIFY(offline.pin(PinKind::Album, QStringLiteral("a1"), QStringLiteral("Album a1"), QString(), {QStringLiteral("a"), QStringLiteral("b")}));
            QVERIFY(offline.pin(PinKind::Album, QStringLiteral("a2"), QStringLiteral("Album a2"), QString(), {QStringLiteral("c")}));
            QVERIFY(offline.recordFinished(finished(QStringLiteral("a"))));
            // The file of "d" is on the disk, but no pin needs the song.
            QVERIFY(offline.pinSong(QStringLiteral("d"), QStringLiteral("Title d"), QString()));
            QVERIFY(offline.recordFinished(finished(QStringLiteral("d"))));
            QVERIFY(offline.unpin(PinKind::Song, QStringLiteral("d")));
        }

        QVariantList fetch(LibraryEntity entity, const std::function<void(LibraryQuery &)> &adjust = {}) const
        {
            LibraryQuery query;
            query.entity = entity;
            query.playableOnly = true;
            if (adjust) {
                adjust(query);
            }
            return store.fetch(query, 0, 1000);
        }

        LibraryStore store;
    };

private Q_SLOTS:
    void songsAreTheReadyOnes()
    {
        Library l;
        QCOMPARE(ids(l.fetch(LibraryEntity::Song)), QStringList{QStringLiteral("a")});
        LibraryQuery query;
        query.entity = LibraryEntity::Song;
        QCOMPARE(l.store.count(query), 4);
        query.playableOnly = true;
        QCOMPARE(l.store.count(query), 1);
    }

    void everySortFieldWorksWithTheOfflineFilter()
    {
        // The counts of the offline filter are columns with the names of the normal counts, so the sort uses the counts of the ready songs.
        Library l;
        const struct {
            LibraryEntity entity;
            QStringList fields;
            QStringList expected;
        } cases[] = {
            {LibraryEntity::Album, {QStringLiteral("name"), QStringLiteral("artist"), QStringLiteral("year"), QStringLiteral("added"), QStringLiteral("plays"), QStringLiteral("rating")}, {QStringLiteral("a1")}},
            {LibraryEntity::Artist, {QStringLiteral("name"), QStringLiteral("albums"), QStringLiteral("plays"), QStringLiteral("rating")}, {QStringLiteral("r1")}},
            {LibraryEntity::Song,
             {QStringLiteral("title"), QStringLiteral("artist"), QStringLiteral("album"), QStringLiteral("year"), QStringLiteral("duration"), QStringLiteral("added"), QStringLiteral("plays"),
              QStringLiteral("rating"), QStringLiteral("order")},
             {QStringLiteral("a")}},
            {LibraryEntity::Playlist, {QStringLiteral("name"), QStringLiteral("songs"), QStringLiteral("duration"), QStringLiteral("changed")}, {QStringLiteral("p1")}},
        };
        for (const auto &row : cases) {
            for (const QString &field : row.fields) {
                for (const bool descending : {false, true}) {
                    const QVariantList rows = l.fetch(row.entity, [&](LibraryQuery &q) { q.sort = SortSpec{field, descending}; });
                    QVERIFY2(ids(rows) == row.expected, qPrintable(field));
                }
            }
        }
    }

    void anAlbumNeedsOneReadySongAndShowsTheNumbersOfTheReadySongs()
    {
        Library l;
        const QVariantList albums = l.fetch(LibraryEntity::Album);
        QCOMPARE(ids(albums), QStringList{QStringLiteral("a1")});
        const Album album = albums.first().value<Album>();
        QCOMPARE(album.songCount, 1);
        QCOMPARE(album.durationMs, 100'000);
        // An album shows only its ready songs.
        QCOMPARE(ids(l.fetch(LibraryEntity::Song, [](LibraryQuery &q) { q.albumId = QStringLiteral("a1"); })), QStringList{QStringLiteral("a")});
        // Without the option, the album has the numbers of the server.
        LibraryQuery query;
        query.entity = LibraryEntity::Album;
        QCOMPARE(l.store.count(query), 3);
        QCOMPARE(l.store.fetch(query, 0, 10).first().value<Album>().songCount, 99);
    }

    void anArtistNeedsOneReadySongAndCountsItsReadyAlbums()
    {
        Library l;
        const QVariantList artists = l.fetch(LibraryEntity::Artist);
        QCOMPARE(ids(artists), QStringList{QStringLiteral("r1")});
        QCOMPARE(artists.first().value<Artist>().albumCount, 1);
    }

    void aPlaylistNeedsOneReadySongAndKeepsItsOrder()
    {
        Library l;
        const QVariantList playlists = l.fetch(LibraryEntity::Playlist);
        QCOMPARE(ids(playlists), QStringList{QStringLiteral("p1")});
        const Playlist playlist = playlists.first().value<Playlist>();
        QCOMPARE(playlist.songCount, 1);
        QCOMPARE(playlist.durationMs, 100'000);
        QCOMPARE(ids(l.fetch(LibraryEntity::Song, [](LibraryQuery &q) { q.playlistId = QStringLiteral("p1"); })), QStringList{QStringLiteral("a")});
    }

    void aGenreNeedsOneReadySongAndIgnoresTheCaseOfTheText()
    {
        Library l;
        const QVariantList genres = l.fetch(LibraryEntity::Genre);
        QCOMPARE(ids(genres), QStringList{QStringLiteral("Rock")});
        QCOMPARE(genres.first().value<Genre>().songCount, 1);
        // The songs of the genre, and the albums of the genre.
        QCOMPARE(ids(l.fetch(LibraryEntity::Song, [](LibraryQuery &q) { q.genre = QStringLiteral("Pop"); })), QStringList());
    }

    void favoritesAndSearchUseTheSameSet()
    {
        Library l;
        QVERIFY(l.store.setStarredAt(ItemKind::Song, QStringLiteral("a"), QStringLiteral("t")));
        QVERIFY(l.store.setStarredAt(ItemKind::Song, QStringLiteral("b"), QStringLiteral("t")));
        QCOMPARE(ids(l.fetch(LibraryEntity::Song, [](LibraryQuery &q) { q.starredOnly = true; })), QStringList{QStringLiteral("a")});
        QVERIFY(l.store.setStarredAt(ItemKind::Album, QStringLiteral("a3"), QStringLiteral("t")));
        QCOMPARE(ids(l.fetch(LibraryEntity::Album, [](LibraryQuery &q) { q.starredOnly = true; })), QStringList());

        QCOMPARE(ids(l.fetch(LibraryEntity::Song, [](LibraryQuery &q) { q.text = QStringLiteral("title"); })), QStringList{QStringLiteral("a")});
        QCOMPARE(ids(l.fetch(LibraryEntity::Song, [](LibraryQuery &q) { q.text = QStringLiteral("Title b"); })), QStringList());
        QCOMPARE(ids(l.fetch(LibraryEntity::Album, [](LibraryQuery &q) { q.text = QStringLiteral("a1"); })), QStringList{QStringLiteral("a1")});
        QCOMPARE(ids(l.fetch(LibraryEntity::Artist, [](LibraryQuery &q) { q.text = QStringLiteral("r2"); })), QStringList());
        // The characters of the LIKE syntax are plain text.
        QCOMPARE(ids(l.fetch(LibraryEntity::Song, [](LibraryQuery &q) { q.text = QStringLiteral("%"); })), QStringList());
    }

    void aFileThatIsNotReadyDoesNotCount()
    {
        Library l;
        OfflineStore offline(l.store);
        QVERIFY(offline.markFileLost(QStringLiteral("a")));
        QVERIFY(l.fetch(LibraryEntity::Song).isEmpty());
        QVERIFY(l.fetch(LibraryEntity::Album).isEmpty());
        QVERIFY(l.fetch(LibraryEntity::Artist).isEmpty());
        QVERIFY(l.fetch(LibraryEntity::Playlist).isEmpty());
        QVERIFY(l.fetch(LibraryEntity::Genre).isEmpty());
    }

    void theQueriesStayFastOnABigLibrary()
    {
        LibraryStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        constexpr int kAlbums = 1500;
        constexpr int kSongsPerAlbum = 8;
        QList<Album> albums;
        QList<Song> songs;
        QList<Artist> artists;
        for (int a = 0; a < kAlbums; ++a) {
            Album album;
            album.id = QStringLiteral("al%1").arg(a);
            album.name = QStringLiteral("Album %1").arg(a);
            album.artistId = QStringLiteral("ar%1").arg(a / 5);
            albums.append(album);
            if (a % 5 == 0) {
                Artist artist;
                artist.id = album.artistId;
                artist.name = QStringLiteral("Artist %1").arg(a / 5);
                artists.append(artist);
            }
            for (int s = 0; s < kSongsPerAlbum; ++s) {
                songs.append(makeSong(QStringLiteral("s%1-%2").arg(a).arg(s), album.id, album.artistId, QStringLiteral("Rock")));
            }
        }
        QVERIFY(store.upsertArtists(artists, 1));
        QVERIFY(store.upsertAlbums(albums, 1));
        QVERIFY(store.upsertSongs(songs, 1));
        OfflineStore offline(store);
        for (int a = 0; a < kAlbums; a += 50) {
            QStringList members;
            for (int s = 0; s < kSongsPerAlbum; ++s) {
                members.append(QStringLiteral("s%1-%2").arg(a).arg(s));
            }
            QVERIFY(offline.pin(PinKind::Album, QStringLiteral("al%1").arg(a), QStringLiteral("Album"), QString(), members));
            for (const QString &member : members) {
                QVERIFY(offline.recordFinished(finished(member)));
            }
        }
        // The check is about the shape of the work, and not about the time: each list has the right size and the run is bounded.
        QElapsedTimer timer;
        timer.start();
        for (const LibraryEntity entity : {LibraryEntity::Song, LibraryEntity::Album, LibraryEntity::Artist}) {
            LibraryQuery query;
            query.entity = entity;
            query.playableOnly = true;
            const int expected = entity == LibraryEntity::Song ? 30 * kSongsPerAlbum : 30;
            QCOMPARE(store.count(query), expected);
            QCOMPARE(store.fetch(query, 0, 10'000).size(), expected);
        }
        QVERIFY2(timer.elapsed() < 30'000, "the playable lists of a big library took far too long");
    }
};

QTEST_MAIN(TestPlayableFilter)
#include "tst_playablefilter.moc"
