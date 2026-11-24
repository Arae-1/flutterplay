// SPDX-License-Identifier: GPL-3.0-or-later
// These tests use the fake server, mock radio server, and fake group discovery only. No test talks to a real server.
#include "testing/clicktrack.h"
#include "core/queue/playqueuesync.h"
#include "group/groupplayback.h"
#include "testing/fakediscovery.h"
#include "testing/fakenavidrome.h"
#include "testing/memorycredentialstore.h"
#include "testing/mockhttpserver.h"
#include "ui/glue/annotations.h"
#include "ui/glue/bookmarks.h"
#include "ui/glue/playback.h"
#include "ui/glue/radiostations.h"
#include "ui/glue/scrobbler.h"
#include "ui/glue/search.h"
#include "ui/glue/session.h"

#include <KLocalizedString>

#include <QDir>
#include <QFile>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>

using namespace Araeplay;
using namespace Araeplay::Testing;

class TestRadioStations : public QObject
{
    Q_OBJECT

private:
    static constexpr int waitMs = 15'000;

    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    QTemporaryDir m_audio;
    MemoryCredentialStore m_credentials;
    QByteArray m_wav;

    struct Fixture {
        Fixture(TestRadioStations *test, FakeNavidrome &server)
            : session(test->m_data.path(), test->m_cache.path(), &test->m_credentials)
            , playback(&session)
            , search(&session)
            , radio(&session, &playback)
        {
            server.streamData = test->m_wav;
            playback.setGroupDiscovery(&publisher, &browserBackend);
            MpvPlayer::Options options;
            options.audioOutput = QStringLiteral("null");
            QString error;
            if (!playback.initialize(options, &error)) {
                qFatal("%s", qPrintable(error));
            }
            scrobbler = std::make_unique<Scrobbler>(&session, &playback);
            annotations = std::make_unique<Annotations>(&session, &playback, &search);
            bookmarks = std::make_unique<Bookmarks>(&session, &playback);
            session.start();
            session.connectToServer(QString(), server.url().toString(), server.user, server.password);
            session.confirmPlainHttp();
            QTRY_COMPARE_WITH_TIMEOUT(session.state(), Session::Ready, waitMs);
            QTRY_VERIFY_WITH_TIMEOUT(!session.isSyncing(), 30'000);
        }

        FakePublisher publisher;
        FakeBrowserBackend browserBackend;
        Session session;
        Playback playback;
        Search search;
        std::unique_ptr<Scrobbler> scrobbler;
        std::unique_ptr<Annotations> annotations;
        std::unique_ptr<Bookmarks> bookmarks;
        RadioStations radio;
    };

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C");
        KLocalizedString::setApplicationDomain("araeplay");
        QVERIFY(m_audio.isValid());
        const QString path = m_audio.filePath(QStringLiteral("click.wav"));
        QVERIFY(writeClickTrack(path, 30));
        QFile file(path);
        QVERIFY(file.open(QIODevice::ReadOnly));
        m_wav = file.readAll();
    }

    void init()
    {
        QDir(m_data.path()).removeRecursively();
        QDir(m_cache.path()).removeRecursively();
        m_credentials.passwords.clear();
    }

    void loadsOnReadyClearsOnDisconnectAndReloadsOnRefresh()
    {
        FakeNavidrome server(2, 1, 2);
        server.radioStations.append({QStringLiteral("r1"),
                                     QStringLiteral("Jazz FM"),
                                     QStringLiteral("https://jazz.example/live"),
                                     QStringLiteral("https://jazz.example"),
                                     QStringLiteral("rc1")});
        QVERIFY(server.start());
        Fixture f(this, server);

        QTRY_VERIFY_WITH_TIMEOUT(f.radio.isLoaded(), waitMs);
        QCOMPARE(f.radio.count(), 1);
        const QHash<int, QByteArray> roles = f.radio.roleNames();
        const QModelIndex row0 = f.radio.index(0, 0);
        QCOMPARE(f.radio.data(row0, roles.key("id")).toString(), QStringLiteral("r1"));
        QCOMPARE(f.radio.data(row0, roles.key("name")).toString(), QStringLiteral("Jazz FM"));
        QCOMPARE(f.radio.data(row0, roles.key("streamUrl")).toString(), QStringLiteral("https://jazz.example/live"));
        QCOMPARE(f.radio.data(row0, roles.key("homePageUrl")).toString(), QStringLiteral("https://jazz.example"));
        QCOMPARE(f.radio.data(row0, roles.key("coverArtId")).toString(), QStringLiteral("rc1"));
        QCOMPARE(f.radio.item(0).value<InternetRadioStation>().id, QStringLiteral("r1"));
        QVERIFY(!f.radio.item(1).isValid());

        server.radioStations.append({QStringLiteral("r2"), QStringLiteral("Rock FM"), QStringLiteral("http://rock.example/live"), {}, {}});
        f.radio.refresh();
        QTRY_COMPARE_WITH_TIMEOUT(f.radio.count(), 2, waitMs);

        f.session.signInAgain();
        QCOMPARE(f.session.state(), Session::NoServer);
        QCOMPARE(f.radio.count(), 0);
        QVERIFY(!f.radio.isLoaded());
    }

