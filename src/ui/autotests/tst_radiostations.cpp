// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_radiostations.cpp to the Rust list model RadioStations (crate flutterplay_desktop, module radio).
// The core runs on the fake server, as in the application. The case names are the names of tst_radiostations.cpp.
//
// DIFFERENCES FROM tst_radiostations.cpp (see the report of the slice):
//  - The Rust objects change when the core answers, so the checks wait (QTRY) for the value where the C++ test waits. The checks of the
//    input and of the offline mode do not wait: the object shows those errors at once, as the C++ class does.
//  - The Rust core answers a refusal, so the case playStationRefusesInGroup waits for the signal (the C++ test checks at once).
//  - The Rust test has no Scrobbler and no Search object: the core scrobbles on its own, and no Search part is needed here.
//  - The scripted audio player does not open the stream. The case checks the address that the player was given (scripted_current_url)
//    and sets the position with scripted_set_position.
//  - isValidStreamUrl is an instance method of the Rust object (cxx-qt has no static invokable). The case calls it on the object.
#include "flutterplay_desktop/src/annotations.cxxqt.h"
#include "flutterplay_desktop/src/backend.cxxqt.h"
#include "flutterplay_desktop/src/bookmarks.cxxqt.h"
#include "flutterplay_desktop/src/group_playback.cxxqt.h"
#include "flutterplay_desktop/src/play_queue_model.cxxqt.h"
#include "flutterplay_desktop/src/playback.cxxqt.h"
#include "flutterplay_desktop/src/playback_controller.cxxqt.h"
#include "flutterplay_desktop/src/radio.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "ui/shim/recordsdata.h"
#include "testing/fakenavidrome.h"
#include "testing/metaobjectdump.h"
#include "testing/mockhttpserver.h"

#include <KLocalizedString>

#include <QDir>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <memory>
#include <string>

using namespace Flutterplay;
using namespace Flutterplay::Testing;

namespace
{
constexpr int waitMs = 15'000;

/// The text of a station value of the QML side. The C++ type of the station is InternetRadioStation.
QString stationName(const QVariant &value)
{
    return value.value<InternetRadioStation>().name;
}
} // namespace

