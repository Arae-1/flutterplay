// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/api/httptransport.h"
#include "core/api/nativeclient.h"
#include "testing/capture.h"
#include "testing/mockhttpserver.h"

#include <QJsonDocument>
#include <QJsonObject>
#include <QNetworkAccessManager>
#include <QTest>

using namespace Araeplay;
using namespace Araeplay::Testing;

namespace
{
const QString kUser = QStringLiteral("ann");
const QString kPassword = QStringLiteral("correct horse");

MockResponse json(const QByteArray &body, int status = 200)
{
    MockResponse response;
    response.status = status;
    response.body = body;
    return response;
}

// A server that accepts one password and gives out numbered tokens.
class FakeNavidrome
{
public:
    explicit FakeNavidrome(MockHttpServer *server)
    {
        server->setHandler([this](const MockRequest &request) {
            return handle(request);
        });
    }

    int logins = 0;
    QByteArray validToken;
    QByteArray refreshedTokenToSend;
    QByteArray refreshHeaderName = "X-ND-Authorization";
    int totalCount = 5;

private:
    MockResponse handle(const MockRequest &request)
    {
        if (request.path == QLatin1String("/auth/login")) {
            const QJsonObject body = QJsonDocument::fromJson(request.body).object();
            if (body.value(QStringLiteral("username")).toString() != kUser || body.value(QStringLiteral("password")).toString() != kPassword) {
                return json(R"({"error":"Invalid username or password"})", 401);
            }
            ++logins;
            validToken = "token-" + QByteArray::number(logins);
            return json(R"({"id":"u1","username":"ann","isAdmin":false,"token":")" + validToken + R"(","subsonicSalt":"abc","subsonicToken":"def"})");
        }
        if (request.headers.value("x-nd-authorization") != "Bearer " + validToken) {
            return json(R"({"error":"Not authenticated"})", 401);
        }
        MockResponse response = json(R"([{"id":"s1"},{"id":"s2"}])");
        response.headers.append({"X-Total-Count", QByteArray::number(totalCount)});
        if (!refreshedTokenToSend.isEmpty()) {
            response.headers.append({refreshHeaderName, refreshedTokenToSend});
        }
        return response;
    }
};
} // namespace

class TestNativeClient : public QObject
{
    Q_OBJECT

private:
    QNetworkAccessManager m_manager;
    HttpTransport m_transport{&m_manager};

    NativeListRequest songRequest(int start = 0, int end = 2) const
    {
        NativeListRequest request;
        request.resource = QStringLiteral("song");
        request.start = start;
        request.end = end;
        request.sort = QStringLiteral("id");
        return request;
    }

private Q_SLOTS:
    void loginSendsCredentialsAndKeepsTheToken()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        FakeNavidrome navidrome(&server);

        NativeClient client(ServerProfile{server.url(), kUser}, kPassword, &m_transport);
        QVERIFY(!client.isLoggedIn());
        Capture<QString> capture;
        client.login(this, capture.callback());
        QTRY_VERIFY(capture.done());
        QVERIFY(capture.result().ok());
        QCOMPARE(capture.result().value(), QStringLiteral("token-1"));
        QVERIFY(client.isLoggedIn());

