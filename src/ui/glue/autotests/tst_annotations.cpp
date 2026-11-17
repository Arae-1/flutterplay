// SPDX-License-Identifier: GPL-3.0-or-later
// These tests use the fake server only. No test talks to a real server.
#include "core/library/librarymodel.h"
#include "core/player/clicktrack.h"
#include "testing/fakenavidrome.h"
#include "testing/memorycredentialstore.h"
#include "ui/glue/annotations.h"
#include "ui/glue/playback.h"
#include "ui/glue/search.h"
#include "ui/glue/session.h"

#include <KLocalizedString>

#include <QFile>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>

using namespace Araeplay;
using namespace Araeplay::Testing;

class TestAnnotations : public QObject
{
    Q_OBJECT

private:
    static constexpr int waitMs = 15'000;

    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    QTemporaryDir m_audio;
    MemoryCredentialStore m_credentials;
    QByteArray m_wav;

    struct Fixture {
        Fixture(TestAnnotations *test, FakeNavidrome &server)
            : session(test->m_data.path(), test->m_cache.path(), &test->m_credentials)
            , playback(&session)
            , search(&session)
            , annotations(&session, &playback, &search)
        {
            server.streamData = test->m_wav;
            MpvPlayer::Options options;
            options.audioOutput = QStringLiteral("null");
            QString error;
            if (!playback.initialize(options, &error)) {
                qFatal("%s", qPrintable(error));
            }
            session.start();
            session.connectToServer(QString(), server.url().toString(), server.user, server.password);
            session.confirmPlainHttp();
            QTRY_COMPARE_WITH_TIMEOUT(session.state(), Session::Ready, waitMs);
            QTRY_VERIFY_WITH_TIMEOUT(!session.isSyncing(), 30'000);
        }

        Session session;
        Playback playback;
        Search search;
        Annotations annotations;
    };

    static Song song(int index)
    {
        Song result;
        result.id = QStringLiteral("s0-0-%1").arg(index);
        result.title = QStringLiteral("Title %1").arg(index);
        return result;
    }

    /// The song as the library cache holds it.
    static Song cached(Session &session, const QString &songId)
    {
        Song found;
        bool done = false;
        session.library()->run<QVariantList>(
            [](LibraryStore &store) {
                LibraryQuery query;
                query.entity = LibraryEntity::Song;
                return store.fetch(query, 0, 1000);
            },
            &session,
            [&](QVariantList rows) {
                for (const QVariant &row : rows) {
                    if (row.value<Song>().id == songId) {
                        found = row.value<Song>();
                    }
                }
                done = true;
            });
        if (!QTest::qWaitFor([&done]() { return done; }, waitMs)) {
            qWarning("The library did not answer.");
        }
        return found;
    }

    template<typename T>
    static T cachedItem(Session &session, LibraryEntity entity, const QString &id)
    {
        T found;
        bool done = false;
        session.library()->run<QVariantList>(
            [entity](LibraryStore &store) {
                LibraryQuery query;
                query.entity = entity;
                return store.fetch(query, 0, 1000);
            },
            &session,
            [&](QVariantList rows) {
                for (const QVariant &row : rows) {
                    if (row.value<T>().id == id) {
                        found = row.value<T>();
                    }
                }
                done = true;
            });
        if (!QTest::qWaitFor([&done]() { return done; }, waitMs)) {
            qWarning("The library did not answer.");
        }
        return found;
    }

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
        KLocalizedString::setApplicationDomain("araeplay");
        QVERIFY(m_audio.isValid());
        const QString path = m_audio.filePath(QStringLiteral("click.wav"));
        QVERIFY(writeClickTrack(path, 30));
        QFile file(path);
        QVERIFY(file.open(QIODevice::ReadOnly));
        m_wav = file.readAll();
    }

    void init()
    {
        QDir(m_data.path()).removeRecursively();
        QDir(m_cache.path()).removeRecursively();
        m_credentials.passwords.clear();
    }