    void createUpdateAndDeleteStationWork()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        Fixture f(this, server);
        QTRY_VERIFY_WITH_TIMEOUT(f.radio.isLoaded(), waitMs);
        QCOMPARE(f.radio.count(), 0);

        QSignalSpy created(&f.radio, &RadioStations::stationCreated);
        QSignalSpy updated(&f.radio, &RadioStations::stationUpdated);
        QSignalSpy deleted(&f.radio, &RadioStations::stationDeleted);

        f.radio.createStation(QStringLiteral("  Chill Radio  "),
                              QStringLiteral("  https://chill.example/stream  "),
                              QStringLiteral("  https://chill.example  "));
        QTRY_COMPARE_WITH_TIMEOUT(created.size(), 1, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(f.radio.count(), 1, waitMs);
        QCOMPARE(server.radioStations.size(), 1);
        QCOMPARE(server.radioStations.first().name, QStringLiteral("Chill Radio"));
        QCOMPARE(server.radioStations.first().streamUrl, QStringLiteral("https://chill.example/stream"));
        QCOMPARE(server.radioStations.first().homePageUrl, QStringLiteral("https://chill.example"));

        const QString id = server.radioStations.first().id;
        f.radio.updateStation(id, QStringLiteral("Chill Radio HD"), QStringLiteral("http://chill.example/hd"), QString());
        QTRY_COMPARE_WITH_TIMEOUT(updated.size(), 1, waitMs);
        QCOMPARE(updated.constFirst().at(0).toString(), id);
        QTRY_COMPARE_WITH_TIMEOUT(f.radio.item(0).value<InternetRadioStation>().name, QStringLiteral("Chill Radio HD"), waitMs);
        QCOMPARE(server.radioStations.first().streamUrl, QStringLiteral("http://chill.example/hd"));
        QVERIFY(server.radioStations.first().homePageUrl.isEmpty());

        f.radio.deleteStation(id);
        QTRY_COMPARE_WITH_TIMEOUT(deleted.size(), 1, waitMs);
        QCOMPARE(deleted.constFirst().at(0).toString(), id);
        QCOMPARE(f.radio.count(), 0);
        QVERIFY(server.radioStations.isEmpty());
    }

    void rejectsInvalidUrls()
    {
        QVERIFY(RadioStations::isValidStreamUrl(QStringLiteral("https://radio.example/live")));
        QVERIFY(RadioStations::isValidStreamUrl(QStringLiteral("http://127.0.0.1:8000/stream")));
        QVERIFY(!RadioStations::isValidStreamUrl(QStringLiteral("ftp://radio.example/live")));
        QVERIFY(!RadioStations::isValidStreamUrl(QStringLiteral("file:///tmp/audio.mp3")));
        QVERIFY(!RadioStations::isValidStreamUrl(QStringLiteral("http://")));
        QVERIFY(!RadioStations::isValidStreamUrl(QString()));

        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        Fixture f(this, server);
        QTRY_VERIFY_WITH_TIMEOUT(f.radio.isLoaded(), waitMs);
        server.clearHits();

        QSignalSpy errors(&f.radio, &RadioStations::errorOccurred);
        f.radio.createStation(QStringLiteral("Bad"), QStringLiteral("file:///tmp/stream.wav"));
        QCOMPARE(errors.size(), 1);
        f.radio.createStation(QStringLiteral("Bad Home"), QStringLiteral("https://ok.example/stream"), QStringLiteral("javascript:alert(1)"));
        QCOMPARE(errors.size(), 2);
        QCOMPARE(server.hits(QStringLiteral("/rest/createInternetRadioStation")), 0);
    }

    void playStationUsesDirectStreamAndSkipsServerGuards()
    {
        MockHttpServer radioServer;
        QVERIFY(radioServer.start());
        radioServer.setHandler([this](const MockRequest &) {
            MockResponse response;
            response.contentType = "audio/wav";
            response.body = m_wav;
            return response;
        });

        FakeNavidrome server(1, 1, 2);
        const QString streamUrl = radioServer.url().toString() + QStringLiteral("/live.wav");
        server.radioStations.append({QStringLiteral("r1"), QStringLiteral("Live Stream"), streamUrl, QStringLiteral("https://live.example"), {}});
        server.radioStations.append({QStringLiteral("r2"), QStringLiteral("Bad Stream"), QStringLiteral("file:///tmp/bad.wav"), {}, {}});
        QVERIFY(server.start());
        Fixture f(this, server);
        QTRY_COMPARE_WITH_TIMEOUT(f.radio.count(), 2, waitMs);

        // Put a song in the queue first, then replace it by playing the station.
        f.playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->isPlaying(), waitMs);
        server.clearHits();
        server.scrobbles.clear();
        server.annotationCalls.clear();

