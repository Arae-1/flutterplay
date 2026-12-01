// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_homealbumlist.cpp to the Rust object HomeAlbumList (crate flutterplay_desktop, module
// home_album_list). The core runs as in the application: the Rust Backend connects to the fake server. The case names are the same as in
// the C++ test. Each case has its own folders, so no case reads the cache of another one.
#include "flutterplay_desktop/src/backend.cxxqt.h"
#include "flutterplay_desktop/src/home_album_list.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "ui/shim/recordsdata.h"
#include "testing/fakenavidrome.h"
#include "testing/metaobjectdump.h"

#include <KLocalizedString>

#include <QDateTime>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QTemporaryDir>
#include <QTest>

#include <memory>
#include <string>

using namespace Flutterplay;
using namespace Flutterplay::Testing;

namespace
{
using State = Backend::BackendState;

/// The number of albums that one request asks for (HomeAlbumList::kSize in C++).
constexpr int kSize = 20;

/// The lifetime of the cached list "recent" (one minute). The core keeps the same rule.
constexpr qint64 kRecentLifetimeMs = 60'000;

void connectConfirmed(Backend &session, const QString &url, const QString &userName, const QString &password)
{
    session.connectToServer(QString(), url, userName, password);
    session.confirmPlainHttp();
}

/// The number of calls of getAlbumList2 for one type.
int callsOf(const FakeNavidrome &server, const QString &type)
{
    int calls = 0;
    for (const QString &call : server.albumListCalls) {
        calls += call.startsWith(type + QLatin1Char(' ')) ? 1 : 0;
    }
    return calls;
}

QStringList idsOf(const Rust::HomeAlbumList &list)
{
    QStringList ids;
    for (int row = 0; row < list.rowCount(QModelIndex()); ++row) {
        ids.append(list.item(row).value<Album>().id);
    }
    return ids;
}
} // namespace

class TestHomeAlbumListRs : public QObject
{
    Q_OBJECT

private:
    std::unique_ptr<QTemporaryDir> m_data;
    std::unique_ptr<QTemporaryDir> m_cache;
    ::rust::Box<TestWallet> m_wallet = new_test_wallet();
    std::unique_ptr<Backend> m_session;

