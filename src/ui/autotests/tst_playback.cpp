// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_playback.cpp to the Rust object Playback (crate flutterplay_desktop, module playback). The case names
// are the names of tst_playback.cpp. The core runs on the fake server; the audio is the scripted player (the test plays the engine).
//
// DIFFERENCES FROM tst_playback.cpp (see the report of the slice):
//  - The Rust object shows the state that the core sends, so the checks wait (QTRY) for a value that a call changes. The checks are the same.
//  - The scripted player does not read the stream. A check of the stream asks the URL of the file that plays (scripted_current_url).
//  - A song ends with scripted_finish_song(), not with a seek to the end. A failure of the engine comes with scripted_fail_song().
//  - shutdown() is the stop of the test application: it ends the core, and the core writes the queue first (AppEntry::shutdown).
//  - The Song values of a list action reach the core as song ids. The core takes the songs from its library cache.
//
// NOT PORTED HERE (blocked, see the report): the cases of a group (S23), the star of a song (S15), and the
// replace of the queue with the Song values of a group. The crossfade case checks the clamp, the signal, and the equalizer of the
// secondary player.
#include "flutterplay_desktop/src/backend.cxxqt.h"
#include "flutterplay_desktop/src/equalizer.cxxqt.h"
#include "flutterplay_desktop/src/play_queue_model.cxxqt.h"
#include "flutterplay_desktop/src/playback.cxxqt.h"
#include "flutterplay_desktop/src/playback_controller.cxxqt.h"
#include "flutterplay_desktop/src/queue_schedule.cxxqt.h"
#include "flutterplay_desktop/src/song_links.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "testing/fakenavidrome.h"

#include <array>
#include "testing/metaobjectdump.h"
#include "ui/shim/enums.h"

#include <KLocalizedString>

#include <QDir>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>
#include <QUrl>
#include <QUrlQuery>

#include <memory>
#include <string>

using namespace Flutterplay;
using namespace Flutterplay::Testing;

namespace
{
using State = Backend::BackendState;

/// The URL of the file that the scripted player plays now. Empty when nothing plays.
QString currentUrl()
{
    return QString::fromStdString(std::string(scripted_current_url()));
}

/// The value of a query item of the URL of the file that plays.
QString currentQuery(const QString &name)
{
    return QUrlQuery(QUrl(currentUrl())).queryItemValue(name);
}

/// The song ids of the rows of the queue, in order.
QStringList queueIds(Rust::PlayQueueModel &queue)
{
    QStringList ids;
    const int count = queue.property("count").toInt();
    for (int row = 0; row < count; ++row) {
        ids.append(queue.item(row).value<Song>().id);
    }
    return ids;
}

QString currentId(Rust::PlayQueueModel &queue)
{
    return queue.item(queue.property("currentIndex").toInt()).value<Song>().id;
}

Song seedSong(const QString &id)
{
    Song song;
    song.id = id;
    song.title = QStringLiteral("Seed ") + id;
    song.artistId = QStringLiteral("ar0");
    return song;
}

/// The stream of a song: the requests of the server for its stream, in order.
QList<MockRequest> streamRequests(FakeNavidrome &server, const QString &id)
{
    QList<MockRequest> result;
    for (const MockRequest &request : server.http().requests()) {
        if (request.path == QLatin1String("/rest/stream") && request.query.queryItemValue(QStringLiteral("id")) == id) {
            result.append(request);
        }
    }
    return result;
}
} // namespace

