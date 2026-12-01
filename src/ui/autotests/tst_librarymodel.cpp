// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/core/library/autotests/tst_librarymodel.cpp to the Rust object LibraryModel (crate flutterplay_desktop, module
// library_model). The core runs as in the application: the Rust Backend connects to the fake server, and the test seeds the library
// through a second connection to the library file (testing.rs). The case names are the same as in the C++ test. The first case
// (theQueryOfAListTakesTheKeysOfThePage) tests a function without a QObject: it is the cargo test of the same name in
// flutterplay_desktop_logic::song_query.
#include "flutterplay_desktop/src/backend.cxxqt.h"
#include "flutterplay_desktop/src/library_model.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "ui/shim/recordsdata.h"
#include "testing/fakenavidrome.h"

#include <KLocalizedString>

#include <QAbstractItemModelTester>
#include <QDir>
#include <QElapsedTimer>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <memory>
#include <string>

using namespace Flutterplay;
using namespace Flutterplay::Testing;

namespace
{
using State = Backend::BackendState;

/// The number of rows for each request (LibraryModel::kPageSize in C++).
constexpr int kPageSize = 100;

::rust::Box<TestWallet> makeWallet()
{
    return new_test_wallet();
}

void connectConfirmed(Backend &session, const QString &url, const QString &userName, const QString &password)
{
    session.connectToServer(QString(), url, userName, password);
    session.confirmPlainHttp();
}

/// Load all pages of the model.
void loadAll(Rust::LibraryModel &model)
{
    QElapsedTimer timer;
    timer.start();
    while (timer.elapsed() < 10'000) {
        if (model.canFetchMore(QModelIndex())) {
            model.fetchMore(QModelIndex());
        } else if (!model.getLoading()) {
            return;
        }
        QTest::qWait(2);
    }
}
} // namespace

