// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/api/httptransport.h"
#include "core/lyrics/lyricsservice.h"
#include "testing/fakenavidrome.h"

#include <QElapsedTimer>
#include <QNetworkAccessManager>
#include <QTcpServer>
#include <QTcpSocket>
#include <QTest>

using namespace Araeplay;
using namespace Araeplay::Testing;

namespace
{
const QString kSong = QStringLiteral("s0-0-0");
const QString kArtist = QStringLiteral("Artist 0000");
const QString kTitle = QStringLiteral("Song 0000-0-00");

MockResponse jsonBody(const QByteArray &body, int status = 200)
{
    MockResponse response;
    response.status = status;
    response.body = body;
    return response;
}
} // namespace

class TestLyricsService : public QObject
{
    Q_OBJECT

private:
    /// The test owns a fake Navidrome server, a fake LRCLIB server, and a service that uses both.
    struct Setup {
        Setup()
            : navidrome(1, 1, 2)
        {
        }

        bool start(int timeoutMs = 8000, bool waitForExtensions = true)
        {
            if (!navidrome.start() || !lrclibServer.start()) {
                return false;
            }
            lrclibServer.setHandler([this](const MockRequest &) {
                return lrclibAnswer;
            });
            LrclibClient::Options options;
            options.baseUrl = lrclibServer.url();
            options.allowPlainHttp = true;
            options.userAgent = QStringLiteral("araeplay/9.9");
            options.timeoutMs = timeoutMs;
            lrclib = std::make_unique<LrclibClient>(options);
            service = std::make_unique<LyricsService>(lrclib.get());
            client = std::make_unique<SubsonicClient>(ServerProfile{navidrome.url(), navidrome.user}, navidrome.password, &transport);
            if (waitForExtensions) {
                client->detectCapabilities(service.get(), [this]() {
                    detected = true;
                });
            }
            service->setClient(client.get());
            return !waitForExtensions || QTest::qWaitFor([this]() { return detected; }, 5'000);
        }

        /// Ask for the lyrics of a song and wait for the answer. A lookup that gets no answer in time gives the status Failed.
        LyricsResult fetchResult(const QString &songId = kSong, const QString &artist = kArtist, const QString &title = kTitle)
        {
            LyricsResult result = LyricsResult::failed();
            bool done = false;
            service->fetch({songId, artist, title, QStringLiteral("Album 0000-0"), 200'400}, service.get(), [&](LyricsResult answer) {
                result = std::move(answer);
                done = true;
            });
            static_cast<void>(QTest::qWaitFor([&]() { return done; }, 15'000));
            return result;
        }

        /// The lyrics of fetchResult(), or nothing for "not found" and for a failure.
        std::optional<Lyrics> fetch(const QString &songId = kSong, const QString &artist = kArtist, const QString &title = kTitle)
        {
            return fetchResult(songId, artist, title).value();
        }

        FakeNavidrome navidrome;
        MockHttpServer lrclibServer;
        MockResponse lrclibAnswer = jsonBody("{}", 404);
        QNetworkAccessManager manager;
        HttpTransport transport{&manager};
        std::unique_ptr<LrclibClient> lrclib;
        std::unique_ptr<LyricsService> service;
        std::unique_ptr<SubsonicClient> client;
        bool detected = false;
    };

    static FakeNavidrome::FakeLyrics synced(qint64 offset = 0)
    {
        FakeNavidrome::FakeLyrics lyrics;
        lyrics.synced = true;
        lyrics.offsetMs = offset;
        lyrics.lines = {{1'000, QStringLiteral("First")}, {4'000, QStringLiteral("Second")}, {6'000, QString()}};
        return lyrics;
    }

private Q_SLOTS:
    void serverSyncedLyrics()
    {
        Setup setup;
        setup.navidrome.lyrics.insert(kSong, synced());
        QVERIFY(setup.start());
        const auto lyrics = setup.fetch();
        QVERIFY(lyrics.has_value());
        QVERIFY(lyrics->synced);
        QCOMPARE(lyrics->source, Lyrics::Source::Server);
        const QList<LyricLine> expected{{1'000, QStringLiteral("First")}, {4'000, QStringLiteral("Second")}, {6'000, QString()}};
        QCOMPARE(lyrics->lines, expected);
        QCOMPARE(setup.navidrome.hits(QStringLiteral("/rest/getLyricsBySongId")), 1);
        QCOMPARE(setup.navidrome.hits(QStringLiteral("/rest/getLyrics")), 0);
    }

    void serverOffsetIsApplied()
    {
        Setup setup;
        setup.navidrome.lyrics.insert(kSong, synced(500));
        QVERIFY(setup.start());
        const auto lyrics = setup.fetch();
        QVERIFY(lyrics.has_value());
        // A positive offset makes the lines appear sooner.
        QCOMPARE(lyrics->lines.constFirst().startMs, 500);
        QCOMPARE(lyrics->lines.at(1).startMs, 3'500);
    }

    void serverUnsyncedLyrics()
    {
        Setup setup;
        FakeNavidrome::FakeLyrics plain;
        plain.lines = {{0, QStringLiteral("One")}, {0, QString()}, {0, QStringLiteral("Two")}};
        setup.navidrome.lyrics.insert(kSong, plain);
        QVERIFY(setup.start());
        const auto lyrics = setup.fetch();
        QVERIFY(lyrics.has_value());
        QVERIFY(!lyrics->synced);
        QCOMPARE(lyrics->lines.size(), 3);
        QCOMPARE(lyrics->lines.at(2).text, QStringLiteral("Two"));
    }

    void oldCallWhenTheServerHasNoSongLyrics()
    {
        Setup setup;
        setup.navidrome.songLyricsExtension = false;
        setup.navidrome.lyrics.insert(kSong, synced());
        QVERIFY(setup.start());
        QVERIFY(!setup.client->capabilities().songLyrics);
        const auto lyrics = setup.fetch();
        QVERIFY(lyrics.has_value());
        // The old call has no times: the text is plain.
        QVERIFY(!lyrics->synced);
        QCOMPARE(lyrics->lines.constFirst().text, QStringLiteral("First"));
        QCOMPARE(setup.navidrome.hits(QStringLiteral("/rest/getLyricsBySongId")), 0);
        QCOMPARE(setup.navidrome.hits(QStringLiteral("/rest/getLyrics")), 1);
    }

    void noLyricsAnywhereWithSettingOffMakesNoRequestToLrclib()
    {
        Setup setup;
        QVERIFY(setup.start());
        QVERIFY(!setup.fetch().has_value());
        QCOMPARE(setup.lrclibServer.requests().size(), 0);
    }

    void settingOnAsksLrclibWithTheRightQueryAndNoSecrets()
    {
        Setup setup;
        setup.lrclibAnswer = jsonBody(R"({"instrumental":false,"plainLyrics":"Plain one\nPlain two","syncedLyrics":"[00:01.50] Line A\n[00:03.00] Line B"})");
        QVERIFY(setup.start());
        setup.service->setLookupOnLrclib(true);
        const auto lyrics = setup.fetch();
        QVERIFY(lyrics.has_value());
        QVERIFY(lyrics->synced);
        QCOMPARE(lyrics->source, Lyrics::Source::Lrclib);
        QCOMPARE(lyrics->lines.constFirst().startMs, 1'500);

        const QList<MockRequest> requests = setup.lrclibServer.requests();
        QCOMPARE(requests.size(), 1);
        const MockRequest &request = requests.constFirst();
        QCOMPARE(request.method, QByteArray("GET"));
        QCOMPARE(request.path, QStringLiteral("/api/get"));
        QCOMPARE(request.query.queryItemValue(QStringLiteral("artist_name"), QUrl::FullyDecoded), kArtist);
        QCOMPARE(request.query.queryItemValue(QStringLiteral("track_name"), QUrl::FullyDecoded), kTitle);
        QCOMPARE(request.query.queryItemValue(QStringLiteral("album_name"), QUrl::FullyDecoded), QStringLiteral("Album 0000-0"));
        QCOMPARE(request.query.queryItemValue(QStringLiteral("duration")), QStringLiteral("200"));
        QCOMPARE(request.query.queryItems().size(), 4);
        QCOMPARE(request.headers.value("user-agent"), QByteArray("araeplay/9.9"));
        // No credential, token, cookie, or address of the Navidrome server.
        QVERIFY(!request.headers.contains("authorization"));
        QVERIFY(!request.headers.contains("cookie"));
        const QStringList forbidden{setup.navidrome.password, setup.navidrome.user, QString::number(setup.navidrome.url().port())};
        QString everything = request.path + QLatin1Char(' ') + request.query.toString();
        for (auto it = request.headers.cbegin(); it != request.headers.cend(); ++it) {
            if (it.key() != "host") {
                everything += QLatin1Char(' ') + QString::fromUtf8(it.value());
            }
        }
        for (const QString &secret : forbidden) {
            QVERIFY2(!everything.contains(secret), qPrintable(secret));
        }
        QVERIFY(!request.query.hasQueryItem(QStringLiteral("t")));
        QVERIFY(!request.query.hasQueryItem(QStringLiteral("s")));
    }

    void serverLyricsWinOverLrclib()
    {
        Setup setup;
        setup.navidrome.lyrics.insert(kSong, synced());
        setup.lrclibAnswer = jsonBody(R"({"plainLyrics":"x"})");
        QVERIFY(setup.start());
        setup.service->setLookupOnLrclib(true);
        QVERIFY(setup.fetch().has_value());
        QCOMPARE(setup.lrclibServer.requests().size(), 0);
    }

    void lrclibPlainLyricsWhenNoSyncedLyrics()
    {
        Setup setup;
        setup.lrclibAnswer = jsonBody(R"({"plainLyrics":"One\n\nTwo","syncedLyrics":null})");
        QVERIFY(setup.start());
        setup.service->setLookupOnLrclib(true);
        const auto lyrics = setup.fetch();
        QVERIFY(lyrics.has_value());
        QVERIFY(!lyrics->synced);
        QCOMPARE(lyrics->lines.size(), 3);
    }

    void lrclibInstrumentalIsNone()
    {
        Setup setup;
        setup.lrclibAnswer = jsonBody(R"({"instrumental":true,"plainLyrics":null,"syncedLyrics":null})");
        QVERIFY(setup.start());
        setup.service->setLookupOnLrclib(true);
        QVERIFY(!setup.fetch().has_value());
    }

    void lrclibNotFoundIsCachedAsNone()
    {
        Setup setup;
        QVERIFY(setup.start());
        setup.service->setLookupOnLrclib(true);
        QVERIFY(!setup.fetch().has_value());
        QVERIFY(!setup.fetch().has_value());
        QCOMPARE(setup.lrclibServer.requests().size(), 1);
        QCOMPARE(setup.navidrome.hits(QStringLiteral("/rest/getLyricsBySongId")), 1);
    }

    void lrclibServerErrorIsNotCached()
    {
        Setup setup;
        setup.lrclibAnswer = jsonBody("{}", 500);
        QVERIFY(setup.start());
        setup.service->setLookupOnLrclib(true);
        QVERIFY(!setup.fetch().has_value());
        QVERIFY(!setup.fetch().has_value());
        QCOMPARE(setup.lrclibServer.requests().size(), 2);
    }

    void lrclibRedirectIsRefused()
    {
        Setup setup;
        MockHttpServer target;
        QVERIFY(target.start());
        target.setHandler([](const MockRequest &) {
            return jsonBody(R"({"plainLyrics":"redirected"})");
        });
        // The target is plain http, as a downgrade would be.
        setup.lrclibAnswer = jsonBody(QByteArray(), 302);
        setup.lrclibAnswer.headers.append({"Location", target.url().toEncoded()});
        QVERIFY(setup.start());
        setup.service->setLookupOnLrclib(true);
        QVERIFY(!setup.fetch().has_value());
        QCOMPARE(setup.lrclibServer.requests().size(), 1);
        QCOMPARE(target.requests().size(), 0);
    }

    void lrclibAddressThatIsNotHttpsIsRefused()
    {
        Setup setup;
        QVERIFY(setup.start());
        // A client with the default options: the test address is plain http.
        LrclibClient::Options options;
        options.baseUrl = setup.lrclibServer.url();
        LrclibClient strict(options);
        LyricsService service(&strict);
        service.setClient(setup.client.get());
        service.setLookupOnLrclib(true);
        bool done = false;
        std::optional<Lyrics> result;
        service.fetch({kSong, kArtist, kTitle, QString(), 0}, &service, [&](LyricsResult answer) {
            result = answer.value();
            done = true;
        });
        QTRY_VERIFY(done);
        QVERIFY(!result.has_value());
        QCOMPARE(setup.lrclibServer.requests().size(), 0);
    }

    void lrclibTimeout()
    {
        Setup setup;
        QVERIFY(setup.start(300));
        // A server that accepts the connection and never answers.
        QTcpServer silent;
        QVERIFY(silent.listen(QHostAddress::LocalHost));
        QList<QTcpSocket *> sockets;
        connect(&silent, &QTcpServer::newConnection, this, [&]() {
            sockets.append(silent.nextPendingConnection());
        });
        LrclibClient::Options options;
        options.baseUrl = QUrl(QStringLiteral("http://127.0.0.1:%1").arg(silent.serverPort()));
        options.allowPlainHttp = true;
        options.timeoutMs = 300;
        LrclibClient slow(options);
        LyricsService service(&slow);
        service.setClient(setup.client.get());
        service.setLookupOnLrclib(true);
        QElapsedTimer timer;
        timer.start();
        bool done = false;
        std::optional<Lyrics> result;
        service.fetch({kSong, kArtist, kTitle, QString(), 0}, &service, [&](LyricsResult answer) {
            result = answer.value();
            done = true;
        });
        QTRY_VERIFY_WITH_TIMEOUT(done, 10'000);
        QVERIFY(!result.has_value());
        QVERIFY(timer.elapsed() < 5'000);
        QCOMPARE(sockets.size(), 1);
        // A time-out is not cached: the next request asks again.
        done = false;
        service.fetch({kSong, kArtist, kTitle, QString(), 0}, &service, [&](LyricsResult) {
            done = true;
        });
        QTRY_VERIFY_WITH_TIMEOUT(done, 10'000);
        QCOMPARE(sockets.size(), 2);
    }

    void defaultOptionsUseHttpsAndEightSeconds()
    {
        const LrclibClient::Options options;
        QCOMPARE(options.baseUrl, QUrl(QStringLiteral("https://lrclib.net")));
        QCOMPARE(options.timeoutMs, 8000);
        QVERIFY(!options.allowPlainHttp);
    }

    void cacheKeepsServerResultAndNoneForTheSession()
    {
        Setup setup;
        setup.navidrome.lyrics.insert(kSong, synced());
        QVERIFY(setup.start());
        QVERIFY(setup.fetch().has_value());
        QVERIFY(setup.fetch().has_value());
        QCOMPARE(setup.navidrome.hits(QStringLiteral("/rest/getLyricsBySongId")), 1);
        const QString other = QStringLiteral("s0-0-1");
        QVERIFY(!setup.fetch(other).has_value());
        QVERIFY(!setup.fetch(other).has_value());
        QCOMPARE(setup.navidrome.hits(QStringLiteral("/rest/getLyricsBySongId")), 2);
    }

    void changingTheSettingForgetsNoneEntries()
    {
        Setup setup;
        QVERIFY(setup.start());
        QVERIFY(!setup.fetch().has_value());
        setup.lrclibAnswer = jsonBody(R"({"plainLyrics":"Found"})");
        setup.service->setLookupOnLrclib(true);
        const auto lyrics = setup.fetch();
        QVERIFY(lyrics.has_value());
        QCOMPARE(setup.lrclibServer.requests().size(), 1);
    }

    void serverErrorIsNotCachedAndSkipsLrclib()
    {
        Setup setup;
        setup.navidrome.failingEndpoint = QStringLiteral("getLyricsBySongId");
        QVERIFY(setup.start());
        setup.service->setLookupOnLrclib(true);
        QVERIFY(!setup.fetch().has_value());
        QVERIFY(!setup.fetch().has_value());
        QCOMPARE(setup.lrclibServer.requests().size(), 0);
        QCOMPARE(setup.navidrome.hits(QStringLiteral("/rest/getLyricsBySongId")), 2);
    }

    void noClientGivesNoneWithoutCaching()
    {
        LrclibClient lrclib{LrclibClient::Options{}};
        LyricsService service(&lrclib);
        bool done = false;
        service.fetch({kSong, kArtist, kTitle, QString(), 0}, &service, [&](LyricsResult answer) {
            QCOMPARE(answer.status, LyricsResult::Status::Failed);
            done = true;
        });
        QTRY_VERIFY(done);
        QCOMPARE(service.cache().size(), 0);
    }

    void theResultTellsNotFoundFromAFailure()
    {
        Setup setup;
        setup.navidrome.lyrics.insert(kSong, synced());
        QVERIFY(setup.start());
        QCOMPARE(setup.fetchResult().status, LyricsResult::Status::Found);
        // A song without lyrics is an answer. The service keeps it.
        const QString other = QStringLiteral("s0-0-1");
        QCOMPARE(setup.fetchResult(other).status, LyricsResult::Status::NotFound);
        QCOMPARE(setup.service->cache().size(), 2);
        // A server that fails is a failure. The service keeps nothing.
        setup.service->cache().clear();
        setup.navidrome.offline = true;
        QCOMPARE(setup.fetchResult().status, LyricsResult::Status::Failed);
        QCOMPARE(setup.service->cache().size(), 0);
    }


    void firstLookupWaitsForTheExtensions()
    {
        Setup setup;
        setup.navidrome.lyrics.insert(kSong, synced());
        setup.navidrome.extensionsDelayMs = 300;
        // The extensions are not read when the first lookup starts.
        QVERIFY(setup.start(8000, false));
        QVERIFY(!setup.detected);
        const auto lyrics = setup.fetch();
        QVERIFY(lyrics.has_value());
        QVERIFY(lyrics->synced);
        QCOMPARE(setup.navidrome.hits(QStringLiteral("/rest/getLyrics")), 0);
        QCOMPARE(setup.navidrome.hits(QStringLiteral("/rest/getLyricsBySongId")), 1);
    }

    void settingTurnedOnDuringALookupDropsTheStaleNone()
    {
        Setup setup;
        setup.navidrome.lyricsDelayMs = 300;
        setup.lrclibAnswer = jsonBody(R"({"plainLyrics":"Found"})");
        QVERIFY(setup.start());
        LyricsResult result = LyricsResult::failed();
        bool done = false;
        setup.service->fetch({kSong, kArtist, kTitle, QString(), 200'400}, setup.service.get(), [&](LyricsResult answer) {
            result = std::move(answer);
            done = true;
        });
        QTest::qWait(100);
        setup.service->setLookupOnLrclib(true);
        QTRY_VERIFY_WITH_TIMEOUT(done, 10'000);
        // The server answer was made with the setting off. The caller gets the answer for the setting that is on now.
        QCOMPARE(result.status, LyricsResult::Status::Found);
        QCOMPARE(setup.lrclibServer.requests().size(), 1);
        std::optional<Lyrics> cached;
        QVERIFY(setup.service->cache().lookup(kSong, &cached));
        QVERIFY(cached.has_value());
    }

    void settingTurnedOffDuringALookupDropsTheLrclibResult()
    {
        Setup setup;
        setup.lrclibAnswer = jsonBody(R"({"plainLyrics":"Found"})");
        setup.lrclibAnswer.delayMs = 300;
        QVERIFY(setup.start());
        setup.service->setLookupOnLrclib(true);
        LyricsResult result = LyricsResult::failed();
        bool done = false;
        setup.service->fetch({kSong, kArtist, kTitle, QString(), 200'400}, setup.service.get(), [&](LyricsResult answer) {
            result = std::move(answer);
            done = true;
        });
        QTRY_VERIFY_WITH_TIMEOUT(setup.lrclibServer.requests().size() == 1, 5'000);
        setup.service->setLookupOnLrclib(false);
        QTRY_VERIFY_WITH_TIMEOUT(done, 10'000);
        QCOMPARE(result.status, LyricsResult::Status::NotFound);
        std::optional<Lyrics> cached;
        QVERIFY(setup.service->cache().lookup(kSong, &cached));
        QVERIFY(!cached.has_value());
    }

    void aFailedLookupIsNeverANegativeEntry()
    {
        Setup setup;
        setup.navidrome.failingEndpoint = QStringLiteral("getLyricsBySongId");
        QVERIFY(setup.start());
        QCOMPARE(setup.fetchResult().status, LyricsResult::Status::Failed);
        std::optional<Lyrics> cached;
        QVERIFY(!setup.service->cache().lookup(kSong, &cached));
        setup.navidrome.failingEndpoint.clear();
        QCOMPARE(setup.fetchResult().status, LyricsResult::Status::NotFound);
    }

    void theLocalSourceAnswersBeforeTheServer()
    {
        Setup setup;
        setup.navidrome.lyrics.insert(kSong, synced());
        QVERIFY(setup.start());
        QStringList asked;
        setup.service->setLocalSource([&](const QString &songId, QObject *context, std::function<void(std::optional<LyricsResult>)> answer) {
            asked.append(songId);
            QMetaObject::invokeMethod(
                context,
                [songId, answer = std::move(answer)]() {
                    Lyrics lyrics;
                    lyrics.lines = {{0, QStringLiteral("local")}};
                    if (songId == kSong) {
                        answer(LyricsResult::found(lyrics));
                    } else if (songId == QLatin1String("s0-0-1")) {
                        answer(LyricsResult::notFound());
                    } else {
                        answer(std::nullopt);
                    }
                },
                Qt::QueuedConnection);
        });
        // A record: no call of the server.
        const LyricsResult found = setup.fetchResult();
        QCOMPARE(found.status, LyricsResult::Status::Found);
        QCOMPARE(found.lyrics.lines.first().text, QStringLiteral("local"));
        QCOMPARE(setup.fetchResult(QStringLiteral("s0-0-1")).status, LyricsResult::Status::NotFound);
        QCOMPARE(setup.navidrome.hits(QStringLiteral("/rest/getLyricsBySongId")), 0);
        // No record: the server answers.
        setup.navidrome.lyrics.insert(QStringLiteral("s0-0-2"), synced());
        QCOMPARE(setup.fetchResult(QStringLiteral("s0-0-2")).status, LyricsResult::Status::Found);
        QCOMPARE(setup.navidrome.hits(QStringLiteral("/rest/getLyricsBySongId")), 1);
        // The cache answers a second request without the source.
        asked.clear();
        QCOMPARE(setup.fetchResult().status, LyricsResult::Status::Found);
        QVERIFY(asked.isEmpty());
        // A source that is removed asks nothing.
        setup.service->cache().clear();
        setup.service->setLocalSource({});
        QCOMPARE(setup.fetchResult().lyrics.lines.first().text, QStringLiteral("First"));
    }

    void theLocalSourceWorksWithoutAServer()
    {
        LrclibClient lrclib{LrclibClient::Options{}};
        LyricsService service(&lrclib);
        service.setLocalSource([](const QString &, QObject *context, std::function<void(std::optional<LyricsResult>)> answer) {
            QMetaObject::invokeMethod(
                context,
                [answer = std::move(answer)]() {
                    Lyrics lyrics;
                    lyrics.lines = {{0, QStringLiteral("offline")}};
                    answer(LyricsResult::found(lyrics));
                },
                Qt::QueuedConnection);
        });
        bool done = false;
        service.fetch({kSong, kArtist, kTitle, QString(), 0}, &service, [&](LyricsResult answer) {
            QVERIFY(answer.isFound());
            done = true;
        });
        QTRY_VERIFY(done);
    }

    void serverWordCuesAreParsedAndPreferred()
    {
        Setup setup;
        // First set: synced main without cues.
        FakeNavidrome::FakeLyrics plainSynced = synced();
        plainSynced.kind = QStringLiteral("main");
        setup.navidrome.lyrics.insert(kSong, plainSynced);

        // Second set: translation (must be ignored even with cues).
        FakeNavidrome::FakeLyrics translation;
        translation.synced = true;
        translation.kind = QStringLiteral("translation");
        translation.cueLines = {{1'000, 2'000, {{1'000, 2'000, QStringLiteral("Translated")}}}};

        // Third set: synced main with word cues (must win over plainSynced and translation).
        FakeNavidrome::FakeLyrics enhancedMain;
        enhancedMain.synced = true;
        enhancedMain.kind = QStringLiteral("main");
        enhancedMain.cueLines = {{1'000, 2'500, {{1'000, 1'700, QStringLiteral("Word ")}, {1'700, 0, QStringLiteral("cue")}}}};
        setup.navidrome.extraLyrics.insert(kSong, {translation, enhancedMain});

        QVERIFY(setup.start());
        const auto fetched = setup.fetch();
        QVERIFY(fetched.has_value());
        QVERIFY(fetched->synced);
        QVERIFY(fetched->hasWordTiming());
        QCOMPARE(fetched->lines.size(), 1);
        QCOMPARE(fetched->lines.constFirst().text, QStringLiteral("Word cue"));
        QCOMPARE(fetched->lines.constFirst().cues,
                 (QList<LyricCue>{
                     {1'000, 1'700, QStringLiteral("Word ")},
                     {1'700, 2'500, QStringLiteral("cue")},
                 }));
    }

    void chooseStructuredFallsBackFromMainToNonTranslationAndUnsynced()
    {
        Setup setup;
        // Translation plus synced pronunciation plus unsynced main: synced non-translation wins over unsynced.
        FakeNavidrome::FakeLyrics translation;
        translation.synced = true;
        translation.kind = QStringLiteral("translation");
        translation.lines = {{1'000, QStringLiteral("Translation")}};

        FakeNavidrome::FakeLyrics unsyncedMain;
        unsyncedMain.synced = false;
        unsyncedMain.kind = QStringLiteral("main");
        unsyncedMain.lines = {{0, QStringLiteral("Unsynced main")}};

        FakeNavidrome::FakeLyrics syncedPronunciation;
        syncedPronunciation.synced = true;
        syncedPronunciation.kind = QStringLiteral("pronunciation");
        syncedPronunciation.lines = {{1'000, QStringLiteral("Pronunciation")}};

        setup.navidrome.lyrics.insert(kSong, translation);
        setup.navidrome.extraLyrics.insert(kSong, {unsyncedMain, syncedPronunciation});

        // Song 2: only translation -> NotFound.
        const QString onlyTranslationSong = QStringLiteral("s0-0-1");
        setup.navidrome.lyrics.insert(onlyTranslationSong, translation);

        QVERIFY(setup.start());
        const auto fetched = setup.fetch();
        QVERIFY(fetched.has_value());
        QVERIFY(fetched->synced);
        QCOMPARE(fetched->lines.constFirst().text, QStringLiteral("Pronunciation"));

        QCOMPARE(setup.fetchResult(onlyTranslationSong).status, LyricsResult::Status::NotFound);
    }
};

QTEST_GUILESS_MAIN(TestLyricsService)
#include "tst_lyricsservice.moc"
