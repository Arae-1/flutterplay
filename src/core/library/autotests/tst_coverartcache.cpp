// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/coverartcache.h"
#include "testing/capture.h"
#include "testing/fakenavidrome.h"

#include <QDir>
#include <QNetworkAccessManager>
#include <QTemporaryDir>
#include <QTest>

using namespace Araeplay;
using namespace Araeplay::Testing;

class TestCoverArtCache : public QObject
{
    Q_OBJECT

private:
    QNetworkAccessManager m_manager;
    HttpTransport m_transport{&m_manager};

private Q_SLOTS:
    void downloadsOnceAndThenReadsTheFile()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        QTemporaryDir directory;
        SubsonicClient client(ServerProfile{server.url(), server.user}, server.password, &m_transport);
        CoverArtCache cache(&client, &m_transport, directory.path(), nullptr);

        Capture<QByteArray> first;
        cache.request(QStringLiteral("al-al0-0"), 256, this, first.callback());
        QTRY_VERIFY(first.done());
        QVERIFY(first.result().ok());
        QVERIFY(first.result().value().startsWith("\x89PNG"));
        QCOMPARE(server.hits(QStringLiteral("/rest/getCoverArt")), 1);
        QVERIFY(QFile::exists(cache.cachePath(QStringLiteral("al-al0-0"), 256)));

