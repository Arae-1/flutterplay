// SPDX-License-Identifier: GPL-3.0-or-later
// The offline mode in the application: the state, the gate, the queue of writes, and the rules of the player. The tests use the fake server
// and temporary folders only. A stopped server models a lost connection.
#include "core/library/playqueuecopystore.h"
#include "core/offline/offlinemanager.h"
#include "core/player/clicktrack.h"
#include "testing/fakediscovery.h"
#include "testing/fakenavidrome.h"
#include "testing/memorycredentialstore.h"
#include "ui/glue/annotations.h"
#include "ui/glue/appsettings.h"
#include "ui/glue/lyricscontroller.h"
#include "ui/glue/offlinebinding.h"
#include "ui/glue/playback.h"
#include "ui/glue/scrobbler.h"
#include "ui/glue/search.h"
#include "ui/glue/session.h"

#include <KLocalizedString>

#include <QDir>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>

using namespace Araeplay;
using namespace Araeplay::Testing;

namespace
{
constexpr qint64 kPlentyOfSpace = 100LL * 1024 * 1024 * 1024;
constexpr int kLongWait = 30'000;

QByteArray contentOf(const QString &path)
{
    QFile file(path);
    return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray();
}

Song songOf(const QString &id)
{
    Song song;
    song.id = id;
    song.title = QStringLiteral("Song ") + id;
    song.durationMs = 30'000;
    return song;
}
} // namespace

