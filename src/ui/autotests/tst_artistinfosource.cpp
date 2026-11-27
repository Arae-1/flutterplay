// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_artistinfosource.cpp to the Rust object ArtistInfoSource (crate flutterplay_desktop, module
// artist_info_source). The core runs as in the application: the Rust Backend connects to the fake server. The case names are the same as
// in the C++ test. Each case has its own folders, so no case reads the cache of another one.
#include "flutterplay_desktop/src/artist_info_source.cxxqt.h"
#include "flutterplay_desktop/src/backend.cxxqt.h"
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

/// The lifetime of an answer about an artist: 7 days (the core keeps the same rule).
constexpr qint64 kArtistLifetimeMs = 7LL * 24 * 60 * 60 * 1000;

/// The number of similar artists that one request asks for (ArtistInfoSource::kSimilarCount in C++).
constexpr int kSimilarCount = 20;

void connectConfirmed(Backend &session, const QString &url, const QString &userName, const QString &password)
{
    session.connectToServer(QString(), url, userName, password);
    session.confirmPlainHttp();
}

QStringList similarIds(const Rust::ArtistInfoSource &source)
{
    QStringList ids;
    for (const QVariant &artist : source.getSimilarArtists()) {
        ids.append(artist.value<Artist>().id);
    }
    return ids;
}
} // namespace

