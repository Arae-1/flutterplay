// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_search.cpp to the Rust object Search (crate flutterplay_desktop, module search). The core runs as in
// the application: the Rust Backend connects to the fake server. The case names are the same as in the C++ test. Each case has its own
// folders. The contract case compares the metaobject of the Rust object with Search.json.
#include "flutterplay_desktop/src/backend.cxxqt.h"
#include "flutterplay_desktop/src/search.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "ui/shim/recordsdata.h"
#include "ui/shim/sortspec.h"
#include "testing/fakenavidrome.h"
#include "testing/metaobjectdump.h"
#include "ui/shim/enums.h"

#include <KLocalizedString>

#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <algorithm>
#include <functional>
#include <memory>
#include <string>

using namespace Flutterplay;
using namespace Flutterplay::Testing;

namespace
{
using State = Rust::Search::SearchState;

void connectConfirmed(Backend &session, const QString &url, const QString &userName, const QString &password)
{
    session.connectToServer(QString(), url, userName, password);
    session.confirmPlainHttp();
}
} // namespace

class TestSearchRs : public QObject
{
    Q_OBJECT

private:
    std::unique_ptr<QTemporaryDir> m_data;
    std::unique_ptr<QTemporaryDir> m_cache;
    ::rust::Box<TestWallet> m_wallet = new_test_wallet();
    std::unique_ptr<Backend> m_session;

    /// Start the core of the test application on the folders of the case, and wait until the first sync ends.
    void connectAndSync(FakeNavidrome &server)
    {
        stop_test_app();
        const std::string data = m_data->path().toStdString();
        const std::string cache = m_cache->path().toStdString();
        prepare_test_app(::rust::Str(data), ::rust::Str(cache), *m_wallet);
        m_session = std::make_unique<Backend>();
        m_session->start();
        connectConfirmed(*m_session, server.url().toString(), server.user, server.password);
        QTRY_COMPARE_WITH_TIMEOUT(m_session->getState(), Backend::BackendState::Ready, 15'000);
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

    void findsArtistsAlbumsAndSongs()
    {
        FakeNavidrome server(3, 2, 2);
        QVERIFY(server.start());
        connectAndSync(server);
        Rust::Search search;
        QCOMPARE(search.getState(), State::Idle);

        QSignalSpy states(&search, &Rust::Search::stateChanged);
        search.search(QStringLiteral("  0001  "));
        QCOMPARE(search.getState(), State::Searching);
        QTRY_COMPARE(search.getState(), State::Done);
        QCOMPARE(search.getQuery(), QStringLiteral("0001"));
        QCOMPARE(search.artistsList().size(), 1);
        QCOMPARE(search.albumsList().size(), 2);
        QCOMPARE(search.songsList().size(), 4);
        QCOMPARE(search.artistsList().constFirst().value<Artist>().id, QStringLiteral("ar1"));
        QCOMPARE(search.albumsList().constFirst().value<Album>().artistId, QStringLiteral("ar1"));
        QCOMPARE(search.songsList().constFirst().value<Song>().artistId, QStringLiteral("ar1"));
        // The search only reads: it asks for search3 and for nothing else.
        QCOMPARE(server.hits(QStringLiteral("/rest/search3")), 1);

        // A text without matches gives empty lists, not an error.
        search.search(QStringLiteral("zzz"));
        QTRY_COMPARE(search.getState(), State::Done);
        QVERIFY(search.artistsList().isEmpty());
        QVERIFY(search.albumsList().isEmpty());
        QVERIFY(search.songsList().isEmpty());
    }

    void textOfOnlySpacesClearsTheResults()
    {
        FakeNavidrome server(2, 1, 1);
        QVERIFY(server.start());
        connectAndSync(server);
        Rust::Search search;
        search.search(QStringLiteral("Artist"));
        QTRY_COMPARE(search.getState(), State::Done);
        QCOMPARE(search.artistsList().size(), 2);

        const int hits = server.hits(QStringLiteral("/rest/search3"));
        search.search(QStringLiteral("   "));
        QCOMPARE(search.getState(), State::Idle);
        QVERIFY(search.getQuery().isEmpty());
        QVERIFY(search.artistsList().isEmpty());
        QCOMPARE(server.hits(QStringLiteral("/rest/search3")), hits);
    }

    void aNewSearchReplacesTheRunningSearch()
    {
        FakeNavidrome server(3, 1, 1);
        QVERIFY(server.start());
        connectAndSync(server);
        Rust::Search search;
        search.search(QStringLiteral("Artist 0000"));
        search.search(QStringLiteral("Artist 0002"));
        QTRY_COMPARE(search.getState(), State::Done);
        QTest::qWait(200);
        QCOMPARE(search.getQuery(), QStringLiteral("Artist 0002"));
        QCOMPARE(search.artistsList().size(), 1);
        QCOMPARE(search.artistsList().constFirst().value<Artist>().id, QStringLiteral("ar2"));
    }

    void anErrorOfTheServerGivesAMessageAndKeepsNoResults()
    {
        FakeNavidrome server(2, 1, 1);
        QVERIFY(server.start());
        connectAndSync(server);
        Rust::Search search;
        server.failingEndpoint = QStringLiteral("search3");
        search.search(QStringLiteral("Artist"));
        QTRY_COMPARE(search.getState(), State::Failed);
        QVERIFY(!search.getErrorMessage().isEmpty());
        QVERIFY(search.artistsList().isEmpty());

        // The next search clears the error.
        server.failingEndpoint.clear();
        search.search(QStringLiteral("Artist"));
        QTRY_COMPARE(search.getState(), State::Done);
        QVERIFY(search.getErrorMessage().isEmpty());
        QCOMPARE(search.artistsList().size(), 2);
    }

    void searchWithoutServerDoesNothing()
    {
        Rust::Search search;
        search.search(QStringLiteral("Artist"));
        QCOMPARE(search.getState(), State::Idle);
    }

    void theOrderOfTheSongsFollowsTheSortOrderWithoutANewSearch()
    {
        FakeNavidrome server(3, 2, 3);
        QVERIFY(server.start());
        connectAndSync(server);
        Rust::Search search;
        search.search(QStringLiteral("0001"));
        QTRY_COMPARE(search.getState(), State::Done);
        const auto ids = [&search]() {
            QStringList result;
            for (const QVariant &song : search.songsList()) {
                result.append(song.value<Song>().id);
            }
            return result;
        };
        const QStringList serverOrder = ids();
        QCOMPARE(serverOrder.size(), 6);
        QCOMPARE(search.getSongSort(), SortSpec());
        QSignalSpy changes(&search, &Rust::Search::resultsChanged);

        search.setSongSort(SortSpec{QStringLiteral("title"), true});
        QStringList descending = serverOrder;
        std::sort(descending.begin(), descending.end(), std::greater<QString>());
        QCOMPARE(ids(), descending);
        QCOMPARE(changes.size(), 1);
        // The sort sends no new request.
        QCOMPARE(server.hits(QStringLiteral("/rest/search3")), 1);

        search.setSongSort(SortSpec{QStringLiteral("relevance"), false});
        QCOMPARE(ids(), serverOrder);
    }

    /// The Rust object has the contract of the C++ class (Search.json: the properties, the methods, and the enum State of the shim).
    void theContractOfSearchStaysTheSame()
    {
        QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/Search.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "Search.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        const QByteArray actualText = QJsonDocument(Testing::dumpContract(Rust::Search::staticMetaObject, &SearchEnums::staticMetaObject)).toJson();
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }
};

QTEST_GUILESS_MAIN(TestSearchRs)
#include "tst_search.moc"
