// SPDX-License-Identifier: GPL-3.0-or-later
// These tests use the fake server only. No test talks to a real server.
#include "core/player/clicktrack.h"
#include "testing/fakediscovery.h"
#include "testing/fakenavidrome.h"
#include "testing/memorycredentialstore.h"
#include "ui/glue/annotations.h"
#include "ui/glue/playback.h"
#include "ui/glue/search.h"
#include "ui/glue/session.h"

#include <KLocalizedString>

#include <QFile>
#include <QSet>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>
#include <cmath>
#include <functional>

using namespace Araeplay;
using namespace Araeplay::Testing;

class TestPlayback : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    QTemporaryDir m_audio;
    MemoryCredentialStore m_credentials;
    QByteArray m_wav;

    struct Fixture {
        Fixture(TestPlayback *test, const QString &dataPath, const QString &cachePath)
            : session(dataPath, cachePath, &test->m_credentials)
            , playback(&session)
        {
            playback.setGroupDiscovery(&publisher, &browserBackend);
        }
        FakePublisher publisher;
        FakeBrowserBackend browserBackend;
        Session session;
        Playback playback;
    };

    /// A session and a playback object for the fake server. The audio output is the null output.
    /// With "url" the session uses this address for the server, and with the directories it has its own data.
    std::unique_ptr<Fixture> makeFixture(FakeNavidrome &server, bool restoreQueue = true, const QString &url = QString(),
                                         const QString &dataPath = QString(), const QString &cachePath = QString())
    {
        server.streamData = m_wav;
        auto fixture = std::make_unique<Fixture>(this, dataPath.isEmpty() ? m_data.path() : dataPath, cachePath.isEmpty() ? m_cache.path() : cachePath);
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        QString error;
        if (!fixture->playback.initialize(options, &error)) {
            qFatal("%s", qPrintable(error));
        }
        fixture->playback.setRestoreQueue(restoreQueue);
        fixture->session.start();
        fixture->session.connectToServer(QString(), url.isEmpty() ? server.url().toString() : url, server.user, server.password);
        fixture->session.confirmPlainHttp();
        return fixture;
    }

    static void waitForLibrary(Session &session)
    {
        QTRY_COMPARE_WITH_TIMEOUT(session.state(), Session::Ready, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(!session.isSyncing(), 30'000);
    }

    static QStringList queueIds(const PlayQueueModel &queue)
    {
        QStringList ids;
        for (const Song &song : queue.songs()) {
            ids.append(song.id);
        }
        return ids;
    }

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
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

    void restoresTheStoredQueueWithoutPlaying()
    {
        FakeNavidrome server(1, 1, 5);
        server.playQueue = {{QStringLiteral("s0-0-3"), QStringLiteral("s0-0-1"), QStringLiteral("s0-0-4")}, 1, 8000, {}, QStringLiteral("other app")};
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);

        QTRY_COMPARE_WITH_TIMEOUT(f->playback.queue()->count(), 3, 10'000);
        QCOMPARE(f->playback.queue()->currentIndex(), 1);
        QCOMPARE(f->playback.queue()->currentSong().id, QStringLiteral("s0-0-1"));
        QCOMPARE(f->playback.controller()->positionMs(), 8000);
        QVERIFY(!f->playback.controller()->isPlaying());
        // The restore reads the queue. It writes nothing.
        QTest::qWait(300);
        QCOMPARE(server.playQueueSaves, 0);
        QCOMPARE(server.hits(QStringLiteral("/rest/stream")), 0);

        // A play command continues at the stored position.
        f->playback.controller()->play();
        QTRY_VERIFY_WITH_TIMEOUT(f->playback.controller()->positionMs() >= 7900, 15'000);
        QVERIFY(f->playback.controller()->isPlaying());
    }

    void withoutRestoreTheQueueStartsEmptyAndTheServerQueueIsNotRead()
    {
        FakeNavidrome server(1, 1, 5);
        server.playQueue = {{QStringLiteral("s0-0-3"), QStringLiteral("s0-0-1")}, 1, 8000, {}, QStringLiteral("other app")};
        QVERIFY(server.start());
        auto f = makeFixture(server, false);
        waitForLibrary(f->session);

        QTest::qWait(500);
        QCOMPARE(f->playback.queue()->count(), 0);
        QCOMPARE(server.hits(QStringLiteral("/rest/getPlayQueue")), 0);
        QCOMPARE(server.playQueueSaves, 0);

        // The first song that the user adds replaces the stored queue.
        f->playback.addSongToQueue(QVariant::fromValue(Song{.id = QStringLiteral("s0-0-2")}));
        QTRY_COMPARE_WITH_TIMEOUT(server.playQueueSaves, 1, 10'000);
        QCOMPARE(server.playQueue.ids, QStringList{QStringLiteral("s0-0-2")});
    }

    void theWriteIntervalReachesTheSyncOfTheQueue()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);
        f->playback.setQueueWriteInterval(5);

        // The first write follows the start of the song after 2 s. The interval of 5 s adds a write at 5 s and one at 10 s.
        // With the interval of 15 s there would be one write in this time.
        f->playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTRY_VERIFY_WITH_TIMEOUT(f->playback.controller()->isPlaying(), 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(server.playQueueSaves >= 3, 14'000);
        f->playback.shutdown();
    }

    void playReplacesTheQueueWithTheSongsOfAList()
    {
        FakeNavidrome server(2, 2, 4);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);

        f->playback.play({{QStringLiteral("albumId"), QStringLiteral("al1-0")}}, 2);
        QTRY_COMPARE_WITH_TIMEOUT(f->playback.queue()->count(), 4, 10'000);
        QCOMPARE(f->playback.queue()->currentSong().id, QStringLiteral("s1-0-2"));
        QCOMPARE(f->playback.queue()->songAt(0).id, QStringLiteral("s1-0-0"));
        QVERIFY(f->playback.controller()->isPlaying());
        QTRY_VERIFY_WITH_TIMEOUT(f->playback.controller()->positionMs() > 500, 15'000);
        QVERIFY(f->playback.errorMessage().isEmpty());

        // The first stream request is for the song that plays. It asks for the original file.
        // The next song can be requested already (gapless playback), so the later requests do not count.
        MockRequest request;
        for (const MockRequest &candidate : server.http().requests()) {
            if (candidate.path == QLatin1String("/rest/stream")) {
                request = candidate;
                break;
            }
        }
        QCOMPARE(request.path, QStringLiteral("/rest/stream"));
        QCOMPARE(request.query.queryItemValue(QStringLiteral("id")), QStringLiteral("s1-0-2"));
        QCOMPARE(request.query.queryItemValue(QStringLiteral("format")), QStringLiteral("raw"));
    }

    void shufflePlayQueuesAllSongsInRandomOrderAndPlays()
    {
        FakeNavidrome server(1, 2, 12);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);

        f->playback.shufflePlay({});
        QTRY_COMPARE_WITH_TIMEOUT(f->playback.queue()->count(), 24, 10'000);
        QStringList ids = queueIds(*f->playback.queue());
        QStringList sorted = ids;
        sorted.sort();
        QCOMPARE(QSet<QString>(ids.begin(), ids.end()).size(), 24);
        // The chance that 24 songs come in sorted order is nearly zero.
        QVERIFY(ids != sorted);
        QCOMPARE(f->playback.queue()->currentIndex(), 0);
        QVERIFY(f->playback.controller()->isPlaying());
        QTRY_VERIFY_WITH_TIMEOUT(f->playback.controller()->positionMs() > 500, 15'000);
    }

    void shufflePlayByAlbumKeepsTheAlbumsInTrackOrder()
    {
        FakeNavidrome server(1, 3, 4);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);

        f->playback.queue()->modes()->setShuffleStyle(PlaybackModes::ShuffleByAlbum);
        f->playback.shufflePlay({{QStringLiteral("artistId"), QStringLiteral("ar0")}});
        QTRY_COMPARE_WITH_TIMEOUT(f->playback.queue()->count(), 12, 10'000);
        const QStringList ids = queueIds(*f->playback.queue());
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
        waitForLibrary(f->session);

        f->playback.shufflePlay({});
        QTRY_COMPARE_WITH_TIMEOUT(f->playback.queue()->count(), Playback::kMaxListSongs, 20'000);
        const QStringList ids = queueIds(*f->playback.queue());
        QCOMPARE(QSet<QString>(ids.begin(), ids.end()).size(), Playback::kMaxListSongs);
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
        waitForLibrary(f->session);

        f->playback.queue()->modes()->setAutoContinue(true);
        Song song;
        song.id = QStringLiteral("s0-0-0");
        song.artistId = QStringLiteral("ar0");
        f->playback.playSong(QVariant::fromValue(song));
        QTRY_VERIFY_WITH_TIMEOUT(f->playback.controller()->positionMs() > 300, 15'000);
        f->playback.controller()->seek(29'000);
        // The song ends. The server has no similar songs, so the random songs follow. The first song is not added twice.
        QTRY_COMPARE_WITH_TIMEOUT(f->playback.queue()->count(), 4, 15'000);
        QCOMPARE(server.hits(QStringLiteral("/rest/getSimilarSongs2")), 1);
        QCOMPARE(server.hits(QStringLiteral("/rest/getRandomSongs")), 1);
        QCOMPARE(f->playback.queue()->currentIndex(), 1);
        QVERIFY(f->playback.controller()->isPlaying());
        QCOMPARE(queueIds(*f->playback.queue()).count(QStringLiteral("s0-0-0")), 1);
    }

    void theStreamCarriesTheMaximumBitRate()
    {
        FakeNavidrome server(1, 1, 4);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);

        QCOMPARE(f->playback.maxStreamBitRate(), 0);
        // A value that is not in the list does nothing.
        f->playback.setMaxStreamBitRate(100);
        QCOMPARE(f->playback.maxStreamBitRate(), 0);

        const QList<int> rates = Playback::streamBitRates();
        QCOMPARE(rates, (QList<int>{0, 64, 96, 128, 192, 256, 320}));
        for (int i = 0; i < rates.size(); ++i) {
            const int rate = rates.at(i);
            const QString id = QStringLiteral("s0-0-%1").arg(i % 4);
            f->playback.setMaxStreamBitRate(rate);
            QCOMPARE(f->playback.maxStreamBitRate(), rate);
            server.http().clearRequests();
            Song song;
            song.id = id;
            f->playback.playSong(QVariant::fromValue(song));
            MockRequest request;
            QTRY_VERIFY_WITH_TIMEOUT(
                [&]() {
                    for (const MockRequest &candidate : server.http().requests()) {
                        if (candidate.path == QLatin1String("/rest/stream") && candidate.query.queryItemValue(QStringLiteral("id")) == id) {
                            request = candidate;
                            return true;
                        }
                    }
                    return false;
                }(),
                15'000);
            QCOMPARE(request.query.queryItemValue(QStringLiteral("id")), id);
            if (rate == 0) {
                QVERIFY(!request.query.hasQueryItem(QStringLiteral("maxBitRate")));
                QCOMPARE(request.query.queryItemValue(QStringLiteral("format")), QStringLiteral("raw"));
            } else {
                QCOMPARE(request.query.queryItemValue(QStringLiteral("maxBitRate")), QString::number(rate));
                QVERIFY(!request.query.hasQueryItem(QStringLiteral("format")));
            }
        }
    }

    /// The stream requests of a song, in order.
    static QList<MockRequest> streamRequests(FakeNavidrome &server, const QString &id)
    {
        QList<MockRequest> result;
        for (const MockRequest &request : server.http().requests()) {
            if (request.path == QLatin1String("/rest/stream") && request.query.queryItemValue(QStringLiteral("id")) == id) {
                result.append(request);
            }
        }
        return result;
    }

    /// Plays a song with the bit rate of the fake library (above every limit) under a limit, and waits until it plays.
    static void playLimited(Fixture &f, FakeNavidrome &server, int limit)
    {
        f.playback.setMaxStreamBitRate(limit);
        Song song;
        song.id = QStringLiteral("s0-0-0");
        song.bitRate = 900;
        song.durationMs = 30'000;
        f.playback.playSong(QVariant::fromValue(song));
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->positionMs() > 300, 15'000);
        QCOMPARE(streamRequests(server, song.id).size(), 1);
    }

    void aSeekWithoutALimitKeepsTheStream()
    {
        FakeNavidrome server(1, 1, 4);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);

        playLimited(*f, server, 0);
        f->playback.controller()->seek(10'000);
        QTRY_VERIFY_WITH_TIMEOUT(f->playback.controller()->positionMs() >= 9900, 15'000);
        const QList<MockRequest> requests = streamRequests(server, QStringLiteral("s0-0-0"));
        QCOMPARE(requests.size(), 1);
        QVERIFY(!requests.first().query.hasQueryItem(QStringLiteral("timeOffset")));
    }

    void aSeekUnderALimitStartsTheStreamAtTheOffset()
    {
        FakeNavidrome server(1, 1, 4);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);

        playLimited(*f, server, 192);
        f->playback.controller()->seek(10'400);
        QTRY_COMPARE_WITH_TIMEOUT(streamRequests(server, QStringLiteral("s0-0-0")).size(), 2, 15'000);
        const MockRequest request = streamRequests(server, QStringLiteral("s0-0-0")).last();
        QCOMPARE(request.query.queryItemValue(QStringLiteral("timeOffset")), QStringLiteral("10"));
        QCOMPARE(request.query.queryItemValue(QStringLiteral("maxBitRate")), QStringLiteral("192"));
        // The position is the offset plus the position in the new stream, which has 20 seconds left.
        QTRY_VERIFY_WITH_TIMEOUT(f->playback.controller()->positionMs() >= 10'000, 15'000);
        QVERIFY(f->playback.controller()->positionMs() < 12'000);
        QVERIFY(f->playback.controller()->isPlaying());

        // A second seek replaces the first stream.
        f->playback.controller()->seek(20'000);
        QTRY_COMPARE_WITH_TIMEOUT(streamRequests(server, QStringLiteral("s0-0-0")).size(), 3, 15'000);
        QCOMPARE(streamRequests(server, QStringLiteral("s0-0-0")).last().query.queryItemValue(QStringLiteral("timeOffset")), QStringLiteral("20"));
        QTRY_VERIFY_WITH_TIMEOUT(f->playback.controller()->positionMs() >= 20'000, 15'000);
        QVERIFY(f->playback.controller()->positionMs() < 22'000);
    }

    void aSeekInASongBelowTheLimitKeepsTheStream()
    {
        FakeNavidrome server(1, 1, 4);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);

        // The server sends this song as it is, so an offset would not apply.
        playLimited(*f, server, 192);
        Song song;
        song.id = QStringLiteral("s0-0-1");
        song.bitRate = 128;
        song.durationMs = 30'000;
        f->playback.playSong(QVariant::fromValue(song));
        QTRY_COMPARE_WITH_TIMEOUT(streamRequests(server, song.id).size(), 1, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(f->playback.controller()->positionMs() > 300, 15'000);
        f->playback.controller()->seek(10'000);
        QTRY_VERIFY_WITH_TIMEOUT(f->playback.controller()->positionMs() >= 9900, 15'000);
        QCOMPARE(streamRequests(server, song.id).size(), 1);
    }

    void aSeekWithoutTheServerCapabilityKeepsTheStream()
    {
        FakeNavidrome server(1, 1, 4);
        server.transcodeOffset = false;
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);

        playLimited(*f, server, 192);
        f->playback.controller()->seek(10'000);
        QTRY_VERIFY_WITH_TIMEOUT(f->playback.controller()->positionMs() >= 9900, 15'000);
        const QList<MockRequest> requests = streamRequests(server, QStringLiteral("s0-0-0"));
        QCOMPARE(requests.size(), 1);
        QVERIFY(!requests.first().query.hasQueryItem(QStringLiteral("timeOffset")));
    }

    void autoContinueUsesSimilarSongsWhenTheServerHasThem()
    {
        FakeNavidrome server(1, 1, 4);
        server.similarSongsAvailable = true;
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);

        f->playback.queue()->modes()->setAutoContinue(true);
        Song song;
        song.id = QStringLiteral("s0-0-0");
        song.artistId = QStringLiteral("ar0");
        f->playback.playSong(QVariant::fromValue(song));
        QTRY_VERIFY_WITH_TIMEOUT(f->playback.controller()->positionMs() > 300, 15'000);
        f->playback.controller()->seek(29'000);
        QTRY_COMPARE_WITH_TIMEOUT(f->playback.queue()->count(), 4, 15'000);
        QCOMPARE(server.hits(QStringLiteral("/rest/getRandomSongs")), 0);
    }

    void autoContinueIsOffByDefault()
    {
        FakeNavidrome server(1, 1, 4);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);

        Song song;
        song.id = QStringLiteral("s0-0-0");
        song.artistId = QStringLiteral("ar0");
        f->playback.playSong(QVariant::fromValue(song));
        QTRY_VERIFY_WITH_TIMEOUT(f->playback.controller()->positionMs() > 300, 15'000);
        f->playback.controller()->seek(29'000);
        QTRY_VERIFY_WITH_TIMEOUT(!f->playback.controller()->isPlaying(), 15'000);
        QCOMPARE(server.hits(QStringLiteral("/rest/getSimilarSongs2")), 0);
        QCOMPARE(f->playback.queue()->count(), 1);
    }

    static Song seedSong(const QString &id)
    {
        Song song;
        song.id = id;
        song.title = QStringLiteral("Seed ") + id;
        song.artistId = QStringLiteral("ar0");
        return song;
    }

    void playSimilarReplacesTheQueueWithTheSongFirstAndTheSimilarSongsAfter()
    {
        FakeNavidrome server(1, 1, 4);
        server.similarSongsAvailable = true;
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);
        // A queue that the action replaces.
        f->playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 2);
        QTRY_COMPARE_WITH_TIMEOUT(f->playback.queue()->count(), 4, 10'000);
        QSignalSpy messages(&f->playback, &Playback::message);

        f->playback.playSimilar(QStringLiteral("s0-0-1"), QVariant::fromValue(seedSong(QStringLiteral("s0-0-1"))));
        // The answer is the songs from the last one on. It holds the seed too, which the queue holds once and at the first place.
        QTRY_COMPARE_WITH_TIMEOUT(queueIds(*f->playback.queue()),
                                  (QStringList{QStringLiteral("s0-0-1"), QStringLiteral("s0-0-3"), QStringLiteral("s0-0-2"), QStringLiteral("s0-0-0")}),
                                  10'000);
        QCOMPARE(f->playback.queue()->currentSong().id, QStringLiteral("s0-0-1"));
        QTRY_VERIFY_WITH_TIMEOUT(f->playback.controller()->positionMs() > 300, 15'000);
        // The call has the id of the song and the count of the application.
        QCOMPARE(server.similarSongsCalls, (QStringList{QStringLiteral("s0-0-1 %1").arg(Playback::kSimilarSongs)}));
        QVERIFY(messages.isEmpty());
    }

    void playSimilarOfAnArtistPlaysTheAnswerWithNoSeed()
    {
        FakeNavidrome server(1, 1, 4);
        server.similarSongsAvailable = true;
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);

        f->playback.playSimilar(QStringLiteral("ar0"));
        QTRY_COMPARE_WITH_TIMEOUT(queueIds(*f->playback.queue()),
                                  (QStringList{QStringLiteral("s0-0-3"), QStringLiteral("s0-0-2"), QStringLiteral("s0-0-1"), QStringLiteral("s0-0-0")}),
                                  10'000);
        QCOMPARE(f->playback.queue()->currentSong().id, QStringLiteral("s0-0-3"));
        QCOMPARE(server.similarSongsCalls, (QStringList{QStringLiteral("ar0 %1").arg(Playback::kSimilarSongs)}));
    }

    void playSimilarWithNoSimilarSongsKeepsTheQueueAndSaysIt()
    {
        FakeNavidrome server(1, 1, 4);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);
        f->playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 1);
        QTRY_COMPARE_WITH_TIMEOUT(f->playback.queue()->count(), 4, 10'000);
        const QStringList before = queueIds(*f->playback.queue());
        QSignalSpy messages(&f->playback, &Playback::message);

        // The server has no similar songs (Navidrome without an outside source): the answer is an empty element.
        f->playback.playSimilar(QStringLiteral("s0-0-1"), QVariant::fromValue(seedSong(QStringLiteral("s0-0-1"))));
        QTRY_COMPARE_WITH_TIMEOUT(messages.size(), 1, 10'000);
        QCOMPARE(messages.first().first().toString(), QStringLiteral("No similar songs found."));
        QCOMPARE(queueIds(*f->playback.queue()), before);
        QCOMPARE(f->playback.queue()->currentSong().id, QStringLiteral("s0-0-1"));

        // The same for an artist.
        f->playback.playSimilar(QStringLiteral("ar0"));
        QTRY_COMPARE_WITH_TIMEOUT(messages.size(), 2, 10'000);
        QCOMPARE(queueIds(*f->playback.queue()), before);
    }

    void playSimilarInOfflineModeAsksNothingAndSaysIt()
    {
        FakeNavidrome server(1, 1, 4);
        server.similarSongsAvailable = true;
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);
        QVERIFY(f->session.offlineMode()->setManualOffline(true));
        QSignalSpy messages(&f->playback, &Playback::message);

        f->playback.playSimilar(QStringLiteral("s0-0-1"), QVariant::fromValue(seedSong(QStringLiteral("s0-0-1"))));
        QCOMPARE(messages.size(), 1);
        QCOMPARE(messages.first().first().toString(), QStringLiteral("Not available in offline mode"));
        QTest::qWait(300);
        QVERIFY(server.similarSongsCalls.isEmpty());
        QCOMPARE(f->playback.queue()->count(), 0);
    }

    void playSimilarWithAnErrorOfTheServerKeepsTheQueueAndSaysIt()
    {
        FakeNavidrome server(1, 1, 4);
        server.similarSongsAvailable = true;
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);
        QSignalSpy messages(&f->playback, &Playback::message);

        server.failingEndpoint = QStringLiteral("getSimilarSongs2");
        f->playback.playSimilar(QStringLiteral("s0-0-1"), QVariant::fromValue(seedSong(QStringLiteral("s0-0-1"))));
        QTRY_COMPARE_WITH_TIMEOUT(messages.size(), 1, 10'000);
        QVERIFY(messages.first().first().toString().startsWith(QLatin1String("Similar songs could not be loaded")));
        QCOMPARE(f->playback.queue()->count(), 0);
    }

    void aNewPlaySimilarReplacesTheOneThatStillWaits()
    {
        FakeNavidrome server(1, 1, 4);
        server.similarSongsAvailable = true;
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);
        server.latencyMs = 300;

        f->playback.playSimilar(QStringLiteral("s0-0-0"), QVariant::fromValue(seedSong(QStringLiteral("s0-0-0"))));
        f->playback.playSimilar(QStringLiteral("s0-0-2"), QVariant::fromValue(seedSong(QStringLiteral("s0-0-2"))));
        QTRY_COMPARE_WITH_TIMEOUT(f->playback.queue()->count(), 4, 10'000);
        QTest::qWait(600);
        // Both calls went to the server, and only the answer of the second one is in the queue.
        QCOMPARE(server.similarSongsCalls.size(), 2);
        QCOMPARE(f->playback.queue()->currentSong().id, QStringLiteral("s0-0-2"));
        QCOMPARE(queueIds(*f->playback.queue()).first(), QStringLiteral("s0-0-2"));
    }

    void playNextAndAddUseTheLists()
    {
        FakeNavidrome server(2, 2, 3);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);

        f->playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}});
        QTRY_COMPARE_WITH_TIMEOUT(f->playback.queue()->count(), 3, 10'000);
        f->playback.playNext({{QStringLiteral("albumId"), QStringLiteral("al1-1")}});
        QTRY_COMPARE_WITH_TIMEOUT(f->playback.queue()->count(), 6, 10'000);
        QCOMPARE(queueIds(*f->playback.queue()).mid(0, 5),
                 (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s1-1-0"), QStringLiteral("s1-1-1"), QStringLiteral("s1-1-2"), QStringLiteral("s0-0-1")}));
        f->playback.addToQueue({{QStringLiteral("playlistId"), QStringLiteral("p1")}});
        QTRY_COMPARE_WITH_TIMEOUT(f->playback.queue()->count(), 8, 10'000);
        // The playlist keeps its own order.
        QCOMPARE(queueIds(*f->playback.queue()).mid(6), (QStringList{QStringLiteral("s0-0-1"), QStringLiteral("s0-0-0")}));
        QCOMPARE(f->playback.queue()->currentSong().id, QStringLiteral("s0-0-0"));
    }

    void artistSongsPlayInTheOrderOfTheirAlbums()
    {
        FakeNavidrome server(2, 2, 2);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);

        f->playback.addToQueue({{QStringLiteral("artistId"), QStringLiteral("ar1")}, {QStringLiteral("sort"), QStringLiteral("album")}});
        QTRY_COMPARE_WITH_TIMEOUT(f->playback.queue()->count(), 4, 10'000);
        QCOMPARE(queueIds(*f->playback.queue()), (QStringList{QStringLiteral("s1-0-0"), QStringLiteral("s1-0-1"), QStringLiteral("s1-1-0"), QStringLiteral("s1-1-1")}));
    }

    void singleSongActions()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);
        Song song;
        song.id = QStringLiteral("s0-0-2");
        f->playback.addSongToQueue(QVariant::fromValue(song));
        song.id = QStringLiteral("s0-0-1");
        f->playback.playSongNext(QVariant::fromValue(song));
        QCOMPARE(queueIds(*f->playback.queue()), (QStringList{QStringLiteral("s0-0-2"), QStringLiteral("s0-0-1")}));
        // A value that is not a song does nothing.
        f->playback.addSongToQueue(QVariant(QStringLiteral("text")));
        QCOMPARE(f->playback.queue()->count(), 2);
    }

    void playSongReplacesTheQueueWithOneSong()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);

        f->playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}});
        QTRY_COMPARE(f->playback.queue()->count(), 3);
        Song song;
        song.id = QStringLiteral("s0-0-1");
        f->playback.playSong(QVariant::fromValue(song));
        QCOMPARE(queueIds(*f->playback.queue()), QStringList{QStringLiteral("s0-0-1")});
        QCOMPARE(f->playback.controller()->currentSongVariant().value<Song>().id, QStringLiteral("s0-0-1"));
        // A value that is not a song does nothing.
        f->playback.playSong(QVariant(QStringLiteral("text")));
        QCOMPARE(f->playback.queue()->count(), 1);
    }

    void aLongListGivesTheSongsFromTheRow()
    {
        FakeNavidrome server(1, 21, 100);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);

        f->playback.play({}, 2050);
        QTRY_COMPARE_WITH_TIMEOUT(f->playback.queue()->count(), 50, 20'000);
        QCOMPARE(f->playback.queue()->currentIndex(), 0);
    }

    void queueChangesGoToTheServer()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);
        // The read of the stored queue has to end first. The server has no stored queue, so there is no signal to wait for.
        QTRY_VERIFY_WITH_TIMEOUT(server.hits(QStringLiteral("/rest/getPlayQueueByIndex")) == 1, 10'000);
        QTest::qWait(100);

        f->playback.addToQueue({{QStringLiteral("albumId"), QStringLiteral("al0-0")}});
        QTRY_COMPARE_WITH_TIMEOUT(f->playback.queue()->count(), 3, 10'000);
        // The default delay of the write is two seconds.
        QTRY_COMPARE_WITH_TIMEOUT(server.playQueueSaves, 1, 10'000);
        QCOMPARE(server.playQueue.ids, queueIds(*f->playback.queue()));
        QCOMPARE(server.playQueue.changedBy, QStringLiteral("araeplay"));
    }

    void inAGroupTheListActionsGoThroughTheGroup()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);
        QTRY_VERIFY_WITH_TIMEOUT(server.hits(QStringLiteral("/rest/getPlayQueueByIndex")) == 1, 10'000);
        QTest::qWait(100);

        // The own queue waits aside while the device is in the group.
        f->playback.addSongToQueue(QVariant::fromValue(Song{.id = QStringLiteral("own")}));
        QTRY_COMPARE_WITH_TIMEOUT(server.playQueueSaves, 1, 10'000);
        GroupPlayback *group = f->playback.group();
        QVERIFY(group);
        QVERIFY(group->host(QStringLiteral("Room"), QStringLiteral("Room"), GroupMode::Equal));
        QVERIFY(f->publisher.active);
        QVERIFY(f->playback.queue()->count() == 0);

        // The group stores the songs. The player gets them from the group.
        f->playback.addToQueue({{QStringLiteral("albumId"), QStringLiteral("al0-0")}});
        QTRY_COMPARE_WITH_TIMEOUT(int(group->state().queue.size()), 3, 10'000);
        QCOMPARE(queueIds(*f->playback.queue()).size(), 3);
        QVERIFY(!queueIds(*f->playback.queue()).contains(QStringLiteral("own")));
        f->playback.addSongToQueue(QVariant::fromValue(Song{.id = QStringLiteral("s0-0-0"), .title = QStringLiteral("T")}));
        QCOMPARE(int(group->state().queue.size()), 4);

        // The song is the next song. The order of a list stays.
        f->playback.playNext({{QStringLiteral("albumId"), QStringLiteral("al0-0")}});
        QTRY_COMPARE_WITH_TIMEOUT(int(group->state().queue.size()), 7, 10'000);

        // A play replaces the queue of the group.
        f->playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 1);
        QTRY_COMPARE_WITH_TIMEOUT(int(group->state().queue.size()), 3, 10'000);
        QTRY_VERIFY_WITH_TIMEOUT(f->playback.controller()->isPlaying(), 15'000);
        QCOMPARE(f->playback.queue()->currentIndex(), 1);

        // The server never gets the queue of the group.
        QTest::qWait(2600);
        QCOMPARE(server.playQueueSaves, 1);
        QCOMPARE(server.playQueue.ids, QStringList{QStringLiteral("own")});

        // The own queue comes back, and the server stays as it is.
        group->leave();
        QCOMPARE(queueIds(*f->playback.queue()), QStringList{QStringLiteral("own")});
        QVERIFY(!f->publisher.active);
        QTest::qWait(2600);
        QCOMPARE(server.playQueueSaves, 1);
        QCOMPARE(server.playQueue.ids, QStringList{QStringLiteral("own")});

        // Outside of the group the queue is written again.
        f->playback.addSongToQueue(QVariant::fromValue(Song{.id = QStringLiteral("s0-0-1")}));
        QTRY_COMPARE_WITH_TIMEOUT(server.playQueueSaves, 2, 10'000);
    }

private:
    /// Two devices with their own data. The host puts the song in its queue. The member probes it with its own server.
    struct ProbeRun {
        int matched = -1;
        int checked = -1;
        bool joined = false;
    };
    void runProbe(ProbeRun &run, FakeNavidrome &hostServer, const QString &hostUrl, FakeNavidrome &memberServer, const QString &memberUrl, const Song &song,
                      const std::function<void()> &beforeJoin = {})
    {
        QTemporaryDir hostData;
        QTemporaryDir hostCache;
        QTemporaryDir memberData;
        QTemporaryDir memberCache;
        auto host = makeFixture(hostServer, true, hostUrl, hostData.path(), hostCache.path());
        auto member = makeFixture(memberServer, true, memberUrl, memberData.path(), memberCache.path());
        waitForLibrary(host->session);
        waitForLibrary(member->session);
        GroupPlayback *hostGroup = host->playback.group();
        if (!hostGroup->host(QStringLiteral("Room"), QStringLiteral("Room"), GroupMode::Equal)) {
            return;
        }
        host->playback.addSongToQueue(QVariant::fromValue(song));
        QTRY_COMPARE_WITH_TIMEOUT(int(hostGroup->state().queue.size()), 1, 10'000);
        if (beforeJoin) {
            beforeJoin();
        }
        GroupPlayback *memberGroup = member->playback.group();
        QSignalSpy finished(memberGroup, &GroupPlayback::serverProbeFinished);
        memberGroup->join(QStringLiteral("127.0.0.1"), hostGroup->port(), hostGroup->joinKey(), QStringLiteral("Sam"));
        QTRY_VERIFY_WITH_TIMEOUT(memberGroup->inGroup(), 15'000);
        run.joined = true;
        QTRY_COMPARE_WITH_TIMEOUT(finished.count(), 1, 15'000);
        run.matched = finished.first().at(0).toInt();
        run.checked = finished.first().at(1).toInt();
    }

    static QString localhostUrl(const FakeNavidrome &server)
    {
        return QStringLiteral("http://localhost:%1").arg(server.url().port());
    }

private Q_SLOTS:
    void membersWithAnotherSpellingOfTheServerJoinAndMatch()
    {
        // Both devices use the same server. The host writes the address with the IP address, the member with the name.
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        const Song song{.id = QStringLiteral("s0-0-1"), .title = QStringLiteral("Song 0000-0-01"), .artistName = QStringLiteral("Artist 0000")};
        ProbeRun run;
        runProbe(run, server, server.url().toString(), server, localhostUrl(server), song);
        QVERIFY(run.joined);
        // The probe has the song of the queue. The library of the host (3 songs) gives the other 2 songs, when its cache is read.
        QVERIFY(run.checked >= 1 && run.checked <= 3);
        QCOMPARE(run.matched, run.checked);
    }

    void theProbeIgnoresCaseAndSpacesInTitleAndArtist()
    {
        FakeNavidrome hostServer(0, 0, 0);
        FakeNavidrome memberServer(1, 1, 3);
        QVERIFY(hostServer.start());
        QVERIFY(memberServer.start());
        const Song song{.id = QStringLiteral("s0-0-1"), .title = QStringLiteral("  SONG 0000-0-01 "), .artistName = QStringLiteral("artist 0000")};
        ProbeRun run;
        runProbe(run, hostServer, hostServer.url().toString(), memberServer, memberServer.url().toString(), song);
        QVERIFY(run.joined);
        QCOMPARE(run.checked, 1);
        QCOMPARE(run.matched, 1);
    }

    void aDifferentTitleIsNoMatchButTheJoinWorks()
    {
        FakeNavidrome hostServer(0, 0, 0);
        FakeNavidrome memberServer(1, 1, 3);
        QVERIFY(hostServer.start());
        QVERIFY(memberServer.start());
        const Song song{.id = QStringLiteral("s0-0-1"), .title = QStringLiteral("Another title"), .artistName = QStringLiteral("Artist 0000")};
        ProbeRun run;
        runProbe(run, hostServer, hostServer.url().toString(), memberServer, memberServer.url().toString(), song);
        QVERIFY(run.joined);
        QCOMPARE(run.checked, 1);
        QCOMPARE(run.matched, 0);
        QVERIFY(GroupPlayback::suggestsOtherServer(run.matched, run.checked));
    }

    void aSongThatTheServerDoesNotHaveIsNoMatch()
    {
        FakeNavidrome hostServer(0, 0, 0);
        FakeNavidrome memberServer(1, 1, 3);
        QVERIFY(hostServer.start());
        QVERIFY(memberServer.start());
        const Song song{.id = QStringLiteral("missing"), .title = QStringLiteral("Title"), .artistName = QStringLiteral("Artist 0000")};
        ProbeRun run;
        runProbe(run, hostServer, hostServer.url().toString(), memberServer, memberServer.url().toString(), song);
        QVERIFY(run.joined);
        QCOMPARE(run.checked, 1);
        QCOMPARE(run.matched, 0);
    }

    void aNetworkErrorIsUnknownAndNotNoMatch()
    {
        FakeNavidrome hostServer(0, 0, 0);
        FakeNavidrome memberServer(1, 1, 3);
        QVERIFY(hostServer.start());
        QVERIFY(memberServer.start());
        const Song song{.id = QStringLiteral("s0-0-1"), .title = QStringLiteral("Song 0000-0-01"), .artistName = QStringLiteral("Artist 0000")};
        // The server of the member goes down after the member has read its library.
        ProbeRun run;
        runProbe(run, hostServer, hostServer.url().toString(), memberServer, memberServer.url().toString(), song,
                                      [&memberServer] { memberServer.offline = true; });
        QVERIFY(run.joined);
        QCOMPARE(run.checked, 0);
        QCOMPARE(run.matched, 0);
        QVERIFY(!GroupPlayback::suggestsOtherServer(run.matched, run.checked));
    }

    void shutdownWritesAtOnce()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);
        QTRY_VERIFY_WITH_TIMEOUT(server.hits(QStringLiteral("/rest/getPlayQueueByIndex")) == 1, 10'000);
        QTest::qWait(100);

        f->playback.addToQueue({{QStringLiteral("albumId"), QStringLiteral("al0-0")}});
        QTRY_COMPARE_WITH_TIMEOUT(f->playback.queue()->count(), 3, 10'000);
        f->playback.shutdown();
        QCOMPARE(server.playQueueSaves, 1);
        QCOMPARE(server.playQueue.ids.size(), 3);
    }

    void aSongThatCannotPlayGivesAMessage()
    {
        FakeNavidrome server(1, 1, 2);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        server.streamData.clear(); // The server answers with an error document.
        waitForLibrary(f->session);

        f->playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}});
        QTRY_VERIFY_WITH_TIMEOUT(!f->playback.errorMessage().isEmpty(), 15'000);
        QVERIFY(!f->playback.errorMessage().contains(QStringLiteral("t=")));
        f->playback.dismissError();
        QVERIFY(f->playback.errorMessage().isEmpty());
    }

    void forgettingTheServerClearsTheQueue()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);

        f->playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}});
        QTRY_COMPARE_WITH_TIMEOUT(f->playback.queue()->count(), 3, 10'000);
        f->session.forgetServer();
        QCOMPARE(f->playback.queue()->count(), 0);
        QVERIFY(!f->playback.controller()->isPlaying());
        // Without a server a play command does nothing.
        f->playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}});
        QTest::qWait(100);
        QCOMPARE(f->playback.queue()->count(), 0);
    }

    /// A song of a group: the song id and the texts, and nothing else.
    static Song bareSong(const QString &id)
    {
        Song song;
        song.id = id;
        song.title = QStringLiteral("Title");
        song.artistName = QStringLiteral("Artist");
        song.albumName = QStringLiteral("Album");
        song.durationMs = 123'000;
        song.coverArtId = id;
        return song;
    }

    /// A song without the artist id and the album id (a song of a group) gets them from the library cache. When the cache has no such song,
    /// the server is asked once for each song id.
    void theLinksOfASongWithoutIdsComeFromTheCacheAndOneLookupForEachSongIdOfTheServer()
    {
        FakeNavidrome server(1, 1, 5);
        server.removedSongs = {QStringLiteral("s0-0-4")};
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);
        server.removedSongs.clear(); // The song s0-0-4 is on the server, but not in the library cache.
        SongLinks *links = f->playback.currentLinks();
        QVERIFY(links);
        QSignalSpy changed(links, &SongLinks::changed);
        const auto lookups = [&server]() {
            return server.hits(QStringLiteral("/rest/getSong"));
        };
        server.clearHits();

        // The ids are empty until the answer comes. A song of the cache needs no request of the server.
        f->playback.queue()->replace({bareSong(QStringLiteral("s0-0-1")), bareSong(QStringLiteral("s0-0-1")), bareSong(QStringLiteral("s0-0-4")), bareSong(QStringLiteral("s9-9-9"))});
        QVERIFY(links->artistId().isEmpty());
        QVERIFY(links->albumId().isEmpty());
        QTRY_COMPARE(links->artistId(), QStringLiteral("ar0"));
        QCOMPARE(links->albumId(), QStringLiteral("al0-0"));
        QCOMPARE(changed.count(), 1);
        // The queue holds two songs that the cache lacks. Each gets one request.
        QTRY_COMPARE(lookups(), 2);

        // The same song id again, and a song that came from the server: no request.
        QVERIFY(f->playback.queue()->setCurrentIndex(1));
        QCOMPARE(links->artistId(), QStringLiteral("ar0"));
        QVERIFY(f->playback.queue()->setCurrentIndex(2));
        QTRY_COMPARE(links->albumId(), QStringLiteral("al0-0"));
        QVERIFY(f->playback.queue()->setCurrentIndex(0));
        QCOMPARE(links->artistId(), QStringLiteral("ar0"));
        QCOMPARE(lookups(), 2);

        // A song that nobody has keeps empty ids, and the server is asked once.
        QVERIFY(f->playback.queue()->setCurrentIndex(3));
        QTest::qWait(200);
        QVERIFY(links->artistId().isEmpty());
        QVERIFY(links->albumId().isEmpty());
        QVERIFY(f->playback.queue()->setCurrentIndex(0));
        QVERIFY(f->playback.queue()->setCurrentIndex(3));
        QTest::qWait(200);
        QCOMPARE(lookups(), 2);
        QVERIFY(links->artistId().isEmpty());
    }

    /// The interface can ask for the ids of any song id (a suggestion of a group). The answer comes once for each id, the revision follows
    /// each answer, and a song that nobody has keeps empty ids.
    void theLinksOfAnySongIdComeFromTheCacheAndOneLookupForEachId()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);
        SongLinks *links = f->playback.currentLinks();
        QVERIFY(links);
        QSignalSpy revisions(links, &SongLinks::revisionChanged);
        const int before = links->revision();
        server.clearHits();

        QVERIFY(links->artistIdOf(QStringLiteral("s0-0-2")).isEmpty());
        links->request(QStringLiteral("s0-0-2"));
        links->request(QStringLiteral("s0-0-2"));
        links->request(QStringLiteral("s9-9-9"));
        links->request(QString());
        QTRY_COMPARE(revisions.count(), 2);
        QCOMPARE(links->revision(), before + 2);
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

    /// The songs of a group get their data from the library cache of the device: the star, the ReplayGain values, the album, the artist,
    /// and the bit rate. The texts and the length stay as the group gave them.
    void aSongOfAGroupGetsItsDataFromTheLibraryCache()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);
        server.clearHits();

        f->playback.queue()->replace({bareSong(QStringLiteral("s0-0-0")), bareSong(QStringLiteral("s0-0-1"))});
        QTRY_VERIFY(!f->playback.queue()->songAt(1).albumId.isEmpty());
        QTRY_VERIFY(!f->playback.queue()->songAt(0).albumId.isEmpty());
        const Song starred = f->playback.queue()->songAt(0);
        const Song plain = f->playback.queue()->songAt(1);
        QVERIFY(starred.isStarred()); // The fake server starts with this song as a favorite.
        QVERIFY(!plain.isStarred());
        QCOMPARE(starred.albumId, QStringLiteral("al0-0"));
        QCOMPARE(starred.artistId, QStringLiteral("ar0"));
        QVERIFY(starred.bitRate > 0);
        const auto gain = FakeNavidrome::replayGainOf(0, 0);
        QVERIFY(gain);
        QCOMPARE(starred.replayGainTrackGain, gain->trackGain);
        QCOMPARE(starred.replayGainAlbumGain, gain->albumGain);
        QCOMPARE(starred.replayGainTrackPeak, gain->trackPeak);
        QCOMPARE(starred.replayGainAlbumPeak, gain->albumPeak);
        // The texts, the length, and the cover of the row are the ones of the group.
        QCOMPARE(starred.title, QStringLiteral("Title"));
        QCOMPARE(starred.artistName, QStringLiteral("Artist"));
        QCOMPARE(starred.albumName, QStringLiteral("Album"));
        QCOMPARE(starred.durationMs, 123'000);
        QCOMPARE(starred.coverArtId, QStringLiteral("s0-0-0"));
        // The cache has both songs, so the server was not asked.
        QCOMPARE(server.hits(QStringLiteral("/rest/getSong")), 0);
    }

    /// A song that the cache lacks comes from one call of getSong. A song that nobody has stays as the group gave it.
    void aSongOfAGroupThatTheCacheLacksComesFromTheServerAndAMissingSongStaysPlain()
    {
        FakeNavidrome server(1, 1, 5);
        server.removedSongs = {QStringLiteral("s0-0-4")};
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);
        server.removedSongs.clear(); // The song s0-0-4 is on the server, but not in the library cache.
        server.clearHits();

        f->playback.queue()->replace({bareSong(QStringLiteral("s0-0-4")), bareSong(QStringLiteral("s9-9-9"))});
        QTRY_COMPARE(f->playback.queue()->songAt(0).albumId, QStringLiteral("al0-0"));
        QTRY_COMPARE(server.hits(QStringLiteral("/rest/getSong")), 2);
        QTest::qWait(200);
        const Song missing = f->playback.queue()->songAt(1);
        QVERIFY(missing.albumId.isEmpty());
        QVERIFY(missing.artistId.isEmpty());
        QVERIFY(!missing.isStarred());
        QVERIFY(std::isnan(missing.replayGainTrackGain));
        QCOMPARE(missing.title, QStringLiteral("Title"));
        QCOMPARE(missing.durationMs, 123'000);
        // A song that nobody has is not asked for again.
        f->playback.queue()->replace({bareSong(QStringLiteral("s9-9-9")), bareSong(QStringLiteral("s9-9-9"))});
        QTest::qWait(300);
        QCOMPARE(server.hits(QStringLiteral("/rest/getSong")), 2);
    }

    /// The data of a song of a group follows the star that the user sets: the queue shows it at once, and a failed call puts it back.
    void theStarOfASongOfAGroupTogglesAndRollsBack()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);
        Search search(&f->session);
        Annotations annotations(&f->session, &f->playback, &search);

        f->playback.queue()->replace({bareSong(QStringLiteral("s0-0-1"))});
        QTRY_VERIFY(!f->playback.queue()->songAt(0).albumId.isEmpty());
        QVERIFY(!f->playback.queue()->songAt(0).isStarred());

        annotations.setStarred(QVariant::fromValue(f->playback.queue()->songAt(0)), true);
        QVERIFY(f->playback.queue()->songAt(0).isStarred());
        QTRY_VERIFY(server.starredIds.contains(QStringLiteral("s0-0-1")));

        // A failed call: the heart goes back, and the other data of the song stays.
        server.failingEndpoint = QStringLiteral("unstar");
        annotations.setStarred(QVariant::fromValue(f->playback.queue()->songAt(0)), false);
        QVERIFY(!f->playback.queue()->songAt(0).isStarred());
        QTRY_VERIFY(!annotations.errorMessage().isEmpty());
        QVERIFY(f->playback.queue()->songAt(0).isStarred());
        QCOMPARE(f->playback.queue()->songAt(0).albumId, QStringLiteral("al0-0"));
        QCOMPARE(f->playback.queue()->songAt(0).durationMs, 123'000);
    }

    /// A song that has its ids needs no request.
    void aSongWithIdsNeedsNoLookup()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);
        f->playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}});
        QTRY_COMPARE_WITH_TIMEOUT(f->playback.queue()->count(), 3, 10'000);
        server.clearHits();
        QCOMPARE(f->playback.currentLinks()->artistId(), QStringLiteral("ar0"));
        QCOMPARE(f->playback.currentLinks()->albumId(), QStringLiteral("al0-0"));
        QTest::qWait(200);
        QCOMPARE(server.hits(QStringLiteral("/rest/getSong")), 0);
    }

    void crossfadePropertyClampsAndSyncsEqualizerToSecondaryPlayer()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        auto f = makeFixture(server);

        QCOMPARE(f->playback.crossfadeSeconds(), 0);
        QSignalSpy spy(&f->playback, &Playback::crossfadeSecondsChanged);
        f->playback.setCrossfadeSeconds(5);
        QCOMPARE(f->playback.crossfadeSeconds(), 5);
        QCOMPARE(f->playback.controller()->crossfadeSeconds(), 5);
        QCOMPARE(spy.count(), 1);

        f->playback.setCrossfadeSeconds(99);
        QCOMPARE(f->playback.crossfadeSeconds(), Playback::maxCrossfadeSeconds());
        QCOMPARE(f->playback.controller()->crossfadeSeconds(), Playback::maxCrossfadeSeconds());
        QCOMPARE(spy.count(), 2);

        f->playback.equalizer()->setEnabled(true);
        f->playback.equalizer()->setGain(0, 4.5);
        QCOMPARE(f->playback.secondaryPlayer()->equalizer(), f->playback.equalizer()->settings());
    }
};

QTEST_MAIN(TestPlayback)
#include "tst_playback.moc"