class TestArtistInfoSourceRs : public QObject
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
        QTRY_COMPARE_WITH_TIMEOUT(m_session->getState(), State::Ready, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(!m_session->getSyncing(), 30'000);
    }

    /// Make the stored answer of an artist old.
    void makeOld(const QString &artistId)
    {
        const qint64 old = QDateTime::currentMSecsSinceEpoch() - kArtistLifetimeMs - 1000;
        const std::string id = artistId.toStdString();
        QVERIFY(artist_info_age(::rust::Str(id), old));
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

    void withTheOptionOffNothingIsAskedAndNothingShows()
    {
        FakeNavidrome server(4, 2, 1);
        QVERIFY(server.start());
        connectAndSync(server);

        Rust::ArtistInfoSource source;
        source.setSession(m_session.get());
        source.setArtistId(QStringLiteral("ar1"));
        QVERIFY(!source.getEnabled());
        QTest::qWait(300);
        QVERIFY(server.artistInfoCalls.isEmpty());
        QCOMPARE(server.hits(QStringLiteral("/rest/getArtistInfo2")), 0);
        QVERIFY(!source.getHasInfo());
        QVERIFY(source.getBiography().isEmpty());
        QVERIFY(source.getSimilarArtists().isEmpty());
    }

    void withTheOptionOnTheServerIsAskedOnceAndTheInfoShows()
    {
        FakeNavidrome server(4, 2, 1);
        QVERIFY(server.start());
        connectAndSync(server);

        Rust::ArtistInfoSource source;
        source.setSession(m_session.get());
        source.setArtistId(QStringLiteral("ar1"));
        source.setEnabled(true);
        QTRY_VERIFY(source.getHasInfo());
        QTRY_VERIFY(!source.getLoading());
        QCOMPARE(server.artistInfoCalls, (QStringList{QStringLiteral("ar1 %1").arg(kSimilarCount)}));
        // The tags are gone. The link text stays.
        QVERIFY(source.getBiography().startsWith(QLatin1String("Artist 0001 is a band that the fake server made up.")));
        QVERIFY(source.getBiography().endsWith(QLatin1String("Read more on Last.fm")));
        QVERIFY(!source.getBiography().contains(QLatin1Char('<')));
        QCOMPARE(source.getLastFmUrl(), QStringLiteral("https://www.last.fm/music/Artist 0001").replace(QLatin1Char(' '), QLatin1String("%20")));
        QCOMPARE(source.getMusicBrainzUrl(), QStringLiteral("https://musicbrainz.org/artist/00000000-0000-4000-8000-000000000001"));
        // The server names the next two artists. Both are in the library.
        QCOMPARE(similarIds(source), (QStringList{QStringLiteral("ar2"), QStringLiteral("ar3")}));
        QCOMPARE(source.getSimilarArtists().constFirst().value<Artist>().name, QStringLiteral("Artist 0002"));
    }

    void aSimilarArtistThatTheLibraryLacksIsLeftOut()
    {
        FakeNavidrome server(4, 2, 1);
        QVERIFY(server.start());
        server.similarArtists.insert(0, {3, 99, 1});
        connectAndSync(server);

        Rust::ArtistInfoSource source;
        source.setSession(m_session.get());
        source.setArtistId(QStringLiteral("ar0"));
        source.setEnabled(true);
        QTRY_VERIFY(source.getHasInfo());
        // The order is the order of the server. The artist that the library does not have is not there.
        QCOMPARE(similarIds(source), (QStringList{QStringLiteral("ar3"), QStringLiteral("ar1")}));
    }

    void theAnswerIsCachedForEachArtist()
    {
        FakeNavidrome server(4, 2, 1);
        QVERIFY(server.start());
        connectAndSync(server);
        {
            Rust::ArtistInfoSource source;
            source.setSession(m_session.get());
            source.setArtistId(QStringLiteral("ar1"));
            source.setEnabled(true);
            QTRY_VERIFY(source.getHasInfo());
            QTRY_VERIFY(!source.getLoading());
        }
        // A new object for the same artist reads the cache and asks for nothing.
        Rust::ArtistInfoSource again;
        again.setSession(m_session.get());
        again.setArtistId(QStringLiteral("ar1"));
        again.setEnabled(true);
        QTRY_VERIFY(again.getHasInfo());
        QTest::qWait(200);
        QCOMPARE(server.artistInfoCalls.size(), 1);

        // Another artist is another request.
        again.setArtistId(QStringLiteral("ar2"));
        QTRY_COMPARE(server.artistInfoCalls.size(), 2);
        QTRY_VERIFY(again.getBiography().startsWith(QLatin1String("Artist 0002")));
        QCOMPARE(similarIds(again), (QStringList{QStringLiteral("ar3"), QStringLiteral("ar0")}));
        // The first artist is still in the cache.
        again.setArtistId(QStringLiteral("ar1"));
        QTRY_VERIFY(again.getBiography().startsWith(QLatin1String("Artist 0001")));
        QTest::qWait(200);
        QCOMPARE(server.artistInfoCalls.size(), 2);
    }

    void anOldAnswerIsAskedForAgain()
    {
        FakeNavidrome server(4, 2, 1);
        QVERIFY(server.start());
        connectAndSync(server);
        {
            Rust::ArtistInfoSource source;
            source.setSession(m_session.get());
            source.setArtistId(QStringLiteral("ar1"));
            source.setEnabled(true);
            QTRY_VERIFY(source.getHasInfo());
            QTRY_VERIFY(!source.getLoading());
        }
        makeOld(QStringLiteral("ar1"));
        server.artistBiography = QStringLiteral("A new text.");
        Rust::ArtistInfoSource again;
        again.setSession(m_session.get());
        again.setArtistId(QStringLiteral("ar1"));
        again.setEnabled(true);
        QTRY_COMPARE(again.getBiography(), QStringLiteral("A new text."));
        QCOMPARE(server.artistInfoCalls.size(), 2);
    }

    void offlineModeSendsNoRequestAndShowsTheCachedAnswer()
    {
        FakeNavidrome server(4, 2, 1);
        QVERIFY(server.start());
        connectAndSync(server);
        Rust::ArtistInfoSource source;
        source.setSession(m_session.get());
        source.setArtistId(QStringLiteral("ar1"));
        source.setEnabled(true);
        QTRY_VERIFY(source.getHasInfo());
        QTRY_VERIFY(!source.getLoading());
        QCOMPARE(similarIds(source).size(), 2);

        // Offline: the biography stays, and the similar artists are the ones that are ready offline. This library has no pin.
        QVERIFY(m_session->offlineModeOf()->setManualOffline(true));
        QTRY_VERIFY(source.getSimilarArtists().isEmpty());
        QVERIFY(source.getBiography().startsWith(QLatin1String("Artist 0001")));
        QVERIFY(source.getHasInfo());

        // An artist that was never asked about has nothing offline, and the object asks nothing.
        const int calls = server.artistInfoCalls.size();
        source.setArtistId(QStringLiteral("ar2"));
        QTest::qWait(300);
        QVERIFY(!source.getHasInfo());
        QVERIFY(!source.getLoading());
        QCOMPARE(server.artistInfoCalls.size(), calls);

        // The way back to online mode asks for the artist that has no answer.
        m_session->offlineModeOf()->goOnline();
        QTRY_VERIFY(source.getHasInfo());
        QCOMPARE(server.artistInfoCalls.size(), calls + 1);
    }

    void turningTheOptionOnAsksAndTurningItOffClears()
    {
        FakeNavidrome server(4, 2, 1);
        QVERIFY(server.start());
        connectAndSync(server);
        Rust::ArtistInfoSource source;
        source.setSession(m_session.get());
        source.setArtistId(QStringLiteral("ar1"));
        QTest::qWait(200);
        QVERIFY(server.artistInfoCalls.isEmpty());
        source.setEnabled(true);
        QTRY_VERIFY(source.getHasInfo());
        QCOMPARE(server.artistInfoCalls.size(), 1);

        // Off again: nothing shows, also not from the cache, and a new artist makes no request.
        source.setEnabled(false);
        QVERIFY(!source.getHasInfo());
        source.setArtistId(QStringLiteral("ar2"));
        QTest::qWait(300);
        QVERIFY(!source.getHasInfo());
        QCOMPARE(server.artistInfoCalls.size(), 1);
    }

    void aServerWithoutExternalSourcesGivesAnEmptyAnswerThatIsKept()
    {
        FakeNavidrome server(4, 2, 1);
        QVERIFY(server.start());
        server.artistInfoAvailable = false;
        connectAndSync(server);
        {
            Rust::ArtistInfoSource source;
            source.setSession(m_session.get());
            source.setArtistId(QStringLiteral("ar1"));
            source.setEnabled(true);
            QTRY_COMPARE(server.artistInfoCalls.size(), 1);
            QTRY_VERIFY(!source.getLoading());
            QVERIFY(!source.getHasInfo());
        }
        // The empty answer is in the cache, so the server is not asked again at once.
        Rust::ArtistInfoSource again;
        again.setSession(m_session.get());
        again.setArtistId(QStringLiteral("ar1"));
        again.setEnabled(true);
        QTest::qWait(300);
        QCOMPARE(server.artistInfoCalls.size(), 1);
        QVERIFY(!again.getHasInfo());
    }

    void aFailedRequestShowsNothingAndKeepsTheOldInfo()
    {
        FakeNavidrome server(4, 2, 1);
        QVERIFY(server.start());
        connectAndSync(server);
        Rust::ArtistInfoSource source;
        source.setSession(m_session.get());
        source.setEnabled(true);
        server.failingEndpoint = QStringLiteral("getArtistInfo2");
        source.setArtistId(QStringLiteral("ar1"));
        QTRY_COMPARE(server.hits(QStringLiteral("/rest/getArtistInfo2")), 1);
        QTRY_VERIFY(!source.getLoading());
        QVERIFY(!source.getHasInfo());

        // A later request works. An old answer stays when a new request fails.
        server.failingEndpoint.clear();
        source.setArtistId(QStringLiteral("ar2"));
        QTRY_VERIFY(source.getHasInfo());
        makeOld(QStringLiteral("ar2"));
        server.failingEndpoint = QStringLiteral("getArtistInfo2");
        source.setArtistId(QStringLiteral("ar2"));
        source.setEnabled(false);
        source.setEnabled(true);
        QTRY_VERIFY(source.getHasInfo());
        QTRY_COMPARE(server.hits(QStringLiteral("/rest/getArtistInfo2")), 3);
        QTRY_VERIFY(!source.getLoading());
        QVERIFY(source.getHasInfo());
    }

    /// The Rust object has the contract of the C++ class (ArtistInfoSource.json). The registration is in qmltypes.h and tst_qmlcontract.
    void theContractOfArtistInfoSourceStaysTheSame()
    {
        QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/ArtistInfoSource.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "ArtistInfoSource.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        const QByteArray actualText = QJsonDocument(Testing::dumpContract(Rust::ArtistInfoSource::staticMetaObject)).toJson();
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }

    void anotherServerClearsTheInfo()
    {
        FakeNavidrome server(4, 2, 1);
        QVERIFY(server.start());
        connectAndSync(server);
        Rust::ArtistInfoSource source;
        source.setSession(m_session.get());
        source.setArtistId(QStringLiteral("ar1"));
        source.setEnabled(true);
        QTRY_VERIFY(source.getHasInfo());
        m_session->forgetServer();
        QTRY_VERIFY(!source.getHasInfo());
    }
};

QTEST_GUILESS_MAIN(TestArtistInfoSourceRs)
#include "tst_artistinfosource.moc"
