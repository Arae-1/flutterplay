// SPDX-License-Identifier: GPL-3.0-or-later
// These tests use the fake server only. No test talks to a real server.
#include "core/library/homeliststore.h"
#include "testing/fakenavidrome.h"
#include "testing/memorycredentialstore.h"
#include "ui/glue/homealbumlist.h"
#include "ui/glue/session.h"

#include <KLocalizedString>

#include <QDateTime>
#include <QSignalSpy>
#include <QSqlQuery>
#include <QTemporaryDir>
#include <QTest>

using namespace Araeplay;
using namespace Araeplay::Testing;

class TestHomeAlbumList : public QObject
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

    /// The number of calls of getAlbumList2 for one type.
    static int callsOf(const FakeNavidrome &server, const QString &type)
    {
        int calls = 0;
        for (const QString &call : server.albumListCalls) {
            calls += call.startsWith(type + QLatin1Char(' ')) ? 1 : 0;
        }
        return calls;
    }

    static QStringList idsOf(const HomeAlbumList &list)
    {
        QStringList ids;
        for (int row = 0; row < list.rowCount(); ++row) {
            ids.append(list.item(row).value<Album>().id);
        }
        return ids;
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
    }

    void theTypeGoesToTheServerWithTheSizeAndTheListShows()
    {
        FakeNavidrome server(3, 2, 2);
        QVERIFY(server.start());
        server.recentAlbumIds = {QStringLiteral("al2-1"), QStringLiteral("al0-0")};
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);

        HomeAlbumList list;
        list.setSession(&session);
        list.setKind(QStringLiteral("recent"));
        QTRY_COMPARE(idsOf(list), (QStringList{QStringLiteral("al2-1"), QStringLiteral("al0-0")}));
        QVERIFY(list.isLoaded());
        QCOMPARE(callsOf(server, QStringLiteral("recent")), 1);
        QVERIFY(server.albumListCalls.contains(QStringLiteral("recent %1 0").arg(HomeAlbumList::kSize)));
        QCOMPARE(list.count(), 2);

        // The roles are the properties of the album, and the item is an album value.
        QCOMPARE(list.data(list.index(0), Qt::UserRole + Album::staticMetaObject.indexOfProperty("name") ).toString(), QStringLiteral("Album 0002-1"));
        QCOMPARE(list.item(0).value<Album>().artistId, QStringLiteral("ar2"));
        QVERIFY(!list.item(5).isValid());
    }

    void theNewestListHasTheLastAddedAlbumFirstAndAnEmptyListStaysEmpty()
    {
        FakeNavidrome server(2, 2, 1);
        QVERIFY(server.start());
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);

        HomeAlbumList newest;
        newest.setSession(&session);
        newest.setKind(QStringLiteral("newest"));
        QTRY_COMPARE(newest.count(), 4);
        QCOMPARE(idsOf(newest).first(), QStringLiteral("al1-1"));

        // A user who played nothing has empty lists.
        HomeAlbumList frequent;
        frequent.setSession(&session);
        frequent.setKind(QStringLiteral("frequent"));
        QTRY_VERIFY(frequent.isLoaded());
        QTRY_COMPARE(callsOf(server, QStringLiteral("frequent")), 1);
        QTRY_VERIFY(!frequent.isLoading());
        QCOMPARE(frequent.count(), 0);
    }

    void aCurrentListIsNotAskedForAgainAndRefreshAsksAtOnce()
    {
        FakeNavidrome server(3, 2, 1);
        QVERIFY(server.start());
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);

        {
            HomeAlbumList list;
            list.setSession(&session);
            list.setKind(QStringLiteral("random"));
            QTRY_COMPARE(list.count(), 6);
            QCOMPARE(callsOf(server, QStringLiteral("random")), 1);
        }
        // The page opens again: the cache has the list and it is current.
        HomeAlbumList again;
        again.setSession(&session);
        again.setKind(QStringLiteral("random"));
        QTRY_VERIFY(again.isLoaded());
        QCOMPARE(again.count(), 6);
        QTest::qWait(100);
        QCOMPARE(callsOf(server, QStringLiteral("random")), 1);

        // The refresh button asks the server for other albums.
        const QStringList before = idsOf(again);
        again.refresh();
        QTRY_COMPARE(callsOf(server, QStringLiteral("random")), 2);
        QTRY_VERIFY(!again.isLoading());
        QVERIFY(idsOf(again) != before);
        QCOMPARE(again.count(), 6);
    }

    void aListThatIsTooOldIsAskedForAgain()
    {
        FakeNavidrome server(2, 2, 1);
        QVERIFY(server.start());
        server.recentAlbumIds = {QStringLiteral("al0-0")};
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);
        {
            HomeAlbumList list;
            list.setSession(&session);
            list.setKind(QStringLiteral("recent"));
            QTRY_COMPARE(list.count(), 1);
        }
        // The user played more. The lifetime of the list has passed: the table holds an old time.
        server.recentAlbumIds = {QStringLiteral("al1-1"), QStringLiteral("al0-0")};
        const qint64 old = QDateTime::currentMSecsSinceEpoch() - HomeAlbumList::lifetimeMs(QStringLiteral("recent")) - 1000;
        bool stored = false;
        session.library()->run<bool>(
            [old](LibraryStore &store) {
                QSqlQuery query(store.connection());
                return query.exec(QStringLiteral("UPDATE home_list_state SET fetched_at = %1").arg(old));
            },
            this,
            [&stored](bool done) {
                stored = done;
            });
        QTRY_VERIFY(stored);

        HomeAlbumList list;
        list.setSession(&session);
        list.setKind(QStringLiteral("recent"));
        QTRY_COMPARE(list.count(), 2);
        QCOMPARE(callsOf(server, QStringLiteral("recent")), 2);
    }

    void offlineModeSendsNoRequestAndShowsTheCachedList()
    {
        FakeNavidrome server(3, 2, 1);
        QVERIFY(server.start());
        server.recentAlbumIds = {QStringLiteral("al0-0"), QStringLiteral("al1-1")};
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);
        HomeAlbumList list;
        list.setSession(&session);
        list.setKind(QStringLiteral("recent"));
        QTRY_COMPARE(list.count(), 2);

        // Offline mode shows only the albums that are ready offline. This library has no pin, so no album is ready.
        const int calls = server.albumListCalls.size();
        QVERIFY(session.offlineMode()->setManualOffline(true));
        QTRY_COMPARE(list.count(), 0);
        QVERIFY(list.isLoaded());
        list.refresh();
        QTest::qWait(200);
        QCOMPARE(server.albumListCalls.size(), calls);
        QVERIFY(!list.isLoading());

        // The way back to online mode reads the cached list again. It is current, so no request goes out.
        session.offlineMode()->goOnline();
        QTRY_COMPARE(list.count(), 2);
        QCOMPARE(callsOf(server, QStringLiteral("recent")), 1);
    }

    void aPageOfflineFromTheStartShowsTheCacheOfTheLastRun()
    {
        // This test needs its own folders: a session loads the first profile of the folder.
        QTemporaryDir data;
        QTemporaryDir cache;
        FakeNavidrome server(2, 2, 1);
        QVERIFY(server.start());
        server.frequentAlbumIds = {QStringLiteral("al1-0")};
        {
            Session session(data.path(), cache.path(), &m_credentials);
            connectAndSync(session, server);
            HomeAlbumList list;
            list.setSession(&session);
            list.setKind(QStringLiteral("frequent"));
            QTRY_COMPARE(list.count(), 1);
            // Wait until the list is in the database.
            QTest::qWait(300);
        }
        // A new session finds a server that does not answer.
        server.http().stop();
        Session second(data.path(), cache.path(), &m_credentials);
        second.start();
        QTRY_COMPARE_WITH_TIMEOUT(second.state(), Session::Ready, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(second.offlineMode()->isOffline(), 15'000);
        const int calls = server.albumListCalls.size();
        HomeAlbumList list;
        list.setSession(&second);
        list.setKind(QStringLiteral("frequent"));
        QTRY_VERIFY(list.isLoaded());
        QTest::qWait(200);
        QCOMPARE(server.albumListCalls.size(), calls);
        // The album is not ready offline, so the offline list is empty. The cache itself holds the list.
        QCOMPARE(list.count(), 0);
        int stored = -1;
        second.library()->run<int>(
            [](LibraryStore &store) {
                return int(HomeListStore(store).load(QStringLiteral("frequent")).albums.size());
            },
            this,
            [&stored](int size) {
                stored = size;
            });
        QTRY_COMPARE(stored, 1);
    }

    void aFailedRequestKeepsTheRows()
    {
        FakeNavidrome server(2, 2, 1);
        QVERIFY(server.start());
        server.recentAlbumIds = {QStringLiteral("al0-0")};
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);
        HomeAlbumList list;
        list.setSession(&session);
        list.setKind(QStringLiteral("recent"));
        QTRY_COMPARE(list.count(), 1);

        server.failingEndpoint = QStringLiteral("getAlbumList2");
        list.refresh();
        QTRY_COMPARE(callsOf(server, QStringLiteral("recent")), 1);
        QTRY_VERIFY(!list.isLoading());
        QCOMPARE(list.count(), 1);
    }

    void anotherServerGetsAnEmptyList()
    {
        FakeNavidrome server(2, 2, 1);
        QVERIFY(server.start());
        server.recentAlbumIds = {QStringLiteral("al0-0")};
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);
        HomeAlbumList list;
        list.setSession(&session);
        list.setKind(QStringLiteral("recent"));
        QTRY_COMPARE(list.count(), 1);
        session.forgetServer();
        QTRY_COMPARE(list.count(), 0);
    }
};

QTEST_GUILESS_MAIN(TestHomeAlbumList)
#include "tst_homealbumlist.moc"