        Capture<QByteArray> second;
        cache.request(QStringLiteral("al-al0-0"), 256, this, second.callback());
        QTRY_VERIFY(second.done());
        QCOMPARE(second.result().value(), first.result().value());
        QCOMPARE(server.hits(QStringLiteral("/rest/getCoverArt")), 1);
    }

    /// In the offline mode the transport is blocked. An image in the cache directory is still given, and no other image is requested.
    void aBlockedTransportGivesTheCachedImageAndNoRequest()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        QTemporaryDir directory;
        SubsonicClient client(ServerProfile{server.url(), server.user}, server.password, &m_transport);
        CoverArtCache cache(&client, &m_transport, directory.path(), nullptr);

        Capture<QByteArray> loaded;
        cache.request(QStringLiteral("ar-ar0"), 128, this, loaded.callback());
        QTRY_VERIFY(loaded.done());
        QVERIFY(loaded.result().ok());
        QCOMPARE(server.hits(QStringLiteral("/rest/getCoverArt")), 1);

        m_transport.setBlocked(true);
        Capture<QByteArray> cached;
        cache.request(QStringLiteral("ar-ar0"), 128, this, cached.callback());
        QTRY_VERIFY(cached.done());
        QCOMPARE(cached.result().value(), loaded.result().value());
        Capture<QByteArray> missing;
        cache.request(QStringLiteral("ar-ar1"), 128, this, missing.callback());
        QTRY_VERIFY(missing.done());
        QVERIFY(!missing.result().ok());
        m_transport.setBlocked(false);
        QCOMPARE(server.hits(QStringLiteral("/rest/getCoverArt")), 1);
    }

    void anOfflineFileComesBeforeTheCacheAndTheServer()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        QTemporaryDir directory;
        QTemporaryDir offline;
        SubsonicClient client(ServerProfile{server.url(), server.user}, server.password, &m_transport);
        CoverArtCache cache(&client, &m_transport, directory.path(), nullptr);
        const QString file = offline.filePath(QStringLiteral("cover with space ä"));
        cache.setOfflineCovers([file](const QString &id) {
            return id == QLatin1String("al-al0-0") ? file : QString();
        });

        // Without the file, the server answers and the cache keeps the answer.
        Capture<QByteArray> network;
        cache.request(QStringLiteral("al-al0-0"), 256, this, network.callback());
        QTRY_VERIFY(network.done());
        QCOMPARE(server.hits(QStringLiteral("/rest/getCoverArt")), 1);
        QVERIFY(cache.offlineFile(QStringLiteral("al-al0-0")).isEmpty());
        QCOMPARE(cache.existingFile(QStringLiteral("al-al0-0"), 256), cache.cachePath(QStringLiteral("al-al0-0"), 256));

        // With the file, every size gets the file, also a size that the cache has.
        QFile out(file);
        QVERIFY(out.open(QIODevice::WriteOnly));
        out.write("offline image");
        out.close();
        for (const int size : {64, 256, 1024}) {
            Capture<QByteArray> local;
            cache.request(QStringLiteral("al-al0-0"), size, this, local.callback());
            QTRY_VERIFY(local.done());
            QCOMPARE(local.result().value(), QByteArray("offline image"));
        }
        QCOMPARE(server.hits(QStringLiteral("/rest/getCoverArt")), 1);
        QCOMPARE(cache.offlineFile(QStringLiteral("al-al0-0")), file);
        QCOMPARE(cache.existingFile(QStringLiteral("al-al0-0"), 64), file);

        // Another cover has no offline file: the server is asked.
        Capture<QByteArray> other;
        cache.request(QStringLiteral("al-other"), 64, this, other.callback());
        QTRY_VERIFY(other.done());
        QCOMPARE(server.hits(QStringLiteral("/rest/getCoverArt")), 2);

        // An empty file counts as no file, and so does a removed source.
        QVERIFY(out.open(QIODevice::WriteOnly | QIODevice::Truncate));
        out.close();
        QVERIFY(cache.offlineFile(QStringLiteral("al-al0-0")).isEmpty());
        cache.setOfflineCovers({});
        QVERIFY(cache.offlineFile(QStringLiteral("al-al0-0")).isEmpty());
    }

    void cacheSurvivesANewInstance()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        QTemporaryDir directory;
        SubsonicClient client(ServerProfile{server.url(), server.user}, server.password, &m_transport);
        {
            CoverArtCache cache(&client, &m_transport, directory.path(), nullptr);
            Capture<QByteArray> capture;
            cache.request(QStringLiteral("al-al0-0"), 128, this, capture.callback());
            QTRY_VERIFY(capture.done());
        }
        CoverArtCache cache(&client, &m_transport, directory.path(), nullptr);
        Capture<QByteArray> capture;
        cache.request(QStringLiteral("al-al0-0"), 128, this, capture.callback());
        QTRY_VERIFY(capture.done());
        QVERIFY(capture.result().ok());
        QCOMPARE(server.hits(QStringLiteral("/rest/getCoverArt")), 1);
    }

    void differentSizesAreDifferentFiles()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        QTemporaryDir directory;
        SubsonicClient client(ServerProfile{server.url(), server.user}, server.password, &m_transport);
        CoverArtCache cache(&client, &m_transport, directory.path(), nullptr);

        Capture<QByteArray> small;
        Capture<QByteArray> large;
        cache.request(QStringLiteral("al-al0-0"), 128, this, small.callback());
        cache.request(QStringLiteral("al-al0-0"), 512, this, large.callback());
        QTRY_VERIFY(small.done() && large.done());
        QCOMPARE(server.hits(QStringLiteral("/rest/getCoverArt")), 2);
        QVERIFY(cache.cachePath(QStringLiteral("al-al0-0"), 128) != cache.cachePath(QStringLiteral("al-al0-0"), 512));
    }

    void requestsForTheSameImageShareOneDownload()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        QTemporaryDir directory;
        SubsonicClient client(ServerProfile{server.url(), server.user}, server.password, &m_transport);
        CoverArtCache cache(&client, &m_transport, directory.path(), nullptr);

        Capture<QByteArray> a;
        Capture<QByteArray> b;
        cache.request(QStringLiteral("al-al0-0"), 256, this, a.callback());
        cache.request(QStringLiteral("al-al0-0"), 256, this, b.callback());
        QTRY_VERIFY(a.done() && b.done());
        QCOMPARE(server.hits(QStringLiteral("/rest/getCoverArt")), 1);
    }

    void answerThatIsNoImageIsAnErrorAndIsNotCached()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        QTemporaryDir directory;
        SubsonicClient client(ServerProfile{server.url(), server.user}, server.password, &m_transport);
        CoverArtCache cache(&client, &m_transport, directory.path(), nullptr);

        Capture<QByteArray> capture;
        cache.request(QStringLiteral("none-1"), 256, this, capture.callback());
        QTRY_VERIFY(capture.done());
        QVERIFY(!capture.result().ok());
        QCOMPARE(int(capture.result().error().kind), int(ApiError::Kind::Server));
        QVERIFY(!QFile::exists(cache.cachePath(QStringLiteral("none-1"), 256)));
    }

    void errorDocumentWithStatus200IsNotCached_data()
    {
        QTest::addColumn<QByteArray>("contentType");
        QTest::addColumn<QByteArray>("body");
        const QByteArray json = R"({"subsonic-response":{"status":"failed","version":"1.16.1","error":{"code":70,"message":"Artwork not found"}}})";
        const QByteArray xml = R"(<subsonic-response status="failed"><error code="70" message="Artwork not found"/></subsonic-response>)";
        QTest::newRow("json") << QByteArray("application/json") << json;
        QTest::newRow("application xml") << QByteArray("application/xml") << xml;
        QTest::newRow("text xml") << QByteArray("text/xml") << xml;
    }

    void errorDocumentWithStatus200IsNotCached()
    {
        QFETCH(QByteArray, contentType);
        QFETCH(QByteArray, body);
        MockHttpServer server;
        server.setHandler([&](const MockRequest &) {
            MockResponse response;
            response.contentType = contentType;
            response.body = body;
            return response;
        });
        QVERIFY(server.start());
        QTemporaryDir directory;
        SubsonicClient client(ServerProfile{server.url(), QStringLiteral("ann")}, QStringLiteral("x"), &m_transport);
        CoverArtCache cache(&client, &m_transport, directory.path(), nullptr);

        Capture<QByteArray> capture;
        cache.request(QStringLiteral("al-1"), 256, this, capture.callback());
        QTRY_VERIFY(capture.done());
        QVERIFY(!capture.result().ok());
        QVERIFY(!QFile::exists(cache.cachePath(QStringLiteral("al-1"), 256)));
    }

    void emptyIdIsNotRequested()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        QTemporaryDir directory;
        SubsonicClient client(ServerProfile{server.url(), server.user}, server.password, &m_transport);
        CoverArtCache cache(&client, &m_transport, directory.path(), nullptr);

        Capture<QByteArray> capture;
        cache.request(QString(), 256, this, capture.callback());
        QTRY_VERIFY(capture.done());
        QVERIFY(!capture.result().ok());
        QCOMPARE(server.hits(QStringLiteral("/rest/getCoverArt")), 0);
    }

    void networkErrorIsReported()
    {
        QUrl url;
        {
            FakeNavidrome server(1, 1, 1);
            QVERIFY(server.start());
            url = server.url();
        }
        QTemporaryDir directory;
        SubsonicClient client(ServerProfile{url, QStringLiteral("ann")}, QStringLiteral("x"), &m_transport);
        CoverArtCache cache(&client, &m_transport, directory.path(), nullptr);
        Capture<QByteArray> capture;
        cache.request(QStringLiteral("al-1"), 256, this, capture.callback());
        QTRY_VERIFY(capture.done());
        QCOMPARE(int(capture.result().error().kind), int(ApiError::Kind::Network));
    }

    void idCannotLeaveTheCacheDirectory()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        QTemporaryDir directory;
        SubsonicClient client(ServerProfile{server.url(), server.user}, server.password, &m_transport);
        CoverArtCache cache(&client, &m_transport, directory.path(), nullptr);
        const QString path = cache.cachePath(QStringLiteral("../../etc/passwd"), 1);
        QVERIFY(path.startsWith(directory.path() + QLatin1Char('/')));
        QVERIFY(!path.mid(directory.path().size() + 1).contains(QLatin1Char('/')));
    }

    void callbackDoesNotRunAfterTheContextIsDeleted()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        QTemporaryDir directory;
        SubsonicClient client(ServerProfile{server.url(), server.user}, server.password, &m_transport);
        CoverArtCache cache(&client, &m_transport, directory.path(), nullptr);

        bool called = false;
        auto *context = new QObject;
        cache.request(QStringLiteral("al-al0-0"), 256, context, [&called](ApiResult<QByteArray>) {
            called = true;
        });
        delete context;
        QTRY_COMPARE(server.hits(QStringLiteral("/rest/getCoverArt")), 1);
        QTest::qWait(100);
        QVERIFY(!called);
    }
};

QTEST_MAIN(TestCoverArtCache)
#include "tst_coverartcache.moc"
