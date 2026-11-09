// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/api/nativeclient.h"
#include "core/api/subsonicclient.h"
#include "core/library/libraryservice.h"
#include "core/library/librarysync.h"
#include "testing/fakenavidrome.h"

#include <QElapsedTimer>
#include <QNetworkAccessManager>
#include <QSignalSpy>
#include <QTest>

#include <memory>
#include <optional>

using namespace Araeplay;
using namespace Araeplay::Testing;

namespace
{
LibraryQuery query(LibraryEntity entity)
{
    LibraryQuery q;
    q.entity = entity;
    return q;
}
} // namespace

/// A fake server, the clients, and a sync with a library in memory.
class Environment
{
public:
    Environment(int artists, int albumsPerArtist, int songsPerAlbum, bool withNative = true, const QString &password = {})
        : server(artists, albumsPerArtist, songsPerAlbum)
        , transport(&manager)
    {
        started = server.start();
        const QString used = password.isEmpty() ? server.password : password;
        const ServerProfile profile{server.url(), server.user};
        subsonic = std::make_unique<SubsonicClient>(profile, used, &transport);
        if (withNative) {
            native = std::make_unique<NativeClient>(profile, used, &transport);
        }
        sync = std::make_unique<LibrarySync>(subsonic.get(), native.get(), &library);
        QEventLoop loop;
        library.open(QStringLiteral(":memory:"), &library, [&loop](QString error) {
            if (!error.isEmpty()) {
                qWarning() << error;
            }
            loop.quit();
        });
        loop.exec();
    }

    /// Run a job on the database thread and wait for the result.
    template<typename R>
    R read(std::function<R(LibraryStore &)> job)
    {
        std::optional<R> result;
        library.run<R>(std::move(job), &library, [&result](R value) {
            result = std::move(value);
        });
        QElapsedTimer timer;
        timer.start();
        while (!result && timer.elapsed() < 10'000) {
            QTest::qWait(2);
        }
        return result.value_or(R());
    }

    int count(LibraryEntity entity)
    {
        return read<int>([entity](LibraryStore &store) {
            return store.count(query(entity));
        });
    }

    int countWithGenre(LibraryEntity entity, const QString &genre)
    {
        return read<int>([entity, genre](LibraryStore &store) {
            LibraryQuery q = query(entity);
            q.genre = genre;
            return store.count(q);
        });
    }

    QString state(const QString &key)
    {
        return read<QString>([key](LibraryStore &store) {
            return store.syncState(key);
        });
    }

    /// Start a sync and wait until it ends. Return true when it finished without an error.
    bool runSync(bool force = false)
    {
        QSignalSpy finished(sync.get(), &LibrarySync::finished);
        QSignalSpy failed(sync.get(), &LibrarySync::failed);
        sync->start(force);
        QElapsedTimer timer;
        timer.start();
        while (finished.isEmpty() && failed.isEmpty() && timer.elapsed() < 60'000) {
            QTest::qWait(5);
        }
        if (!failed.isEmpty()) {
            lastError = failed.first().first().value<ApiError>();
        }
        return !finished.isEmpty();
    }

    FakeNavidrome server;
    QNetworkAccessManager manager;
    HttpTransport transport;
    std::unique_ptr<SubsonicClient> subsonic;
    std::unique_ptr<NativeClient> native;
    LibraryService library;
    std::unique_ptr<LibrarySync> sync;
    bool started = false;
    ApiError lastError;
};

