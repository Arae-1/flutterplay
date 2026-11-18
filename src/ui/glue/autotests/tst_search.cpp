// SPDX-License-Identifier: GPL-3.0-or-later
// These tests use the fake server only. No test talks to a real server.
#include "testing/fakenavidrome.h"
#include "testing/memorycredentialstore.h"
#include "ui/glue/search.h"
#include "ui/glue/session.h"

#include <KLocalizedString>

#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

using namespace Araeplay;
using namespace Araeplay::Testing;

class TestSearch : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    MemoryCredentialStore m_credentials;

    static void connectAndSync(Session &session, FakeNavidrome &server)
    {
        session.start();
        session.connectToServer(QString(), server.url().toString(), server.user, server.password);
        session.confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(session.state(), Session::Ready, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(!session.isSyncing(), 30'000);
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
    }

    void findsArtistsAlbumsAndSongs()
    {
        FakeNavidrome server(3, 2, 2);
        QVERIFY(server.start());
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);
        Search search(&session);
        QCOMPARE(search.state(), Search::Idle);

        QSignalSpy states(&search, &Search::stateChanged);
        search.search(QStringLiteral("  0001  "));
        QCOMPARE(search.state(), Search::Searching);
        QTRY_COMPARE(search.state(), Search::Done);
        QCOMPARE(search.query(), QStringLiteral("0001"));
        QCOMPARE(search.artists().size(), 1);
        QCOMPARE(search.albums().size(), 2);
        QCOMPARE(search.songs().size(), 4);
        QCOMPARE(search.artists().constFirst().value<Artist>().id, QStringLiteral("ar1"));
        QCOMPARE(search.albums().constFirst().value<Album>().artistId, QStringLiteral("ar1"));
        QCOMPARE(search.songs().constFirst().value<Song>().artistId, QStringLiteral("ar1"));
        // The search only reads: it asks for search3 and for nothing else.
        QCOMPARE(server.hits(QStringLiteral("/rest/search3")), 1);

        // A text without matches gives empty lists, not an error.
        search.search(QStringLiteral("zzz"));
        QTRY_COMPARE(search.state(), Search::Done);
        QVERIFY(search.artists().isEmpty());
        QVERIFY(search.albums().isEmpty());
        QVERIFY(search.songs().isEmpty());
    }

    void textOfOnlySpacesClearsTheResults()
    {
        FakeNavidrome server(2, 1, 1);
        QVERIFY(server.start());
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);
        Search search(&session);
        search.search(QStringLiteral("Artist"));
        QTRY_COMPARE(search.state(), Search::Done);
        QCOMPARE(search.artists().size(), 2);

        const int hits = server.hits(QStringLiteral("/rest/search3"));
        search.search(QStringLiteral("   "));
        QCOMPARE(search.state(), Search::Idle);
        QVERIFY(search.query().isEmpty());
        QVERIFY(search.artists().isEmpty());
        QCOMPARE(server.hits(QStringLiteral("/rest/search3")), hits);
    }

    void aNewSearchReplacesTheRunningSearch()
    {
        FakeNavidrome server(3, 1, 1);
        QVERIFY(server.start());
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);
        Search search(&session);
        search.search(QStringLiteral("Artist 0000"));
        search.search(QStringLiteral("Artist 0002"));
        QTRY_COMPARE(search.state(), Search::Done);
        QTest::qWait(200);
        QCOMPARE(search.query(), QStringLiteral("Artist 0002"));
        QCOMPARE(search.artists().size(), 1);
        QCOMPARE(search.artists().constFirst().value<Artist>().id, QStringLiteral("ar2"));
    }

    void anErrorOfTheServerGivesAMessageAndKeepsNoResults()
    {
        FakeNavidrome server(2, 1, 1);
        QVERIFY(server.start());
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);
        Search search(&session);
        server.failingEndpoint = QStringLiteral("search3");
        search.search(QStringLiteral("Artist"));
        QTRY_COMPARE(search.state(), Search::Failed);
        QVERIFY(!search.errorMessage().isEmpty());
        QVERIFY(search.artists().isEmpty());

        // The next search clears the error.
        server.failingEndpoint.clear();
        search.search(QStringLiteral("Artist"));
        QTRY_COMPARE(search.state(), Search::Done);
        QVERIFY(search.errorMessage().isEmpty());
        QCOMPARE(search.artists().size(), 2);
    }

    void searchWithoutServerDoesNothing()
    {
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        Search search(&session);
        search.search(QStringLiteral("Artist"));
        QCOMPARE(search.state(), Search::Idle);
    }

    void theOrderOfTheSongsFollowsTheSortOrderWithoutANewSearch()
    {
        FakeNavidrome server(3, 2, 3);
        QVERIFY(server.start());
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);
        Search search(&session);
        search.search(QStringLiteral("0001"));
        QTRY_COMPARE(search.state(), Search::Done);
        const auto ids = [&search]() {
            QStringList result;
            for (const QVariant &song : search.songs()) {
                result.append(song.value<Song>().id);
            }
            return result;
        };
        const QStringList serverOrder = ids();
        QCOMPARE(serverOrder.size(), 6);
        QCOMPARE(search.songSort(), SortSpec());
        QSignalSpy changes(&search, &Search::resultsChanged);

        search.setSongSort(SortSpec{SortField::Title, true});
        QStringList descending = serverOrder;
        std::sort(descending.begin(), descending.end(), std::greater<QString>());
        QCOMPARE(ids(), descending);
        QCOMPARE(changes.size(), 1);
        // The sort sends no new request.
        QCOMPARE(server.hits(QStringLiteral("/rest/search3")), 1);

        search.setSongSort(SortSpec{SortField::Relevance, false});
        QCOMPARE(ids(), serverOrder);
    }
};

QTEST_MAIN(TestSearch)
#include "tst_search.moc"