    void aStarShowsAtOnceInTheQueueAndGoesToTheCacheAndTheServer()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f(this, server);
        f.playback.controller()->playSongs({song(1), song(2)});
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->isPlaying(), waitMs);
        QSignalSpy songChanged(f.playback.controller(), &PlaybackController::currentSongChanged);
        QSignalSpy infoChanged(f.playback.controller(), &PlaybackController::currentSongInfoChanged);
        QSignalSpy began(f.playback.controller(), &PlaybackController::playBegan);

        f.annotations.setStarred(QVariant::fromValue(song(1)), true);
        // The queue shows the star before the cache or the server has done anything.
        QVERIFY(f.playback.queue()->songAt(0).isStarred());
        QVERIFY(!f.playback.queue()->songAt(1).isStarred());
        QCOMPARE(infoChanged.size(), 1);
        QVERIFY(f.playback.controller()->currentSongVariant().value<Song>().isStarred());
        // The song is the same song. The playback goes on and does not start again.
        QCOMPARE(songChanged.size(), 0);
        QCOMPARE(began.size(), 0);
        QVERIFY(f.playback.controller()->isPlaying());

        QTRY_VERIFY_WITH_TIMEOUT(server.starredIds.contains(QStringLiteral("s0-0-1")), waitMs);
        QVERIFY(cached(f.session, QStringLiteral("s0-0-1")).isStarred());
        QVERIFY(f.annotations.errorMessage().isEmpty());

        f.annotations.setStarred(QVariant::fromValue(song(1)), false);
        QVERIFY(!f.playback.queue()->songAt(0).isStarred());
        QTRY_VERIFY_WITH_TIMEOUT(!server.starredIds.contains(QStringLiteral("s0-0-1")), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!cached(f.session, QStringLiteral("s0-0-1")).isStarred(), waitMs);
    }

    void aListOfStarredSongsFollowsTheChange()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f(this, server);
        LibraryModel model;
        model.setLibrary(f.session.library());
        model.setEntity(QStringLiteral("song"));
        model.setStarredOnly(true);
        model.fetchMore({}); // A view asks for the first page.
        QTRY_COMPARE_WITH_TIMEOUT(model.totalCount(), 1, waitMs); // The fake server starts with one starred song.

        f.annotations.setStarred(QVariant::fromValue(song(3)), true);
        QTRY_COMPARE_WITH_TIMEOUT(model.totalCount(), 2, waitMs);
        f.annotations.setStarred(QVariant::fromValue(song(3)), false);
        QTRY_COMPARE_WITH_TIMEOUT(model.totalCount(), 1, waitMs);
    }

    void albumsAndArtistsCanBeStarred()
    {
        FakeNavidrome server(2, 1, 2);
        QVERIFY(server.start());
        Fixture f(this, server);
        Album album;
        album.id = QStringLiteral("al1-0");
        album.name = QStringLiteral("An album");
        Artist artist;
        artist.id = QStringLiteral("ar1");
        artist.name = QStringLiteral("An artist");

        f.annotations.setStarred(QVariant::fromValue(album), true);
        f.annotations.setStarred(QVariant::fromValue(artist), true);
        QTRY_VERIFY_WITH_TIMEOUT(server.starredIds.contains(QStringLiteral("al1-0")) && server.starredIds.contains(QStringLiteral("ar1")), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(cachedItem<Album>(f.session, LibraryEntity::Album, QStringLiteral("al1-0")).isStarred(), waitMs);
        QVERIFY(cachedItem<Artist>(f.session, LibraryEntity::Artist, QStringLiteral("ar1")).isStarred());

        f.annotations.setStarred(QVariant::fromValue(album), false);
        QTRY_VERIFY_WITH_TIMEOUT(!server.starredIds.contains(QStringLiteral("al1-0")), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!cachedItem<Album>(f.session, LibraryEntity::Album, QStringLiteral("al1-0")).isStarred(), waitMs);
    }

    void aRatingShowsAtOnceAndGoesToTheCacheAndTheServer()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f(this, server);
        f.playback.controller()->playSongs({song(1)});
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->isPlaying(), waitMs);

        f.annotations.setRating(QVariant::fromValue(song(1)), 4);
        QCOMPARE(f.playback.queue()->songAt(0).rating, 4);
        QCOMPARE(f.playback.controller()->currentSongVariant().value<Song>().rating, 4);
        QTRY_COMPARE_WITH_TIMEOUT(server.ratings.value(QStringLiteral("s0-0-1")), 4, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(cached(f.session, QStringLiteral("s0-0-1")).rating, 4, waitMs);

        f.annotations.setRating(QVariant::fromValue(song(1)), 0);
        QCOMPARE(f.playback.queue()->songAt(0).rating, 0);
        QTRY_COMPARE_WITH_TIMEOUT(server.ratings.value(QStringLiteral("s0-0-1")), 0, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(cached(f.session, QStringLiteral("s0-0-1")).rating, 0, waitMs);
        // The rating is a song feature only.
        Album album;
        album.id = QStringLiteral("al0-0");
        f.annotations.setRating(QVariant::fromValue(album), 3);
        QTest::qWait(200);
        QVERIFY(!server.ratings.contains(QStringLiteral("al0-0")));
    }

    void searchResultsShowTheChange()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f(this, server);
        f.search.search(QStringLiteral("Song 0000-0-02"));
        QTRY_COMPARE_WITH_TIMEOUT(f.search.state(), Search::Done, waitMs);
        QCOMPARE(f.search.songs().size(), 1);
        const Song found = f.search.songs().first().value<Song>();
        QCOMPARE(found.id, QStringLiteral("s0-0-2"));
        QVERIFY(!found.isStarred());

        QSignalSpy results(&f.search, &Search::resultsChanged);
        f.annotations.setStarred(QVariant::fromValue(found), true);
        QVERIFY(f.search.songs().first().value<Song>().isStarred());
        QCOMPARE(results.size(), 1);
        f.annotations.setRating(QVariant::fromValue(found), 5);
        QCOMPARE(f.search.songs().first().value<Song>().rating, 5);
    }

    void aFailedStarIsRolledBackWithAMessage()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f(this, server);
        f.playback.controller()->playSongs({song(1)});
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->isPlaying(), waitMs);
        f.search.search(QStringLiteral("Song 0000-0-01"));
        QTRY_COMPARE_WITH_TIMEOUT(f.search.state(), Search::Done, waitMs);
        QSignalSpy errors(&f.annotations, &Annotations::errorChanged);

        server.failingEndpoint = QStringLiteral("star");
        f.annotations.setStarred(QVariant::fromValue(song(1)), true);
        QVERIFY(f.playback.queue()->songAt(0).isStarred()); // The change shows first.
        QTRY_VERIFY_WITH_TIMEOUT(!f.annotations.errorMessage().isEmpty(), waitMs);
        // Everything is as before: the queue, the search results, and the cache.
        QVERIFY(!f.playback.queue()->songAt(0).isStarred());
        QVERIFY(!f.playback.controller()->currentSongVariant().value<Song>().isStarred());
        QVERIFY(!f.search.songs().first().value<Song>().isStarred());
        QTRY_VERIFY_WITH_TIMEOUT(!cached(f.session, QStringLiteral("s0-0-1")).isStarred(), waitMs);
        QVERIFY(f.annotations.errorMessage().contains(QStringLiteral("Title 1")));
        QVERIFY(f.annotations.errorMessage().contains(QStringLiteral("favorites")));
        QVERIFY(!server.starredIds.contains(QStringLiteral("s0-0-1")));

        f.annotations.dismissError();
        QVERIFY(f.annotations.errorMessage().isEmpty());
        QVERIFY(errors.size() >= 2);
    }

    void aFailedUnstarPutsTheStarBack()
    {
        FakeNavidrome server(1, 1, 5); // The song s0-0-0 is starred on the server from the start.
        QVERIFY(server.start());
        Fixture f(this, server);
        QVERIFY(cached(f.session, QStringLiteral("s0-0-0")).isStarred());
        f.playback.controller()->playSongs({cached(f.session, QStringLiteral("s0-0-0"))});
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->isPlaying(), waitMs);
        QVERIFY(f.playback.queue()->songAt(0).isStarred());

        server.failingEndpoint = QStringLiteral("unstar");
        f.annotations.setStarred(QVariant::fromValue(f.playback.queue()->songAt(0)), false);
        QVERIFY(!f.playback.queue()->songAt(0).isStarred());
        QTRY_VERIFY_WITH_TIMEOUT(!f.annotations.errorMessage().isEmpty(), waitMs);
        QVERIFY(f.playback.queue()->songAt(0).isStarred());
        QTRY_VERIFY_WITH_TIMEOUT(cached(f.session, QStringLiteral("s0-0-0")).isStarred(), waitMs);
        QVERIFY(f.annotations.errorMessage().contains(QStringLiteral("removed")));
    }

    void aFailedRatingGoesBackToTheEarlierRating()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f(this, server);
        f.playback.controller()->playSongs({song(2)});
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->isPlaying(), waitMs);
        f.annotations.setRating(QVariant::fromValue(song(2)), 2);
        QTRY_COMPARE_WITH_TIMEOUT(server.ratings.value(QStringLiteral("s0-0-2")), 2, waitMs);

        server.failingEndpoint = QStringLiteral("setRating");
        f.annotations.setRating(QVariant::fromValue(song(2)), 5);
        QCOMPARE(f.playback.queue()->songAt(0).rating, 5);
        QTRY_VERIFY_WITH_TIMEOUT(!f.annotations.errorMessage().isEmpty(), waitMs);
        QCOMPARE(f.playback.queue()->songAt(0).rating, 2);
        QTRY_COMPARE_WITH_TIMEOUT(cached(f.session, QStringLiteral("s0-0-2")).rating, 2, waitMs);
        QCOMPARE(server.ratings.value(QStringLiteral("s0-0-2")), 2);
    }

    void aServerThatIsDownGivesAMessageWithTheReason()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f(this, server);
        f.playback.controller()->playSongs({song(1)});
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->isPlaying(), waitMs);
        server.offline = true;
        f.annotations.setStarred(QVariant::fromValue(song(1)), true);
        QTRY_VERIFY_WITH_TIMEOUT(!f.annotations.errorMessage().isEmpty(), waitMs);
        QVERIFY(f.annotations.errorMessage().contains(QStringLiteral("503")));
        QVERIFY(!f.playback.queue()->songAt(0).isStarred());
    }

    void aNewMarkClearsTheEarlierMessage()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f(this, server);
        server.failingEndpoint = QStringLiteral("star");
        f.annotations.setStarred(QVariant::fromValue(song(1)), true);
        QTRY_VERIFY_WITH_TIMEOUT(!f.annotations.errorMessage().isEmpty(), waitMs);
        server.failingEndpoint.clear();
        f.annotations.setStarred(QVariant::fromValue(song(1)), true);
        QVERIFY(f.annotations.errorMessage().isEmpty());
        QTRY_VERIFY_WITH_TIMEOUT(server.starredIds.contains(QStringLiteral("s0-0-1")), waitMs);
    }

    void rapidRatingsGoOutInOrderAndCollapseToTheLastOne()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f(this, server);
        server.latencyMs = 150;
        for (int rating = 1; rating <= 4; ++rating) {
            f.annotations.setRating(QVariant::fromValue(song(1)), rating);
        }
        QTRY_COMPARE_WITH_TIMEOUT(server.ratings.value(QStringLiteral("s0-0-1")), 4, waitMs);
        QTest::qWait(500);
        // The first call is in flight alone. The newer values wait and the last one goes out after it.
        QCOMPARE(server.annotationCalls, (QStringList{QStringLiteral("setRating s0-0-1 1"), QStringLiteral("setRating s0-0-1 4")}));
        QTRY_COMPARE_WITH_TIMEOUT(cached(f.session, QStringLiteral("s0-0-1")).rating, 4, waitMs);
        QVERIFY(f.annotations.errorMessage().isEmpty());
    }

    void rapidStarsGoOutInOrderAndCollapseToTheLastOne()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f(this, server);
        server.latencyMs = 150;
        f.annotations.setStarred(QVariant::fromValue(song(1)), true);
        f.annotations.setStarred(QVariant::fromValue(song(1)), false);
        f.annotations.setStarred(QVariant::fromValue(song(1)), true);
        f.annotations.setStarred(QVariant::fromValue(song(1)), false);
        QTRY_COMPARE_WITH_TIMEOUT(server.annotationCalls.size(), 2, waitMs);
        QTest::qWait(500);
        QCOMPARE(server.annotationCalls, (QStringList{QStringLiteral("star s0-0-1"), QStringLiteral("unstar s0-0-1")}));
        QVERIFY(!server.starredIds.contains(QStringLiteral("s0-0-1")));
        QTRY_VERIFY_WITH_TIMEOUT(!cached(f.session, QStringLiteral("s0-0-1")).isStarred(), waitMs);
    }

    void aFailedFirstCallDoesNotUndoANewerRating()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f(this, server);
        f.playback.controller()->playSongs({song(1)});
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->isPlaying(), waitMs);
        server.latencyMs = 150;
        server.failingEndpoint = QStringLiteral("setRating");
        f.annotations.setRating(QVariant::fromValue(song(1)), 2);
        QTRY_COMPARE_WITH_TIMEOUT(server.annotationCalls.size(), 1, waitMs);
        server.failingEndpoint.clear(); // The first call is in flight and will fail. The next call works.
        f.annotations.setRating(QVariant::fromValue(song(1)), 5);
        QTRY_COMPARE_WITH_TIMEOUT(server.ratings.value(QStringLiteral("s0-0-1")), 5, waitMs);
        QTest::qWait(500);
        QCOMPARE(f.playback.queue()->songAt(0).rating, 5);
        QCOMPARE(cached(f.session, QStringLiteral("s0-0-1")).rating, 5);
        QVERIFY(f.annotations.errorMessage().isEmpty());
    }

    void aRollbackGoesToTheLastValueThatTheServerHas()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f(this, server);
        f.playback.controller()->playSongs({song(1)});
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->isPlaying(), waitMs);
        f.annotations.setRating(QVariant::fromValue(song(1)), 3);
        QTRY_COMPARE_WITH_TIMEOUT(server.ratings.value(QStringLiteral("s0-0-1")), 3, waitMs);

        server.latencyMs = 150;
        server.failingEndpoint = QStringLiteral("setRating");
        f.annotations.setRating(QVariant::fromValue(song(1)), 1);
        f.annotations.setRating(QVariant::fromValue(song(1)), 5);
        QTRY_VERIFY_WITH_TIMEOUT(!f.annotations.errorMessage().isEmpty(), waitMs);
        QTest::qWait(500);
        // Both calls failed. The server still has 3, so the song goes back to 3, not to 1.
        QCOMPARE(f.playback.queue()->songAt(0).rating, 3);
        QTRY_COMPARE_WITH_TIMEOUT(cached(f.session, QStringLiteral("s0-0-1")).rating, 3, waitMs);
        QCOMPARE(server.ratings.value(QStringLiteral("s0-0-1")), 3);
    }

    void aFailedFirstStarDoesNotUndoANewerUnstar()
    {
        FakeNavidrome server(1, 1, 5); // The song s0-0-0 is starred on the server from the start.
        QVERIFY(server.start());
        Fixture f(this, server);
        const QString id = QStringLiteral("s0-0-0");
        server.latencyMs = 150;
        server.failingEndpoint = QStringLiteral("unstar");
        f.annotations.setStarred(QVariant::fromValue(song(0)), false);
        QTRY_COMPARE_WITH_TIMEOUT(server.annotationCalls.size(), 1, waitMs);
        server.failingEndpoint.clear();
        f.annotations.setStarred(QVariant::fromValue(song(0)), true);
        f.annotations.setStarred(QVariant::fromValue(song(0)), false);
        QTRY_VERIFY_WITH_TIMEOUT(!server.starredIds.contains(id), waitMs);
        QTest::qWait(500);
        QTRY_VERIFY_WITH_TIMEOUT(!cached(f.session, id).isStarred(), waitMs);
        QVERIFY(f.annotations.errorMessage().isEmpty());
    }

    void anItemWithoutAnIdOrOfAnotherTypeDoesNothing()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f(this, server);
        const int starsBefore = server.starredIds.size();
        f.annotations.setStarred(QVariant::fromValue(Song()), true);
        f.annotations.setStarred(QVariant(QStringLiteral("text")), true);
        f.annotations.setStarred(QVariant(), true);
        QTest::qWait(300);
        QCOMPARE(server.starredIds.size(), starsBefore);
        QCOMPARE(server.hits(QStringLiteral("/rest/star")), 0);
    }
};

QTEST_MAIN(TestAnnotations)
#include "tst_annotations.moc"