class TestOfflineModeApp : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    QTemporaryDir m_audio;
    QTemporaryDir m_config;
    MemoryCredentialStore m_credentials;
    QByteArray m_shortWav;
    QByteArray m_longWav;

    /// The objects of the application, as the composition root makes them.
    struct App {
        explicit App(TestOfflineModeApp *test)
            : session(test->m_data.path(), test->m_cache.path(), &test->m_credentials)
            , offline(session.transport())
            , playback(&session)
            , settings(KSharedConfig::openConfig(test->m_config.filePath(QStringLiteral("araeplayrc")), KConfig::SimpleConfig))
            , search(&session)
            , annotations(&session, &playback, &search)
        {
            playback.setGroupDiscovery(&publisher, &browserBackend);
            playback.setOfflineCache(&offline);
            offline.downloader()->setFreeSpaceFunction([](const QString &) {
                return kPlentyOfSpace;
            });
            offline.downloader()->setRetryDelays({0, 0, 0});
            MpvPlayer::Options options;
            options.audioOutput = QStringLiteral("null");
            QString error;
            if (!playback.initialize(options, &error)) {
                qFatal("%s", qPrintable(error));
            }
            playback.setRestoreQueue(false);
            // These objects need an initialized playback object.
            scrobbler = std::make_unique<Scrobbler>(&session, &playback);
            lyrics = std::make_unique<LyricsController>(&session, &playback);
            settings.setOfflineSettings(OfflineSettings::fromStored(test->m_data.filePath(QStringLiteral("offline")), QStringLiteral("original"), true));
            binding = std::make_unique<OfflineBinding>(&session, &offline, lyrics->service(), &settings);
            session.offlineMode()->setProbeIntervalMs(100);
        }

        FakePublisher publisher;
        FakeBrowserBackend browserBackend;
        Session session;
        OfflineManager offline;
        Playback playback;
        AppSettings settings;
        Search search;
        Annotations annotations;
        std::unique_ptr<Scrobbler> scrobbler;
        std::unique_ptr<LyricsController> lyrics;
        std::unique_ptr<OfflineBinding> binding;
    };

    /// A first run: connect to the server and wait for the sync of the library.
    std::unique_ptr<App> connectedApp(FakeNavidrome &server)
    {
        auto app = std::make_unique<App>(this);
        app->session.start();
        app->session.connectToServer(QString(), server.url().toString(), server.user, server.password);
        app->session.confirmPlainHttp();
        waitForLibrary(app->session);
        return app;
    }

    static void waitForLibrary(Session &session)
    {
        QTRY_COMPARE_WITH_TIMEOUT(session.state(), Session::Ready, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(!session.isSyncing(), kLongWait);
        QTRY_VERIFY_WITH_TIMEOUT(session.lastSyncTime().isValid(), kLongWait);
    }

    static bool pin(App &app, PinKind kind, const QString &id, int expectedFiles)
    {
        QSignalSpy finished(&app.offline, &OfflineManager::pinFinished);
        app.offline.pin(kind, id);
        if (!QTest::qWaitFor([&]() { return !finished.isEmpty(); }, kLongWait) || finished.first().at(2).value<PinError>() != PinError::None) {
            return false;
        }
        return QTest::qWaitFor([&]() { return app.offline.downloader()->isIdle() && app.offline.localFiles()->count() == expectedFiles; }, kLongWait);
    }

    void prepare(FakeNavidrome &server)
    {
        server.serveSongFiles = true;
        for (int album = 0; album < 2; ++album) {
            for (int song = 0; song < server.totalSongs() / 2; ++song) {
                server.songFiles.insert(QStringLiteral("s0-%1-%2").arg(album).arg(song), m_shortWav);
            }
        }
    }

    static int songCount(Session &session)
    {
        std::optional<int> count;
        LibraryQuery query;
        query.entity = LibraryEntity::Song;
        session.library()->run<int>([query](LibraryStore &store) { return store.count(query); }, &session, [&count](int value) { count = value; });
        // A timeout leaves the value empty. The caller then sees -1.
        if (!QTest::qWaitFor([&]() { return count.has_value(); }, kLongWait)) {
            return -1;
        }
        return *count;
    }

    /// The local copy of the play queue in the library cache of the session.
    static PlayQueueCopy localCopy(Session &session)
    {
        std::optional<PlayQueueCopy> copy;
        session.library()->run<PlayQueueCopy>([](LibraryStore &store) { return PlayQueueCopyStore(store).load(); }, &session, [&copy](PlayQueueCopy value) { copy = value; });
        // A timeout gives an empty copy. The caller then sees an empty queue.
        if (!QTest::qWaitFor([&]() { return copy.has_value(); }, kLongWait)) {
            return PlayQueueCopy();
        }
        return *copy;
    }

    /// Make three API requests that fail. The third one switches the mode to OfflineAutomatic.
    static void failThreeRequests(App &app)
    {
        for (int i = 0; i < OfflineMode::kFailuresBeforeOffline; ++i) {
            bool done = false;
            app.session.subsonic()->getGenres(&app.session, [&done](ApiResult<QList<Genre>>) { done = true; });
            QTRY_VERIFY_WITH_TIMEOUT(done, kLongWait);
        }
    }

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
        KLocalizedString::setApplicationDomain("araeplay");
        QVERIFY(m_audio.isValid());
        QVERIFY(writeClickTrack(m_audio.filePath(QStringLiteral("short.wav")), 2));
        m_shortWav = contentOf(m_audio.filePath(QStringLiteral("short.wav")));
        QVERIFY(!m_shortWav.isEmpty());
    }

    void init()
    {
        QDir(m_data.path()).removeRecursively();
        QDir(m_cache.path()).removeRecursively();
        QFile::remove(m_config.filePath(QStringLiteral("araeplayrc")));
        m_credentials.passwords.clear();
    }

    void theManualChoiceStaysAcrossARestart()
    {
        FakeNavidrome server(1, 2, 3);
        QVERIFY(server.start());
        {
            auto app = connectedApp(server);
            QVERIFY(!app->session.offlineMode()->isOffline());
            QVERIFY(app->session.offlineMode()->setManualOffline(true));
            QVERIFY(app->settings.manualOffline());
            QVERIFY(!app->offline.isAllowed());
        }
        server.clearHits();
        // A new start of the application with the same settings: the mode is the stored choice, and no request goes out.
        App app(this);
        app.session.start();
        QTRY_COMPARE_WITH_TIMEOUT(app.session.state(), Session::Ready, 15'000);
        QCOMPARE(app.session.offlineMode()->state(), OfflineMode::OfflineManual);
        QTest::qWait(300);
        QCOMPARE(server.hits(QStringLiteral("/rest/ping")), 0);
        QCOMPARE(server.hits(QStringLiteral("/rest/getScanStatus")), 0);
        QVERIFY(!app.session.isSyncing());
        QVERIFY(!app.offline.isAllowed());
        QVERIFY(app.playback.group()->isAvailable() == false);

        // The user leaves the offline mode. The choice is stored, the server answers, and the sync runs.
        app.session.offlineMode()->goOnline();
        QTRY_VERIFY_WITH_TIMEOUT(!app.session.offlineMode()->isOffline(), kLongWait);
        QVERIFY(!app.settings.manualOffline());
        QVERIFY(app.offline.isAllowed());
        QTRY_VERIFY_WITH_TIMEOUT(server.hits(QStringLiteral("/rest/getScanStatus")) > 0, kLongWait);
    }

    void theStartWithTheServerDownUsesTheCachedLibrary()
    {
        FakeNavidrome server(1, 2, 3);
        QVERIFY(server.start());
        {
            auto app = connectedApp(server);
            QCOMPARE(songCount(app->session), 6);
        }
        server.http().stop();
        App app(this);
        app.session.start();
        QTRY_COMPARE_WITH_TIMEOUT(app.session.offlineMode()->state(), OfflineMode::OfflineAutomatic, kLongWait);
        QCOMPARE(app.session.state(), Session::Ready);
        QVERIFY(app.session.errorMessage().isEmpty());
        QVERIFY(app.session.library());
        QCOMPARE(songCount(app.session), 6);
        QVERIFY(!app.session.isSyncing());
        QVERIFY(!app.offline.isAllowed());

        // The server comes back. The probe finds it, and the sync runs.
        QVERIFY(server.http().start());
        QTRY_COMPARE_WITH_TIMEOUT(app.session.offlineMode()->state(), OfflineMode::Online, kLongWait);
        QVERIFY(app.offline.isAllowed());
        QTRY_VERIFY_WITH_TIMEOUT(server.hits(QStringLiteral("/rest/getScanStatus")) > 0, kLongWait);
    }

    void theStartWithTheServerDownAndNoCachedLibraryGivesAClearError()
    {
        FakeNavidrome server(1, 2, 3);
        QVERIFY(server.start());
        {
            // Only the profile and the password exist. The library never synced.
            ProfileStore profiles;
            QVERIFY(QDir().mkpath(m_data.path()));
            QVERIFY(profiles.open(m_data.filePath(QStringLiteral("app.sqlite"))));
            ServerProfile profile;
            profile.baseUrl = server.url();
            profile.userName = server.user;
            profile.confirmPlainHttp();
            QVERIFY(profiles.save(profile));
            m_credentials.passwords.insert(profile.id, server.password);
        }
        server.http().stop();
        App app(this);
        app.session.start();
        QTRY_COMPARE_WITH_TIMEOUT(app.session.state(), Session::NoServer, kLongWait);
        QVERIFY(!app.session.errorMessage().isEmpty());
        QVERIFY(!app.session.library());
        // The application does not probe a server that it dropped.
        QVERIFY(!app.session.offlineMode()->isProbing());
    }

    void failedRequestsSwitchToOfflineButNotInAGroupAndTheProbeGoesBack()
    {
        FakeNavidrome server(1, 2, 3);
        QVERIFY(server.start());
        auto app = connectedApp(server);
        // A group (the host) needs the server for the songs: the mode never switches by itself while it exists.
        QVERIFY(app->playback.group()->host(QStringLiteral("Room"), QStringLiteral("Room"), GroupMode::Equal));
        server.http().stop();
        failThreeRequests(*app);
        failThreeRequests(*app);
        QCOMPARE(app->session.offlineMode()->state(), OfflineMode::Online);
        QVERIFY(!app->session.offlineMode()->setManualOffline(true));
        app->playback.group()->leave();
        QVERIFY(!app->playback.group()->inGroup());

        failThreeRequests(*app);
        QCOMPARE(app->session.offlineMode()->state(), OfflineMode::OfflineAutomatic);
        QVERIFY(!app->offline.isAllowed());
        // A group cannot start in offline mode.
        QSignalSpy refused(app->playback.group(), &GroupPlayback::unavailable);
        QVERIFY(!app->playback.group()->host(QStringLiteral("Room"), QStringLiteral("Room"), GroupMode::Equal));
        app->playback.group()->join(QStringLiteral("127.0.0.1"), 1, QStringLiteral("key"), QStringLiteral("name"));
        QCOMPARE(refused.count(), 2);
        QVERIFY(!app->session.offlineMode()->groupAvailable());

        QVERIFY(server.http().start());
        QTRY_COMPARE_WITH_TIMEOUT(app->session.offlineMode()->state(), OfflineMode::Online, kLongWait);
        QVERIFY(app->playback.group()->isAvailable());
        QVERIFY(app->offline.isAllowed());
    }

    void inOfflineModeNoPartOfTheApplicationSendsARequest()
    {
        FakeNavidrome server(1, 2, 3);
        server.lyrics.insert(QStringLiteral("s0-0-0"), {false, 0, {{0, QStringLiteral("a line")}}});
        QVERIFY(server.start());
        auto app = connectedApp(server);
        app->session.offlineMode()->setManualOffline(true);
        QTest::qWait(200);
        server.http().clearRequests();

        app->session.refresh(true);
        app->search.search(QStringLiteral("Song"));
        QTRY_COMPARE_WITH_TIMEOUT(app->search.state(), Search::Done, kLongWait);
        // A cover that nothing cached gives an error at once and no request.
        bool coverDone = false;
        app->session.coverArtCache()->request(QStringLiteral("mf-s0-0-0"), 64, &app->session, [&](ApiResult<QByteArray> result) {
            coverDone = true;
            QCOMPARE(result.error().kind, ApiError::Kind::Offline);
        });
        QTRY_VERIFY_WITH_TIMEOUT(coverDone, kLongWait);
        // Lyrics, the saved play queue, a scrobble, and a star.
        std::optional<LyricsResult> lyricsResult;
        LyricsRequest request;
        request.songId = QStringLiteral("s0-0-0");
        request.title = QStringLiteral("t");
        app->lyrics->service()->fetch(request, &app->session, [&](LyricsResult result) { lyricsResult = result; });
        QTRY_VERIFY_WITH_TIMEOUT(lyricsResult.has_value(), kLongWait);
        QCOMPARE(lyricsResult->status, LyricsResult::Status::Failed);
        app->playback.queue()->append({songOf(QStringLiteral("s0-0-0"))});
        app->scrobbler->queue()->scrobble(QStringLiteral("s0-0-0"), 5, &app->session, [](ApiResult<Nothing>) {});
        Song song = songOf(QStringLiteral("s0-0-1"));
        app->annotations.setStarred(QVariant::fromValue(song), true);
        QTest::qWait(500);
        QCOMPARE(app->session.offlineMode()->state(), OfflineMode::OfflineManual);
        QVERIFY2(server.http().requests().isEmpty(), "a request went to the server in offline mode");
        // The gate did not count as a failure and no error is on the screen.
        QVERIFY(app->session.syncError().isEmpty());
        QVERIFY(app->annotations.errorMessage().isEmpty());
        QVERIFY(app->playback.errorMessage().isEmpty());
    }

    void heartsRatingsScrobblesAndTheQueueOfTheUserWaitForTheServer()
    {
        FakeNavidrome server(1, 2, 3);
        QVERIFY(server.start());
        auto app = connectedApp(server);
        server.starredIds.remove(QStringLiteral("s0-0-0"));
        app->session.offlineMode()->setManualOffline(true);

        app->annotations.setStarred(QVariant::fromValue(songOf(QStringLiteral("s0-0-1"))), true);
        app->annotations.setRating(QVariant::fromValue(songOf(QStringLiteral("s0-0-2"))), 4);
        app->scrobbler->queue()->scrobble(QStringLiteral("s0-0-0"), 12345, &app->session, [](ApiResult<Nothing>) {});
        app->playback.queue()->append({songOf(QStringLiteral("s0-0-0")), songOf(QStringLiteral("s0-0-1"))});
        // The star and the rating change the cache at once. The queue holds the writes.
        QTRY_COMPARE_WITH_TIMEOUT(app->session.writeQueue()->pendingCount(), 4, 15'000);
        QVERIFY(server.scrobbles.isEmpty());
        QVERIFY(!server.starredIds.contains(QStringLiteral("s0-0-1")));
        std::optional<QString> starredAt;
        app->session.library()->run<QString>([](LibraryStore &store) { return store.starredAt(ItemKind::Song, QStringLiteral("s0-0-1")); }, &app->session,
                                             [&starredAt](QString value) { starredAt = value; });
        QTRY_VERIFY_WITH_TIMEOUT(starredAt.has_value(), kLongWait);
        QVERIFY(!starredAt->isEmpty());
        QCOMPARE(app->scrobbler->pendingCount(), 1);

        // The server is there again. The queue goes out in order. The play keeps its time.
        app->session.offlineMode()->goOnline();
        QTRY_COMPARE_WITH_TIMEOUT(app->session.writeQueue()->pendingCount(), 0, kLongWait);
        QVERIFY(server.starredIds.contains(QStringLiteral("s0-0-1")));
        QCOMPARE(server.ratings.value(QStringLiteral("s0-0-2")), 4);
        QCOMPARE(server.scrobbles.size(), 1);
        QCOMPARE(server.scrobbles.first().playedAtMs, 12345);
        QCOMPARE(server.playQueue.ids, (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1")}));
    }

    void aConnectionFailureWhileOnlineKeepsTheHeartAndSendsItLater()
    {
        FakeNavidrome server(1, 2, 3);
        QVERIFY(server.start());
        auto app = connectedApp(server);
        server.starredIds.remove(QStringLiteral("s0-0-1"));
        app->session.writeQueue()->setTimings(100, 1);
        server.http().stop();
        app->annotations.setStarred(QVariant::fromValue(songOf(QStringLiteral("s0-0-1"))), true);
        QTRY_COMPARE_WITH_TIMEOUT(app->session.writeQueue()->pendingCount(), 1, kLongWait);
        QVERIFY(app->annotations.errorMessage().isEmpty()); // The mark stays: no message and no rollback.
        QVERIFY(server.http().start());
        QTRY_COMPARE_WITH_TIMEOUT(app->session.writeQueue()->pendingCount(), 0, kLongWait);
        QVERIFY(server.starredIds.contains(QStringLiteral("s0-0-1")));
    }

    void theSearchOfflineFindsOnlyWhatIsReady()
    {
        FakeNavidrome server(1, 2, 3);
        prepare(server);
        QVERIFY(server.start());
        auto app = connectedApp(server);
        QVERIFY(pin(*app, PinKind::Album, QStringLiteral("al0-0"), 3));
        app->session.offlineMode()->setManualOffline(true);
        // The names of the first album and its songs hold "0000-0". The songs of the second album are not ready.
        app->search.search(QStringLiteral("0000-"));
        QTRY_COMPARE_WITH_TIMEOUT(app->search.state(), Search::Done, kLongWait);
        QCOMPARE(app->search.songs().size(), 3);
        QCOMPARE(app->search.artists().size(), 0);
        QCOMPARE(app->search.albums().size(), 1);
        QVERIFY(app->search.songs().first().value<Song>().id.startsWith(QStringLiteral("s0-0-")));
    }

    void cachedSongCoverAndLyricsKeepWorkingOffline()
    {
        FakeNavidrome server(1, 2, 3);
        prepare(server);
        server.lyrics.insert(QStringLiteral("s0-0-1"), {false, 0, {{0, QStringLiteral("stored line")}}});
        QVERIFY(server.start());
        auto app = connectedApp(server);
        QVERIFY(pin(*app, PinKind::Album, QStringLiteral("al0-0"), 3));
        QTRY_VERIFY_WITH_TIMEOUT(app->offline.downloader()->isIdle(), kLongWait);
        // The cover files come after the song files.
        QTRY_VERIFY_WITH_TIMEOUT(!app->session.coverArtCache()->offlineFile(QStringLiteral("al-al0-0")).isEmpty(), kLongWait);
        app->session.offlineMode()->setManualOffline(true);
        QTest::qWait(200);
        server.http().clearRequests();

        // The song plays from its file.
        app->playback.playSong(QVariant::fromValue(songOf(QStringLiteral("s0-0-1"))));
        QTRY_VERIFY_WITH_TIMEOUT(app->playback.controller()->positionMs() > 300, kLongWait);
        QVERIFY(app->playback.controller()->isPlaying());
        // The lyrics come from the offline record.
        std::optional<LyricsResult> lyricsResult;
        LyricsRequest request;
        request.songId = QStringLiteral("s0-0-1");
        request.title = QStringLiteral("t");
        app->lyrics->service()->fetch(request, &app->session, [&](LyricsResult result) { lyricsResult = result; });
        QTRY_VERIFY_WITH_TIMEOUT(lyricsResult.has_value(), kLongWait);
        QCOMPARE(lyricsResult->status, LyricsResult::Status::Found);
        // The offline cover file answers. A song of an album pin has a cover file.
        const QString coverId = QStringLiteral("al-al0-0");
        QVERIFY(!app->offline.localFiles()->coverPath(coverId).isEmpty());
        std::optional<ApiResult<QByteArray>> cover;
        app->session.coverArtCache()->request(coverId, 256, &app->session, [&](ApiResult<QByteArray> result) { cover = std::move(result); });
        QTRY_VERIFY_WITH_TIMEOUT(cover.has_value(), kLongWait);
        QVERIFY(cover->ok());
        QVERIFY(server.http().requests().isEmpty());
    }

    void playingAnAlbumInTheOfflineModeQueuesOnlyTheReadySongs()
    {
        FakeNavidrome server(1, 2, 3);
        prepare(server);
        QVERIFY(server.start());
        auto app = connectedApp(server);
        // Two of the three songs of the second album are ready.
        QVERIFY(pin(*app, PinKind::Song, QStringLiteral("s0-1-0"), 1));
        QVERIFY(pin(*app, PinKind::Song, QStringLiteral("s0-1-2"), 2));
        app->session.offlineMode()->setManualOffline(true);
        server.clearHits();

        app->playback.addToQueue({{QStringLiteral("albumId"), QStringLiteral("al0-1")}});
        QTRY_COMPARE_WITH_TIMEOUT(app->playback.queue()->count(), 2, kLongWait);
        QCOMPARE(app->playback.queue()->songAt(0).id, QStringLiteral("s0-1-0"));
        QCOMPARE(app->playback.queue()->songAt(1).id, QStringLiteral("s0-1-2"));

        // Online the same list holds all songs of the album.
        app->session.offlineMode()->goOnline();
        QTRY_VERIFY_WITH_TIMEOUT(!app->session.offlineMode()->isOffline(), kLongWait);
        app->playback.addToQueue({{QStringLiteral("albumId"), QStringLiteral("al0-1")}});
        QTRY_COMPARE_WITH_TIMEOUT(app->playback.queue()->count(), 5, kLongWait);
    }

    void theQueueSkipsSongsThatAreNotReadyWithOneMessageForEachRun()
    {
        FakeNavidrome server(1, 2, 3);
        prepare(server);
        QVERIFY(server.start());
        auto app = connectedApp(server);
        QVERIFY(pin(*app, PinKind::Album, QStringLiteral("al0-0"), 3));
        app->session.offlineMode()->setManualOffline(true);
        server.clearHits();

        QStringList notices;
        connect(&app->playback, &Playback::offlineNotice, this, [&notices](const QString &text) { notices.append(text); });
        // Ready: s0-0-*. Not ready: s0-1-*.
        const QList<Song> queue{songOf(QStringLiteral("s0-0-0")), songOf(QStringLiteral("s0-1-0")), songOf(QStringLiteral("s0-1-1")), songOf(QStringLiteral("s0-0-1")),
                                songOf(QStringLiteral("s0-1-2")), songOf(QStringLiteral("s0-0-2"))};
        app->playback.controller()->playSongs(queue, 0);
        QTRY_VERIFY_WITH_TIMEOUT(app->playback.controller()->positionMs() > 300, kLongWait);
        QCOMPARE(app->playback.queue()->count(), 6); // The queue keeps all songs.
        QVERIFY(notices.isEmpty());

        // Next skips two songs with one message.
        app->playback.controller()->next();
        QCOMPARE(app->playback.queue()->currentSong().id, QStringLiteral("s0-0-1"));
        QCOMPARE(notices.size(), 1);
        // The end of the song goes on to the next song that is ready. The player never gets the address of a song that is not ready.
        QTRY_COMPARE_WITH_TIMEOUT(app->playback.queue()->currentSong().id, QStringLiteral("s0-0-2"), kLongWait);
        QCOMPARE(notices.size(), 2);
        // Previous skips the same way.
        app->playback.controller()->previous();
        QCOMPARE(app->playback.queue()->currentSong().id, QStringLiteral("s0-0-1"));
        QCOMPARE(notices.size(), 3);
        QCOMPARE(server.hits(QStringLiteral("/rest/stream")), 0);

        // A jump to a song that is not ready goes to the next song that is ready.
        app->playback.controller()->playIndex(1);
        QCOMPARE(app->playback.queue()->currentSong().id, QStringLiteral("s0-0-1"));
        QCOMPARE(notices.size(), 4);
    }

    void aQueueWithNoSongThatIsReadyStopsWithOneMessage()
    {
        FakeNavidrome server(1, 2, 3);
        prepare(server);
        QVERIFY(server.start());
        auto app = connectedApp(server);
        app->session.offlineMode()->setManualOffline(true);
        server.clearHits();
        QSignalSpy notices(&app->playback, &Playback::offlineNotice);
        app->playback.controller()->playSongs({songOf(QStringLiteral("s0-1-0")), songOf(QStringLiteral("s0-1-1"))}, 0);
        QTRY_COMPARE_WITH_TIMEOUT(notices.count(), 1, kLongWait);
        QVERIFY(!app->playback.controller()->isPlaying());
        QCOMPARE(app->playback.queue()->count(), 2);
        QCOMPARE(server.hits(QStringLiteral("/rest/stream")), 0);
    }

    void aSongThatIsNotReadyPlaysAgainWhenTheServerIsBack()
    {
        FakeNavidrome server(1, 2, 3);
        prepare(server);
        QVERIFY(server.start());
        auto app = connectedApp(server);
        app->session.offlineMode()->setManualOffline(true);
        app->playback.controller()->playSongs({songOf(QStringLiteral("s0-1-0"))}, 0);
        QTRY_VERIFY_WITH_TIMEOUT(!app->playback.controller()->isPlaying(), kLongWait);
        app->session.offlineMode()->goOnline();
        QTRY_VERIFY_WITH_TIMEOUT(!app->session.offlineMode()->isOffline(), kLongWait);
        app->playback.controller()->playSongs({songOf(QStringLiteral("s0-1-0"))}, 0);
        QTRY_VERIFY_WITH_TIMEOUT(app->playback.controller()->positionMs() > 300, kLongWait);
        QVERIFY(server.hits(QStringLiteral("/rest/stream")) > 0);
    }

    void aStartWithoutTheServerRestoresTheLocalCopyOfTheQueue()
    {
        FakeNavidrome server(1, 2, 3);
        prepare(server);
        QVERIFY(server.start());
        {
            auto app = connectedApp(server);
            QVERIFY(pin(*app, PinKind::Album, QStringLiteral("al0-0"), 3));
            app->playback.queue()->replace({songOf(QStringLiteral("s0-0-0")), songOf(QStringLiteral("s0-1-0")), songOf(QStringLiteral("s0-0-1"))}, 1);
            QTRY_COMPARE_WITH_TIMEOUT(server.playQueueSaves, 1, kLongWait);
            QTRY_COMPARE_WITH_TIMEOUT(localCopy(app->session).songIds.size(), 3, kLongWait);
            QCOMPARE(localCopy(app->session).currentIndex, 1);
        }
        // The next start has no server: the queue comes from the local copy, and the server gets no write.
        server.http().stop();
        server.playQueueSaves = 0;
        App app(this);
        app.playback.setRestoreQueue(true);
        app.session.start();
        QTRY_COMPARE_WITH_TIMEOUT(app.session.offlineMode()->state(), OfflineMode::OfflineAutomatic, kLongWait);
        QTRY_COMPARE_WITH_TIMEOUT(app.playback.queue()->count(), 3, kLongWait);
        QCOMPARE(app.playback.queue()->currentIndex(), 1);
        QCOMPARE(app.playback.queue()->currentSong().id, QStringLiteral("s0-1-0"));
        QVERIFY(!app.playback.controller()->isPlaying());
        QTest::qWait(300);
        QCOMPARE(server.playQueueSaves, 0);
    }

    void theQueueOfAReachableServerWinsOverTheLocalCopy()
    {
        FakeNavidrome server(1, 2, 3);
        QVERIFY(server.start());
        {
            auto app = connectedApp(server);
            app->playback.queue()->replace({songOf(QStringLiteral("s0-0-0")), songOf(QStringLiteral("s0-0-1"))}, 0);
            QTRY_COMPARE_WITH_TIMEOUT(localCopy(app->session).songIds.size(), 2, kLongWait);
        }
        // Another device wrote a different queue in the meantime.
        server.playQueue.ids = {QStringLiteral("s0-1-0"), QStringLiteral("s0-1-1"), QStringLiteral("s0-1-2")};
        server.playQueue.current = 2;
        server.playQueueSaves = 0;
        App app(this);
        app.playback.setRestoreQueue(true);
        app.session.start();
        QTRY_COMPARE_WITH_TIMEOUT(app.playback.queue()->count(), 3, kLongWait);
        QCOMPARE(app.playback.queue()->currentSong().id, QStringLiteral("s0-1-2"));
        // The local copy follows the queue of the server.
        QTRY_COMPARE_WITH_TIMEOUT(localCopy(app.session).songIds.size(), 3, kLongWait);
        QCOMPARE(localCopy(app.session).currentIndex, 2);
        QCOMPARE(server.playQueueSaves, 0);
    }

    void theSavedQueueIsReadAgainWhenTheServerIsBackAndKeepsAllSongs()
    {
        FakeNavidrome server(1, 2, 3);
        prepare(server);
        server.playQueue.ids = {QStringLiteral("s0-0-0"), QStringLiteral("s0-1-0"), QStringLiteral("s0-0-1")};
        server.playQueue.current = 1;
        QVERIFY(server.start());
        {
            auto app = connectedApp(server);
            QVERIFY(pin(*app, PinKind::Album, QStringLiteral("al0-0"), 3));
        }
        // The next start has no server. The stored queue cannot be read.
        server.http().stop();
        App app(this);
        app.playback.setRestoreQueue(true);
        app.session.start();
        QTRY_COMPARE_WITH_TIMEOUT(app.session.offlineMode()->state(), OfflineMode::OfflineAutomatic, kLongWait);
        // No local copy exists: the first app did not restore or write a queue. The queue stays empty until the server is back.
        QTest::qWait(300);
        QCOMPARE(app.playback.queue()->count(), 0);
        QVERIFY(server.http().start());
        QTRY_COMPARE_WITH_TIMEOUT(app.session.offlineMode()->state(), OfflineMode::Online, kLongWait);
        QTRY_COMPARE_WITH_TIMEOUT(app.playback.queue()->count(), 3, kLongWait);
        // Offline again: the queue keeps its three songs, and play starts at the first song that is ready from the current row on.
        app.session.offlineMode()->setManualOffline(true);
        QTRY_VERIFY_WITH_TIMEOUT(app.offline.localFiles()->count() == 3, kLongWait);
        QCOMPARE(app.playback.queue()->currentIndex(), 1);
        app.playback.controller()->play();
        QTRY_COMPARE_WITH_TIMEOUT(app.playback.queue()->currentSong().id, QStringLiteral("s0-0-1"), kLongWait);
        QCOMPARE(app.playback.queue()->count(), 3);
    }
};

QTEST_MAIN(TestOfflineModeApp)
#include "tst_offlinemodeapp.moc"
