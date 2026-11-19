// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/libraryservice.h"
#include "core/library/listeningstatsstore.h"
#include "core/library/playhistorystore.h"

#include <QDate>
#include <QDateTime>
#include <QTest>
#include <QTime>

using namespace Araeplay;

namespace
{
Song makeSong(const QString &id,
              const QString &title,
              const QString &artistId,
              const QString &artistName,
              const QString &albumId,
              const QString &albumName,
              qint64 durationMs = 180'000)
{
    Song song;
    song.id = id;
    song.title = title;
    song.artistId = artistId;
    song.artistName = artistName;
    song.albumId = albumId;
    song.albumName = albumName;
    song.durationMs = durationMs;
    song.coverArtId = QStringLiteral("cov-") + albumId;
    return song;
}

qint64 localMs(const QDate &date, int hour = 12, int minute = 0)
{
    return QDateTime(date, QTime(hour, minute, 0)).toMSecsSinceEpoch();
}
} // namespace

class TestListeningStatsStore : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void emptyHistoryGivesZeroTotalsAndEmptyLists()
    {
        LibraryStore library;
        QVERIFY(library.open(QStringLiteral(":memory:")));
        ListeningStatsStore stats(library);

        const ListeningSummary summary = stats.summary();
        QCOMPARE(summary.totalPlays, 0);
        QCOMPARE(summary.totalDurationMs, 0);
        QCOMPARE(summary.uniqueSongs, 0);
        QCOMPARE(summary.uniqueAlbums, 0);
        QCOMPARE(summary.uniqueArtists, 0);
        QVERIFY(stats.topArtists().isEmpty());
        QVERIFY(stats.topAlbums().isEmpty());
        QVERIFY(stats.topSongs().isEmpty());
        QVERIFY(stats.dailyPlays().isEmpty());
    }

