// SPDX-License-Identifier: GPL-3.0-or-later
// These tests use the fake server only. No test talks to a real server.
#include "core/library/artistinfostore.h"
#include "testing/fakenavidrome.h"
#include "testing/memorycredentialstore.h"
#include "ui/glue/artistinfosource.h"
#include "ui/glue/session.h"

#include <KLocalizedString>

#include <QDateTime>
#include <QSqlQuery>
#include <QTemporaryDir>
#include <QTest>

using namespace Araeplay;
using namespace Araeplay::Testing;

class TestArtistInfoSource : public QObject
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

    static QStringList similarIds(const ArtistInfoSource &source)
    {
        QStringList ids;
        for (const QVariant &artist : source.similarArtists()) {
            ids.append(artist.value<Artist>().id);
        }
        return ids;
    }

    /// Make the stored answer of an artist old.
    void makeOld(Session &session, const QString &artistId)
    {
        const qint64 old = QDateTime::currentMSecsSinceEpoch() - ArtistInfoSource::kLifetimeMs - 1000;
        bool done = false;
        session.library()->run<bool>(
            [old, artistId](LibraryStore &store) {
                QSqlQuery query(store.connection());
                query.prepare(QStringLiteral("UPDATE artist_info SET fetched_at = ? WHERE artist_id = ?"));
                query.addBindValue(old);
                query.addBindValue(artistId);
                return query.exec();
            },
            this,
            [&done](bool ok) {
                done = ok;
            });
        QTRY_VERIFY(done);
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
    }

    void withTheOptionOffNothingIsAskedAndNothingShows()
    {
        FakeNavidrome server(4, 2, 1);
        QVERIFY(server.start());
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);

        ArtistInfoSource source;
        source.setSession(&session);
        source.setArtistId(QStringLiteral("ar1"));
        QVERIFY(!source.isEnabled());
        QTest::qWait(300);
        QVERIFY(server.artistInfoCalls.isEmpty());
        QCOMPARE(server.hits(QStringLiteral("/rest/getArtistInfo2")), 0);
        QVERIFY(!source.hasInfo());
        QVERIFY(source.biography().isEmpty());
        QVERIFY(source.similarArtists().isEmpty());
    }

    void withTheOptionOnTheServerIsAskedOnceAndTheInfoShows()
    {
        FakeNavidrome server(4, 2, 1);
        QVERIFY(server.start());
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);

        ArtistInfoSource source;
        source.setSession(&session);
        source.setArtistId(QStringLiteral("ar1"));
        source.setEnabled(true);
        QTRY_VERIFY(source.hasInfo());
        QTRY_VERIFY(!source.isLoading());
        QCOMPARE(server.artistInfoCalls, (QStringList{QStringLiteral("ar1 %1").arg(ArtistInfoSource::kSimilarCount)}));
        // The tags are gone. The link text stays.
        QVERIFY(source.biography().startsWith(QLatin1String("Artist 0001 is a band that the fake server made up.")));
        QVERIFY(source.biography().endsWith(QLatin1String("Read more on Last.fm")));
        QVERIFY(!source.biography().contains(QLatin1Char('<')));
        QCOMPARE(source.lastFmUrl(), QStringLiteral("https://www.last.fm/music/Artist 0001").replace(QLatin1Char(' '), QLatin1String("%20")));
        QCOMPARE(source.musicBrainzUrl(), QStringLiteral("https://musicbrainz.org/artist/00000000-0000-4000-8000-000000000001"));
        // The server names the next two artists. Both are in the library.
        QCOMPARE(similarIds(source), (QStringList{QStringLiteral("ar2"), QStringLiteral("ar3")}));
        QCOMPARE(source.similarArtists().constFirst().value<Artist>().name, QStringLiteral("Artist 0002"));
    }

    void aSimilarArtistThatTheLibraryLacksIsLeftOut()
    {
        FakeNavidrome server(4, 2, 1);
        QVERIFY(server.start());
        server.similarArtists.insert(0, {3, 99, 1});
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);

        ArtistInfoSource source;
        source.setSession(&session);
        source.setArtistId(QStringLiteral("ar0"));
        source.setEnabled(true);
        QTRY_VERIFY(source.hasInfo());
        // The order is the order of the server. The artist that the library does not have is not there.
        QCOMPARE(similarIds(source), (QStringList{QStringLiteral("ar3"), QStringLiteral("ar1")}));
    }

    void theAnswerIsCachedForEachArtist()
    {
        FakeNavidrome server(4, 2, 1);
        QVERIFY(server.start());
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);
        {
            ArtistInfoSource source;
            source.setSession(&session);
            source.setArtistId(QStringLiteral("ar1"));
            source.setEnabled(true);
            QTRY_VERIFY(source.hasInfo());
            QTRY_VERIFY(!source.isLoading());
        }
        // A new object for the same artist reads the cache and asks for nothing.
        ArtistInfoSource again;
        again.setSession(&session);
        again.setArtistId(QStringLiteral("ar1"));
        again.setEnabled(true);
        QTRY_VERIFY(again.hasInfo());
        QTest::qWait(200);
        QCOMPARE(server.artistInfoCalls.size(), 1);

        // Another artist is another request.
        again.setArtistId(QStringLiteral("ar2"));
        QTRY_COMPARE(server.artistInfoCalls.size(), 2);
        QTRY_VERIFY(again.biography().startsWith(QLatin1String("Artist 0002")));
        QCOMPARE(similarIds(again), (QStringList{QStringLiteral("ar3"), QStringLiteral("ar0")}));
        // The first artist is still in the cache.
        again.setArtistId(QStringLiteral("ar1"));
        QTRY_VERIFY(again.biography().startsWith(QLatin1String("Artist 0001")));
        QTest::qWait(200);
        QCOMPARE(server.artistInfoCalls.size(), 2);
    }

    void anOldAnswerIsAskedForAgain()
    {
        FakeNavidrome server(4, 2, 1);
        QVERIFY(server.start());
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);
        {
            ArtistInfoSource source;
            source.setSession(&session);
            source.setArtistId(QStringLiteral("ar1"));
            source.setEnabled(true);
            QTRY_VERIFY(source.hasInfo());
            QTRY_VERIFY(!source.isLoading());
        }
        makeOld(session, QStringLiteral("ar1"));
        server.artistBiography = QStringLiteral("A new text.");
        ArtistInfoSource again;
        again.setSession(&session);
        again.setArtistId(QStringLiteral("ar1"));
        again.setEnabled(true);
        QTRY_COMPARE(again.biography(), QStringLiteral("A new text."));
        QCOMPARE(server.artistInfoCalls.size(), 2);
    }

    void offlineModeSendsNoRequestAndShowsTheCachedAnswer()
    {
        FakeNavidrome server(4, 2, 1);
        QVERIFY(server.start());
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);
        ArtistInfoSource source;
        source.setSession(&session);
        source.setArtistId(QStringLiteral("ar1"));
        source.setEnabled(true);
        QTRY_VERIFY(source.hasInfo());
        QTRY_VERIFY(!source.isLoading());
        QCOMPARE(similarIds(source).size(), 2);

        // Offline: the biography stays, and the similar artists are the ones that are ready offline. This library has no pin.
        QVERIFY(session.offlineMode()->setManualOffline(true));
        QTRY_VERIFY(source.similarArtists().isEmpty());
        QVERIFY(source.biography().startsWith(QLatin1String("Artist 0001")));
        QVERIFY(source.hasInfo());

        // An artist that was never asked about has nothing offline, and the object asks nothing.
        const int calls = server.artistInfoCalls.size();
        source.setArtistId(QStringLiteral("ar2"));
        QTest::qWait(300);
        QVERIFY(!source.hasInfo());
        QVERIFY(!source.isLoading());
        QCOMPARE(server.artistInfoCalls.size(), calls);

        // The way back to online mode asks for the artist that has no answer.
        session.offlineMode()->goOnline();
        QTRY_VERIFY(source.hasInfo());
        QCOMPARE(server.artistInfoCalls.size(), calls + 1);
    }

    void turningTheOptionOnAsksAndTurningItOffClears()
    {
        FakeNavidrome server(4, 2, 1);
        QVERIFY(server.start());
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);
        ArtistInfoSource source;
        source.setSession(&session);
        source.setArtistId(QStringLiteral("ar1"));
        QTest::qWait(200);
        QVERIFY(server.artistInfoCalls.isEmpty());
        source.setEnabled(true);
        QTRY_VERIFY(source.hasInfo());
        QCOMPARE(server.artistInfoCalls.size(), 1);

        // Off again: nothing shows, also not from the cache, and a new artist makes no request.
        source.setEnabled(false);
        QVERIFY(!source.hasInfo());
        source.setArtistId(QStringLiteral("ar2"));
        QTest::qWait(300);
        QVERIFY(!source.hasInfo());
        QCOMPARE(server.artistInfoCalls.size(), 1);
    }

    void aServerWithoutExternalSourcesGivesAnEmptyAnswerThatIsKept()
    {
        FakeNavidrome server(4, 2, 1);
        QVERIFY(server.start());
        server.artistInfoAvailable = false;
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);
        {
            ArtistInfoSource source;
            source.setSession(&session);
            source.setArtistId(QStringLiteral("ar1"));
            source.setEnabled(true);
            QTRY_COMPARE(server.artistInfoCalls.size(), 1);
            QTRY_VERIFY(!source.isLoading());
            QVERIFY(!source.hasInfo());
        }
        // The empty answer is in the cache, so the server is not asked again at once.
        ArtistInfoSource again;
        again.setSession(&session);
        again.setArtistId(QStringLiteral("ar1"));
        again.setEnabled(true);
        QTest::qWait(300);
        QCOMPARE(server.artistInfoCalls.size(), 1);
        QVERIFY(!again.hasInfo());
    }

    void aFailedRequestShowsNothingAndKeepsTheOldInfo()
    {
        FakeNavidrome server(4, 2, 1);
        QVERIFY(server.start());
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);
        ArtistInfoSource source;
        source.setSession(&session);
        source.setEnabled(true);
        server.failingEndpoint = QStringLiteral("getArtistInfo2");
        source.setArtistId(QStringLiteral("ar1"));
        QTRY_COMPARE(server.hits(QStringLiteral("/rest/getArtistInfo2")), 1);
        QTRY_VERIFY(!source.isLoading());
        QVERIFY(!source.hasInfo());

        // A later request works. An old answer stays when a new request fails.
        server.failingEndpoint.clear();
        source.setArtistId(QStringLiteral("ar2"));
        QTRY_VERIFY(source.hasInfo());
        makeOld(session, QStringLiteral("ar2"));
        server.failingEndpoint = QStringLiteral("getArtistInfo2");
        source.setArtistId(QStringLiteral("ar2"));
        source.setEnabled(false);
        source.setEnabled(true);
        QTRY_VERIFY(source.hasInfo());
        QTRY_COMPARE(server.hits(QStringLiteral("/rest/getArtistInfo2")), 3);
        QTRY_VERIFY(!source.isLoading());
        QVERIFY(source.hasInfo());
    }

    void anotherServerClearsTheInfo()
    {
        FakeNavidrome server(4, 2, 1);
        QVERIFY(server.start());
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);
        ArtistInfoSource source;
        source.setSession(&session);
        source.setArtistId(QStringLiteral("ar1"));
        source.setEnabled(true);
        QTRY_VERIFY(source.hasInfo());
        session.forgetServer();
        QTRY_VERIFY(!source.hasInfo());
    }
};

QTEST_GUILESS_MAIN(TestArtistInfoSource)
#include "tst_artistinfosource.moc"