class TestLibrarySync : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initTestCase()
    {
        qRegisterMetaType<ApiError>();
    }

    void fullSyncThroughTheNativeApi()
    {
        Environment env(5, 4, 6);
        QVERIFY(env.started);
        QVERIFY(env.runSync());

        QVERIFY(env.sync->lastSyncUsedNativeSongs());
        QCOMPARE(env.sync->phase(), LibrarySync::Phase::Idle);
        QCOMPARE(env.count(LibraryEntity::Artist), 5);
        QCOMPARE(env.count(LibraryEntity::Album), 20);
        QCOMPARE(env.count(LibraryEntity::Song), 120);
        QCOMPARE(env.count(LibraryEntity::Genre), 2);
        QCOMPARE(env.count(LibraryEntity::Playlist), 2);
        QCOMPARE(env.server.hits(QStringLiteral("/rest/getAlbum")), 0);
        QCOMPARE(env.server.hits(QStringLiteral("/api/song")), 1);
        QCOMPARE(env.state(QStringLiteral("last_scan")), env.server.lastScan);
        QCOMPARE(env.state(QStringLiteral("content_complete")), QStringLiteral("1"));

        // Songs from the native API get the cover art of their album.
        const QVariantList songs = env.read<QVariantList>([](LibraryStore &store) {
            LibraryQuery q = query(LibraryEntity::Song);
            q.albumId = QStringLiteral("al1-2");
            return store.fetch(q, 0, 100);
        });
        QCOMPARE(songs.size(), 6);
        QCOMPARE(songs.first().value<Song>().coverArtId, QStringLiteral("al-al1-2"));
        QCOMPARE(songs.first().value<Song>().trackNumber, 1);
    }

    void updateTimeOfTheFileComesFromTheNativeApiOnly()
    {
        for (const bool native : {true, false}) {
            Environment env(1, 1, 3);
            env.server.nativeEnabled = native;
            env.server.songUpdatedAt.insert(QStringLiteral("s0-0-1"), QStringLiteral("2026-03-03T03:03:03Z"));
            QVERIFY(env.runSync());
            const QVariantList songs = env.read<QVariantList>([](LibraryStore &store) {
                return store.fetch(query(LibraryEntity::Song), 0, 100);
            });
            QCOMPARE(songs.size(), 3);
            for (const QVariant &row : songs) {
                const Song song = row.value<Song>();
                const QString expected = song.id == QLatin1String("s0-0-1") ? QStringLiteral("2026-03-03T03:03:03Z") : QString::fromLatin1(FakeNavidrome::kDefaultUpdatedAt);
                QCOMPARE(song.updatedAt, native ? expected : QString());
            }
        }
    }

    void theEndOfASyncStoresItsTime()
    {
        Environment env(2, 2, 4);
        const auto lastSyncTime = [&env]() {
            return env.read<QDateTime>([](LibraryStore &store) {
                return LibrarySync::lastSyncTime(store);
            });
        };
        QVERIFY(!lastSyncTime().isValid());
        const QDateTime before = QDateTime::currentDateTimeUtc().addSecs(-2);
        QVERIFY(env.runSync());
        QVERIFY(lastSyncTime().isValid());
        QVERIFY(lastSyncTime() >= before);
        QVERIFY(lastSyncTime() <= QDateTime::currentDateTimeUtc().addSecs(2));
    }

    void replayGainValuesOfTheServerAreStored()
    {
        // The native API and the OpenSubsonic API give the same four values. A song without data has no value.
        for (const bool native : {true, false}) {
            Environment env(2, 2, 4);
            env.server.nativeEnabled = native;
            QVERIFY(env.runSync());
            const QVariantList songs = env.read<QVariantList>([](LibraryStore &store) {
                LibraryQuery q = query(LibraryEntity::Song);
                q.albumId = QStringLiteral("al1-1");
                return store.fetch(q, 0, 100);
            });
            QCOMPARE(songs.size(), 4);
            for (int index = 0; index < songs.size(); ++index) {
                const Song song = songs.at(index).value<Song>();
                const auto expected = FakeNavidrome::replayGainOf(1, song.trackNumber - 1);
                if (!expected) {
                    QVERIFY(qIsNaN(song.replayGainTrackGain) && qIsNaN(song.replayGainAlbumGain));
                    QVERIFY(qIsNaN(song.replayGainTrackPeak) && qIsNaN(song.replayGainAlbumPeak));
                    continue;
                }
                QCOMPARE(song.replayGainTrackGain, expected->trackGain);
                QCOMPARE(song.replayGainAlbumGain, expected->albumGain);
                QCOMPARE(song.replayGainTrackPeak, expected->trackPeak);
                QCOMPARE(song.replayGainAlbumPeak, expected->albumPeak);
            }
        }
    }

    void playlistsAndStarredItemsAreStored()
    {
        Environment env(2, 2, 3);
        QVERIFY(env.runSync());

        const QVariantList playlistSongs = env.read<QVariantList>([](LibraryStore &store) {
            LibraryQuery q = query(LibraryEntity::Song);
            q.playlistId = QStringLiteral("p1");
            return store.fetch(q, 0, 100);
        });
        QCOMPARE(playlistSongs.size(), 2);
        QCOMPARE(playlistSongs.at(0).value<Song>().id, QStringLiteral("s0-0-1"));
        QCOMPARE(playlistSongs.at(1).value<Song>().id, QStringLiteral("s0-0-0"));

        const int starredSongs = env.read<int>([](LibraryStore &store) {
            LibraryQuery q = query(LibraryEntity::Song);
            q.starredOnly = true;
            return store.count(q);
        });
        const int starredAlbums = env.read<int>([](LibraryStore &store) {
            LibraryQuery q = query(LibraryEntity::Album);
            q.starredOnly = true;
            return store.count(q);
        });
        QCOMPARE(starredSongs, 1);
        QCOMPARE(starredAlbums, 1);
    }

    void withoutNativeApiTheSyncReadsAlbumByAlbum()
    {
        Environment env(5, 4, 6);
        env.server.nativeEnabled = false;
        QVERIFY(env.runSync());
        QVERIFY(!env.sync->lastSyncUsedNativeSongs());
        QCOMPARE(env.count(LibraryEntity::Song), 120);
        QCOMPARE(env.server.hits(QStringLiteral("/rest/getAlbum")), 20);
    }

    void withoutNativeClientTheSyncReadsAlbumByAlbum()
    {
        Environment env(3, 3, 4, false);
        QVERIFY(env.runSync());
        QVERIFY(!env.sync->lastSyncUsedNativeSongs());
        QCOMPARE(env.count(LibraryEntity::Song), 36);
        QCOMPARE(env.server.hits(QStringLiteral("/auth/login")), 0);
    }

    void nativeCountMismatchFallsBackToAlbums()
    {
        Environment env(3, 3, 4);
        env.server.nativeDropsLastSong = true;
        QVERIFY(env.runSync());
        QVERIFY(!env.sync->lastSyncUsedNativeSongs());
        QCOMPARE(env.count(LibraryEntity::Song), 36);
    }

    void nativeRequestFiltersMissingSongs()
    {
        Environment env(3, 3, 4);
        env.server.missingSongs = 50;
        QVERIFY(env.runSync());
        QVERIFY(env.sync->lastSyncUsedNativeSongs());
        QCOMPARE(env.count(LibraryEntity::Song), 36);
        for (const MockRequest &request : env.server.http().requests()) {
            if (request.path == QLatin1String("/api/song")) {
                QCOMPARE(request.query.queryItemValue(QStringLiteral("missing")), QStringLiteral("false"));
            }
        }
    }

    void genreTextsThatDifferInCaseBelongToTheSameGenre()
    {
        // The albums have the genres "Rock", "pop", "rock", and none.
        Environment env(1, 4, 2);
        env.server.messyGenres = true;
        QVERIFY(env.runSync());
        QCOMPARE(env.count(LibraryEntity::Album), 4);
        QCOMPARE(env.count(LibraryEntity::Song), 8);
        QCOMPARE(env.countWithGenre(LibraryEntity::Album, QStringLiteral("Rock")), 2);
        QCOMPARE(env.countWithGenre(LibraryEntity::Song, QStringLiteral("Rock")), 4);
        QCOMPARE(env.countWithGenre(LibraryEntity::Album, QStringLiteral("Pop")), 1);
        QCOMPARE(env.countWithGenre(LibraryEntity::Song, QStringLiteral("Pop")), 2);
    }

    void scanDateWithNanosecondsIsStoredAsText()
    {
        Environment env(1, 1, 1);
        QVERIFY(env.runSync());
        QCOMPARE(env.state(QStringLiteral("last_scan")), QStringLiteral("2026-11-01T10:20:30.123456789Z"));
        env.server.clearHits();
        QVERIFY(env.runSync());
        QCOMPARE(env.server.hits(QStringLiteral("/rest/getAlbumList2")), 0);

        // A change in the last digit is a change.
        env.server.lastScan = QStringLiteral("2026-11-01T10:20:30.123456788Z");
        QVERIFY(env.runSync());
        QCOMPARE(env.server.hits(QStringLiteral("/rest/getAlbumList2")), 1);
    }

    void albumsComeInPages()
    {
        // 26 artists with 20 albums are 520 albums: one page of 500 and one page of 20.
        Environment env(26, 20, 1);
        env.server.nativeEnabled = false;
        QVERIFY(env.runSync());
        QCOMPARE(env.server.hits(QStringLiteral("/rest/getAlbumList2")), 2);
        QCOMPARE(env.count(LibraryEntity::Album), 520);
        QCOMPARE(env.count(LibraryEntity::Song), 520);
    }

    void albumListThatEndsOnAFullPageEndsWithAnEmptyPage()
    {
        // 500 albums fill the first page. The second page is empty and ends the list.
        Environment env(25, 20, 1);
        env.server.nativeEnabled = false;
        QVERIFY(env.runSync());
        QCOMPARE(env.server.hits(QStringLiteral("/rest/getAlbumList2")), 2);
        QCOMPARE(env.count(LibraryEntity::Album), 500);
    }

    void libraryOfTenThousandSongs()
    {
        Environment env(100, 10, 10);
        QVERIFY(env.runSync());
        QVERIFY(env.sync->lastSyncUsedNativeSongs());
        QCOMPARE(env.count(LibraryEntity::Song), 10'000);
        QCOMPARE(env.count(LibraryEntity::Album), 1000);
        QCOMPARE(env.server.hits(QStringLiteral("/api/song")), 10);
        QCOMPARE(env.server.hits(QStringLiteral("/rest/getAlbumList2")), 3);
    }

    void unchangedScanSkipsTheContent()
    {
        Environment env(3, 3, 4);
        QVERIFY(env.runSync());
        env.server.clearHits();

        QVERIFY(env.runSync());
        QVERIFY(env.sync->lastSyncSkippedContent());
        QCOMPARE(env.server.hits(QStringLiteral("/rest/getAlbumList2")), 0);
        QCOMPARE(env.server.hits(QStringLiteral("/api/song")), 0);
        QCOMPARE(env.server.hits(QStringLiteral("/rest/getArtists")), 0);
        // The playlists and the stars can change without a scan. The sync reads them every time.
        QCOMPARE(env.server.hits(QStringLiteral("/rest/getPlaylists")), 1);
        QCOMPARE(env.server.hits(QStringLiteral("/rest/getStarred2")), 1);
        QCOMPARE(env.count(LibraryEntity::Song), 36);
    }

    void changedScanReadsTheContentAgain()
    {
        Environment env(3, 3, 4);
        QVERIFY(env.runSync());
        env.server.clearHits();
        env.server.lastScan = QStringLiteral("2026-11-02T00:00:00Z");

        QVERIFY(env.runSync());
        QVERIFY(!env.sync->lastSyncSkippedContent());
        QCOMPARE(env.server.hits(QStringLiteral("/rest/getAlbumList2")), 1);
        QCOMPARE(env.state(QStringLiteral("last_scan")), QStringLiteral("2026-11-02T00:00:00Z"));
        QCOMPARE(env.count(LibraryEntity::Song), 36);
    }

    void forceReadsTheContentAgain()
    {
        Environment env(3, 3, 4);
        QVERIFY(env.runSync());
        env.server.clearHits();
        QVERIFY(env.runSync(true));
        QVERIFY(!env.sync->lastSyncSkippedContent());
        QCOMPARE(env.server.hits(QStringLiteral("/rest/getAlbumList2")), 1);
    }

    void serverWithoutScanStatusStillSyncs()
    {
        Environment env(2, 2, 2);
        env.server.failingEndpoint = QStringLiteral("getScanStatus");
        QVERIFY2(env.runSync(), qPrintable(env.lastError.detail));
        QCOMPARE(env.count(LibraryEntity::Song), 8);
        // Without a scan time the next sync cannot know that the content is current.
        env.server.clearHits();
        QVERIFY(env.runSync());
        QVERIFY(!env.sync->lastSyncSkippedContent());
        QCOMPARE(env.server.hits(QStringLiteral("/rest/getAlbumList2")), 1);
    }

    void wrongPasswordFailsWithAnAuthError()
    {
        Environment env(2, 2, 2, true, QStringLiteral("wrong"));
        QVERIFY(!env.runSync());
        QCOMPARE(int(env.lastError.kind), int(ApiError::Kind::Auth));
        QCOMPARE(env.sync->phase(), LibrarySync::Phase::Idle);
        QCOMPARE(env.count(LibraryEntity::Album), 0);
    }

    void unreachableServerFailsWithANetworkError()
    {
        Environment env(2, 2, 2);
        const QUrl url = env.server.url();
        // Use a client for a port where nobody listens.
        QUrl closed = url;
        closed.setPort(1);
        SubsonicClient client(ServerProfile{closed, env.server.user}, env.server.password, &env.transport);
        LibrarySync sync(&client, nullptr, &env.library);
        QSignalSpy failed(&sync, &LibrarySync::failed);
        sync.start();
        QTRY_VERIFY_WITH_TIMEOUT(!failed.isEmpty(), 10'000);
        QCOMPARE(int(failed.first().first().value<ApiError>().kind), int(ApiError::Kind::Network));
    }

    void failedSyncIsIncompleteAndTheNextSyncRepeatsIt()
    {
        Environment env(3, 3, 4);
        env.server.nativeEnabled = false;
        env.server.failingEndpoint = QStringLiteral("getAlbum");
        QVERIFY(!env.runSync());
        QCOMPARE(int(env.lastError.kind), int(ApiError::Kind::Server));
        QCOMPARE(env.state(QStringLiteral("content_complete")), QStringLiteral("0"));

        env.server.failingEndpoint.clear();
        env.server.clearHits();
        QVERIFY(env.runSync());
        // The scan time is the same as before, but the first sync did not end. The sync must read the content.
        QVERIFY(!env.sync->lastSyncSkippedContent());
        QCOMPARE(env.server.hits(QStringLiteral("/rest/getAlbumList2")), 1);
        QCOMPARE(env.count(LibraryEntity::Song), 36);
        QCOMPARE(env.state(QStringLiteral("content_complete")), QStringLiteral("1"));
    }

    void cancelStopsWithoutASignal()
    {
        Environment env(3, 3, 4);
        QSignalSpy finished(env.sync.get(), &LibrarySync::finished);
        QSignalSpy failed(env.sync.get(), &LibrarySync::failed);
        env.sync->start();
        QVERIFY(env.sync->isRunning());
        env.sync->cancel();
        QVERIFY(!env.sync->isRunning());
        QTest::qWait(300);
        QVERIFY(finished.isEmpty());
        QVERIFY(failed.isEmpty());
        QCOMPARE(env.sync->phase(), LibrarySync::Phase::Idle);
    }

    void startWhileRunningIsIgnored()
    {
        Environment env(2, 2, 2);
        QSignalSpy finished(env.sync.get(), &LibrarySync::finished);
        env.sync->start();
        env.sync->start();
        QTRY_COMPARE_WITH_TIMEOUT(finished.size(), 1, 20'000);
        QTest::qWait(100);
        QCOMPARE(finished.size(), 1);
        QCOMPARE(env.server.hits(QStringLiteral("/rest/getArtists")), 1);
    }

    void libraryChangedIsEmittedWhenDataArrives()
    {
        Environment env(2, 2, 2);
        QSignalSpy changed(&env.library, &LibraryService::libraryChanged);
        QVERIFY(env.runSync());
        QVERIFY(changed.size() >= 3);
    }
};

QTEST_MAIN(TestLibrarySync)
#include "tst_librarysync.moc"