        f.radio.playStation(0);
        QTRY_COMPARE_WITH_TIMEOUT(f.playback.queue()->currentSong().id, QStringLiteral("r1"), waitMs);
        QVERIFY(f.playback.queue()->currentSong().isRadio());
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->positionMs() > 300, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!radioServer.requests().isEmpty(), waitMs);

        // No Subsonic stream, getSong, scrobble, bookmark, or annotation call goes out for the radio station.
        QTest::qWait(200);
        QCOMPARE(server.hits(QStringLiteral("/rest/stream")), 0);
        QCOMPARE(server.hits(QStringLiteral("/rest/getSong")), 0);
        QCOMPARE(server.hits(QStringLiteral("/rest/getCoverArt")), 0);
        QVERIFY(server.scrobbles.isEmpty());

        f.bookmarks->bookmarkCurrent(QStringLiteral("Should ignore"));
        f.annotations->setStarred(f.playback.queue()->item(0), true);
        f.annotations->setRating(f.playback.queue()->item(0), 5);
        QTest::qWait(100);
        QVERIFY(server.bookmarks.isEmpty());
        QVERIFY(server.annotationCalls.isEmpty());

        QSignalSpy errors(&f.radio, &RadioStations::errorOccurred);
        f.radio.playStation(1);
        QCOMPARE(errors.size(), 1);
        QCOMPARE(f.playback.queue()->currentSong().id, QStringLiteral("r1"));
    }

    void offlineModeBlocksWritesRefreshAndPlayback()
    {
        FakeNavidrome server(1, 1, 1);
        server.radioStations.append({QStringLiteral("r1"), QStringLiteral("Jazz FM"), QStringLiteral("https://jazz.example/live"), {}, {}});
        QVERIFY(server.start());
        Fixture f(this, server);
        QTRY_COMPARE_WITH_TIMEOUT(f.radio.count(), 1, waitMs);

        QVERIFY(f.session.offlineMode()->setManualOffline(true));
        // A station read that started before offline mode must reach the server first.
        QTRY_VERIFY_WITH_TIMEOUT(!f.radio.isLoading(), waitMs);
        server.clearHits();

        QSignalSpy errors(&f.radio, &RadioStations::errorOccurred);
        f.radio.createStation(QStringLiteral("New"), QStringLiteral("https://new.example/live"));
        QCOMPARE(errors.size(), 1);
        QCOMPARE(errors.last().at(0).toString(), QStringLiteral("Not available in offline mode"));

        f.radio.updateStation(QStringLiteral("r1"), QStringLiteral("Edited"), QStringLiteral("https://jazz.example/live"));
        QCOMPARE(errors.size(), 2);
        QCOMPARE(errors.last().at(0).toString(), QStringLiteral("Not available in offline mode"));

        f.radio.deleteStation(QStringLiteral("r1"));
        QCOMPARE(errors.size(), 3);
        QCOMPARE(errors.last().at(0).toString(), QStringLiteral("Not available in offline mode"));

        f.radio.playStation(0);
        QCOMPARE(errors.size(), 4);
        QCOMPARE(errors.last().at(0).toString(), QStringLiteral("Not available in offline mode"));
        QCOMPARE(f.playback.queue()->count(), 0);

        f.radio.refresh();
        QTest::qWait(50);

        QCOMPARE(server.hits(QStringLiteral("/rest/createInternetRadioStation")), 0);
        QCOMPARE(server.hits(QStringLiteral("/rest/updateInternetRadioStation")), 0);
        QCOMPARE(server.hits(QStringLiteral("/rest/deleteInternetRadioStation")), 0);
        QCOMPARE(server.hits(QStringLiteral("/rest/getInternetRadioStations")), 0);
        QCOMPARE(f.radio.count(), 1);
    }

    void playStationRefusesInGroup()
    {
        FakeNavidrome server(1, 1, 2);
        server.radioStations.append({QStringLiteral("r1"), QStringLiteral("Jazz FM"), QStringLiteral("https://jazz.example/live"), {}, {}});
        QVERIFY(server.start());
        Fixture f(this, server);
        QTRY_COMPARE_WITH_TIMEOUT(f.radio.count(), 1, waitMs);

        QVERIFY(f.playback.group()->host(QStringLiteral("Room"), QStringLiteral("Host"), GroupMode::Equal, 0));
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.group()->inGroup(), waitMs);

        QSignalSpy errors(&f.radio, &RadioStations::errorOccurred);
        f.radio.playStation(0);
        QCOMPARE(errors.size(), 1);
        QCOMPARE(errors.last().at(0).toString(), QStringLiteral("Not available in a group"));
        QCOMPARE(f.playback.queue()->count(), 0);
    }
};

QTEST_MAIN(TestRadioStations)
#include "tst_radiostations.moc"
