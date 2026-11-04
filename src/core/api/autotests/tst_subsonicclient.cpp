// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/api/httptransport.h"
#include "core/api/subsonicauth.h"
#include "core/api/subsonicclient.h"
#include "testing/capture.h"
#include "testing/mockhttpserver.h"

#include <QNetworkAccessManager>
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
        QCOMPARE(int(capture.result().error().kind), int(ApiError::Kind::Tls));
        QVERIFY(!capture.result().error().detail.isEmpty());
        QVERIFY2(server.requests().isEmpty(), "No request may reach the server when the certificate is not trusted.");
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