class TestPlaybackRs : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    ::rust::Box<TestWallet> m_wallet = new_test_wallet();

    /// The application of a test: a backend and a playback object on one core. The core starts with the backend.
    struct Fixture {
        std::unique_ptr<Backend> session;
        std::unique_ptr<Rust::Playback> playback;
    };

    /// A session and a playback object for the fake server. The stored queue is restored when "restoreQueue" is true.
    Fixture makeFixture(FakeNavidrome &server, bool restoreQueue = true)
    {
        stop_test_app();
        const std::string data = m_data.path().toStdString();
        const std::string cache = m_cache.path().toStdString();
        prepare_test_app_scripted(::rust::Str(data), ::rust::Str(cache), *m_wallet);
        Fixture fixture;
        fixture.session = std::make_unique<Backend>();
        fixture.session->start();
        fixture.playback = std::make_unique<Rust::Playback>();
        fixture.playback->linkOfflineMode(fixture.session->offlineModeOf());
        fixture.playback->setRestoreQueue(restoreQueue);
        fixture.session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        fixture.session->confirmPlainHttp();
        return fixture;
    }

    /// Wait until the backend is ready and its first sync has ended.
    /// Make the song in a queue row the current song (the queue and the player state of the test platform).
    static void playFeedSong(int row, const char *songId)
    {
        play_queue_feed_player(row, false, 0);
        playback_feed_state(true, ::rust::Str(songId), 0, 180'000, 100, 1.0, false, false, false);
    }

    static void waitForLibrary(Backend &session)
    {
        QTRY_COMPARE_WITH_TIMEOUT(session.getState(), Backend::BackendState::Ready, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(!session.getSyncing() && session.getLastSyncTime().isValid(), 30'000);
    }

    static Rust::PlayQueueModel &queueOf(Fixture &f)
    {
        return *f.playback->getQueue();
    }

    static Rust::PlaybackController &controllerOf(Fixture &f)
    {
        return *f.playback->getController();
    }

    /// The engine reports a position of the song that plays, and the view shows it. The scripted engine does not run the clock. The
    /// song of the current row must be loaded first: a load resets the position, so an earlier report would be lost.
    static void waitForLoaded(Fixture &f)
    {
        QTRY_VERIFY_WITH_TIMEOUT(!controllerOf(f).property("loading").toBool()
                                     && !currentId(queueOf(f)).isEmpty()
                                     && controllerOf(f).property("currentSong").value<Song>().id == currentId(queueOf(f)),
                                 15'000);
    }

    static void reportPosition(Fixture &f, qint64 position)
    {
        waitForLoaded(f);
        scripted_set_position(position);
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("positionMs").toLongLong() >= position, 15'000);
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
    }

    void init()
    {
        QDir(m_data.path()).removeRecursively();
        QDir(m_cache.path()).removeRecursively();
        m_wallet->clear();
        m_wallet->set_failure(::rust::Str(""));
        m_wallet->set_silent(false);
    }

    void cleanup()
    {
        stop_test_app();
    }

    void restoresTheStoredQueueWithoutPlaying()
    {
        FakeNavidrome server(1, 1, 5);
        server.playQueue = {{QStringLiteral("s0-0-3"), QStringLiteral("s0-0-1"), QStringLiteral("s0-0-4")}, 1, 8000, {}, QStringLiteral("other app")};
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);

        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("count").toInt(), 3, 10'000);
        QCOMPARE(queueOf(f).property("currentIndex").toInt(), 1);
        QCOMPARE(currentId(queueOf(f)), QStringLiteral("s0-0-1"));
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("positionMs").toLongLong(), 8000, 10'000);
        QVERIFY(!controllerOf(f).property("playing").toBool());
        // The restore reads the queue. It writes nothing.
        QTest::qWait(300);
        QCOMPARE(server.playQueueSaves, 0);
        QCOMPARE(server.hits(QStringLiteral("/rest/stream")), 0);

        // A play command continues at the stored position.
        controllerOf(f).play();
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), 15'000);
        QVERIFY(controllerOf(f).property("positionMs").toLongLong() >= 7900);
    }

    void withoutRestoreTheQueueStartsEmptyAndTheServerQueueIsNotRead()
    {
        FakeNavidrome server(1, 1, 5);
        server.playQueue = {{QStringLiteral("s0-0-3"), QStringLiteral("s0-0-1")}, 1, 8000, {}, QStringLiteral("other app")};
        QVERIFY(server.start());
        auto f = makeFixture(server, false);
        waitForLibrary(*f.session);

        QTest::qWait(500);
        QCOMPARE(queueOf(f).property("count").toInt(), 0);
        QCOMPARE(server.hits(QStringLiteral("/rest/getPlayQueue")), 0);
        QCOMPARE(server.playQueueSaves, 0);

        // The first song that the user adds replaces the stored queue.
        f.playback->addSongToQueue(QVariant::fromValue(Song{.id = QStringLiteral("s0-0-2")}));
        QTRY_COMPARE_WITH_TIMEOUT(server.playQueueSaves, 1, 10'000);
        QCOMPARE(server.playQueue.ids, QStringList{QStringLiteral("s0-0-2")});
    }

    void theWriteIntervalReachesTheSyncOfTheQueue()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);
        f.playback->setQueueWriteInterval(5);

        // The first write follows the start of the song after 2 s. The interval of 5 s adds a write at 5 s and one at 10 s.
        // With the interval of 15 s there would be one write in this time.
        f.playback->play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(server.playQueueSaves >= 3, 14'000);
        stop_test_app();
    }

    void playReplacesTheQueueWithTheSongsOfAList()
    {
        FakeNavidrome server(2, 2, 4);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);

        f.playback->play({{QStringLiteral("albumId"), QStringLiteral("al1-0")}}, 2);
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("count").toInt(), 4, 10'000);
        QCOMPARE(currentId(queueOf(f)), QStringLiteral("s1-0-2"));
        QCOMPARE(queueOf(f).item(0).value<Song>().id, QStringLiteral("s1-0-0"));
        QVERIFY(controllerOf(f).property("playing").toBool());
        reportPosition(f, 700);
        QVERIFY(f.playback->property("errorMessage").toString().isEmpty());

        // The file that plays is the original file of the song that plays (no limit, no offset).
        QTRY_COMPARE_WITH_TIMEOUT(currentQuery(QStringLiteral("id")), QStringLiteral("s1-0-2"), 10'000);
        QCOMPARE(currentQuery(QStringLiteral("format")), QStringLiteral("raw"));
    }

    void shufflePlayQueuesAllSongsInRandomOrderAndPlays()
    {
        FakeNavidrome server(1, 2, 12);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);

        f.playback->shufflePlay({});
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("count").toInt(), 24, 10'000);
        QStringList ids = queueIds(queueOf(f));
        QStringList sorted = ids;
        sorted.sort();
        QCOMPARE(QSet<QString>(ids.begin(), ids.end()).size(), 24);
        // The chance that 24 songs come in sorted order is nearly zero.
        QVERIFY(ids != sorted);
        QCOMPARE(queueOf(f).property("currentIndex").toInt(), 0);
        QVERIFY(controllerOf(f).property("playing").toBool());
        reportPosition(f, 700);
    }

    void shufflePlayByAlbumKeepsTheAlbumsInTrackOrder()
    {
        FakeNavidrome server(1, 3, 4);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);

        f.playback->getQueue()->getModes()->setShuffleStyle(Rust::PlaybackModes::PlaybackModesShuffleStyle::ShuffleByAlbum);
        // The list action reads the style that the core sent back. It waits for the core, as the QML page does.
        QTRY_COMPARE_WITH_TIMEOUT(f.playback->getQueue()->getModes()->property("shuffleStyle").toInt(),
                                  static_cast<int>(PlaybackModesEnums::ShuffleByAlbum), 10'000);
        QTest::qWait(100);
        f.playback->shufflePlay({{QStringLiteral("artistId"), QStringLiteral("ar0")}});
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("count").toInt(), 12, 10'000);
        const QStringList ids = queueIds(queueOf(f));
        for (int block = 0; block < 3; ++block) {
            const QString album = ids.at(block * 4).section(QLatin1Char('-'), 1, 1);
            for (int track = 0; track < 4; ++track) {
                QCOMPARE(ids.at(block * 4 + track), QStringLiteral("s0-%1-%2").arg(album).arg(track));
            }
        }
    }

    void shufflePlayOfALongListGivesARandomSample()
    {
        FakeNavidrome server(4, 5, 125);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);

        f.playback->shufflePlay({});
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("count").toInt(), 2000, 20'000);
        const QStringList ids = queueIds(queueOf(f));
        QCOMPARE(QSet<QString>(ids.begin(), ids.end()).size(), 2000);
        // The sample is not the first 2000 songs: it holds songs of the last artist.
        QVERIFY(std::any_of(ids.begin(), ids.end(), [](const QString &id) {
            return id.startsWith(QLatin1String("s3-"));
        }));
    }

    void autoContinueAddsRandomSongsWhenThereAreNoSimilarSongs()
    {
        FakeNavidrome server(1, 1, 4);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);

        f.playback->getQueue()->getModes()->setAutoContinue(true);
        Song song;
        song.id = QStringLiteral("s0-0-0");
        song.artistId = QStringLiteral("ar0");
        f.playback->playSong(QVariant::fromValue(song));
        reportPosition(f, 500);
        // The song ends. The server has no similar songs, so the random songs follow. The first song is not added twice.
        scripted_finish_song();
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("count").toInt(), 4, 15'000);
        QCOMPARE(server.hits(QStringLiteral("/rest/getSimilarSongs2")), 1);
        QCOMPARE(server.hits(QStringLiteral("/rest/getRandomSongs")), 1);
        // The row and the play follow the songs in a later update of the core.
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("currentIndex").toInt(), 1, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), 15'000);
        QCOMPARE(queueIds(queueOf(f)).count(QStringLiteral("s0-0-0")), 1);
    }

    void theStreamCarriesTheMaximumBitRate()
    {
        FakeNavidrome server(1, 1, 4);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);

        QCOMPARE(f.playback->property("maxStreamBitRate").toInt(), 0);
        // A value that is not in the list does nothing.
        f.playback->setMaxStreamBitRate(100);
        QCOMPARE(f.playback->property("maxStreamBitRate").toInt(), 0);

        const QList<int> rates = {0, 64, 96, 128, 192, 256, 320};
        QCOMPARE(f.playback->property("streamBitRates").value<QList<int>>(), rates);
        for (int i = 0; i < rates.size(); ++i) {
            const int rate = rates.at(i);
            const QString id = QStringLiteral("s0-0-%1").arg(i % 4);
            f.playback->setMaxStreamBitRate(rate);
            QCOMPARE(f.playback->property("maxStreamBitRate").toInt(), rate);
            Song song;
            song.id = id;
            f.playback->playSong(QVariant::fromValue(song));
            QTRY_COMPARE_WITH_TIMEOUT(currentQuery(QStringLiteral("id")), id, 15'000);
            if (rate == 0) {
                QVERIFY(currentQuery(QStringLiteral("maxBitRate")).isEmpty());
                QCOMPARE(currentQuery(QStringLiteral("format")), QStringLiteral("raw"));
            } else {
                QCOMPARE(currentQuery(QStringLiteral("maxBitRate")), QString::number(rate));
                QVERIFY(!QUrlQuery(QUrl(currentUrl())).hasQueryItem(QStringLiteral("format")));
            }
        }
    }

    void aSeekWithoutALimitKeepsTheStream()
    {
        FakeNavidrome server(1, 1, 4);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);

        f.playback->setMaxStreamBitRate(0);
        Song song;
        song.id = QStringLiteral("s0-0-0");
        f.playback->playSong(QVariant::fromValue(song));
        reportPosition(f, 500);
        const QString before = currentUrl();
        controllerOf(f).seek(10'000);
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("positionMs").toLongLong() >= 9900, 15'000);
        // The file that plays keeps its stream: no new address, and no offset.
        QCOMPARE(currentUrl(), before);
        QVERIFY(!QUrlQuery(QUrl(currentUrl())).hasQueryItem(QStringLiteral("timeOffset")));
    }

    void aSeekUnderALimitStartsTheStreamAtTheOffset()
    {
        FakeNavidrome server(1, 1, 4);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);

        f.playback->setMaxStreamBitRate(192);
        Song song;
        song.id = QStringLiteral("s0-0-0");
        song.bitRate = 900;
        f.playback->playSong(QVariant::fromValue(song));
        reportPosition(f, 500);
        controllerOf(f).seek(10'400);
        QTRY_COMPARE_WITH_TIMEOUT(currentQuery(QStringLiteral("timeOffset")), QStringLiteral("10"), 15'000);
        QCOMPARE(currentQuery(QStringLiteral("maxBitRate")), QStringLiteral("192"));
        // The position is the offset plus the position in the new stream.
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("positionMs").toLongLong() >= 10'000, 15'000);
        QVERIFY(controllerOf(f).property("positionMs").toLongLong() < 12'000);
        QVERIFY(controllerOf(f).property("playing").toBool());

        // A second seek replaces the first stream.
        controllerOf(f).seek(20'000);
        QTRY_COMPARE_WITH_TIMEOUT(currentQuery(QStringLiteral("timeOffset")), QStringLiteral("20"), 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("positionMs").toLongLong() >= 20'000, 15'000);
        QVERIFY(controllerOf(f).property("positionMs").toLongLong() < 22'000);
    }

    void aSeekInASongBelowTheLimitKeepsTheStream()
    {
        FakeNavidrome server(1, 1, 4);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);

        f.playback->setMaxStreamBitRate(192);
        Song limited;
        limited.id = QStringLiteral("s0-0-0");
        limited.bitRate = 900;
        limited.durationMs = 30'000;
        f.playback->playSong(QVariant::fromValue(limited));
        reportPosition(f, 500);
        // The server sends this song as it is, so an offset would not apply.
        Song song;
        song.id = QStringLiteral("s0-0-1");
        song.bitRate = 128;
        song.durationMs = 30'000;
        // The commands carry song ids only, so the core takes the bit rate from the library cache. The cache has 900 for every song
        // of the fake server; the test sets 128 for this song, as the Song value has it.
        QVERIFY(library_seed_song_bit_rate("s0-0-1", 128));
        f.playback->playSong(QVariant::fromValue(song));
        QTRY_COMPARE_WITH_TIMEOUT(currentId(queueOf(f)), QStringLiteral("s0-0-1"), 10'000);
        reportPosition(f, 500);
        const QString before = currentUrl();
        controllerOf(f).seek(10'000);
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("positionMs").toLongLong() >= 9900, 15'000);
        QCOMPARE(currentUrl(), before);
        QVERIFY(!QUrlQuery(QUrl(currentUrl())).hasQueryItem(QStringLiteral("timeOffset")));
    }

    void aSeekWithoutTheServerCapabilityKeepsTheStream()
    {
        FakeNavidrome server(1, 1, 4);
        server.transcodeOffset = false;
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);

        f.playback->setMaxStreamBitRate(192);
        Song song;
        song.id = QStringLiteral("s0-0-0");
        song.bitRate = 900;
        f.playback->playSong(QVariant::fromValue(song));
        reportPosition(f, 500);
        const QString before = currentUrl();
        controllerOf(f).seek(10'000);
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("positionMs").toLongLong() >= 9900, 15'000);
        QCOMPARE(currentUrl(), before);
        QVERIFY(!QUrlQuery(QUrl(currentUrl())).hasQueryItem(QStringLiteral("timeOffset")));
    }

    void autoContinueUsesSimilarSongsWhenTheServerHasThem()
    {
        FakeNavidrome server(1, 1, 4);
        server.similarSongsAvailable = true;
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);

        f.playback->getQueue()->getModes()->setAutoContinue(true);
        Song song;
        song.id = QStringLiteral("s0-0-0");
        song.artistId = QStringLiteral("ar0");
        f.playback->playSong(QVariant::fromValue(song));
        reportPosition(f, 500);
        scripted_finish_song();
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("count").toInt(), 4, 15'000);
        QCOMPARE(server.hits(QStringLiteral("/rest/getRandomSongs")), 0);
    }

    void autoContinueIsOffByDefault()
    {
        FakeNavidrome server(1, 1, 4);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);

        Song song;
        song.id = QStringLiteral("s0-0-0");
        song.artistId = QStringLiteral("ar0");
        f.playback->playSong(QVariant::fromValue(song));
        reportPosition(f, 500);
        scripted_finish_song();
        QTRY_VERIFY_WITH_TIMEOUT(!controllerOf(f).property("playing").toBool(), 15'000);
        QCOMPARE(server.hits(QStringLiteral("/rest/getSimilarSongs2")), 0);
        QCOMPARE(queueOf(f).property("count").toInt(), 1);
    }

    void playSimilarReplacesTheQueueWithTheSongFirstAndTheSimilarSongsAfter()
    {
        FakeNavidrome server(1, 1, 4);
        server.similarSongsAvailable = true;
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);
        // A queue that the action replaces.
        f.playback->play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 2);
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("count").toInt(), 4, 10'000);
        QSignalSpy messages(f.playback.get(), &Rust::Playback::message);

        f.playback->playSimilar(QStringLiteral("s0-0-1"), QVariant::fromValue(seedSong(QStringLiteral("s0-0-1"))));
        // The answer is the songs from the last one on. It holds the seed too, which the queue holds once and at the first place.
        QTRY_COMPARE_WITH_TIMEOUT(queueIds(queueOf(f)),
                                  (QStringList{QStringLiteral("s0-0-1"), QStringLiteral("s0-0-3"), QStringLiteral("s0-0-2"), QStringLiteral("s0-0-0")}),
                                  10'000);
        QTRY_COMPARE_WITH_TIMEOUT(currentId(queueOf(f)), QStringLiteral("s0-0-1"), 10'000);
        reportPosition(f, 500);
        // The call has the id of the song and the count of the application.
        QCOMPARE(server.similarSongsCalls, (QStringList{QStringLiteral("s0-0-1 %1").arg(50)}));
        QVERIFY(messages.isEmpty());
    }

    void playSimilarOfAnArtistPlaysTheAnswerWithNoSeed()
    {
        FakeNavidrome server(1, 1, 4);
        server.similarSongsAvailable = true;
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);

        f.playback->playSimilar(QStringLiteral("ar0"));
        QTRY_COMPARE_WITH_TIMEOUT(queueIds(queueOf(f)),
                                  (QStringList{QStringLiteral("s0-0-3"), QStringLiteral("s0-0-2"), QStringLiteral("s0-0-1"), QStringLiteral("s0-0-0")}),
                                  10'000);
        QCOMPARE(currentId(queueOf(f)), QStringLiteral("s0-0-3"));
        QCOMPARE(server.similarSongsCalls, (QStringList{QStringLiteral("ar0 %1").arg(50)}));
    }

    void playSimilarWithNoSimilarSongsKeepsTheQueueAndSaysIt()
    {
        FakeNavidrome server(1, 1, 4);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);
        f.playback->play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 1);
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("count").toInt(), 4, 10'000);
        const QStringList before = queueIds(queueOf(f));
        QSignalSpy messages(f.playback.get(), &Rust::Playback::message);

        // The server has no similar songs (Navidrome without an outside source): the answer is an empty element.
        f.playback->playSimilar(QStringLiteral("s0-0-1"), QVariant::fromValue(seedSong(QStringLiteral("s0-0-1"))));
        QTRY_COMPARE_WITH_TIMEOUT(messages.size(), 1, 10'000);
        QCOMPARE(messages.first().first().toString(), QStringLiteral("No similar songs found."));
        QCOMPARE(queueIds(queueOf(f)), before);
        QCOMPARE(currentId(queueOf(f)), QStringLiteral("s0-0-1"));

        // The same for an artist.
        f.playback->playSimilar(QStringLiteral("ar0"));
        QTRY_COMPARE_WITH_TIMEOUT(messages.size(), 2, 10'000);
        QCOMPARE(queueIds(queueOf(f)), before);
    }

    void playSimilarInOfflineModeAsksNothingAndSaysIt()
    {
        FakeNavidrome server(1, 1, 4);
        server.similarSongsAvailable = true;
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);
        QVERIFY(f.session->offlineModeOf()->setManualOffline(true));
        // The offline state comes as an update of the core. The object takes it before the call.
        QTRY_VERIFY_WITH_TIMEOUT(f.session->offlineModeOf()->getOffline(), 10'000);
        QSignalSpy messages(f.playback.get(), &Rust::Playback::message);

        f.playback->playSimilar(QStringLiteral("s0-0-1"), QVariant::fromValue(seedSong(QStringLiteral("s0-0-1"))));
        // The core sends the notice, and the object shows it as the message.
        QTRY_COMPARE_WITH_TIMEOUT(messages.size(), 1, 10'000);
        QCOMPARE(messages.first().first().toString(), QStringLiteral("Not available in offline mode"));
        QTest::qWait(300);
        QCOMPARE(messages.size(), 1);
        QVERIFY(server.similarSongsCalls.isEmpty());
        QCOMPARE(queueOf(f).property("count").toInt(), 0);
    }

    /// A bookmark that the offline mode refuses gives `OfflineNotPossible`. The playback object shows only the notice of similar songs.
    void offlineBookmarkNoticeIsNotShownAsTheSimilarSongsMessage()
    {
        FakeNavidrome server(1, 1, 4);
        server.similarSongsAvailable = true;
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);
        QVERIFY(f.session->offlineModeOf()->setManualOffline(true));
        QTRY_VERIFY_WITH_TIMEOUT(f.session->offlineModeOf()->getOffline(), 10'000);
        QSignalSpy messages(f.playback.get(), &Rust::Playback::message);

        QVERIFY(delete_bookmark_for_test(::rust::Str("s0-0-1")));
        QTest::qWait(300);
        QCOMPARE(messages.size(), 0);
        // The similar-songs request gives its own notice. It shows that the core answered and the object got it.
        f.playback->playSimilar(QStringLiteral("s0-0-1"));
        QTRY_COMPARE_WITH_TIMEOUT(messages.size(), 1, 10'000);
        QCOMPARE(messages.first().first().toString(), QStringLiteral("Not available in offline mode"));
        QCOMPARE(server.hits(QStringLiteral("/rest/getSimilarSongs2")), 0);
    }

    void playSimilarWithAnErrorOfTheServerKeepsTheQueueAndSaysIt()
    {
        FakeNavidrome server(1, 1, 4);
        server.similarSongsAvailable = true;
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);
        QSignalSpy messages(f.playback.get(), &Rust::Playback::message);

        server.failingEndpoint = QStringLiteral("getSimilarSongs2");
        f.playback->playSimilar(QStringLiteral("s0-0-1"), QVariant::fromValue(seedSong(QStringLiteral("s0-0-1"))));
        QTRY_COMPARE_WITH_TIMEOUT(messages.size(), 1, 10'000);
        QVERIFY(messages.first().first().toString().startsWith(QLatin1String("Similar songs could not be loaded")));
        QCOMPARE(queueOf(f).property("count").toInt(), 0);
    }

    void aNewPlaySimilarReplacesTheOneThatStillWaits()
    {
        FakeNavidrome server(1, 1, 4);
        server.similarSongsAvailable = true;
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);
        server.latencyMs = 300;

        f.playback->playSimilar(QStringLiteral("s0-0-0"), QVariant::fromValue(seedSong(QStringLiteral("s0-0-0"))));
        f.playback->playSimilar(QStringLiteral("s0-0-2"), QVariant::fromValue(seedSong(QStringLiteral("s0-0-2"))));
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("count").toInt(), 4, 10'000);
        QTest::qWait(600);
        // Both calls went to the server, and only the answer of the second one is in the queue.
        QCOMPARE(server.similarSongsCalls.size(), 2);
        QCOMPARE(currentId(queueOf(f)), QStringLiteral("s0-0-2"));
        QCOMPARE(queueIds(queueOf(f)).first(), QStringLiteral("s0-0-2"));
    }

    void playNextAndAddUseTheLists()
    {
        FakeNavidrome server(2, 2, 3);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);

        f.playback->play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("count").toInt(), 3, 10'000);
        f.playback->playNext({{QStringLiteral("albumId"), QStringLiteral("al1-1")}});
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("count").toInt(), 6, 10'000);
        QCOMPARE(queueIds(queueOf(f)).mid(0, 5),
                 (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s1-1-0"), QStringLiteral("s1-1-1"), QStringLiteral("s1-1-2"), QStringLiteral("s0-0-1")}));
        f.playback->addToQueue({{QStringLiteral("playlistId"), QStringLiteral("p1")}});
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("count").toInt(), 8, 10'000);
        // The playlist keeps its own order.
        QCOMPARE(queueIds(queueOf(f)).mid(6), (QStringList{QStringLiteral("s0-0-1"), QStringLiteral("s0-0-0")}));
        QCOMPARE(currentId(queueOf(f)), QStringLiteral("s0-0-0"));
    }

    void artistSongsPlayInTheOrderOfTheirAlbums()
    {
        FakeNavidrome server(2, 2, 2);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);

        f.playback->addToQueue({{QStringLiteral("artistId"), QStringLiteral("ar1")}, {QStringLiteral("sort"), QStringLiteral("album")}});
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("count").toInt(), 4, 10'000);
        QCOMPARE(queueIds(queueOf(f)), (QStringList{QStringLiteral("s1-0-0"), QStringLiteral("s1-0-1"), QStringLiteral("s1-1-0"), QStringLiteral("s1-1-1")}));
    }

    void singleSongActions()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);
        Song song;
        song.id = QStringLiteral("s0-0-2");
        f.playback->addSongToQueue(QVariant::fromValue(song));
        song.id = QStringLiteral("s0-0-1");
        f.playback->playSongNext(QVariant::fromValue(song));
        QTRY_COMPARE_WITH_TIMEOUT(queueIds(queueOf(f)), (QStringList{QStringLiteral("s0-0-2"), QStringLiteral("s0-0-1")}), 10'000);
        // The song record goes to the queue as it is. The title of the record wins over the title of the library (C++ sends the record).
        Song record;
        record.id = QStringLiteral("s0-0-0");
        record.title = QStringLiteral("Record title");
        f.playback->addSongToQueue(QVariant::fromValue(record));
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("count").toInt(), 3, 10'000);
        QCOMPARE(queueOf(f).item(2).value<Song>().title, QStringLiteral("Record title"));
        // A value that is not a song does nothing.
        f.playback->addSongToQueue(QVariant(QStringLiteral("text")));
        QTest::qWait(200);
        QCOMPARE(queueOf(f).property("count").toInt(), 3);
    }

    void playSongReplacesTheQueueWithOneSong()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);

        f.playback->play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("count").toInt(), 3, 10'000);
        Song song;
        song.id = QStringLiteral("s0-0-1");
        f.playback->playSong(QVariant::fromValue(song));
        QTRY_COMPARE_WITH_TIMEOUT(queueIds(queueOf(f)), QStringList{QStringLiteral("s0-0-1")}, 10'000);
        QCOMPARE(controllerOf(f).property("currentSong").value<Song>().id, QStringLiteral("s0-0-1"));
        // A value that is not a song does nothing.
        f.playback->playSong(QVariant(QStringLiteral("text")));
        QTest::qWait(200);
        QCOMPARE(queueOf(f).property("count").toInt(), 1);
    }

    void aLongListGivesTheSongsFromTheRow()
    {
        FakeNavidrome server(1, 21, 100);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);

        f.playback->play({}, 2050);
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("count").toInt(), 50, 20'000);
        QCOMPARE(queueOf(f).property("currentIndex").toInt(), 0);
    }

    void queueChangesGoToTheServer()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);
        // The read of the stored queue has to end first. The server has no stored queue, so there is no signal to wait for.
        QTRY_VERIFY_WITH_TIMEOUT(server.hits(QStringLiteral("/rest/getPlayQueueByIndex")) == 1, 10'000);
        QTest::qWait(100);

        f.playback->addToQueue({{QStringLiteral("albumId"), QStringLiteral("al0-0")}});
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("count").toInt(), 3, 10'000);
        // The default delay of the write is two seconds.
        QTRY_COMPARE_WITH_TIMEOUT(server.playQueueSaves, 1, 10'000);
        QCOMPARE(server.playQueue.ids, queueIds(queueOf(f)));
        QCOMPARE(server.playQueue.changedBy, QStringLiteral("flutterplay"));
    }

    void shutdownWritesAtOnce()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);
        QTRY_VERIFY_WITH_TIMEOUT(server.hits(QStringLiteral("/rest/getPlayQueueByIndex")) == 1, 10'000);
        QTest::qWait(100);

        f.playback->addToQueue({{QStringLiteral("albumId"), QStringLiteral("al0-0")}});
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("count").toInt(), 3, 10'000);
        // The end of the application: the core writes the queue at once.
        stop_test_app();
        // The write goes to the server at once. The request of the write may end a moment after the core has stopped.
        QTRY_COMPARE_WITH_TIMEOUT(server.playQueueSaves, 1, 3'000);
        QCOMPARE(server.playQueue.ids.size(), 3);
    }

    void aSongThatCannotPlayGivesAMessage()
    {
        FakeNavidrome server(1, 1, 2);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);

        f.playback->play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        waitForLoaded(f);
        const QString first = currentId(queueOf(f));
        // The engine reports the failure of the song that plays. A failed song gives way to the next one, which clears the message
        // (as the controller does in C++). Every song of this server fails (as in C++), so the last failure stays.
        scripted_fail_song("decoder failed");
        QTRY_VERIFY_WITH_TIMEOUT(currentId(queueOf(f)) != first, 15'000);
        waitForLoaded(f);
        scripted_fail_song("decoder failed");
        QTRY_VERIFY_WITH_TIMEOUT(!f.playback->property("errorMessage").toString().isEmpty(), 15'000);
        QVERIFY(f.playback->property("errorMessage").toString().contains(QStringLiteral("decoder failed")));
        QVERIFY(!f.playback->property("errorMessage").toString().contains(QStringLiteral("t=")));
        f.playback->dismissError();
        QVERIFY(f.playback->property("errorMessage").toString().isEmpty());
    }

    void forgettingTheServerClearsTheQueue()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);

        f.playback->play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("count").toInt(), 3, 10'000);
        f.session->forgetServer();
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("count").toInt(), 0, 10'000);
        QVERIFY(!controllerOf(f).property("playing").toBool());
        // Without a server a play command does nothing.
        f.playback->play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTest::qWait(100);
        QCOMPARE(queueOf(f).property("count").toInt(), 0);
    }

    /// The crossfade keeps its name (the secondary player check of the case waits for S14).
    void crossfadePropertyClampsAndSyncsEqualizerToSecondaryPlayer()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        auto f = makeFixture(server);

        QCOMPARE(f.playback->property("crossfadeSeconds").toInt(), 0);
        QSignalSpy spy(f.playback.get(), &Rust::Playback::crossfadeSecondsChanged);
        f.playback->setProperty("crossfadeSeconds", 5);
        QCOMPARE(f.playback->property("crossfadeSeconds").toInt(), 5);
        QCOMPARE(spy.count(), 1);

        f.playback->setProperty("crossfadeSeconds", 99);
        QCOMPARE(f.playback->property("crossfadeSeconds").toInt(), f.playback->property("maxCrossfadeSeconds").toInt());
        QCOMPARE(spy.count(), 2);

        // The equalizer of the player reaches the secondary player (the crossfade deck).
        Rust::Equalizer *equalizer = f.playback->getEqualizer();
        QVERIFY(equalizer);
        equalizer->setEnabled(true);
        equalizer->setGain(0, 4.5);
        const std::array<double, 10> gains{4.5, 0, 0, 0, 0, 0, 0, 0, 0, 0};
        QTRY_VERIFY(secondary_equalizer_is(true, 0.0, ::rust::Slice<const double>(gains.data(), gains.size())));
    }

    /// The links of a song without ids come from the cache, and each song id that the cache lacks gets one lookup of the server.
    /// DIFFERENCE (blocked): the C++ queue filler also asks the server for the bare songs of a replace, when the queue is set. The Rust core
    /// drops the ids that the cache lacks, and bare songs come only from a group (S23). This case checks the lookups of the current song.
    void theLinksOfASongWithoutIdsComeFromTheCacheAndOneLookupForEachSongIdOfTheServer()
    {
        FakeNavidrome server(1, 1, 5);
        server.removedSongs = {QStringLiteral("s0-0-4")}; // The server has no song s0-0-4: the lookup answers nothing.
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);
        Rust::SongLinks *links = f.playback->getCurrentLinks();
        QVERIFY(links);
        QSignalSpy changed(links, &Rust::SongLinks::changed);
        const auto lookups = [&server]() {
            return server.hits(QStringLiteral("/rest/getSong"));
        };
        server.clearHits();

        // A song of the cache needs no request of the server.
        playFeedSong(0, "s0-0-1");
        QTRY_COMPARE(links->getArtistId(), QStringLiteral("ar0"));
        QCOMPARE(links->getAlbumId(), QStringLiteral("al0-0"));
        QCOMPARE(changed.count(), 1);
        QCOMPARE(lookups(), 0);

        // A song that the cache lacks gets one request. The answer is empty, so the ids stay empty.
        playFeedSong(2, "s0-0-4");
        QTRY_COMPARE(lookups(), 1);
        QTest::qWait(200);
        QVERIFY(links->getArtistId().isEmpty());
        QVERIFY(links->getAlbumId().isEmpty());

        // The same song again, and the cached song again: no new request.
        playFeedSong(2, "s0-0-4");
        playFeedSong(0, "s0-0-1");
        QTest::qWait(200);
        QCOMPARE(lookups(), 1);
        QCOMPARE(links->getArtistId(), QStringLiteral("ar0"));
    }

    /// The interface can ask for the ids of any song id. The answer comes once for each id, the revision follows each answer, and a song
    /// that nobody has keeps empty ids.
    void theLinksOfAnySongIdComeFromTheCacheAndOneLookupForEachId()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);
        Rust::SongLinks *links = f.playback->getCurrentLinks();
        QVERIFY(links);
        QSignalSpy revisions(links, &Rust::SongLinks::revisionChanged);
        const int before = links->getRevision();
        server.clearHits();

        QVERIFY(links->artistIdOf(QStringLiteral("s0-0-2")).isEmpty());
        links->request(QStringLiteral("s0-0-2"));
        links->request(QStringLiteral("s0-0-2"));
        links->request(QStringLiteral("s9-9-9"));
        links->request(QString());
        QTRY_COMPARE(revisions.count(), 2);
        QCOMPARE(links->getRevision(), before + 2);
        QCOMPARE(links->artistIdOf(QStringLiteral("s0-0-2")), QStringLiteral("ar0"));
        QCOMPARE(links->albumIdOf(QStringLiteral("s0-0-2")), QStringLiteral("al0-0"));
        QVERIFY(links->artistIdOf(QStringLiteral("s9-9-9")).isEmpty());
        QVERIFY(links->albumIdOf(QStringLiteral("s9-9-9")).isEmpty());
        // The song from the library cache needs no request. The unknown song gets one request, and a second ask gets none.
        links->request(QStringLiteral("s9-9-9"));
        QTest::qWait(200);
        QCOMPARE(server.hits(QStringLiteral("/rest/getSong")), 1);
        QCOMPARE(revisions.count(), 2);
    }

    /// A song with ids needs no lookup of the server: its ids are shown at once.
    void aSongWithIdsNeedsNoLookup()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);
        f.playback->play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("count").toInt(), 3, 10'000);
        server.clearHits();
        QCOMPARE(f.playback->getCurrentLinks()->getArtistId(), QStringLiteral("ar0"));
        QCOMPARE(f.playback->getCurrentLinks()->getAlbumId(), QStringLiteral("al0-0"));
        QTest::qWait(200);
        QCOMPARE(server.hits(QStringLiteral("/rest/getSong")), 0);
    }

    /// The contract of the object is the contract of the C++ class (Playback.json), with the members of the omit file (Playback.rust-omit.json).
    void theContractOfPlaybackStaysTheSame()
    {
        Rust::Playback playback;
        QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/Playback.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "Playback.json");
        const QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();

        QFile omitFile(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/Playback.rust-omit.json"));
        QVERIFY2(omitFile.open(QIODevice::ReadOnly), "Playback.rust-omit.json");
        const QJsonObject delta = QJsonDocument::fromJson(omitFile.readAll()).object();

        const QJsonObject actual = Testing::dumpContract(Rust::Playback::staticMetaObject);
        QJsonObject cppPart;
        QJsonObject rustPart;
        const QString problem = Testing::checkRustDelta(golden, actual, delta, &cppPart, &rustPart);
        QVERIFY2(problem.isEmpty(), qPrintable(problem));

        // The registration (the "qml" key) is compared in tst_qmlcontract.
        cppPart.remove(QStringLiteral("qml"));
        rustPart.remove(QStringLiteral("qml"));
        QCOMPARE(QString::fromUtf8(QJsonDocument(rustPart).toJson()).split(QLatin1Char('\n')),
                 QString::fromUtf8(QJsonDocument(cppPart).toJson()).split(QLatin1Char('\n')));
    }

    /// No-op commands sent to a live Core still emit CommandDone cleanly and reconcile state.
    void noopCommandsReconcileOptimisticUiState()
    {
        FakeNavidrome server(1, 1, 2);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(*f.session);

        Rust::PlaybackController &ctrl = controllerOf(f);
        Rust::PlayQueueModel &queue = queueOf(f);
        QVERIFY(!ctrl.property("playing").toBool());
        QCOMPARE(ctrl.property("positionMs").toLongLong(), 0LL);

        // No-op commands on an empty queue leave UI properties clean and do not leave pending state.
        ctrl.togglePlayPause();
        queue.clear();
        ctrl.seek(5000);
        QTest::qWait(100);
        QVERIFY(!ctrl.property("playing").toBool());
        QCOMPARE(ctrl.property("positionMs").toLongLong(), 0LL);
        QCOMPARE(queue.property("count").toInt(), 0);

        // Play a song, adjust repeat/volume/speed, and verify repeat stays consistent after a no-op repeat command.
        f.playback->play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTRY_COMPARE_WITH_TIMEOUT(queue.property("count").toInt(), 2, 10'000);
        QTRY_VERIFY_WITH_TIMEOUT(ctrl.property("hasSong").toBool(), 10'000);

        ctrl.setVolume(42);
        QCOMPARE(ctrl.property("volume").toInt(), 42);
        QTRY_COMPARE_WITH_TIMEOUT(ctrl.property("volume").toInt(), 42, 5'000);

        ctrl.setRepeat(Rust::PlaybackController::PlaybackControllerRepeatMode::RepeatOne);
        QCOMPARE(queue.property("repeat").toInt(), static_cast<int>(Rust::PlayQueueModel::PlayQueueModelRepeatMode::RepeatOne));
        QTest::qWait(150);
        QCOMPARE(queue.property("repeat").toInt(), static_cast<int>(Rust::PlayQueueModel::PlayQueueModelRepeatMode::RepeatOne));

        // Repeat with the same mode is a Core no-op and reconciles cleanly via CommandDone.
        ctrl.setRepeat(Rust::PlaybackController::PlaybackControllerRepeatMode::RepeatOne);
        QTest::qWait(150);
        QCOMPARE(queue.property("repeat").toInt(), static_cast<int>(Rust::PlayQueueModel::PlayQueueModelRepeatMode::RepeatOne));
    }

    /// Next and previous in shuffle mode update currentIndex and currentSong immediately and match the core's eventual order.
    void shuffleNextAndPreviousUpdateImmediatelyAndMatchCore()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        auto f = makeFixture(server, false);
        waitForLibrary(*f.session);

        f.playback->play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("count").toInt(), 5, 10'000);
        waitForLoaded(f);

        Rust::PlayQueueModel &queue = queueOf(f);
        Rust::PlaybackController &ctrl = controllerOf(f);
        QCoreApplication::processEvents();

        QSignalSpy scheduleChanged(f.playback->getSchedule(), &Rust::QueueSchedule::changed);
        queue.setProperty("shuffle", true);
        QVERIFY(queue.property("shuffle").toBool());
        // Wait for the core to finish processing SetShuffle(true) and deliver Player + PlayOrder.
        QTRY_VERIFY_WITH_TIMEOUT(scheduleChanged.count() >= 1, 10'000);
        QCoreApplication::processEvents();

        const int firstRow = queue.property("currentIndex").toInt();
        const QString firstSong = ctrl.property("currentSong").value<Song>().id;
        QCOMPARE(firstSong, currentId(queue));

        // Single Next moves immediately before the core replies.
        ctrl.next();
        const int secondRow = queue.property("currentIndex").toInt();
        const QString secondSong = ctrl.property("currentSong").value<Song>().id;
        QVERIFY(secondRow != firstRow);
        QCOMPARE(secondSong, currentId(queue));
        QVERIFY(secondSong != firstSong);

        // Wait for the core to load and confirm the same row and song.
        waitForLoaded(f);
        QCOMPARE(queue.property("currentIndex").toInt(), secondRow);
        QCOMPARE(ctrl.property("currentSong").value<Song>().id, secondSong);

        // Rapid Next twice in shuffle mode advances immediately through two distinct songs and settles on the third.
        ctrl.next();
        const int thirdRow = queue.property("currentIndex").toInt();
        const QString thirdSong = ctrl.property("currentSong").value<Song>().id;
        QVERIFY(thirdRow != secondRow);
        QCOMPARE(thirdSong, currentId(queue));

        ctrl.next();
        const int fourthRow = queue.property("currentIndex").toInt();
        const QString fourthSong = ctrl.property("currentSong").value<Song>().id;
        QVERIFY(fourthRow != thirdRow);
        QCOMPARE(fourthSong, currentId(queue));

        QTRY_COMPARE_WITH_TIMEOUT(queue.property("currentIndex").toInt(), fourthRow, 10'000);
        waitForLoaded(f);
        QCOMPARE(queue.property("currentIndex").toInt(), fourthRow);
        QCOMPARE(ctrl.property("currentSong").value<Song>().id, fourthSong);

        // Previous in shuffle mode rewinds immediately back to thirdRow and matches the core.
        ctrl.previous();
        QCOMPARE(queue.property("currentIndex").toInt(), thirdRow);
        QCOMPARE(ctrl.property("currentSong").value<Song>().id, thirdSong);
        waitForLoaded(f);
        QCOMPARE(queue.property("currentIndex").toInt(), thirdRow);
        QCOMPARE(ctrl.property("currentSong").value<Song>().id, thirdSong);
    }
};

QTEST_GUILESS_MAIN(TestPlaybackRs)
#include "tst_playback.moc"
