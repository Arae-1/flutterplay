// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/api/httptransport.h"
#include "core/api/subsonicauth.h"
#include "core/api/subsonicclient.h"
#include "testing/capture.h"
#include "testing/mockhttpserver.h"

#include <QNetworkAccessManager>
#include <QRegularExpression>
#include <QStringList>
#include <QTest>

using namespace Araeplay;
using namespace Araeplay::Testing;

namespace
{
const QString kUser = QStringLiteral("ann");
const QString kPassword = QStringLiteral("correct horse");

MockResponse json(const QByteArray &body)
{
    MockResponse response;
    response.body = body;
    return response;
}

QByteArray okBody(const QByteArray &inner = {})
{
    return R"({"subsonic-response":{"status":"ok","version":"1.16.1",)" + (inner.isEmpty() ? QByteArray(R"("type":"mock")") : inner) + "}}";
}

QByteArray failedBody(int code, const QByteArray &message)
{
    return R"({"subsonic-response":{"status":"failed","version":"1.16.1","error":{"code":)" + QByteArray::number(code) + R"(,"message":")" + message
        + R"("}}})";
}

// Check the token authentication like a server does.
bool authenticated(const MockRequest &request)
{
    const QString salt = request.query.queryItemValue(QStringLiteral("s"));
    return request.query.queryItemValue(QStringLiteral("u")) == kUser && !salt.isEmpty()
        && request.query.queryItemValue(QStringLiteral("t")) == SubsonicAuth::makeToken(kPassword, salt);
}

QStringList g_logLines;
QtMessageHandler g_previousHandler = nullptr;

void collectLog(QtMsgType type, const QMessageLogContext &context, const QString &message)
{
    g_logLines.append(message);
    if (g_previousHandler) {
        g_previousHandler(type, context, message);
    }
}
} // namespace

class TestSubsonicClient : public QObject
{
    Q_OBJECT

private:
    QNetworkAccessManager m_manager;
    HttpTransport m_transport{&m_manager};

    ServerProfile profileFor(const QUrl &url) const
    {
        return ServerProfile{url, kUser};
    }

private Q_SLOTS:
    void requestUrlCarriesTokenAuthentication()
    {
        SubsonicClient client(profileFor(QUrl(QStringLiteral("http://host:4533"))), kPassword, &m_transport);
        const QUrl url = client.requestUrl(QStringLiteral("ping"));
        QCOMPARE(url.path(), QStringLiteral("/rest/ping"));

        const QUrlQuery query(url);
        QCOMPARE(query.queryItemValue(QStringLiteral("u")), kUser);
        QCOMPARE(query.queryItemValue(QStringLiteral("v")), QStringLiteral("1.16.1"));
        QCOMPARE(query.queryItemValue(QStringLiteral("c")), QStringLiteral("araeplay"));
        QCOMPARE(query.queryItemValue(QStringLiteral("f")), QStringLiteral("json"));
        const QString salt = query.queryItemValue(QStringLiteral("s"));
        QCOMPARE(query.queryItemValue(QStringLiteral("t")), SubsonicAuth::makeToken(kPassword, salt));
        QVERIFY(!url.toString().contains(kPassword));
        QVERIFY(!query.hasQueryItem(QStringLiteral("p")));
    }

    void everyRequestUsesANewSalt()
    {
        SubsonicClient client(profileFor(QUrl(QStringLiteral("http://host"))), kPassword, &m_transport);
        QVERIFY(QUrlQuery(client.requestUrl(QStringLiteral("ping"))).queryItemValue(QStringLiteral("s"))
                != QUrlQuery(client.requestUrl(QStringLiteral("ping"))).queryItemValue(QStringLiteral("s")));
    }

    void basePathOfTheServerIsKept()
    {
        SubsonicClient client(profileFor(QUrl(QStringLiteral("https://host/navidrome/"))), kPassword, &m_transport);
        QCOMPARE(client.requestUrl(QStringLiteral("ping")).path(), QStringLiteral("/navidrome/rest/ping"));
        QCOMPARE(client.coverArtUrl(QStringLiteral("al-1"), 256).path(), QStringLiteral("/navidrome/rest/getCoverArt"));
    }

    void coverArtUrlHasIdAndSize()
    {
        SubsonicClient client(profileFor(QUrl(QStringLiteral("http://host"))), kPassword, &m_transport);
        const QUrlQuery query(client.coverArtUrl(QStringLiteral("al-1"), 256));
        QCOMPARE(query.queryItemValue(QStringLiteral("id")), QStringLiteral("al-1"));
        QCOMPARE(query.queryItemValue(QStringLiteral("size")), QStringLiteral("256"));
        QVERIFY(!QUrlQuery(client.coverArtUrl(QStringLiteral("al-1"))).hasQueryItem(QStringLiteral("size")));
    }