class TestRadioStationsRs : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    ::rust::Box<TestWallet> m_wallet = new_test_wallet();

    struct Fixture {
        std::unique_ptr<Backend> session;
        std::unique_ptr<Rust::Playback> playback;
        std::unique_ptr<Rust::Bookmarks> bookmarks;
        std::unique_ptr<Rust::Annotations> annotations;
        std::unique_ptr<Rust::RadioStations> radio;
    };

    /// Make the objects and wait until the backend is ready and its first sync has ended. The QTRY macros need a void function.
    void makeFixture(FakeNavidrome &server, Fixture &f)
    {
        stop_test_app();
        const std::string data = m_data.path().toStdString();
        const std::string cache = m_cache.path().toStdString();
        prepare_test_app_scripted(::rust::Str(data), ::rust::Str(cache), *m_wallet);
        f.session = std::make_unique<Backend>();
        f.session->start();
        f.playback = std::make_unique<Rust::Playback>();
        f.playback->linkOfflineMode(f.session->offlineModeOf());
        f.bookmarks = std::make_unique<Rust::Bookmarks>();
        f.bookmarks->linkOfflineMode(f.session->offlineModeOf());
        f.annotations = std::make_unique<Rust::Annotations>();
        f.radio = std::make_unique<Rust::RadioStations>();
        f.radio->linkOfflineMode(f.session->offlineModeOf());
        f.session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        f.session->confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(f.session->getState(), Backend::BackendState::Ready, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!f.session->getSyncing(), 30'000);
    }

    static Rust::PlaybackController &controllerOf(Fixture &f)
    {
        return *f.playback->getController();
    }

    static Rust::PlayQueueModel &queueOf(Fixture &f)
    {
        return *f.playback->getQueue();
    }

    /// The id of the song that the queue plays now.
    static QString currentId(Fixture &f)
    {
        Rust::PlayQueueModel &queue = queueOf(f);
        return queue.item(queue.property("currentIndex").toInt()).value<Song>().id;
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
        QVERIFY(m_data.isValid());
        QVERIFY(m_cache.isValid());
    }

    void init()
    {
        stop_test_app();
        QDir(m_data.path()).removeRecursively();
        QDir(m_cache.path()).removeRecursively();
    }

    void cleanup()
    {
        stop_test_app();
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
        Fixture f;
        makeFixture(server, f);
        Rust::RadioStations &radio = *f.radio;
        QTRY_VERIFY_WITH_TIMEOUT(radio.property("loaded").toBool(), waitMs);
        QCOMPARE(radio.property("count").toInt(), 1);
        const QHash<int, QByteArray> roles = radio.roleNames();
        const QModelIndex row0 = radio.index(0, 0);
        QCOMPARE(radio.data(row0, roles.key("id")).toString(), QStringLiteral("r1"));
        QCOMPARE(radio.data(row0, roles.key("name")).toString(), QStringLiteral("Jazz FM"));
        QCOMPARE(radio.data(row0, roles.key("streamUrl")).toString(), QStringLiteral("https://jazz.example/live"));
        QCOMPARE(radio.data(row0, roles.key("homePageUrl")).toString(), QStringLiteral("https://jazz.example"));
        QCOMPARE(radio.data(row0, roles.key("coverArtId")).toString(), QStringLiteral("rc1"));
        QCOMPARE(radio.item(0).value<InternetRadioStation>().id, QStringLiteral("r1"));
        QVERIFY(!radio.item(1).isValid());

        server.radioStations.append({QStringLiteral("r2"), QStringLiteral("Rock FM"), QStringLiteral("http://rock.example/live"), {}, {}});
        radio.refresh();
        QTRY_COMPARE_WITH_TIMEOUT(radio.property("count").toInt(), 2, waitMs);

        f.session->signInAgain();
        QTRY_COMPARE_WITH_TIMEOUT(f.session->getState(), Backend::BackendState::NoServer, waitMs);
        QCOMPARE(radio.property("count").toInt(), 0);
        QVERIFY(!radio.property("loaded").toBool());
    }

    void createUpdateAndDeleteStationWork()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        Rust::RadioStations &radio = *f.radio;
        QTRY_VERIFY_WITH_TIMEOUT(radio.property("loaded").toBool(), waitMs);
        QCOMPARE(radio.property("count").toInt(), 0);

        QSignalSpy created(&radio, &Rust::RadioStations::stationCreated);
        QSignalSpy updated(&radio, &Rust::RadioStations::stationUpdated);
        QSignalSpy deleted(&radio, &Rust::RadioStations::stationDeleted);

        radio.createStation(QStringLiteral("  Chill Radio  "),
                            QStringLiteral("  https://chill.example/stream  "),
                            QStringLiteral("  https://chill.example  "));
        QTRY_COMPARE_WITH_TIMEOUT(created.size(), 1, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(radio.property("count").toInt(), 1, waitMs);
        QCOMPARE(server.radioStations.size(), 1);
        QCOMPARE(server.radioStations.first().name, QStringLiteral("Chill Radio"));
        QCOMPARE(server.radioStations.first().streamUrl, QStringLiteral("https://chill.example/stream"));
        QCOMPARE(server.radioStations.first().homePageUrl, QStringLiteral("https://chill.example"));

        const QString id = server.radioStations.first().id;
        radio.updateStation(id, QStringLiteral("Chill Radio HD"), QStringLiteral("http://chill.example/hd"), QString());
        QTRY_COMPARE_WITH_TIMEOUT(updated.size(), 1, waitMs);
        QCOMPARE(updated.constFirst().at(0).toString(), id);
        QTRY_COMPARE_WITH_TIMEOUT(stationName(radio.item(0)), QStringLiteral("Chill Radio HD"), waitMs);
        QCOMPARE(server.radioStations.first().streamUrl, QStringLiteral("http://chill.example/hd"));
        QVERIFY(server.radioStations.first().homePageUrl.isEmpty());

        radio.deleteStation(id);
        QTRY_COMPARE_WITH_TIMEOUT(deleted.size(), 1, waitMs);
        QCOMPARE(deleted.constFirst().at(0).toString(), id);
        QCOMPARE(radio.property("count").toInt(), 0);
        QVERIFY(server.radioStations.isEmpty());
    }

    void rejectsInvalidUrls()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        Rust::RadioStations &radio = *f.radio;
        QTRY_VERIFY_WITH_TIMEOUT(radio.property("loaded").toBool(), waitMs);
        server.clearHits();

        QVERIFY(radio.isValidStreamUrl(QStringLiteral("https://radio.example/live")));
        QVERIFY(radio.isValidStreamUrl(QStringLiteral("http://127.0.0.1:8000/stream")));
        QVERIFY(!radio.isValidStreamUrl(QStringLiteral("ftp://radio.example/live")));
        QVERIFY(!radio.isValidStreamUrl(QStringLiteral("file:///tmp/audio.mp3")));
        QVERIFY(!radio.isValidStreamUrl(QStringLiteral("http://")));
        QVERIFY(!radio.isValidStreamUrl(QString()));

        QSignalSpy errors(&radio, &Rust::RadioStations::errorOccurred);
        radio.createStation(QStringLiteral("Bad"), QStringLiteral("file:///tmp/stream.wav"));
        QCOMPARE(errors.size(), 1);
        radio.createStation(QStringLiteral("Bad Home"), QStringLiteral("https://ok.example/stream"), QStringLiteral("javascript:alert(1)"));
        QCOMPARE(errors.size(), 2);
        QCOMPARE(server.hits(QStringLiteral("/rest/createInternetRadioStation")), 0);
    }

    void playStationUsesDirectStreamAndSkipsServerGuards()
    {
        MockHttpServer radioServer;
        QVERIFY(radioServer.start());
        radioServer.setHandler([](const MockRequest &) {
            MockResponse response;
            response.contentType = "audio/wav";
            return response;
        });

        FakeNavidrome server(1, 1, 2);
        const QString streamUrl = radioServer.url().toString() + QStringLiteral("/live.wav");
        server.radioStations.append({QStringLiteral("r1"), QStringLiteral("Live Stream"), streamUrl, QStringLiteral("https://live.example"), {}});
        server.radioStations.append({QStringLiteral("r2"), QStringLiteral("Bad Stream"), QStringLiteral("file:///tmp/bad.wav"), {}, {}});
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        Rust::RadioStations &radio = *f.radio;
        QTRY_COMPARE_WITH_TIMEOUT(radio.property("count").toInt(), 2, waitMs);

        // Put a song in the queue first, then replace it by playing the station.
        f.playback->play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), waitMs);
        server.clearHits();
        server.scrobbles.clear();
        server.annotationCalls.clear();

        radio.playStation(0);
        QTRY_COMPARE_WITH_TIMEOUT(currentId(f), QStringLiteral("r1"), waitMs);
        QVERIFY(queueOf(f).item(queueOf(f).property("currentIndex").toInt()).value<Song>().isRadio());
        // The scripted player does not open the stream. The address that it got is the address of the station.
        QTRY_COMPARE_WITH_TIMEOUT(QString::fromStdString(std::string(scripted_current_url())), streamUrl, waitMs);
        scripted_set_position(500);
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("positionMs").toLongLong() > 300, waitMs);

        // No Subsonic stream, getSong, scrobble, bookmark, or annotation call goes out for the radio station.
        QTest::qWait(200);
        QCOMPARE(server.hits(QStringLiteral("/rest/stream")), 0);
        QCOMPARE(server.hits(QStringLiteral("/rest/getSong")), 0);
        QCOMPARE(server.hits(QStringLiteral("/rest/getCoverArt")), 0);
        QVERIFY(server.scrobbles.isEmpty());

        f.bookmarks->bookmarkCurrent(QStringLiteral("Should ignore"));
        f.annotations->setStarred(queueOf(f).item(0), true);
        f.annotations->setRating(queueOf(f).item(0), 5);
        QTest::qWait(100);
        QVERIFY(server.bookmarks.isEmpty());
        QVERIFY(server.annotationCalls.isEmpty());

        QSignalSpy errors(&radio, &Rust::RadioStations::errorOccurred);
        radio.playStation(1);
        QCOMPARE(errors.size(), 1);
        QCOMPARE(currentId(f), QStringLiteral("r1"));
    }

    void offlineModeBlocksWritesRefreshAndPlayback()
    {
        FakeNavidrome server(1, 1, 1);
        server.radioStations.append({QStringLiteral("r1"), QStringLiteral("Jazz FM"), QStringLiteral("https://jazz.example/live"), {}, {}});
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        Rust::RadioStations &radio = *f.radio;
        QTRY_COMPARE_WITH_TIMEOUT(radio.property("count").toInt(), 1, waitMs);

        QVERIFY(f.session->offlineModeOf()->setManualOffline(true));
        QTRY_VERIFY_WITH_TIMEOUT(f.session->offlineModeOf()->getOffline(), 10'000);
        // A station read that started before offline mode must reach the server first.
        QTRY_VERIFY_WITH_TIMEOUT(!radio.property("loading").toBool(), waitMs);
        server.clearHits();

        QSignalSpy errors(&radio, &Rust::RadioStations::errorOccurred);
        radio.createStation(QStringLiteral("New"), QStringLiteral("https://new.example/live"));
        QCOMPARE(errors.size(), 1);
        QCOMPARE(errors.last().at(0).toString(), QStringLiteral("Not available in offline mode"));

        radio.updateStation(QStringLiteral("r1"), QStringLiteral("Edited"), QStringLiteral("https://jazz.example/live"));
        QCOMPARE(errors.size(), 2);
        QCOMPARE(errors.last().at(0).toString(), QStringLiteral("Not available in offline mode"));

        radio.deleteStation(QStringLiteral("r1"));
        QCOMPARE(errors.size(), 3);
        QCOMPARE(errors.last().at(0).toString(), QStringLiteral("Not available in offline mode"));

        radio.playStation(0);
        QCOMPARE(errors.size(), 4);
        QCOMPARE(errors.last().at(0).toString(), QStringLiteral("Not available in offline mode"));
        QCOMPARE(queueOf(f).property("count").toInt(), 0);

        radio.refresh();
        QTest::qWait(50);

        QCOMPARE(server.hits(QStringLiteral("/rest/createInternetRadioStation")), 0);
        QCOMPARE(server.hits(QStringLiteral("/rest/updateInternetRadioStation")), 0);
        QCOMPARE(server.hits(QStringLiteral("/rest/deleteInternetRadioStation")), 0);
        QCOMPARE(server.hits(QStringLiteral("/rest/getInternetRadioStations")), 0);
        QCOMPARE(radio.property("count").toInt(), 1);
    }

    void playStationRefusesInGroup()
    {
        FakeNavidrome server(1, 1, 2);
        server.radioStations.append({QStringLiteral("r1"), QStringLiteral("Jazz FM"), QStringLiteral("https://jazz.example/live"), {}, {}});
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        QTRY_COMPARE_WITH_TIMEOUT(f.radio->property("count").toInt(), 1, waitMs);

        QVERIFY(f.playback->getGroup()->host(QStringLiteral("Room"), QStringLiteral("Host"), Rust::GroupPlayback::GroupPlaybackGroupMode::Equal, 0));
        QTRY_VERIFY_WITH_TIMEOUT(f.playback->getGroup()->inGroupValue(), waitMs);

        QSignalSpy errors(f.radio.get(), &Rust::RadioStations::errorOccurred);
        f.radio->playStation(0);
        // The core answers, so the check waits (the C++ test checks at once).
        QTRY_COMPARE_WITH_TIMEOUT(errors.size(), 1, waitMs);
        QCOMPARE(errors.last().at(0).toString(), QStringLiteral("Not available in a group"));
        QCOMPARE(queueOf(f).property("count").toInt(), 0);
    }

    /// The Rust list model has the contract of the C++ class (RadioStations.json: the properties, the methods, the signals, and the roles).
    void theContractOfRadioStaysTheSame()
    {
        QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/RadioStations.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "RadioStations.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        const QJsonObject goldenRoles = golden.take(QStringLiteral("roles")).toObject();
        const QByteArray actualText = QJsonDocument(Testing::dumpContract(Rust::RadioStations::staticMetaObject)).toJson();
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));

        // The roles of a row are the properties of InternetRadioStation, with the same numbers.
        QJsonObject roles;
        Rust::RadioStations radio;
        const QHash<int, QByteArray> names = radio.roleNames();
        for (auto it = names.cbegin(); it != names.cend(); ++it) {
            roles.insert(QString::fromUtf8(it.value()), it.key());
        }
        QCOMPARE(QJsonDocument(roles).toJson(), QJsonDocument(goldenRoles).toJson());
    }
};

QTEST_GUILESS_MAIN(TestRadioStationsRs)
#include "tst_radiostations.moc"
