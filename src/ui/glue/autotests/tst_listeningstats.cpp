// SPDX-License-Identifier: GPL-3.0-or-later
// These tests use the fake server only. No test talks to a real server.
#include "core/library/playhistorystore.h"
#include "testing/fakenavidrome.h"
#include "testing/memorycredentialstore.h"
#include "ui/glue/listeningstats.h"
#include "ui/glue/session.h"

#include <KLocalizedString>

#include <QDate>
#include <QDateTime>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>
#include <QTime>

using namespace Araeplay;
using namespace Araeplay::Testing;

class TestListeningStats : public QObject
{
    Q_OBJECT

private:
    MemoryCredentialStore m_credentials;

    static void connectAndSync(Session &session, FakeNavidrome &server)
    {
        session.start();
        session.connectToServer(QString(), server.url().toString(), server.user, server.password);
        session.confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(session.state(), Session::Ready, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(!session.isSyncing(), 30'000);
    }

    static Song makeSong(const QString &id,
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
        return song;
    }

    static qint64 localMs(const QDate &date, int hour = 12)
    {
        return QDateTime(date, QTime(hour, 0, 0)).toMSecsSinceEpoch();
    }

    void addPlays(Session &session, const QList<QPair<Song, qint64>> &plays)
    {
        bool done = false;
        session.library()->run<bool>(
            [plays](LibraryStore &store) {
                bool ok = true;
                for (const auto &play : plays) {
                    ok = PlayHistoryStore(store).add(play.first, play.second) && ok;
                }
                return ok;
            },
            this,
            [&done, library = session.library()](bool) {
                library->notifyChanged();
                done = true;
            });
        QTRY_VERIFY(done);
    }

    void clearPlays(Session &session)
    {
        bool done = false;
        session.library()->run<bool>(
            [](LibraryStore &store) {
                return PlayHistoryStore(store).clear();
            },
            this,
            [&done, library = session.library()](bool) {
                library->notifyChanged();
                done = true;
            });
        QTRY_VERIFY(done);
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
    }

    void emptyHistoryLoadsZeroTotals()
    {
        QTemporaryDir data;
        QTemporaryDir cache;
        FakeNavidrome server(2, 2, 2);
        QVERIFY(server.start());
        Session session(data.path(), cache.path(), &m_credentials);
        connectAndSync(session, server);

        ListeningStats stats(&session);
        QTRY_VERIFY(stats.isLoaded());
        QVERIFY(!stats.isLoading());
        QCOMPARE(stats.totalPlays(), 0);
        QCOMPARE(stats.totalDurationMs(), 0);
        QCOMPARE(stats.uniqueArtists(), 0);
        QCOMPARE(stats.uniqueAlbums(), 0);
        QCOMPARE(stats.uniqueSongs(), 0);
        QVERIFY(stats.topArtists().isEmpty());
        QVERIFY(stats.topAlbums().isEmpty());
        QVERIFY(stats.topSongs().isEmpty());
        QVERIFY(stats.dailyPlays().isEmpty());
    }

    void periodsFilterStatsAndDailyPlays()
    {
        QTemporaryDir data;
        QTemporaryDir cache;
        FakeNavidrome server(2, 2, 2);
        QVERIFY(server.start());
        Session session(data.path(), cache.path(), &m_credentials);
        connectAndSync(session, server);

        const QDate today(2026, 11, 19);
        const qint64 fixedNow = localMs(today, 18);
        const Song s1 = makeSong(QStringLiteral("s0-0-0"), QStringLiteral("One"), QStringLiteral("ar0"), QStringLiteral("Artist 0"), QStringLiteral("al0-0"), QStringLiteral("Album 0"), 120'000);
        const Song s2 = makeSong(QStringLiteral("s0-0-1"), QStringLiteral("Two"), QStringLiteral("ar1"), QStringLiteral("Artist 1"), QStringLiteral("al1-0"), QStringLiteral("Album 1"), 240'000);

        addPlays(session,
                 {
                     {s1, localMs(today, 10)}, // today
                     {s1, localMs(today.addDays(-3), 10)}, // within 7 days
                     {s2, localMs(today.addDays(-15), 10)}, // within 30 days
                     {s2, localMs(today.addDays(-100), 10)}, // within 365 days
                     {s2, localMs(today.addDays(-400), 10)}, // older than 365 days
                 });

        ListeningStats stats(&session, [fixedNow]() { return fixedNow; });
        QTRY_COMPARE(stats.totalPlays(), 5);
        QCOMPARE(stats.uniqueArtists(), 2);
        QCOMPARE(stats.uniqueAlbums(), 2);
        QCOMPARE(stats.uniqueSongs(), 2);
        QCOMPARE(stats.topSongs().size(), 2);
        QCOMPARE(stats.topSongs().first().value<TopSongStat>().songId, QStringLiteral("s0-0-1"));
        QCOMPARE(stats.topSongs().first().value<TopSongStat>().playCount, 3);

        QSignalSpy periodSpy(&stats, &ListeningStats::periodChanged);
        stats.setPeriod(ListeningStats::Last7Days);
        QCOMPARE(periodSpy.size(), 1);
        QTRY_COMPARE(stats.totalPlays(), 2);
        QCOMPARE(stats.totalDurationMs(), 240'000);
        QCOMPARE(stats.uniqueArtists(), 1);
        QCOMPARE(stats.dailyPlays().size(), 7);
        QCOMPARE(stats.dailyPlays().last().value<DailyPlayCount>().date, QStringLiteral("2026-11-19"));
        QCOMPARE(stats.dailyPlays().last().value<DailyPlayCount>().playCount, 1);

        stats.setPeriod(ListeningStats::Last30Days);
        QTRY_COMPARE(stats.totalPlays(), 3);
        QCOMPARE(stats.dailyPlays().size(), 30);

        stats.setPeriod(ListeningStats::Last365Days);
        QTRY_COMPARE(stats.totalPlays(), 4);
        QCOMPARE(stats.dailyPlays().size(), 365);

        stats.setPeriod(ListeningStats::AllTime);
        QTRY_COMPARE(stats.totalPlays(), 5);
    }

    void statsRefreshOnNewPlayClearAndDisconnect()
    {
        QTemporaryDir data;
        QTemporaryDir cache;
        FakeNavidrome server(2, 2, 2);
        QVERIFY(server.start());
        Session session(data.path(), cache.path(), &m_credentials);
        connectAndSync(session, server);

        ListeningStats stats(&session);
        QTRY_VERIFY(stats.isLoaded());
        QCOMPARE(stats.totalPlays(), 0);

        const Song s1 = makeSong(QStringLiteral("s0-0-0"), QStringLiteral("One"), QStringLiteral("ar0"), QStringLiteral("Artist 0"), QStringLiteral("al0-0"), QStringLiteral("Album 0"), 100'000);
        addPlays(session, {{s1, QDateTime::currentMSecsSinceEpoch()}});
        QTRY_COMPARE(stats.totalPlays(), 1);

        clearPlays(session);
        QTRY_COMPARE(stats.totalPlays(), 0);

        addPlays(session, {{s1, QDateTime::currentMSecsSinceEpoch()}});
        QTRY_COMPARE(stats.totalPlays(), 1);

        session.forgetServer();
        QTRY_COMPARE(stats.totalPlays(), 0);
        QVERIFY(!stats.isLoaded());
    }

    void formatListeningTimeFormatsReadableUnits()
    {
        QCOMPARE(ListeningStats::formatListeningTime(0), QStringLiteral("0 min"));
        QCOMPARE(ListeningStats::formatListeningTime(45'000), QStringLiteral("45 s"));
        QCOMPARE(ListeningStats::formatListeningTime(15 * 60'000), QStringLiteral("15 min"));
        QCOMPARE(ListeningStats::formatListeningTime(2 * 3600'000), QStringLiteral("2 h"));
        QCOMPARE(ListeningStats::formatListeningTime((2 * 3600 + 25 * 60) * 1000LL), QStringLiteral("2 h 25 min"));
    }
};

QTEST_GUILESS_MAIN(TestListeningStats)
#include "tst_listeningstats.moc"