    void pingOverPlainHttp()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &request) {
            return authenticated(request) ? json(okBody(R"("type":"navidrome","serverVersion":"0.64.2","openSubsonic":true)")) : json(failedBody(40, "Wrong"));
        });

        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);
        Capture<ServerInfo> capture;
        client.ping(this, capture.callback());
        QTRY_VERIFY(capture.done());
        QVERIFY(capture.result().ok());
        QCOMPARE(capture.result().value().serverType, QStringLiteral("navidrome"));
        QVERIFY(capture.result().value().openSubsonic);
        QCOMPARE(server.requests().size(), 1);
        QCOMPARE(server.requests().first().path, QStringLiteral("/rest/ping"));
    }

    void wrongPasswordIsAnAuthError()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &request) {
            return authenticated(request) ? json(okBody()) : json(failedBody(40, "Wrong username or password"));
        });

        SubsonicClient client(profileFor(server.url()), QStringLiteral("wrong"), &m_transport);
        Capture<ServerInfo> capture;
        client.ping(this, capture.callback());
        QTRY_VERIFY(capture.done());
        QVERIFY(!capture.result().ok());
        QCOMPARE(int(capture.result().error().kind), int(ApiError::Kind::Auth));
        QCOMPARE(capture.result().error().code, 40);
        QCOMPARE(capture.result().error().detail, QStringLiteral("Wrong username or password"));
    }

    void httpStatusErrors_data()
    {
        QTest::addColumn<int>("status");
        QTest::addColumn<int>("kind");
        QTest::newRow("unauthorized") << 401 << int(ApiError::Kind::Auth);
        QTest::newRow("forbidden") << 403 << int(ApiError::Kind::Auth);
        QTest::newRow("not found") << 404 << int(ApiError::Kind::Http);
        QTest::newRow("server error") << 500 << int(ApiError::Kind::Http);
    }

    void httpStatusErrors()
    {
        QFETCH(int, status);
        QFETCH(int, kind);
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([status](const MockRequest &) {
            MockResponse response;
            response.status = status;
            return response;
        });

        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);
        Capture<ServerInfo> capture;
        client.ping(this, capture.callback());
        QTRY_VERIFY(capture.done());
        QVERIFY(!capture.result().ok());
        QCOMPARE(int(capture.result().error().kind), kind);
        QCOMPARE(capture.result().error().code, status);
    }

    void errorsAndLogsHoldNoSecrets_data()
    {
        QTest::addColumn<int>("status");
        QTest::newRow("unauthorized") << 401;
        QTest::newRow("not found") << 404;
        QTest::newRow("server error") << 500;
        QTest::newRow("refused connection") << 0;
    }

    void errorsAndLogsHoldNoSecrets()
    {
        QFETCH(int, status);
        g_logLines.clear();
        g_previousHandler = qInstallMessageHandler(collectLog);
        QUrl url;
        QStringList secrets;
        {
            MockHttpServer server;
            QVERIFY(server.start());
            server.setHandler([status](const MockRequest &) {
                MockResponse response;
                response.status = status == 0 ? 200 : status;
                return response;
            });
            url = server.url();
            SubsonicClient client(profileFor(url), kPassword, &m_transport);
            if (status == 0) {
                server.stop();
            }
            Capture<ServerInfo> capture;
            client.ping(this, capture.callback());
            QTRY_VERIFY(capture.done());
            QVERIFY(!capture.result().ok());
            const ApiError error = capture.result().error();
            QVERIFY(!error.detail.isEmpty());
            if (status != 0) {
                const MockRequest request = server.requests().constFirst();
                secrets = {request.query.queryItemValue(QStringLiteral("t")), request.query.queryItemValue(QStringLiteral("s"))};
            } else {
                const QUrlQuery query(client.requestUrl(QStringLiteral("ping")));
                secrets = {query.queryItemValue(QStringLiteral("t")), query.queryItemValue(QStringLiteral("s"))};
            }
            qInstallMessageHandler(g_previousHandler);
            for (const QString &secret : secrets) {
                QVERIFY(!secret.isEmpty());
                QVERIFY2(!error.detail.contains(secret), qPrintable(error.detail));
            }
            QVERIFY2(!error.detail.contains(kPassword), qPrintable(error.detail));
        }
        for (const QString &line : std::as_const(g_logLines)) {
            QVERIFY2(!line.contains(kPassword), qPrintable(line));
            QVERIFY2(!line.contains(QRegularExpression(QStringLiteral("[?&]t=[0-9a-f]{32}"))), qPrintable(line));
        }
    }

    void answerThatIsNotJsonIsAParseError()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &) {
            return json("<html>login page</html>");
        });

        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);
        Capture<ServerInfo> capture;
        client.ping(this, capture.callback());
        QTRY_VERIFY(capture.done());
        QCOMPARE(int(capture.result().error().kind), int(ApiError::Kind::Parse));
    }

    void refusedConnectionIsANetworkError()
    {
        QUrl url;
        {
            MockHttpServer server;
            QVERIFY(server.start());
            url = server.url(); // The server stops when it goes out of scope. The port is then closed.
        }
        SubsonicClient client(profileFor(url), kPassword, &m_transport);
        Capture<ServerInfo> capture;
        client.ping(this, capture.callback());
        QTRY_VERIFY(capture.done());
        QCOMPARE(int(capture.result().error().kind), int(ApiError::Kind::Network));
    }

    void untrustedCertificateIsATlsError()
    {
        if (!QSslSocket::supportsSsl()) {
            QSKIP("This build of Qt has no TLS support.");
        }
        MockHttpServer server(true);
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &) {
            return json(okBody());
        });

        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);
        Capture<ServerInfo> capture;
        client.ping(this, capture.callback());
        QTRY_VERIFY_WITH_TIMEOUT(capture.done(), 10'000);
        QVERIFY(!capture.result().ok());
        QCOMPARE(int(capture.result().error().kind), int(ApiError::Kind::Certificate));
        // The detail is the reason of the first certificate error, not the text of the failed handshake.
        const QString detail = capture.result().error().detail;
        QVERIFY2(detail.contains(QLatin1String("self-signed")) || detail.contains(QLatin1String("not trusted"), Qt::CaseInsensitive)
                     || detail.contains(QLatin1String("untrusted"), Qt::CaseInsensitive),
                 qPrintable(detail));
        QVERIFY2(server.requests().isEmpty(), "No request may reach the server when the certificate is not trusted.");
    }

    void httpsToAPlainServerIsNotTls()
    {
        if (!QSslSocket::supportsSsl()) {
            QSKIP("This build of Qt has no TLS support.");
        }
        MockHttpServer server;
        QVERIFY(server.start());
        QUrl url = server.url();
        url.setScheme(QStringLiteral("https"));

        SubsonicClient client(profileFor(url), kPassword, &m_transport);
        Capture<ServerInfo> capture;
        client.ping(this, capture.callback());
        QTRY_VERIFY_WITH_TIMEOUT(capture.done(), 10'000);
        QVERIFY(!capture.result().ok());
        QCOMPARE(int(capture.result().error().kind), int(ApiError::Kind::NotTls));
        QVERIFY2(server.requests().isEmpty(), "No request may reach the server without a handshake.");
    }

    void aPlainRequestOnATlsPortIsDetected()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &) {
            MockResponse response;
            response.status = 400;
            response.contentType = "text/plain";
            response.body = "Client sent an HTTP request to an HTTPS server.\n";
            return response;
        });

        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);
        Capture<ServerInfo> capture;
        client.ping(this, capture.callback());
        QTRY_VERIFY(capture.done());
        QCOMPARE(int(capture.result().error().kind), int(ApiError::Kind::NeedsTls));
    }

    void anOrdinaryBadRequestIsAnHttpError()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &) {
            MockResponse response;
            response.status = 400;
            response.body = "Missing parameter";
            return response;
        });

        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);
        Capture<ServerInfo> capture;
        client.ping(this, capture.callback());
        QTRY_VERIFY(capture.done());
        QCOMPARE(int(capture.result().error().kind), int(ApiError::Kind::Http));
    }

    void albumListSendsTypeSizeAndOffset()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &request) {
            const int offset = request.query.queryItemValue(QStringLiteral("offset")).toInt();
            const QByteArray albums = offset == 0 ? R"({"id":"a1","name":"One"},{"id":"a2","name":"Two"})" : R"({"id":"a3","name":"Three"})";
            return json(okBody(R"("albumList2":{"album":[)" + albums + "]}"));
        });

        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);
        Capture<QList<Album>> first;
        client.getAlbumList(QStringLiteral("alphabeticalByName"), 2, 0, this, first.callback());
        QTRY_VERIFY(first.done());
        QCOMPARE(first.result().value().size(), 2);

        Capture<QList<Album>> second;
        client.getAlbumList(QStringLiteral("alphabeticalByName"), 2, 2, this, second.callback());
        QTRY_VERIFY(second.done());
        QCOMPARE(second.result().value().size(), 1);
        QCOMPARE(second.result().value().first().id, QStringLiteral("a3"));

        const MockRequest request = server.requests().last();
        QCOMPARE(request.path, QStringLiteral("/rest/getAlbumList2"));
        QCOMPARE(request.query.queryItemValue(QStringLiteral("type")), QStringLiteral("alphabeticalByName"));
        QCOMPARE(request.query.queryItemValue(QStringLiteral("size")), QStringLiteral("2"));
        QCOMPARE(request.query.queryItemValue(QStringLiteral("offset")), QStringLiteral("2"));
    }

    void albumAndPlaylistRequestsCarryTheId()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &request) {
            if (request.path.endsWith(QLatin1String("getAlbum"))) {
                return json(okBody(R"("album":{"id":"a1","name":"One","song":[{"id":"s1"}]})"));
            }
            return json(okBody(R"("playlist":{"id":"p1","name":"Mix","entry":[{"id":"s1"},{"id":"s2"}]})"));
        });

        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);
        Capture<AlbumDetail> album;
        client.getAlbum(QStringLiteral("a1"), this, album.callback());
        Capture<PlaylistDetail> playlist;
        client.getPlaylist(QStringLiteral("p1"), this, playlist.callback());
        QTRY_VERIFY(album.done() && playlist.done());
        QCOMPARE(album.result().value().songs.size(), 1);
        QCOMPARE(playlist.result().value().songs.size(), 2);
        for (const MockRequest &request : server.requests()) {
            QVERIFY(request.query.hasQueryItem(QStringLiteral("id")));
        }
    }

    void playlistMutationCallsSendTheirArguments()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &request) {
            if (request.path.endsWith(QLatin1String("createPlaylist"))) {
                return json(okBody(R"("playlist":{"id":"p9","name":"Road","entry":[{"id":"s1"},{"id":"s2"}]})"));
            }
            return json(okBody());
        });

        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);

        Capture<PlaylistDetail> created;
        client.createPlaylist(QStringLiteral("Road"), {QStringLiteral("s1"), QStringLiteral("s2")}, this, created.callback());
        QTRY_VERIFY(created.done());
        QVERIFY(created.result().ok());
        QCOMPARE(created.result().value().playlist.id, QStringLiteral("p9"));
        QCOMPARE(created.result().value().songs.size(), 2);
        const MockRequest createReq = server.requests().last();
        QCOMPARE(createReq.path, QStringLiteral("/rest/createPlaylist"));
        QCOMPARE(createReq.query.queryItemValue(QStringLiteral("name")), QStringLiteral("Road"));
        QCOMPARE(createReq.query.allQueryItemValues(QStringLiteral("songId")), (QStringList{QStringLiteral("s1"), QStringLiteral("s2")}));

        Capture<PlaylistDetail> replaced;
        client.replacePlaylistSongs(QStringLiteral("p9"), {QStringLiteral("s2")}, this, replaced.callback());
        QTRY_VERIFY(replaced.done());
        QVERIFY(replaced.result().ok());
        const MockRequest replaceReq = server.requests().last();
        QCOMPARE(replaceReq.path, QStringLiteral("/rest/createPlaylist"));
        QCOMPARE(replaceReq.query.queryItemValue(QStringLiteral("playlistId")), QStringLiteral("p9"));
        QCOMPARE(replaceReq.query.allQueryItemValues(QStringLiteral("songId")), QStringList{QStringLiteral("s2")});

        Capture<Nothing> updated;
        client.updatePlaylist(QStringLiteral("p9"),
                              QStringLiteral("Renamed"),
                              true,
                              {QStringLiteral("s3"), QStringLiteral("s4")},
                              {0, 2},
                              this,
                              updated.callback());
        QTRY_VERIFY(updated.done());
        QVERIFY(updated.result().ok());
        const MockRequest updateReq = server.requests().last();
        QCOMPARE(updateReq.path, QStringLiteral("/rest/updatePlaylist"));
        QCOMPARE(updateReq.query.queryItemValue(QStringLiteral("playlistId")), QStringLiteral("p9"));
        QCOMPARE(updateReq.query.queryItemValue(QStringLiteral("name")), QStringLiteral("Renamed"));
        QCOMPARE(updateReq.query.queryItemValue(QStringLiteral("public")), QStringLiteral("true"));
        QCOMPARE(updateReq.query.allQueryItemValues(QStringLiteral("songIdToAdd")), (QStringList{QStringLiteral("s3"), QStringLiteral("s4")}));
        QCOMPARE(updateReq.query.allQueryItemValues(QStringLiteral("songIndexToRemove")), (QStringList{QStringLiteral("0"), QStringLiteral("2")}));

        Capture<Nothing> updatedPartial;
        client.updatePlaylist(QStringLiteral("p9"), std::nullopt, std::nullopt, {}, {}, this, updatedPartial.callback());
        QTRY_VERIFY(updatedPartial.done());
        QVERIFY(updatedPartial.result().ok());
        const MockRequest partialReq = server.requests().last();
        QVERIFY(!partialReq.query.hasQueryItem(QStringLiteral("name")));
        QVERIFY(!partialReq.query.hasQueryItem(QStringLiteral("public")));

        Capture<Nothing> deleted;
        client.deletePlaylist(QStringLiteral("p9"), this, deleted.callback());
        QTRY_VERIFY(deleted.done());
        QVERIFY(deleted.result().ok());
        const MockRequest deleteReq = server.requests().last();
        QCOMPARE(deleteReq.path, QStringLiteral("/rest/deletePlaylist"));
        QCOMPARE(deleteReq.query.queryItemValue(QStringLiteral("id")), QStringLiteral("p9"));
    }

    void simpleListsParse()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &request) {
            const QString endpoint = request.path.section(QLatin1Char('/'), -1);
            if (endpoint == QLatin1String("getArtists")) {
                return json(okBody(R"("artists":{"index":[{"name":"A","artist":[{"id":"ar1","name":"Aha"}]}]})"));
            }
            if (endpoint == QLatin1String("getGenres")) {
                return json(okBody(R"("genres":{"genre":[{"value":"Pop","songCount":1,"albumCount":1}]})"));
            }
            if (endpoint == QLatin1String("getPlaylists")) {
                return json(okBody(R"("playlists":{"playlist":[{"id":"p1","name":"Mix"}]})"));
            }
            if (endpoint == QLatin1String("getStarred2")) {
                return json(okBody(R"("starred2":{"song":[{"id":"s1"}]})"));
            }
            return json(okBody(R"("scanStatus":{"scanning":false,"count":3,"lastScan":"2026-11-01T00:00:00Z"})"));
        });

        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);
        Capture<QList<Artist>> artists;
        Capture<QList<Genre>> genres;
        Capture<QList<Playlist>> playlists;
        Capture<StarredItems> starred;
        Capture<ScanStatus> scan;
        client.getArtists(this, artists.callback());
        client.getGenres(this, genres.callback());
        client.getPlaylists(this, playlists.callback());
        client.getStarred(this, starred.callback());
        client.getScanStatus(this, scan.callback());
        QTRY_VERIFY(artists.done() && genres.done() && playlists.done() && starred.done() && scan.done());
        QCOMPARE(artists.result().value().first().name, QStringLiteral("Aha"));
        QCOMPARE(genres.result().value().first().name, QStringLiteral("Pop"));
        QCOMPARE(playlists.result().value().first().id, QStringLiteral("p1"));
        QCOMPARE(starred.result().value().songs.size(), 1);
        QCOMPARE(scan.result().value().lastScan, QStringLiteral("2026-11-01T00:00:00Z"));
    }

    void similarAndRandomSongsSendTheirArguments()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        QStringList requests;
        server.setHandler([&requests](const MockRequest &request) {
            requests.append(request.path.section(QLatin1Char('/'), -1) + QLatin1Char('?') + request.query.toString(QUrl::FullyDecoded));
            if (request.path.endsWith(QLatin1String("getSimilarSongs2"))) {
                return json(okBody(R"("similarSongs2":{})"));
            }
            return json(okBody(R"("randomSongs":{"song":[{"id":"s1"},{"id":"s2"}]})"));
        });
        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);
        Capture<QList<Song>> similar;
        Capture<QList<Song>> random;
        client.getSimilarSongs(QStringLiteral("ar7"), 30, this, similar.callback());
        client.getRandomSongs(100000, this, random.callback());
        QTRY_VERIFY(similar.done() && random.done());
        QVERIFY(similar.result().value().isEmpty());
        QCOMPARE(random.result().value().size(), 2);
        QVERIFY(requests.at(0).startsWith(QStringLiteral("getSimilarSongs2?")));
        QVERIFY(requests.at(0).contains(QStringLiteral("id=ar7")));
        QVERIFY(requests.at(0).contains(QStringLiteral("count=30")));
        // The size is limited to the maximum of the API.
        QVERIFY(requests.at(1).contains(QStringLiteral("size=500")));
    }

    void getArtistInfoSendsTheIdAndTheCount()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        QStringList requests;
        server.setHandler([&requests](const MockRequest &request) {
            requests.append(request.path.section(QLatin1Char('/'), -1) + QLatin1Char('?') + request.query.toString(QUrl::FullyDecoded));
            return json(okBody(R"("artistInfo2":{"biography":"Text <b>bold</b>","similarArtist":[{"id":"ar2","name":"Two"}]})"));
        });
        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);
        Capture<ArtistInfo> info;
        client.getArtistInfo(QStringLiteral("ar7"), 12, this, info.callback());
        QTRY_VERIFY(info.done());
        QVERIFY(info.result().ok());
        QCOMPARE(info.result().value().biography, QStringLiteral("Text bold"));
        QCOMPARE(info.result().value().similarArtists.size(), 1);
        QCOMPARE(requests.size(), 1);
        QVERIFY(requests.at(0).startsWith(QStringLiteral("getArtistInfo2?")));
        QVERIFY(requests.at(0).contains(QStringLiteral("id=ar7")));
        QVERIFY(requests.at(0).contains(QStringLiteral("count=12")));
        // No parameter asks for artists that the library does not have.
        QVERIFY(!requests.at(0).contains(QStringLiteral("includeNotPresent")));
    }

    void getSongSendsTheId()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        QString query;
        server.setHandler([&query](const MockRequest &request) {
            query = request.path.section(QLatin1Char('/'), -1) + QLatin1Char('?') + request.query.toString(QUrl::FullyDecoded);
            return json(okBody(R"("song":{"id":"s9","title":"Title"})"));
        });
        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);
        Capture<Song> song;
        client.getSong(QStringLiteral("s9"), this, song.callback());
        QTRY_VERIFY(song.done());
        QCOMPARE(song.result().value().title, QStringLiteral("Title"));
        QVERIFY(query.startsWith(QStringLiteral("getSong?")));
        QVERIFY(query.contains(QStringLiteral("id=s9")));
    }

    void searchSendsTheQueryAndTheCounts()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &request) {
            Q_UNUSED(request);
            return json(okBody(R"("searchResult3":{"artist":[{"id":"ar1","name":"Aha"}],"song":[{"id":"s1"},{"id":"s2"}]})"));
        });

        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);
        Capture<SearchResults> found;
        client.search(QStringLiteral("a b&c"), 7, this, found.callback());
        QTRY_VERIFY(found.done());
        QCOMPARE(found.result().value().artists.size(), 1);
        QCOMPARE(found.result().value().albums.size(), 0);
        QCOMPARE(found.result().value().songs.size(), 2);

        const MockRequest request = server.requests().last();
        QCOMPARE(request.path.section(QLatin1Char('/'), -1), QStringLiteral("search3"));
        const QUrlQuery query(request.query);
        QCOMPARE(query.queryItemValue(QStringLiteral("query"), QUrl::FullyDecoded), QStringLiteral("a b&c"));
        QCOMPARE(query.queryItemValue(QStringLiteral("artistCount")), QStringLiteral("7"));
        QCOMPARE(query.queryItemValue(QStringLiteral("albumCount")), QStringLiteral("7"));
        QCOMPARE(query.queryItemValue(QStringLiteral("songCount")), QStringLiteral("7"));
    }

    void streamUrlAsksForTheOriginalFile()
    {
        SubsonicClient client(profileFor(QUrl(QStringLiteral("http://host/nd"))), kPassword, &m_transport);
        const QUrl url = client.streamUrl(QStringLiteral("s1"));
        QCOMPARE(url.path(), QStringLiteral("/nd/rest/stream"));
        const QUrlQuery query(url);
        QCOMPARE(query.queryItemValue(QStringLiteral("id")), QStringLiteral("s1"));
        QCOMPARE(query.queryItemValue(QStringLiteral("format")), QStringLiteral("raw"));
        QVERIFY(!query.hasQueryItem(QStringLiteral("maxBitRate")));
        const QString salt = query.queryItemValue(QStringLiteral("s"));
        QCOMPARE(query.queryItemValue(QStringLiteral("t")), SubsonicAuth::makeToken(kPassword, salt));
        QVERIFY(!url.toString().contains(kPassword));
    }

    void streamUrlWithALimitAllowsTranscoding()
    {
        SubsonicClient client(profileFor(QUrl(QStringLiteral("http://host"))), kPassword, &m_transport);
        const QUrlQuery query(client.streamUrl(QStringLiteral("s1"), 192));
        QCOMPARE(query.queryItemValue(QStringLiteral("maxBitRate")), QStringLiteral("192"));
        QVERIFY(!query.hasQueryItem(QStringLiteral("format")));
    }

    void streamUrlWithAFormatTranscodesToThatFormat()
    {
        SubsonicClient client(profileFor(QUrl(QStringLiteral("http://host"))), kPassword, &m_transport);
        const QUrlQuery query(client.streamUrl(QStringLiteral("s1"), 128, 0, QStringLiteral("opus")));
        QCOMPARE(query.queryItemValue(QStringLiteral("maxBitRate")), QStringLiteral("128"));
        QCOMPARE(query.queryItemValue(QStringLiteral("format")), QStringLiteral("opus"));
        QVERIFY(!query.hasQueryItem(QStringLiteral("estimateContentLength")));
    }

    void streamUrlWithAnOffsetStartsLaterInTheSong()
    {
        SubsonicClient client(profileFor(QUrl(QStringLiteral("http://host"))), kPassword, &m_transport);
        const QUrlQuery query(client.streamUrl(QStringLiteral("s1"), 192, 75));
        QCOMPARE(query.queryItemValue(QStringLiteral("maxBitRate")), QStringLiteral("192"));
        QCOMPARE(query.queryItemValue(QStringLiteral("timeOffset")), QStringLiteral("75"));
        QVERIFY(!QUrlQuery(client.streamUrl(QStringLiteral("s1"), 192)).hasQueryItem(QStringLiteral("timeOffset")));
    }

    void detectsCapabilities()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &) {
            return json(okBody(R"("openSubsonicExtensions":[{"name":"indexBasedQueue","versions":[1]},{"name":"formPost","versions":[1]},{"name":"transcodeOffset","versions":[1]}])"));
        });
        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);
        QVERIFY(!client.capabilities().indexBasedQueue);
        QVERIFY(!client.capabilities().transcodeOffset);
        bool done = false;
        client.detectCapabilities(this, [&done]() {
            done = true;
        });
        QTRY_VERIFY(done);
        QVERIFY(client.capabilities().indexBasedQueue);
        QVERIFY(client.capabilities().formPost);
        QVERIFY(client.capabilities().transcodeOffset);
    }

    void failedCapabilityReadGivesPlainCapabilities()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &) {
            return json(failedBody(70, "The endpoint is not known"));
        });
        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);
        bool done = false;
        client.detectCapabilities(this, [&done]() {
            done = true;
        });
        QTRY_VERIFY(done);
        QVERIFY(!client.capabilities().indexBasedQueue);
        QVERIFY(!client.capabilities().formPost);
    }

    void savePlayQueueWithSongIds()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &) {
            return json(okBody());
        });
        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);
        Capture<Nothing> capture;
        client.savePlayQueue({QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("a")}, 2, 4500, this, capture.callback());
        QTRY_VERIFY(capture.done());
        QVERIFY(capture.result().ok());

        const MockRequest request = server.requests().first();
        QCOMPARE(request.method, QByteArray("GET"));
        QCOMPARE(request.path, QStringLiteral("/rest/savePlayQueue"));
        QCOMPARE(request.query.allQueryItemValues(QStringLiteral("id")), (QStringList{QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("a")}));
        // The older call knows the current song only by its id.
        QCOMPARE(request.query.queryItemValue(QStringLiteral("current")), QStringLiteral("a"));
        QCOMPARE(request.query.queryItemValue(QStringLiteral("position")), QStringLiteral("4500"));
        QVERIFY(!request.query.hasQueryItem(QStringLiteral("currentIndex")));
    }

    void savePlayQueueByIndexWithFormBody()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &request) {
            return json(request.path == QLatin1String("/rest/getOpenSubsonicExtensions")
                            ? okBody(R"("openSubsonicExtensions":[{"name":"indexBasedQueue","versions":[1]},{"name":"formPost","versions":[1]}])")
                            : okBody());
        });
        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);
        bool detected = false;
        client.detectCapabilities(this, [&detected]() {
            detected = true;
        });
        QTRY_VERIFY(detected);

        Capture<Nothing> capture;
        client.savePlayQueue({QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("a")}, 2, 4500, this, capture.callback());
        QTRY_VERIFY(capture.done());
        QVERIFY(capture.result().ok());

        const MockRequest request = server.requests().last();
        QCOMPARE(request.method, QByteArray("POST"));
        QCOMPARE(request.path, QStringLiteral("/rest/savePlayQueueByIndex"));
        QCOMPARE(request.headers.value("content-type"), QByteArray("application/x-www-form-urlencoded"));
        // The login token is in the body and not in the address.
        QVERIFY(request.query.isEmpty());
        const QUrlQuery body(QString::fromUtf8(request.body));
        QCOMPARE(body.allQueryItemValues(QStringLiteral("id")).size(), 3);
        QCOMPARE(body.queryItemValue(QStringLiteral("currentIndex")), QStringLiteral("2"));
        QVERIFY(!body.hasQueryItem(QStringLiteral("current")));
        QCOMPARE(body.queryItemValue(QStringLiteral("u")), kUser);
        QVERIFY(!body.queryItemValue(QStringLiteral("t")).isEmpty());
    }

    void savingAnEmptyQueueSendsNoCurrentSong()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &) {
            return json(okBody());
        });
        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);
        Capture<Nothing> capture;
        client.savePlayQueue({}, -1, 0, this, capture.callback());
        QTRY_VERIFY(capture.done());
        const QUrlQuery query = server.requests().first().query;
        QVERIFY(!query.hasQueryItem(QStringLiteral("id")));
        QVERIFY(!query.hasQueryItem(QStringLiteral("current")));
        QVERIFY(!query.hasQueryItem(QStringLiteral("position")));
    }

    void savePlayQueueReportsAnError()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &) {
            return json(failedBody(0, "A generic error"));
        });
        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);
        Capture<Nothing> capture;
        client.savePlayQueue({QStringLiteral("a")}, 0, 0, this, capture.callback());
        QTRY_VERIFY(capture.done());
        QVERIFY(!capture.result().ok());
        QCOMPARE(int(capture.result().error().kind), int(ApiError::Kind::Server));
    }

    void scrobbleSendsTheSongTheTimeAndTheKind()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &) {
            return json(okBody());
        });
        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);
        Capture<Nothing> nowPlaying;
        client.scrobble(QStringLiteral("s1"), 1'700'000'000'123, false, this, nowPlaying.callback());
        QTRY_VERIFY(nowPlaying.done());
        QVERIFY(nowPlaying.result().ok());
        Capture<Nothing> submission;
        client.scrobble(QStringLiteral("s1"), 1'700'000'000'123, true, this, submission.callback());
        QTRY_VERIFY(submission.done());

        const QList<MockRequest> requests = server.requests();
        QCOMPARE(requests.size(), 2);
        QCOMPARE(requests.at(0).path, QStringLiteral("/rest/scrobble"));
        QCOMPARE(requests.at(0).query.queryItemValue(QStringLiteral("id")), QStringLiteral("s1"));
        QCOMPARE(requests.at(0).query.queryItemValue(QStringLiteral("time")), QStringLiteral("1700000000123"));
        QCOMPARE(requests.at(0).query.queryItemValue(QStringLiteral("submission")), QStringLiteral("false"));
        QCOMPARE(requests.at(1).query.queryItemValue(QStringLiteral("submission")), QStringLiteral("true"));
    }

    void scrobbleReportsAnError()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &) {
            return json(failedBody(70, "Data not found"));
        });
        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);
        Capture<Nothing> capture;
        client.scrobble(QStringLiteral("gone"), 1, true, this, capture.callback());
        QTRY_VERIFY(capture.done());
        QVERIFY(!capture.result().ok());
        QCOMPARE(int(capture.result().error().kind), int(ApiError::Kind::Server));
        QCOMPARE(capture.result().error().code, 70);
    }

    void starUsesTheArgumentOfTheKind_data()
    {
        QTest::addColumn<int>("kind");
        QTest::addColumn<bool>("starred");
        QTest::addColumn<QString>("endpoint");
        QTest::addColumn<QString>("argument");

        QTest::newRow("star song") << int(ItemKind::Song) << true << QStringLiteral("/rest/star") << QStringLiteral("id");
        QTest::newRow("unstar song") << int(ItemKind::Song) << false << QStringLiteral("/rest/unstar") << QStringLiteral("id");
        QTest::newRow("star album") << int(ItemKind::Album) << true << QStringLiteral("/rest/star") << QStringLiteral("albumId");
        QTest::newRow("unstar album") << int(ItemKind::Album) << false << QStringLiteral("/rest/unstar") << QStringLiteral("albumId");
        QTest::newRow("star artist") << int(ItemKind::Artist) << true << QStringLiteral("/rest/star") << QStringLiteral("artistId");
        QTest::newRow("unstar artist") << int(ItemKind::Artist) << false << QStringLiteral("/rest/unstar") << QStringLiteral("artistId");
    }

    void starUsesTheArgumentOfTheKind()
    {
        QFETCH(int, kind);
        QFETCH(bool, starred);
        QFETCH(QString, endpoint);
        QFETCH(QString, argument);
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &) {
            return json(okBody());
        });
        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);
        Capture<Nothing> capture;
        client.setStarred(static_cast<ItemKind>(kind), QStringLiteral("x1"), starred, this, capture.callback());
        QTRY_VERIFY(capture.done());
        QVERIFY(capture.result().ok());
        const MockRequest request = server.requests().first();
        QCOMPARE(request.path, endpoint);
        QCOMPARE(request.query.queryItemValue(argument), QStringLiteral("x1"));
        // Only the argument of the kind is there.
        for (const QString &other : {QStringLiteral("id"), QStringLiteral("albumId"), QStringLiteral("artistId")}) {
            QCOMPARE(request.query.hasQueryItem(other), other == argument);
        }
    }

    void setRatingSendsTheRatingAndLimitsIt()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &) {
            return json(okBody());
        });
        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);
        for (const int rating : {4, 0, 9}) {
            Capture<Nothing> capture;
            client.setRating(QStringLiteral("s7"), rating, this, capture.callback());
            QTRY_VERIFY(capture.done());
            QVERIFY(capture.result().ok());
        }
        const QList<MockRequest> requests = server.requests();
        QCOMPARE(requests.size(), 3);
        QCOMPARE(requests.at(0).path, QStringLiteral("/rest/setRating"));
        QCOMPARE(requests.at(0).query.queryItemValue(QStringLiteral("id")), QStringLiteral("s7"));
        QCOMPARE(requests.at(0).query.queryItemValue(QStringLiteral("rating")), QStringLiteral("4"));
        QCOMPARE(requests.at(1).query.queryItemValue(QStringLiteral("rating")), QStringLiteral("0"));
        QCOMPARE(requests.at(2).query.queryItemValue(QStringLiteral("rating")), QStringLiteral("5"));
    }

    void annotationCallsUseAPostBodyWhenTheServerHasFormPost()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &request) {
            return json(request.path == QLatin1String("/rest/getOpenSubsonicExtensions")
                            ? okBody(R"("openSubsonicExtensions":[{"name":"formPost","versions":[1]}])")
                            : okBody());
        });
        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);
        bool detected = false;
        client.detectCapabilities(this, [&detected]() {
            detected = true;
        });
        QTRY_VERIFY(detected);

        Capture<Nothing> capture;
        client.scrobble(QStringLiteral("s1"), 5, true, this, capture.callback());
        QTRY_VERIFY(capture.done());
        const MockRequest request = server.requests().last();
        QCOMPARE(request.method, QByteArray("POST"));
        QVERIFY(request.query.isEmpty());
        const QUrlQuery body(QString::fromUtf8(request.body));
        QCOMPARE(body.queryItemValue(QStringLiteral("id")), QStringLiteral("s1"));
        QCOMPARE(body.queryItemValue(QStringLiteral("time")), QStringLiteral("5"));
    }

    void getPlayQueueUsesTheEndpointOfTheServer()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &request) {
            if (request.path == QLatin1String("/rest/getOpenSubsonicExtensions")) {
                return json(okBody(R"("openSubsonicExtensions":[{"name":"indexBasedQueue","versions":[1]}])"));
            }
            if (request.path == QLatin1String("/rest/getPlayQueueByIndex")) {
                return json(okBody(R"("playQueueByIndex":{"currentIndex":1,"position":7,"entry":[{"id":"a"},{"id":"b"}]})"));
            }
            return json(okBody(R"("playQueue":{"current":"a","position":9,"entry":[{"id":"a"}]})"));
        });
        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);

        Capture<ServerPlayQueue> classic;
        client.getPlayQueue(this, classic.callback());
        QTRY_VERIFY(classic.done());
        QCOMPARE(server.requests().last().path, QStringLiteral("/rest/getPlayQueue"));
        QCOMPARE(classic.result().value().positionMs, 9);

        bool detected = false;
        client.detectCapabilities(this, [&detected]() {
            detected = true;
        });
        QTRY_VERIFY(detected);
        Capture<ServerPlayQueue> byIndex;
        client.getPlayQueue(this, byIndex.callback());
        QTRY_VERIFY(byIndex.done());
        QCOMPARE(server.requests().last().path, QStringLiteral("/rest/getPlayQueueByIndex"));
        QCOMPARE(byIndex.result().value().currentIndex, 1);
        QCOMPARE(byIndex.result().value().songs.size(), 2);
    }

    void bookmarksEndpointsSendArgumentsAndParseReply()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &request) {
            if (request.path == QLatin1String("/rest/getOpenSubsonicExtensions")) {
                return json(okBody(R"("openSubsonicExtensions":[{"name":"formPost","versions":[1]}])"));
            }
            if (request.path == QLatin1String("/rest/getBookmarks")) {
                return json(okBody(R"("bookmarks":{"bookmark":[{"position":15000,"username":"ann","comment":"Solo","entry":{"id":"s1","title":"One"}}]})"));
            }
            return json(okBody());
        });

        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);

        Capture<QList<Bookmark>> list;
        client.getBookmarks(this, list.callback());
        QTRY_VERIFY(list.done());
        QVERIFY(list.result().ok());
        QCOMPARE(list.result().value().size(), 1);
        QCOMPARE(list.result().value().first().entry.id, QStringLiteral("s1"));
        QCOMPARE(list.result().value().first().positionMs, 15'000);
        QCOMPARE(list.result().value().first().comment, QStringLiteral("Solo"));

        Capture<Nothing> created;
        client.createBookmark(QStringLiteral("s1"), 15'000, QStringLiteral("My note"), this, created.callback());
        QTRY_VERIFY(created.done());
        QVERIFY(created.result().ok());
        const MockRequest createReq = server.requests().last();
        QCOMPARE(createReq.method, QByteArray("GET"));
        QCOMPARE(createReq.path, QStringLiteral("/rest/createBookmark"));
        QCOMPARE(createReq.query.queryItemValue(QStringLiteral("id")), QStringLiteral("s1"));
        QCOMPARE(createReq.query.queryItemValue(QStringLiteral("position")), QStringLiteral("15000"));
        QCOMPARE(createReq.query.queryItemValue(QStringLiteral("comment"), QUrl::FullyDecoded), QStringLiteral("My note"));

        Capture<Nothing> deleted;
        client.deleteBookmark(QStringLiteral("s1"), this, deleted.callback());
        QTRY_VERIFY(deleted.done());
        QVERIFY(deleted.result().ok());
        const MockRequest deleteReq = server.requests().last();
        QCOMPARE(deleteReq.path, QStringLiteral("/rest/deleteBookmark"));
        QCOMPARE(deleteReq.query.queryItemValue(QStringLiteral("id")), QStringLiteral("s1"));

        bool detected = false;
        client.detectCapabilities(this, [&detected]() {
            detected = true;
        });
        QTRY_VERIFY(detected);

        Capture<Nothing> postCreated;
        client.createBookmark(QStringLiteral("s2"), 30'000, QString(), this, postCreated.callback());
        QTRY_VERIFY(postCreated.done());
        const MockRequest postReq = server.requests().last();
        QCOMPARE(postReq.method, QByteArray("POST"));
        QCOMPARE(postReq.path, QStringLiteral("/rest/createBookmark"));
        QVERIFY(postReq.query.isEmpty());
        const QUrlQuery body(QString::fromUtf8(postReq.body));
        QCOMPARE(body.queryItemValue(QStringLiteral("id")), QStringLiteral("s2"));
        QCOMPARE(body.queryItemValue(QStringLiteral("position")), QStringLiteral("30000"));
        QVERIFY(!body.hasQueryItem(QStringLiteral("comment")));
    }

    void internetRadioEndpointsSendArgumentsAndParseReply()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &request) {
            if (request.path == QLatin1String("/rest/getOpenSubsonicExtensions")) {
                return json(okBody(R"("openSubsonicExtensions":[{"name":"formPost","versions":[1]}])"));
            }
            if (request.path == QLatin1String("/rest/getInternetRadioStations")) {
                return json(okBody(
                    "\"internetRadioStations\":{\"internetRadioStation\":[{\"id\":\"r1\",\"name\":\"Jazz FM\",\"streamUrl\":\"https://jazz.example/live\",\"homepageUrl\":\"https://jazz.example\",\"coverArt\":\"rc1\"}]}"));
            }
            return json(okBody());
        });

        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);

        Capture<QList<InternetRadioStation>> list;
        client.getInternetRadioStations(this, list.callback());
        QTRY_VERIFY(list.done());
        QVERIFY(list.result().ok());
        QCOMPARE(list.result().value().size(), 1);
        QCOMPARE(list.result().value().first().id, QStringLiteral("r1"));
        QCOMPARE(list.result().value().first().name, QStringLiteral("Jazz FM"));
        QCOMPARE(list.result().value().first().streamUrl, QStringLiteral("https://jazz.example/live"));
        QCOMPARE(list.result().value().first().homePageUrl, QStringLiteral("https://jazz.example"));
        QCOMPARE(list.result().value().first().coverArtId, QStringLiteral("rc1"));

        Capture<Nothing> created;
        client.createInternetRadioStation(QStringLiteral("Indie Radio"),
                                          QStringLiteral("https://indie.example/stream"),
                                          QStringLiteral("https://indie.example"),
                                          this,
                                          created.callback());
        QTRY_VERIFY(created.done());
        QVERIFY(created.result().ok());
        const MockRequest createReq = server.requests().last();
        QCOMPARE(createReq.method, QByteArray("GET"));
        QCOMPARE(createReq.path, QStringLiteral("/rest/createInternetRadioStation"));
        QCOMPARE(createReq.query.queryItemValue(QStringLiteral("name"), QUrl::FullyDecoded), QStringLiteral("Indie Radio"));
        QCOMPARE(createReq.query.queryItemValue(QStringLiteral("streamUrl"), QUrl::FullyDecoded), QStringLiteral("https://indie.example/stream"));
        QCOMPARE(createReq.query.queryItemValue(QStringLiteral("homepageUrl"), QUrl::FullyDecoded), QStringLiteral("https://indie.example"));

        Capture<Nothing> updated;
        client.updateInternetRadioStation(QStringLiteral("r1"),
                                          QStringLiteral("Jazz FM 2"),
                                          QStringLiteral("http://jazz.example/stream2"),
                                          QString(),
                                          this,
                                          updated.callback());
        QTRY_VERIFY(updated.done());
        QVERIFY(updated.result().ok());
        const MockRequest updateReq = server.requests().last();
        QCOMPARE(updateReq.path, QStringLiteral("/rest/updateInternetRadioStation"));
        QCOMPARE(updateReq.query.queryItemValue(QStringLiteral("id")), QStringLiteral("r1"));
        QCOMPARE(updateReq.query.queryItemValue(QStringLiteral("name"), QUrl::FullyDecoded), QStringLiteral("Jazz FM 2"));
        QCOMPARE(updateReq.query.queryItemValue(QStringLiteral("streamUrl"), QUrl::FullyDecoded), QStringLiteral("http://jazz.example/stream2"));
        QVERIFY(!updateReq.query.hasQueryItem(QStringLiteral("homepageUrl")));

        Capture<Nothing> deleted;
        client.deleteInternetRadioStation(QStringLiteral("r1"), this, deleted.callback());
        QTRY_VERIFY(deleted.done());
        QVERIFY(deleted.result().ok());
        const MockRequest deleteReq = server.requests().last();
        QCOMPARE(deleteReq.path, QStringLiteral("/rest/deleteInternetRadioStation"));
        QCOMPARE(deleteReq.query.queryItemValue(QStringLiteral("id")), QStringLiteral("r1"));

        bool detected = false;
        client.detectCapabilities(this, [&detected]() {
            detected = true;
        });
        QTRY_VERIFY(detected);

        Capture<Nothing> postCreated;
        client.createInternetRadioStation(QStringLiteral("Rock FM"), QStringLiteral("https://rock.example/live"), QString(), this, postCreated.callback());
        QTRY_VERIFY(postCreated.done());
        const MockRequest postReq = server.requests().last();
        QCOMPARE(postReq.method, QByteArray("POST"));
        QCOMPARE(postReq.path, QStringLiteral("/rest/createInternetRadioStation"));
        QVERIFY(postReq.query.isEmpty());
        const QUrlQuery body(QString::fromUtf8(postReq.body));
        QCOMPARE(body.queryItemValue(QStringLiteral("name"), QUrl::FullyDecoded), QStringLiteral("Rock FM"));
        QCOMPARE(body.queryItemValue(QStringLiteral("streamUrl"), QUrl::FullyDecoded), QStringLiteral("https://rock.example/live"));
        QVERIFY(!body.hasQueryItem(QStringLiteral("homepageUrl")));
    }

    void getLyricsBySongIdSendsEnhancedAndParsesCueLines()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &) {
            return json(okBody(R"("lyricsList":{"structuredLyrics":[{"kind":"main","synced":true,"line":[{"start":1000,"value":"Hi there"}],"cueLine":[{"start":1000,"end":2200,"cue":[{"start":1000,"end":1500,"value":"Hi "},{"start":1500,"value":"there"}]}]}]})"));
        });

        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);
        Capture<QList<StructuredLyrics>> capture;
        client.getLyricsBySongId(QStringLiteral("s1"), this, capture.callback());
        QTRY_VERIFY(capture.done());
        QVERIFY(capture.result().ok());
        QCOMPARE(capture.result().value().size(), 1);
        const StructuredLyrics &lyrics = capture.result().value().constFirst();
        QCOMPARE(lyrics.kind, QStringLiteral("main"));
        QVERIFY(lyrics.synced);
        QCOMPARE(lyrics.lines.size(), 1);
        QCOMPARE(lyrics.lines.constFirst().text, QStringLiteral("Hi there"));
        QCOMPARE(lyrics.lines.constFirst().cues, (QList<LyricCue>{{1000, 1500, QStringLiteral("Hi ")}, {1500, 2200, QStringLiteral("there")}}));

        const MockRequest request = server.requests().last();
        QCOMPARE(request.path, QStringLiteral("/rest/getLyricsBySongId"));
        QCOMPARE(request.query.queryItemValue(QStringLiteral("id")), QStringLiteral("s1"));
        QCOMPARE(request.query.queryItemValue(QStringLiteral("enhanced")), QStringLiteral("true"));
    }

    void callbackDoesNotRunAfterTheContextIsDeleted()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &) {
            return json(okBody());
        });

        SubsonicClient client(profileFor(server.url()), kPassword, &m_transport);
        bool called = false;
        auto *context = new QObject;
        client.ping(context, [&called](ApiResult<ServerInfo>) {
            called = true;
        });
        delete context;
        QTRY_COMPARE(server.requests().size(), 1);
        QTest::qWait(50);
        QVERIFY(!called);
    }
};

QTEST_MAIN(TestSubsonicClient)
#include "tst_subsonicclient.moc"