class TestLibraryModelRs : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    ::rust::Box<TestWallet> m_wallet = makeWallet();
    std::unique_ptr<Backend> m_session;

    /// Start the core of the test application with the fake server, and wait for the first sync. The sync fills the library with the
    /// content of the fake server. The test then removes that content, so each case starts with an empty library.
    void startLibrary(FakeNavidrome &server)
    {
        stop_test_app();
        const std::string data = m_data.path().toStdString();
        const std::string cache = m_cache.path().toStdString();
        prepare_test_app(::rust::Str(data), ::rust::Str(cache), *m_wallet);
        m_session = std::make_unique<Backend>();
        m_session->start();
        connectConfirmed(*m_session, server.url().toString(), server.user, server.password);
        QTRY_COMPARE_WITH_TIMEOUT(m_session->getState(), State::Ready, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(!m_session->getSyncing() && m_session->getLastSyncTime().isValid(), 30'000);
        QVERIFY(library_prune());
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
    }

    void init()
    {
        // Each case starts with no profile, as the C++ test opens a new library in init().
        stop_test_app();
        QDir(m_data.path()).removeRecursively();
        QDir(m_cache.path()).removeRecursively();
        m_wallet->clear();
        m_wallet->set_failure(::rust::Str(""));
        m_wallet->set_silent(false);
    }

    void cleanup()
    {
        m_session.reset();
        stop_test_app();
    }

    void withoutALibraryNothingCanBeFetched()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        startLibrary(server);
        Rust::LibraryModel model;
        QVERIFY(!model.canFetchMore(QModelIndex()));
        QCOMPARE(model.rowCount(QModelIndex()), 0);
    }

    void emptyLibraryEndsAfterOnePage()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        startLibrary(server);
        Rust::LibraryModel model;
        model.setLibrary(m_session->libraryOf());
        QVERIFY(model.canFetchMore(QModelIndex()));
        QCOMPARE(model.getTotalCount(), -1);
        loadAll(model);
        QCOMPARE(model.getTotalCount(), 0);
        QVERIFY(!model.canFetchMore(QModelIndex()));
    }

    void rowsComeInPages()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        startLibrary(server);
        QVERIFY(library_seed_songs(0, 250, "al", false));
        Rust::LibraryModel model;
        model.setEntity(QStringLiteral("song"));
        model.setLibrary(m_session->libraryOf());
        QVERIFY(model.canFetchMore(QModelIndex()));
        model.fetchMore(QModelIndex());
        QVERIFY(model.getLoading());
        QVERIFY(!model.canFetchMore(QModelIndex()));
        QTRY_COMPARE(model.rowCount(QModelIndex()), 100);
        QCOMPARE(model.getTotalCount(), 250);
        QVERIFY(!model.getLoading());
        model.fetchMore(QModelIndex());
        QTRY_COMPARE(model.rowCount(QModelIndex()), 200);
        model.fetchMore(QModelIndex());
        QTRY_COMPARE(model.rowCount(QModelIndex()), 250);
        QVERIFY(!model.canFetchMore(QModelIndex()));
    }

    void dataComesFromTheRecordProperties()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        startLibrary(server);
        QVERIFY(library_seed_song(7, "al", false, 0));
        Rust::LibraryModel model;
        model.setEntity(QStringLiteral("song"));
        model.setLibrary(m_session->libraryOf());
        loadAll(model);
        QCOMPARE(model.rowCount(QModelIndex()), 1);
        const QHash<int, QByteArray> roles = model.roleNames();
        const int titleRole = roles.key("title");
        const int durationRole = roles.key("durationMs");
        const int starredRole = roles.key("starred");
        QVERIFY(titleRole != 0);
        QCOMPARE(model.data(model.index(0, 0, QModelIndex()), titleRole).toString(), QStringLiteral("Title 0007"));
        QCOMPARE(model.data(model.index(0, 0, QModelIndex()), durationRole).toLongLong(), 7000);
        QCOMPARE(model.data(model.index(0, 0, QModelIndex()), starredRole).toBool(), false);
        QCOMPARE(model.item(0).value<Song>().id, QStringLiteral("s0007"));
        QVERIFY(!model.item(5).isValid());
    }

    void changingTheEntityChangesTheRoles()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        startLibrary(server);
        QVERIFY(library_seed_album_blue());
        QVERIFY(library_seed_song(1, "al", false, 0));
        Rust::LibraryModel model;
        QAbstractItemModelTester tester(&model);
        model.setLibrary(m_session->libraryOf());
        QCOMPARE(model.entityName(), QStringLiteral("album"));
        QVERIFY(model.roleNames().values().contains("coverArtId"));
        QVERIFY(!model.roleNames().values().contains("title"));
        loadAll(model);
        QCOMPARE(model.rowCount(QModelIndex()), 1);
        model.setEntity(QStringLiteral("song"));
        QCOMPARE(model.rowCount(QModelIndex()), 0);
        QVERIFY(model.roleNames().values().contains("title"));
        loadAll(model);
        QCOMPARE(model.rowCount(QModelIndex()), 1);
        QCOMPARE(model.item(0).value<Song>().id, QStringLiteral("s0001"));
    }

    void unknownEntityNameSelectsAlbums()
    {
        Rust::LibraryModel model;
        model.setEntity(QStringLiteral("nonsense"));
        QCOMPARE(model.entityName(), QStringLiteral("album"));
    }

    void filterChangeStartsAgain()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        startLibrary(server);
        QVERIFY(library_seed_song(1, "x", false, 0));
        QVERIFY(library_seed_song(2, "y", false, 0));
        QVERIFY(library_seed_song(3, "y", false, 0));
        Rust::LibraryModel model;
        QAbstractItemModelTester tester(&model);
        model.setEntity(QStringLiteral("song"));
        model.setLibrary(m_session->libraryOf());
        loadAll(model);
        QCOMPARE(model.rowCount(QModelIndex()), 3);
        model.setAlbumId(QStringLiteral("y"));
        QCOMPARE(model.rowCount(QModelIndex()), 0);
        loadAll(model);
        QCOMPARE(model.rowCount(QModelIndex()), 2);
        QCOMPARE(model.getTotalCount(), 2);
    }

    void answerForAnOldQueryIsDropped()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        startLibrary(server);
        QVERIFY(library_seed_song(1, "x", false, 0));
        QVERIFY(library_seed_song(2, "y", false, 0));
        Rust::LibraryModel model;
        QAbstractItemModelTester tester(&model);
        model.setEntity(QStringLiteral("song"));
        model.setLibrary(m_session->libraryOf());
        model.fetchMore(QModelIndex()); // The request is on its way ...
        model.setAlbumId(QStringLiteral("y")); // ... and the query changes before the answer arrives.
        loadAll(model);
        QCOMPARE(model.rowCount(QModelIndex()), 1);
        QCOMPARE(model.item(0).value<Song>().albumId, QStringLiteral("y"));
    }

    void starredOnlyFilter()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        startLibrary(server);
        QVERIFY(library_seed_song(1, "al", true, 0));
        QVERIFY(library_seed_song(2, "al", false, 0));
        Rust::LibraryModel model;
        model.setEntity(QStringLiteral("song"));
        model.setStarredOnly(true);
        model.setLibrary(m_session->libraryOf());
        loadAll(model);
        QCOMPARE(model.rowCount(QModelIndex()), 1);
        QCOMPARE(model.item(0).value<Song>().id, QStringLiteral("s0001"));
    }

    void playlistOwnerAndSharedFilters()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        startLibrary(server);
        QVERIFY(library_seed_playlists());
        Rust::LibraryModel model;
        QSignalSpy filterSpy(&model, &Rust::LibraryModel::filterChanged);
        model.setEntity(QStringLiteral("playlist"));
        model.setPlaylistOwner(QStringLiteral("ann"));
        QCOMPARE(model.getPlaylistOwner(), QStringLiteral("ann"));
        QVERIFY(!model.getSharedPlaylistsOnly());
        QCOMPARE(filterSpy.size(), 1);
        model.setLibrary(m_session->libraryOf());
        loadAll(model);
        QCOMPARE(model.rowCount(QModelIndex()), 1);
        QCOMPARE(model.item(0).value<Playlist>().id, QStringLiteral("p1"));
        model.setSharedPlaylistsOnly(true);
        QVERIFY(model.getSharedPlaylistsOnly());
        QCOMPARE(filterSpy.size(), 2);
        loadAll(model);
        QCOMPARE(model.rowCount(QModelIndex()), 1);
        QCOMPARE(model.item(0).value<Playlist>().id, QStringLiteral("p2"));
    }

    void newRowsAppearAfterTheLibraryChanges()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        startLibrary(server);
        QVERIFY(library_seed_song(1, "al", false, 0));
        Rust::LibraryModel model;
        QAbstractItemModelTester tester(&model);
        model.setEntity(QStringLiteral("song"));
        model.setLibrary(m_session->libraryOf());
        loadAll(model);
        QCOMPARE(model.rowCount(QModelIndex()), 1);
        QVERIFY(library_seed_song(2, "al", false, 0));
        QVERIFY(library_notify());
        QTRY_COMPARE(model.rowCount(QModelIndex()), 2);
        QCOMPARE(model.getTotalCount(), 2);
    }

    void changedValuesKeepTheRowsInPlace()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        startLibrary(server);
        QVERIFY(library_seed_song(1, "al", false, 0));
        QVERIFY(library_seed_song(2, "al", false, 0));
        Rust::LibraryModel model;
        model.setEntity(QStringLiteral("song"));
        model.setLibrary(m_session->libraryOf());
        loadAll(model);
        QSignalSpy reset(&model, &QAbstractItemModel::modelReset);
        QSignalSpy changed(&model, &QAbstractItemModel::dataChanged);
        QVERIFY(library_seed_song(1, "al", false, 5));
        QVERIFY(library_notify());
        QTRY_VERIFY(!changed.isEmpty());
        QCOMPARE(reset.size(), 0);
        QCOMPARE(model.item(0).value<Song>().rating, 5);
    }

    void libraryOfTenThousandSongsIsReadLazily()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        startLibrary(server);
        QVERIFY(library_seed_songs(0, 10'000, "al", false));
        Rust::LibraryModel model;
        model.setEntity(QStringLiteral("song"));
        model.setLibrary(m_session->libraryOf());
        model.fetchMore(QModelIndex());
        QTRY_COMPARE(model.rowCount(QModelIndex()), kPageSize);
        QCOMPARE(model.getTotalCount(), 10'000);
        // Only the first page is in memory.
        QCOMPARE(model.rowCount(QModelIndex()), 100);
    }

    void newRowsPastTheLoadedPageResetCanFetchMore()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        startLibrary(server);
        QVERIFY(library_seed_songs(0, kPageSize, "al", false));
        Rust::LibraryModel model;
        model.setEntity(QStringLiteral("song"));
        model.setLibrary(m_session->libraryOf());
        loadAll(model);
        QCOMPARE(model.rowCount(QModelIndex()), kPageSize);
        QCOMPARE(model.getTotalCount(), kPageSize);
        QVERIFY(!model.canFetchMore(QModelIndex()));

        // Seed 5 new songs that sort after the first 100 rows: the loaded page keeps the same identities,
        // but totalCount increases from 100 to 105.
        bool canFetchMoreDuringReset = false;
        connect(&model, &QAbstractItemModel::modelReset, this, [&] {
            canFetchMoreDuringReset = model.canFetchMore(QModelIndex());
        });
        QSignalSpy reset(&model, &QAbstractItemModel::modelReset);
        QVERIFY(library_seed_songs(kPageSize, 5, "al", false));
        QVERIFY(library_notify());
        QTRY_COMPARE(model.getTotalCount(), kPageSize + 5);
        QCOMPARE(reset.size(), 1);
        QVERIFY(canFetchMoreDuringReset);
        QVERIFY(model.canFetchMore(QModelIndex()));
        loadAll(model);
        QCOMPARE(model.rowCount(QModelIndex()), kPageSize + 5);
        QVERIFY(!model.canFetchMore(QModelIndex()));
    }
};

QTEST_MAIN(TestLibraryModelRs)
#include "tst_librarymodel.moc"