    void summaryAndTopListsFollowTimeBoundsAndLimits()
    {
        LibraryStore library;
        QVERIFY(library.open(QStringLiteral(":memory:")));
        PlayHistoryStore history(library);

        const QDate day1(2026, 11, 1);
        const QDate day2(2026, 11, 10);
        const QDate day3(2026, 11, 12);

        const Song s1 = makeSong(QStringLiteral("s1"), QStringLiteral("Alpha"), QStringLiteral("ar1"), QStringLiteral("Artist One"), QStringLiteral("al1"), QStringLiteral("Album One"), 100'000);
        const Song s2 = makeSong(QStringLiteral("s2"), QStringLiteral("Beta"), QStringLiteral("ar1"), QStringLiteral("Artist One"), QStringLiteral("al2"), QStringLiteral("Album Two"), 200'000);
        const Song s3 = makeSong(QStringLiteral("s3"), QStringLiteral("Gamma"), QStringLiteral("ar2"), QStringLiteral("Artist Two"), QStringLiteral("al3"), QStringLiteral("Album Three"), 300'000);

        // Add one old play on day1 and recent plays on day2 and day3.
        QVERIFY(history.add(s3, localMs(day1, 10)));
        QVERIFY(history.add(s1, localMs(day2, 9)));
        QVERIFY(history.add(s1, localMs(day2, 11)));
        QVERIFY(history.add(s2, localMs(day3, 14)));
        QVERIFY(history.add(s3, localMs(day3, 16)));

        ListeningStatsStore stats(library);

        // Check all-time summary.
        const ListeningSummary allSummary = stats.summary(0);
        QCOMPARE(allSummary.totalPlays, 5);
        QCOMPARE(allSummary.totalDurationMs, 100'000 + 100'000 + 200'000 + 300'000 + 300'000);
        QCOMPARE(allSummary.uniqueSongs, 3);
        QCOMPARE(allSummary.uniqueAlbums, 3);
        QCOMPARE(allSummary.uniqueArtists, 2);

        // Check bounded summary from day2 onward.
        const qint64 sinceDay2 = localMs(day2, 0);
        const ListeningSummary recentSummary = stats.summary(sinceDay2);
        QCOMPARE(recentSummary.totalPlays, 4);
        QCOMPARE(recentSummary.totalDurationMs, 100'000 + 100'000 + 200'000 + 300'000);
        QCOMPARE(recentSummary.uniqueSongs, 3);
        QCOMPARE(recentSummary.uniqueAlbums, 3);
        QCOMPARE(recentSummary.uniqueArtists, 2);

        // Check top artists order and limit.
        const QList<TopArtistStat> artists = stats.topArtists(sinceDay2, 10);
        QCOMPARE(artists.size(), 2);
        QCOMPARE(artists.at(0).artistId, QStringLiteral("ar1"));
        QCOMPARE(artists.at(0).artistName, QStringLiteral("Artist One"));
        QCOMPARE(artists.at(0).playCount, 3);
        QCOMPARE(artists.at(0).totalDurationMs, 400'000);
        QCOMPARE(artists.at(1).artistId, QStringLiteral("ar2"));
        QCOMPARE(artists.at(1).playCount, 1);

        QCOMPARE(stats.topArtists(sinceDay2, 1).size(), 1);

        // Check top albums order and limit.
        const QList<TopAlbumStat> albums = stats.topAlbums(sinceDay2, 2);
        QCOMPARE(albums.size(), 2);
        QCOMPARE(albums.at(0).albumId, QStringLiteral("al1"));
        QCOMPARE(albums.at(0).playCount, 2);
        QCOMPARE(albums.at(0).coverArtId, QStringLiteral("cov-al1"));
        // al3 has 300 s and al2 has 200 s for 1 play each.
        QCOMPARE(albums.at(1).albumId, QStringLiteral("al3"));
        QCOMPARE(albums.at(1).playCount, 1);

        // Check top songs order and limit.
        const QList<TopSongStat> songs = stats.topSongs(sinceDay2, 2);
        QCOMPARE(songs.size(), 2);
        QCOMPARE(songs.at(0).songId, QStringLiteral("s1"));
        QCOMPARE(songs.at(0).playCount, 2);
        QCOMPARE(songs.at(0).durationMs, 100'000);
        QCOMPARE(songs.at(0).song.id, QStringLiteral("s1"));
        QCOMPARE(songs.at(1).songId, QStringLiteral("s3"));
    }

    void topSongUsesLibrarySongWhenPresent()
    {
        LibraryStore library;
        QVERIFY(library.open(QStringLiteral(":memory:")));
        const int gen = library.nextGeneration();

        Artist artist;
        artist.id = QStringLiteral("ar1");
        artist.name = QStringLiteral("Artist One");
        QVERIFY(library.upsertArtists({artist}, gen));

        Album album;
        album.id = QStringLiteral("al1");
        album.name = QStringLiteral("Album One");
        album.artistId = QStringLiteral("ar1");
        album.artistName = QStringLiteral("Artist One");
        QVERIFY(library.upsertAlbums({album}, gen));

        Song cached = makeSong(QStringLiteral("s1"), QStringLiteral("Updated Title"), QStringLiteral("ar1"), QStringLiteral("Artist One"), QStringLiteral("al1"), QStringLiteral("Album One"), 210'000);
        cached.starredAt = QStringLiteral("2026-11-10T00:00:00Z");
        QVERIFY(library.upsertSongs({cached}, gen));

        PlayHistoryStore history(library);
        const Song oldCopy = makeSong(QStringLiteral("s1"), QStringLiteral("Old Title"), QStringLiteral("ar1"), QStringLiteral("Artist One"), QStringLiteral("al1"), QStringLiteral("Album One"), 210'000);
        QVERIFY(history.add(oldCopy, localMs(QDate(2026, 11, 15))));

        const QList<TopSongStat> songs = ListeningStatsStore(library).topSongs();
        QCOMPARE(songs.size(), 1);
        QCOMPARE(songs.first().title, QStringLiteral("Updated Title"));
        QVERIFY(songs.first().song.isStarred());
    }

    void dailyPlaysGroupByLocalDayAndFillBoundedWindow()
    {
        LibraryStore library;
        QVERIFY(library.open(QStringLiteral(":memory:")));
        PlayHistoryStore history(library);

        const QDate d1(2026, 11, 10);
        const QDate d2(2026, 11, 11);
        const QDate d3(2026, 11, 12);
        const Song s1 = makeSong(QStringLiteral("s1"), QStringLiteral("Song"), QStringLiteral("ar1"), QStringLiteral("Artist"), QStringLiteral("al1"), QStringLiteral("Album"));

        QVERIFY(history.add(s1, localMs(d1, 8)));
        QVERIFY(history.add(s1, localMs(d1, 22)));
        QVERIFY(history.add(s1, localMs(d3, 15)));

        ListeningStatsStore stats(library);

        // Bounded window fills zero-play days.
        const QList<DailyPlayCount> bounded = stats.dailyPlays(localMs(d1, 0), localMs(d3, 23));
        QCOMPARE(bounded.size(), 3);
        QCOMPARE(bounded.at(0).date, QStringLiteral("2026-11-10"));
        QCOMPARE(bounded.at(0).playCount, 2);
        QCOMPARE(bounded.at(1).date, QStringLiteral("2026-11-11"));
        QCOMPARE(bounded.at(1).playCount, 0);
        QCOMPARE(bounded.at(2).date, QStringLiteral("2026-11-12"));
        QCOMPARE(bounded.at(2).playCount, 1);

        // All-time returns days with plays in ascending order.
        const QList<DailyPlayCount> all = stats.dailyPlays(0, 0);
        QCOMPARE(all.size(), 2);
        QCOMPARE(all.at(0).date, QStringLiteral("2026-11-10"));
        QCOMPARE(all.at(0).playCount, 2);
        QCOMPARE(all.at(1).date, QStringLiteral("2026-11-12"));
        QCOMPARE(all.at(1).playCount, 1);
    }

    void libraryServiceRunsListeningStatsOnWorkerThread()
    {
        LibraryService service;
        bool opened = false;
        service.open(QStringLiteral(":memory:"), this, [&opened](QString error) {
            opened = error.isEmpty();
        });
        QTRY_VERIFY_WITH_TIMEOUT(opened, 10'000);

        const QDate day(2026, 11, 18);
        bool added = false;
        service.run<bool>(
            [day](LibraryStore &store) {
                return PlayHistoryStore(store).add(
                    makeSong(QStringLiteral("s1"), QStringLiteral("Track"), QStringLiteral("ar1"), QStringLiteral("Artist"), QStringLiteral("al1"), QStringLiteral("Album"), 150'000),
                    localMs(day, 14));
            },
            this,
            [&added](bool ok) {
                added = ok;
            });
        QTRY_VERIFY_WITH_TIMEOUT(added, 10'000);

        bool gotReport = false;
        ListeningStatsReport report;
        service.listeningStats(0, 0, 10, this, [&gotReport, &report](ListeningStatsReport result) {
            report = std::move(result);
            gotReport = true;
        });
        QTRY_VERIFY_WITH_TIMEOUT(gotReport, 10'000);
        QCOMPARE(report.summary.totalPlays, 1);
        QCOMPARE(report.summary.totalDurationMs, 150'000);
        QCOMPARE(report.topArtists.size(), 1);
        QCOMPARE(report.topAlbums.size(), 1);
        QCOMPARE(report.topSongs.size(), 1);
        QCOMPARE(report.dailyPlays.size(), 1);
        QCOMPARE(report.dailyPlays.first().date, QStringLiteral("2026-11-18"));
    }
};

QTEST_MAIN(TestListeningStatsStore)
#include "tst_listeningstatsstore.moc"
