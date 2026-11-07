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

        bool start(int timeoutMs = 8000)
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
            client->detectCapabilities(service.get(), [this]() {
                detected = true;
            });
            service->setClient(client.get());
            return QTest::qWaitFor([this]() { return detected; }, 5'000);
        }

        /// Ask for the lyrics of a song and wait for the answer.
        std::optional<Lyrics> fetch(const QString &songId = kSong, const QString &artist = kArtist, const QString &title = kTitle)
        {
            std::optional<Lyrics> result;
            bool done = false;
            service->fetch({songId, artist, title, QStringLiteral("Album 0000-0"), 200'400}, service.get(), [&](std::optional<Lyrics> lyrics) {
                result = std::move(lyrics);
                done = true;
            });
            static_cast<void>(QTest::qWaitFor([&]() { return done; }, 15'000));
            return result;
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
        service.fetch({kSong, kArtist, kTitle, QString(), 0}, &service, [&](std::optional<Lyrics> lyrics) {
            result = std::move(lyrics);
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
        service.fetch({kSong, kArtist, kTitle, QString(), 0}, &service, [&](std::optional<Lyrics> lyrics) {
            result = std::move(lyrics);
            done = true;
        });
        QTRY_VERIFY_WITH_TIMEOUT(done, 10'000);
        QVERIFY(!result.has_value());
        QVERIFY(timer.elapsed() < 5'000);
        QCOMPARE(sockets.size(), 1);
        // A time-out is not cached: the next request asks again.
        done = false;
        service.fetch({kSong, kArtist, kTitle, QString(), 0}, &service, [&](std::optional<Lyrics>) {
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
        service.fetch({kSong, kArtist, kTitle, QString(), 0}, &service, [&](std::optional<Lyrics> lyrics) {
            QVERIFY(!lyrics.has_value());
            done = true;
        });
        QTRY_VERIFY(done);
        QCOMPARE(service.cache().size(), 0);
    }
};

QTEST_GUILESS_MAIN(TestLyricsService)
#include "tst_lyricsservice.moc"
