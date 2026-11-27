// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_listeningstats.cpp to the Rust object ListeningStats (crate flutterplay_desktop, module
// listening_stats). The core runs as in the application: the Rust Backend connects to the fake server. The case names are the same as in
// the C++ test. Each case has its own folders. The plays are written through a second connection to the library file (testing.rs), and
// the core is asked to read the library again (Refresh) so that the object gets LibraryChanged.
#include "flutterplay_desktop/src/backend.cxxqt.h"
#include "flutterplay_desktop/src/listening_stats.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "ui/shim/liststatsdata.h"
#include "ui/shim/recordsdata.h"
#include "testing/fakenavidrome.h"
#include "testing/metaobjectdump.h"
#include "ui/shim/enums.h"

#include <KLocalizedString>

#include <QDate>
#include <QDateTime>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>
#include <QTime>

#include <memory>
#include <string>

using namespace Flutterplay;
using namespace Flutterplay::Testing;

namespace
{
using Period = Rust::ListeningStats::ListeningStatsPeriod;

/// A play of a song: the fields of the song that the statistics read, and the time of the play.
struct PlaySpec {
    QString id;
    QString title;
    QString artistId;
    QString artistName;
    QString albumId;
    QString albumName;
    qint64 durationMs = 180'000;
    qint64 playedAtMs = 0;
};

qint64 localMs(const QDate &date, int hour = 12)
{
    return QDateTime(date, QTime(hour, 0, 0)).toMSecsSinceEpoch();
}

void addPlays(const QList<PlaySpec> &plays)
{
    for (const PlaySpec &play : plays) {
        QVERIFY(history_add_play(::rust::Str(play.id.toStdString()),
                                 ::rust::Str(play.title.toStdString()),
                                 ::rust::Str(play.artistId.toStdString()),
                                 ::rust::Str(play.artistName.toStdString()),
                                 ::rust::Str(play.albumId.toStdString()),
                                 ::rust::Str(play.albumName.toStdString()),
                                 play.durationMs,
                                 play.playedAtMs));
    }
    // The core reads the library again and raises LibraryChanged.
    QVERIFY(library_refresh());
}

PlaySpec song(const QString &id, const QString &title, const QString &artistId, const QString &artistName, const QString &albumId, const QString &albumName, qint64 durationMs = 180'000)
{
    PlaySpec spec;
    spec.id = id;
    spec.title = title;
    spec.artistId = artistId;
    spec.artistName = artistName;
    spec.albumId = albumId;
    spec.albumName = albumName;
    spec.durationMs = durationMs;
    return spec;
}
} // namespace

class TestListeningStatsRs : public QObject
{
    Q_OBJECT

private:
    std::unique_ptr<QTemporaryDir> m_data;
    std::unique_ptr<QTemporaryDir> m_cache;
    ::rust::Box<TestWallet> m_wallet = new_test_wallet();
    std::unique_ptr<Backend> m_session;