    /// Start the core of the test application on the folders of the case, and wait until the first sync ends.
    void startApp(FakeNavidrome &server)
    {
        stop_test_app();
        const std::string data = m_data->path().toStdString();
        const std::string cache = m_cache->path().toStdString();
        prepare_test_app(::rust::Str(data), ::rust::Str(cache), *m_wallet);
        m_session = std::make_unique<Backend>();
        m_session->start();
        connectConfirmed(*m_session, server.url().toString(), server.user, server.password);
        QTRY_COMPARE_WITH_TIMEOUT(m_session->getState(), State::Ready, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(!m_session->getSyncing(), 30'000);
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
    }

    void init()
    {
        m_data = std::make_unique<QTemporaryDir>();
        m_cache = std::make_unique<QTemporaryDir>();
        m_wallet->clear();
        m_wallet->set_failure(::rust::Str(""));
        m_wallet->set_silent(false);
    }

    void cleanup()
    {
        m_session.reset();
        stop_test_app();
    }

    void theTypeGoesToTheServerWithTheSizeAndTheListShows()
    {
        FakeNavidrome server(3, 2, 2);
        QVERIFY(server.start());
        server.recentAlbumIds = {QStringLiteral("al2-1"), QStringLiteral("al0-0")};
        startApp(server);

        Rust::HomeAlbumList list;
        list.setSession(m_session.get());
        list.setKind(QStringLiteral("recent"));
        QTRY_COMPARE(idsOf(list), (QStringList{QStringLiteral("al2-1"), QStringLiteral("al0-0")}));
        QVERIFY(list.getLoaded());
        QCOMPARE(callsOf(server, QStringLiteral("recent")), 1);
        QVERIFY(server.albumListCalls.contains(QStringLiteral("recent %1 0").arg(kSize)));
        QCOMPARE(list.getCount(), 2);

        // The roles are the properties of the album, and the item is an album value.
        QCOMPARE(list.data(list.index(0, 0, QModelIndex()), Qt::UserRole + Album::staticMetaObject.indexOfProperty("name")).toString(),
                 QStringLiteral("Album 0002-1"));
        QCOMPARE(list.item(0).value<Album>().artistId, QStringLiteral("ar2"));
        QVERIFY(!list.item(5).isValid());
    }

    void theNewestListHasTheLastAddedAlbumFirstAndAnEmptyListStaysEmpty()
    {
        FakeNavidrome server(2, 2, 1);
        QVERIFY(server.start());
        startApp(server);

        Rust::HomeAlbumList newest;
        newest.setSession(m_session.get());
        newest.setKind(QStringLiteral("newest"));
        QTRY_COMPARE(newest.getCount(), 4);
        QCOMPARE(idsOf(newest).first(), QStringLiteral("al1-1"));

        // A user who played nothing has empty lists.
        Rust::HomeAlbumList frequent;
        frequent.setSession(m_session.get());
        frequent.setKind(QStringLiteral("frequent"));
        QTRY_VERIFY(frequent.getLoaded());
        QTRY_COMPARE(callsOf(server, QStringLiteral("frequent")), 1);
        QTRY_VERIFY(!frequent.getLoading());
        QCOMPARE(frequent.getCount(), 0);
    }

    void aCurrentListIsNotAskedForAgainAndRefreshAsksAtOnce()
    {
        FakeNavidrome server(3, 2, 1);
        QVERIFY(server.start());
        startApp(server);

        {
            Rust::HomeAlbumList list;
            list.setSession(m_session.get());
            list.setKind(QStringLiteral("random"));
            QTRY_COMPARE(list.getCount(), 6);
            QCOMPARE(callsOf(server, QStringLiteral("random")), 1);
        }
        // The page opens again: the cache has the list and it is current.
        Rust::HomeAlbumList again;
        again.setSession(m_session.get());
        again.setKind(QStringLiteral("random"));
        QTRY_VERIFY(again.getLoaded());
        QCOMPARE(again.getCount(), 6);
        QTest::qWait(100);
        QCOMPARE(callsOf(server, QStringLiteral("random")), 1);

        // The refresh button asks the server for other albums.
        const QStringList before = idsOf(again);
        again.refresh();
        QTRY_COMPARE(callsOf(server, QStringLiteral("random")), 2);
        QTRY_VERIFY(!again.getLoading());
        QVERIFY(idsOf(again) != before);
        QCOMPARE(again.getCount(), 6);
    }

    void aListThatIsTooOldIsAskedForAgain()
    {
        FakeNavidrome server(2, 2, 1);
        QVERIFY(server.start());
        server.recentAlbumIds = {QStringLiteral("al0-0")};
        startApp(server);
        {
            Rust::HomeAlbumList list;
            list.setSession(m_session.get());
            list.setKind(QStringLiteral("recent"));
            QTRY_COMPARE(list.getCount(), 1);
        }
        // The user played more. The lifetime of the list has passed: the table holds an old time.
        server.recentAlbumIds = {QStringLiteral("al1-1"), QStringLiteral("al0-0")};
        const qint64 old = QDateTime::currentMSecsSinceEpoch() - kRecentLifetimeMs - 1000;
        QVERIFY(home_list_age(::rust::Str("recent"), old));

        Rust::HomeAlbumList list;
        list.setSession(m_session.get());
        list.setKind(QStringLiteral("recent"));
        QTRY_COMPARE(list.getCount(), 2);
        QCOMPARE(callsOf(server, QStringLiteral("recent")), 2);
    }

    void offlineModeSendsNoRequestAndShowsTheCachedList()
    {
        FakeNavidrome server(3, 2, 1);
        QVERIFY(server.start());
        server.recentAlbumIds = {QStringLiteral("al0-0"), QStringLiteral("al1-1")};
        startApp(server);
        Rust::HomeAlbumList list;
        list.setSession(m_session.get());
        list.setKind(QStringLiteral("recent"));
        QTRY_COMPARE(list.getCount(), 2);

        // Offline mode shows only the albums that are ready offline. This library has no pin, so no album is ready.
        const int calls = server.albumListCalls.size();
        QVERIFY(m_session->offlineModeOf()->setManualOffline(true));
        QTRY_COMPARE(list.getCount(), 0);
        QVERIFY(list.getLoaded());
        list.refresh();
        QTest::qWait(200);
        QCOMPARE(server.albumListCalls.size(), calls);
        QVERIFY(!list.getLoading());

        // The way back to online mode reads the cached list again. It is current, so no request goes out.
        m_session->offlineModeOf()->goOnline();
        QTRY_COMPARE(list.getCount(), 2);
        QCOMPARE(callsOf(server, QStringLiteral("recent")), 1);
    }

    void aPageOfflineFromTheStartShowsTheCacheOfTheLastRun()
    {
        FakeNavidrome server(2, 2, 1);
        QVERIFY(server.start());
        server.frequentAlbumIds = {QStringLiteral("al1-0")};
        startApp(server);
        {
            Rust::HomeAlbumList list;
            list.setSession(m_session.get());
            list.setKind(QStringLiteral("frequent"));
            QTRY_COMPARE(list.getCount(), 1);
            // Wait until the list is in the database.
            QTest::qWait(300);
        }
        // A new session finds a server that does not answer. The same folders hold the cache of the last run.
        m_session.reset();
        stop_test_app();
        server.http().stop();
        const std::string data = m_data->path().toStdString();
        const std::string cache = m_cache->path().toStdString();
        prepare_test_app(::rust::Str(data), ::rust::Str(cache), *m_wallet);
        m_session = std::make_unique<Backend>();
        m_session->start();
        QTRY_COMPARE_WITH_TIMEOUT(m_session->getState(), State::Ready, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(m_session->offlineModeOf()->getOffline(), 15'000);
        const int calls = server.albumListCalls.size();
        Rust::HomeAlbumList list;
        list.setSession(m_session.get());
        list.setKind(QStringLiteral("frequent"));
        QTRY_VERIFY(list.getLoaded());
        QTest::qWait(200);
        QCOMPARE(server.albumListCalls.size(), calls);
        // The album is not ready offline, so the offline list is empty. The cache itself holds the list.
        QCOMPARE(list.getCount(), 0);
        QCOMPARE(home_list_count(::rust::Str("frequent")), 1);
    }

    void aFailedRequestKeepsTheRows()
    {
        FakeNavidrome server(2, 2, 1);
        QVERIFY(server.start());
        server.recentAlbumIds = {QStringLiteral("al0-0")};
        startApp(server);
        Rust::HomeAlbumList list;
        list.setSession(m_session.get());
        list.setKind(QStringLiteral("recent"));
        QTRY_COMPARE(list.getCount(), 1);

        server.failingEndpoint = QStringLiteral("getAlbumList2");
        list.refresh();
        QTRY_COMPARE(callsOf(server, QStringLiteral("recent")), 1);
        QTRY_VERIFY(!list.getLoading());
        QCOMPARE(list.getCount(), 1);
    }

    /// The Rust object has the contract of the C++ class (HomeAlbumList.json: the properties, the methods, and the roles). The
    /// registration is in qmltypes.h and tst_qmlcontract.
    void theContractOfHomeAlbumListStaysTheSame()
    {
        QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/HomeAlbumList.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "HomeAlbumList.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        Rust::HomeAlbumList list;
        QJsonObject actual = Testing::dumpContract(Rust::HomeAlbumList::staticMetaObject);
        actual.insert(QStringLiteral("roles"), Testing::dumpRoles(list));
        const QByteArray actualText = QJsonDocument(actual).toJson();
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }

    void anotherServerGetsAnEmptyList()
    {
        FakeNavidrome server(2, 2, 1);
        QVERIFY(server.start());
        server.recentAlbumIds = {QStringLiteral("al0-0")};
        startApp(server);
        Rust::HomeAlbumList list;
        list.setSession(m_session.get());
        list.setKind(QStringLiteral("recent"));
        QTRY_COMPARE(list.getCount(), 1);
        m_session->forgetServer();
        QTRY_COMPARE(list.getCount(), 0);
    }

    void libraryRefreshInvalidatesTheNewestCacheAndReloads()
    {
        FakeNavidrome server(2, 2, 1);
        QVERIFY(server.start());
        startApp(server);
        Rust::HomeAlbumList newest;
        newest.setSession(m_session.get());
        newest.setKind(QStringLiteral("newest"));
        QTRY_COMPARE(newest.getCount(), 4);
        QCOMPARE(callsOf(server, QStringLiteral("newest")), 1);

        // A forced library refresh expires the 5-minute newest cache and reloads mounted HomeAlbumList instances.
        m_session->refresh(true);
        QTRY_COMPARE(callsOf(server, QStringLiteral("newest")), 2);
        QTRY_VERIFY(!newest.getLoading());
        QCOMPARE(newest.getCount(), 4);
    }
};

QTEST_GUILESS_MAIN(TestHomeAlbumListRs)
#include "tst_homealbumlist.moc"