        const MockRequest request = server.requests().first();
        QCOMPARE(request.method, QByteArray("POST"));
        QVERIFY(request.headers.value("content-type").startsWith("application/json"));
    }

    void wrongPasswordIsAnAuthError()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        FakeNavidrome navidrome(&server);

        NativeClient client(ServerProfile{server.url(), kUser}, QStringLiteral("wrong"), &m_transport);
        Capture<QString> capture;
        client.login(this, capture.callback());
        QTRY_VERIFY(capture.done());
        QVERIFY(!capture.result().ok());
        QCOMPARE(int(capture.result().error().kind), int(ApiError::Kind::Auth));
        QCOMPARE(capture.result().error().code, 401);
        QVERIFY(!client.isLoggedIn());
    }

    void loginAnswerWithoutTokenIsAParseError()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &) {
            return json(R"({"id":"u1"})");
        });

        NativeClient client(ServerProfile{server.url(), kUser}, kPassword, &m_transport);
        Capture<QString> capture;
        client.login(this, capture.callback());
        QTRY_VERIFY(capture.done());
        QCOMPARE(int(capture.result().error().kind), int(ApiError::Kind::Parse));
    }

    void listLogsInFirstAndReadsTheTotalCount()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        FakeNavidrome navidrome(&server);
        navidrome.totalCount = 9876;

        NativeClient client(ServerProfile{server.url(), kUser}, kPassword, &m_transport);
        Capture<NativePage> capture;
        client.list(songRequest(500, 1000), this, capture.callback());
        QTRY_VERIFY(capture.done());
        QVERIFY(capture.result().ok());
        QCOMPARE(capture.result().value().items.size(), 2);
        QCOMPARE(capture.result().value().totalCount, 9876);
        QCOMPARE(navidrome.logins, 1);

        const MockRequest request = server.requests().last();
        QCOMPARE(request.path, QStringLiteral("/api/song"));
        QCOMPARE(request.query.queryItemValue(QStringLiteral("_start")), QStringLiteral("500"));
        QCOMPARE(request.query.queryItemValue(QStringLiteral("_end")), QStringLiteral("1000"));
        QCOMPARE(request.query.queryItemValue(QStringLiteral("_sort")), QStringLiteral("id"));
        QCOMPARE(request.query.queryItemValue(QStringLiteral("_order")), QStringLiteral("ASC"));
    }

    void listSendsDescendingOrderAndFilters()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        FakeNavidrome navidrome(&server);

        NativeClient client(ServerProfile{server.url(), kUser}, kPassword, &m_transport);
        NativeListRequest request = songRequest();
        request.descending = true;
        request.filters.append({QStringLiteral("album_id"), QStringLiteral("al1")});
        Capture<NativePage> capture;
        client.list(request, this, capture.callback());
        QTRY_VERIFY(capture.done());

        const MockRequest sent = server.requests().last();
        QCOMPARE(sent.query.queryItemValue(QStringLiteral("_order")), QStringLiteral("DESC"));
        QCOMPARE(sent.query.queryItemValue(QStringLiteral("album_id")), QStringLiteral("al1"));
    }

    void secondListReusesTheToken()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        FakeNavidrome navidrome(&server);

        NativeClient client(ServerProfile{server.url(), kUser}, kPassword, &m_transport);
        for (int i = 0; i < 2; ++i) {
            Capture<NativePage> capture;
            client.list(songRequest(), this, capture.callback());
            QTRY_VERIFY(capture.done());
            QVERIFY(capture.result().ok());
        }
        QCOMPARE(navidrome.logins, 1);
    }

    void refusedTokenCausesOneNewLogin()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        FakeNavidrome navidrome(&server);

        NativeClient client(ServerProfile{server.url(), kUser}, kPassword, &m_transport);
        Capture<NativePage> first;
        client.list(songRequest(), this, first.callback());
        QTRY_VERIFY(first.done());

        navidrome.validToken = "expired"; // The server no longer accepts the token that the client holds.
        Capture<NativePage> second;
        client.list(songRequest(), this, second.callback());
        QTRY_VERIFY(second.done());
        QVERIFY(second.result().ok());
        QCOMPARE(navidrome.logins, 2);
    }

    void refusedTokenAfterNewLoginIsAnError()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &request) {
            if (request.path == QLatin1String("/auth/login")) {
                return json(R"({"token":"t"})");
            }
            return json("{}", 401);
        });

        NativeClient client(ServerProfile{server.url(), kUser}, kPassword, &m_transport);
        Capture<NativePage> capture;
        client.list(songRequest(), this, capture.callback());
        QTRY_VERIFY(capture.done());
        QCOMPARE(int(capture.result().error().kind), int(ApiError::Kind::Auth));
        // The client logged in for this call. It does not log in again when the server refuses the new token.
        QCOMPARE(server.requests().size(), 2);
    }

    void refreshedTokenReplacesTheOldToken_data()
    {
        QTest::addColumn<QByteArray>("headerName");
        QTest::addColumn<QByteArray>("headerValue");
        QTest::newRow("upper case name, raw token") << QByteArray("X-ND-Authorization") << QByteArray("token-refreshed");
        QTest::newRow("server name, raw token") << QByteArray("X-Nd-Authorization") << QByteArray("token-refreshed");
        QTest::newRow("lower case name, raw token") << QByteArray("x-nd-authorization") << QByteArray("token-refreshed");
        QTest::newRow("bearer token") << QByteArray("X-Nd-Authorization") << QByteArray("Bearer token-refreshed");
    }

    void refreshedTokenReplacesTheOldToken()
    {
        QFETCH(QByteArray, headerName);
        QFETCH(QByteArray, headerValue);
        MockHttpServer server;
        QVERIFY(server.start());
        FakeNavidrome navidrome(&server);
        navidrome.refreshHeaderName = headerName;
        navidrome.refreshedTokenToSend = headerValue;

        NativeClient client(ServerProfile{server.url(), kUser}, kPassword, &m_transport);
        Capture<NativePage> first;
        client.list(songRequest(), this, first.callback());
        QTRY_VERIFY(first.done());

        navidrome.validToken = "token-refreshed";
        navidrome.refreshedTokenToSend.clear();
        Capture<NativePage> second;
        client.list(songRequest(), this, second.callback());
        QTRY_VERIFY(second.done());
        QVERIFY(second.result().ok());
        QCOMPARE(navidrome.logins, 1);
    }

    void missingTotalCountHeaderGivesMinusOne()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &request) {
            return request.path == QLatin1String("/auth/login") ? json(R"({"token":"t"})") : json("[]");
        });

        NativeClient client(ServerProfile{server.url(), kUser}, kPassword, &m_transport);
        Capture<NativePage> capture;
        client.list(songRequest(), this, capture.callback());
        QTRY_VERIFY(capture.done());
        QVERIFY(capture.result().ok());
        QCOMPARE(capture.result().value().totalCount, -1);
    }

    void listAnswerThatIsNotAnArrayIsAParseError()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &request) {
            return request.path == QLatin1String("/auth/login") ? json(R"({"token":"t"})") : json(R"({"error":"x"})");
        });

        NativeClient client(ServerProfile{server.url(), kUser}, kPassword, &m_transport);
        Capture<NativePage> capture;
        client.list(songRequest(), this, capture.callback());
        QTRY_VERIFY(capture.done());
        QCOMPARE(int(capture.result().error().kind), int(ApiError::Kind::Parse));
    }

    void serverErrorIsReportedAsHttpError()
    {
        MockHttpServer server;
        QVERIFY(server.start());
        server.setHandler([](const MockRequest &request) {
            return request.path == QLatin1String("/auth/login") ? json(R"({"token":"t"})") : json("{}", 500);
        });

        NativeClient client(ServerProfile{server.url(), kUser}, kPassword, &m_transport);
        Capture<NativePage> capture;
        client.list(songRequest(), this, capture.callback());
        QTRY_VERIFY(capture.done());
        QCOMPARE(int(capture.result().error().kind), int(ApiError::Kind::Http));
        QCOMPARE(capture.result().error().code, 500);
    }
};

QTEST_MAIN(TestNativeClient)
#include "tst_nativeclient.moc"