    /// Start the core of the test application on the folders of the case, and wait until the first sync ends.
    void connectAndSync(FakeNavidrome &server)
    {
        stop_test_app();
        const std::string data = m_data->path().toStdString();
        const std::string cache = m_cache->path().toStdString();
        prepare_test_app(::rust::Str(data), ::rust::Str(cache), *m_wallet);
        m_session = std::make_unique<Backend>();
        m_session->start();
        m_session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        m_session->confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(m_session->getState(), Backend::BackendState::Ready, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(!m_session->getSyncing(), 30'000);
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
    }

    void init()
    {
        m_data = std::make_unique<QTemporaryDir>();
        m_cache = std::make_unique<QTemporaryDir>();
        m_wallet->clear();
        m_wallet->set_failure(::rust::Str(""));
        m_wallet->set_silent(false);
    }

    void cleanup()
    {
        listening_clock_set(-1);
        m_session.reset();
        stop_test_app();
    }

    void emptyHistoryLoadsZeroTotals()
    {
        FakeNavidrome server(2, 2, 2);
        QVERIFY(server.start());
        connectAndSync(server);

        Rust::ListeningStats stats;
        QTRY_VERIFY(stats.getLoaded());
        QVERIFY(!stats.getLoading());
        QCOMPARE(stats.getTotalPlays(), 0);
        QCOMPARE(stats.getTotalDurationMs(), 0);
        QCOMPARE(stats.getUniqueArtists(), 0);
        QCOMPARE(stats.getUniqueAlbums(), 0);
        QCOMPARE(stats.getUniqueSongs(), 0);
        QVERIFY(stats.getTopArtists().isEmpty());
        QVERIFY(stats.getTopAlbums().isEmpty());
        QVERIFY(stats.getTopSongs().isEmpty());
        QVERIFY(stats.getDailyPlays().isEmpty());
    }

    void periodsFilterStatsAndDailyPlays()
    {
        FakeNavidrome server(2, 2, 2);
        QVERIFY(server.start());
        connectAndSync(server);

        const QDate today(2026, 11, 19);
        const qint64 fixedNow = localMs(today, 18);
        listening_clock_set(fixedNow);
        const PlaySpec s1 = song(QStringLiteral("s0-0-0"), QStringLiteral("One"), QStringLiteral("ar0"), QStringLiteral("Artist 0"), QStringLiteral("al0-0"), QStringLiteral("Album 0"), 120'000);
        const PlaySpec s2 = song(QStringLiteral("s0-0-1"), QStringLiteral("Two"), QStringLiteral("ar1"), QStringLiteral("Artist 1"), QStringLiteral("al1-0"), QStringLiteral("Album 1"), 240'000);

        PlaySpec p1 = s1; p1.playedAtMs = localMs(today, 10); // today
        PlaySpec p2 = s1; p2.playedAtMs = localMs(today.addDays(-3), 10); // within 7 days
        PlaySpec p3 = s2; p3.playedAtMs = localMs(today.addDays(-15), 10); // within 30 days
        PlaySpec p4 = s2; p4.playedAtMs = localMs(today.addDays(-100), 10); // within 365 days
        PlaySpec p5 = s2; p5.playedAtMs = localMs(today.addDays(-400), 10); // older than 365 days
        addPlays({p1, p2, p3, p4, p5});

        Rust::ListeningStats stats;
        QTRY_COMPARE(stats.getTotalPlays(), 5);
        QCOMPARE(stats.getUniqueArtists(), 2);
        QCOMPARE(stats.getUniqueAlbums(), 2);
        QCOMPARE(stats.getUniqueSongs(), 2);
        QCOMPARE(stats.getTopSongs().size(), 2);
        QCOMPARE(stats.getTopSongs().first().value<TopSongStat>().songId, QStringLiteral("s0-0-1"));
        QCOMPARE(stats.getTopSongs().first().value<TopSongStat>().playCount, 3);

        QSignalSpy periodSpy(&stats, &Rust::ListeningStats::periodChanged);
        stats.setPeriod(Period::Last7Days);
        QCOMPARE(periodSpy.size(), 1);
        QTRY_COMPARE(stats.getTotalPlays(), 2);
        QCOMPARE(stats.getTotalDurationMs(), 240'000);
        QCOMPARE(stats.getUniqueArtists(), 1);
        QCOMPARE(stats.getDailyPlays().size(), 7);
        QCOMPARE(stats.getDailyPlays().last().value<DailyPlayCount>().date, QStringLiteral("2026-11-19"));
        QCOMPARE(stats.getDailyPlays().last().value<DailyPlayCount>().playCount, 1);

        stats.setPeriod(Period::Last30Days);
        QTRY_COMPARE(stats.getTotalPlays(), 3);
        QCOMPARE(stats.getDailyPlays().size(), 30);

        stats.setPeriod(Period::Last365Days);
        QTRY_COMPARE(stats.getTotalPlays(), 4);
        QCOMPARE(stats.getDailyPlays().size(), 365);

        stats.setPeriod(Period::AllTime);
        QTRY_COMPARE(stats.getTotalPlays(), 5);
    }

    void statsRefreshOnNewPlayClearAndDisconnect()
    {
        FakeNavidrome server(2, 2, 2);
        QVERIFY(server.start());
        connectAndSync(server);

        Rust::ListeningStats stats;
        QTRY_VERIFY(stats.getLoaded());
        QCOMPARE(stats.getTotalPlays(), 0);

        const PlaySpec s1 = song(QStringLiteral("s0-0-0"), QStringLiteral("One"), QStringLiteral("ar0"), QStringLiteral("Artist 0"), QStringLiteral("al0-0"), QStringLiteral("Album 0"), 100'000);
        PlaySpec first = s1;
        first.playedAtMs = QDateTime::currentMSecsSinceEpoch();
        addPlays({first});
        QTRY_COMPARE(stats.getTotalPlays(), 1);

        // The history page clears the plays. The page sends the command ClearPlays, which the test sends with library_clear_plays.
        QVERIFY(library_clear_plays());
        QTRY_COMPARE(stats.getTotalPlays(), 0);

        PlaySpec again = s1;
        again.playedAtMs = QDateTime::currentMSecsSinceEpoch();
        addPlays({again});
        QTRY_COMPARE(stats.getTotalPlays(), 1);

        m_session->forgetServer();
        QTRY_COMPARE(stats.getTotalPlays(), 0);
        QVERIFY(!stats.getLoaded());
    }

    void formatListeningTimeFormatsReadableUnits()
    {
        Rust::ListeningStats stats;
        QCOMPARE(stats.formatListeningTime(0), QStringLiteral("0 min"));
        QCOMPARE(stats.formatListeningTime(45'000), QStringLiteral("45 s"));
        QCOMPARE(stats.formatListeningTime(15 * 60'000), QStringLiteral("15 min"));
        QCOMPARE(stats.formatListeningTime(2 * 3600'000), QStringLiteral("2 h"));
        QCOMPARE(stats.formatListeningTime((2 * 3600 + 25 * 60) * 1000LL), QStringLiteral("2 h 25 min"));
    }

    /// The Rust object has the contract of the C++ class (ListeningStats.json, with the shim enum Period).
    void theContractOfListeningStatsStaysTheSame()
    {
        QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/ListeningStats.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "ListeningStats.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        const QByteArray actualText = QJsonDocument(Testing::dumpContract(Rust::ListeningStats::staticMetaObject, &ListeningStatsEnums::staticMetaObject)).toJson();
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }
};

QTEST_GUILESS_MAIN(TestListeningStatsRs)
#include "tst_listeningstats.moc"
