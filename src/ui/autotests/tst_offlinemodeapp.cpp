// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_offlinemodeapp.cpp to the Rust objects. The C++ test checks the offline mode in the application:
// the state, the gate, the queue of the writes, and the rules of the player. The core runs on the fake server. A stopped server models a
// lost connection. The case names are the names of tst_offlinemodeapp.cpp. The C++ test has 16 cases (the plan says 17).
//
// The audio is the scripted player. It never opens a URL, and it has no audio position. So a check of the player reads the log of the
// URLs that the core gave to the player (scripted_url_log, scripted_current_url):
//  - "The server gets no stream request" is "No URL of the log is a stream (the path /rest/stream)".
//  - "The song plays from its file" is "The URL that plays is the file of the song" (offline_song_path). A song that is not ready never
//    gets a URL: every URL of the log is the file of a song that is ready.
//  - "The position is more than 300 ms" is "The player plays, and the URL is the right one".
//
// DIFFERENCES FROM tst_offlinemodeapp.cpp:
//  - The Rust objects show the state that the core sends, so the checks wait (QTRY). The notices wait 300 ms more, and then the count
//    shall not change.
//  - The lyrics case plays a song that is ready (its offline record has lyrics), so the lyrics are found and no request goes out. The
//    C++ test asked the lyrics service for a song that is not ready (no lyrics). The request log of the server is the same check.
//  - The Rust OfflineMode has no isAllowed. The downloads follow the offline mode, so the check is "the mode is offline".
//  - The scrobble queue has no direct call. A play of a song that is ready (with the fake clock of the scrobbling tests) makes the
//    scrobble, and the time of the scrobble is the time of the start of the play.
//  - The queue of the C++ test is set with replace(), which does not play. The Rust Playback has the call playSongList(), which plays.
//  - The song values of a call reach the core as song ids. The core reads the songs from its library cache.
//  - A restart is a new OfflineApp on the same folders and the same wallet. The stored queue is read at the start, so the restart
//    cases keep the default (restore) and the first apps switch it off before the connect.
#include "flutterplay_desktop/src/app_settings.cxxqt.h"
#include "flutterplay_desktop/src/cover.cxx.h"
#include "flutterplay_desktop/src/group_playback.cxxqt.h"
#include "flutterplay_desktop/src/play_queue_model.cxxqt.h"
#include "flutterplay_desktop/src/playback_controller.cxxqt.h"
#include "flutterplay_desktop/src/scrobbler.cxxqt.h"
#include "flutterplay_desktop/src/search.cxxqt.h"
#include "flutterplay_desktop/src/annotations.cxxqt.h"
#include "ui/shim/recordsdata.h"
#include "testing/clicktrack.h"
#include "offlineapp.h"
#include "testing/fakenavidrome.h"
#include "ui/shim/coverprovider.h"
#include "ui/shim/rustofflinesettingsstore.h"

#include <KLocalizedString>

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QQuickImageResponse>
#include <QQuickTextureFactory>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>
#include <QUrl>
#include <QUrlQuery>

#include <memory>
#include <string>

using namespace Flutterplay;
using namespace Flutterplay::Testing;

namespace
{
using SessionState = Backend::BackendState;
using OfflineState = Rust::OfflineMode::OfflineModeState;
using Kind = Rust::OfflineController::OfflineControllerKind;

constexpr int kLongWait = 30'000;
/// The wall-clock time at which the fake clock starts (scrobble_clock_fake).
constexpr qint64 kBaseEpoch = 1'700'000'000'000;
/// The songs of the fake server are about 200 seconds long (200 440 ms in the core). A play counts after half of the length.
constexpr qint64 kHalfMs = 100'220;

/// A song record as the library gives it. The UI sends the record on a play, and a play of 30 seconds or less does not count.
Song songOf(const QString &id)
{
    Song song;
    song.id = id;
    song.title = QStringLiteral("Song ") + id;
    song.durationMs = 200'440;
    return song;
}

QStringList queueIds(Rust::PlayQueueModel &queue)
{
    QStringList ids;
    const int count = queue.property("count").toInt();
    for (int row = 0; row < count; ++row) {
        ids.append(queue.item(row).value<Song>().id);
    }
    return ids;
}

QString currentId(Rust::PlayQueueModel &queue)
{
    return queue.item(queue.property("currentIndex").toInt()).value<Song>().id;
}

/// Ask the provider for a cover and wait for the answer. An empty size is a cover that no source could give.
QSize cover(CoverArtProvider &provider, const QString &id, int side)
{
    QQuickImageResponse *response = provider.requestImageResponse(id, QSize(side, side));
    QSignalSpy finished(response, &QQuickImageResponse::finished);
    QSize size;
    if (finished.wait(kLongWait) || finished.count() > 0) {
        if (QQuickTextureFactory *factory = response->textureFactory()) {
            size = factory->textureSize();
            delete factory;
        }
    }
    response->deleteLater();
    return size;
}
} // namespace

class TestOfflineModeAppRs : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    QTemporaryDir m_config;
    QTemporaryDir m_audio;
    ::rust::Box<TestWallet> m_wallet = new_test_wallet();

    QString root() const
    {
        return m_data.filePath(QStringLiteral("offline"));
    }

    /// The objects of the application: the offline objects, the search, the annotations, and the scrobbler.
    struct ModeApp {
        ModeApp(TestOfflineModeAppRs *test, bool restoreQueue)
            : app(OfflineApp::Dirs{test->m_data.path(), test->m_cache.path(), test->m_config.path(), &test->m_wallet},
                  OfflineSettingsSpec::fromStored(test->root(), QStringLiteral("original"), true), true)
        {
            app.playback->setRestoreQueue(restoreQueue);
        }

        Backend &session() { return *app.session; }
        Rust::Playback &playback() { return *app.playback; }
        Rust::PlayQueueModel &queue() { return *app.playback->getQueue(); }
        Rust::PlaybackController &controller() { return *app.playback->getController(); }
        Rust::OfflineMode &mode() { return *app.session->offlineModeOf(); }

        OfflineApp app;
        Rust::Search search;
        Rust::Annotations annotations;
        Rust::Scrobbler scrobbler;
    };

    /// Application setup backed by Rust::AppSettings so the manual offline choice persists across restarts.
    struct ManualChoiceApp {
        ManualChoiceApp(TestOfflineModeAppRs *test, bool setOfflineStorage)
        {
            stop_test_app();
            offline_test_hooks(true, 100);
            offline_test_free_bytes(kPlentyOfSpace);
            const std::string data = test->m_data.path().toStdString();
            const std::string cache = test->m_cache.path().toStdString();
            prepare_test_app_scripted(::rust::Str(data), ::rust::Str(cache), *test->m_wallet);

            settings = std::make_unique<Rust::AppSettings>();
            settings->setConfigPath(test->m_config.filePath(QStringLiteral("flutterplayrc")));
            settings->load();
            if (setOfflineStorage) {
                settings->setOfflineSettings(test->root(), QStringLiteral("original"), true);
            }
            store = std::make_unique<Shim::RustOfflineSettingsStore>(settings.get());
            session = std::make_unique<Backend>();
            playback = std::make_unique<Rust::Playback>();
            controller = std::make_unique<Rust::OfflineController>();
            controller->setSettingsStore(store.get());
            settings->bindPlayback(playback.get());
            playback->setRestoreQueue(false);
            playback->getGroup()->linkOfflineMode(session->offlineModeOf());

            session->start();
            settings->bindCore();
        }

        ~ManualChoiceApp()
        {
            if (settings) {
                settings->unbindPlayback();
                settings->shutdown();
            }
            controller.reset();
            playback.reset();
            session.reset();
            store.reset();
            settings.reset();
            stop_test_app();
        }

        Rust::OfflineMode &mode() { return *session->offlineModeOf(); }

        std::unique_ptr<Rust::AppSettings> settings;
        std::unique_ptr<Shim::RustOfflineSettingsStore> store;
        std::unique_ptr<Backend> session;
        std::unique_ptr<Rust::Playback> playback;
        std::unique_ptr<Rust::OfflineController> controller;
    };

    /// A first run: connect to the server and wait for the sync of the library.
    std::unique_ptr<ModeApp> connectedApp(FakeNavidrome &server)
    {
        auto app = std::make_unique<ModeApp>(this, false);
        app->app.connectToServer(server);
        waitForLibrary(*app);
        return app;
    }

    static void waitForLibrary(ModeApp &app)
    {
        QTRY_COMPARE_WITH_TIMEOUT(app.session().getState(), SessionState::Ready, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(!app.session().getSyncing(), kLongWait);
        QTRY_VERIFY_WITH_TIMEOUT(app.session().getLastSyncTime().isValid(), kLongWait);
    }

    static bool pin(ModeApp &app, Kind kind, const QString &id, int expectedFiles)
    {
        return app.app.pinAndWait(kind, id, expectedFiles);
    }

    void prepare(FakeNavidrome &server)
    {
        server.serveSongFiles = true;
        const QByteArray wav = shortWav();
        for (int album = 0; album < 2; ++album) {
            for (int song = 0; song < server.totalSongs() / 2; ++song) {
                server.songFiles.insert(QStringLiteral("s0-%1-%2").arg(album).arg(song), wav);
            }
        }
    }

    QByteArray shortWav() const
    {
        QFile file(m_audio.filePath(QStringLiteral("short.wav")));
        return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray();
    }

    /// Make API requests that fail until the mode switches to OfflineAutomatic. A failed sync counts as at least one failure.
    static void failRequests(ModeApp &app)
    {
        for (int i = 0; i < 6 && app.mode().getState() != OfflineState::OfflineAutomatic; ++i) {
            app.session().refresh(true);
            QTest::qWait(250);
        }
        QTRY_COMPARE_WITH_TIMEOUT(app.mode().getState(), OfflineState::OfflineAutomatic, kLongWait);
    }

    /// The path of the file of a song in the index of the offline cache. Empty when the index has no file.
    QString fileOf(const QString &songId) const
    {
        return offlineFileOf(root(), songId);
    }

    /// Wait until the player plays the file of a song (the URL is its file).
    void waitForFile(ModeApp &app, const QString &songId)
    {
        QTRY_VERIFY_WITH_TIMEOUT(app.controller().property("playing").toBool(), kLongWait);
        const QString file = fileOf(songId);
        QVERIFY(!file.isEmpty());
        QTRY_COMPARE_WITH_TIMEOUT(localPathOf(currentUrl()), file, kLongWait);
    }

    /// True when every URL of the log is the file of one of the songs.
    bool onlyFilesOf(const QStringList &songIds) const
    {
        QStringList files;
        for (const QString &id : songIds) {
            files.append(fileOf(id));
        }
        const QStringList urls = loggedUrls();
        for (const QString &url : urls) {
            if (!files.contains(localPathOf(url))) {
                return false;
            }
        }
        return !urls.isEmpty();
    }

    static QString localCopy()
    {
        return QString::fromStdString(std::string(queue_copy()));
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
        QVERIFY(m_data.isValid() && m_cache.isValid() && m_config.isValid() && m_audio.isValid());
        QVERIFY(writeClickTrack(m_audio.filePath(QStringLiteral("short.wav")), 2));
        QVERIFY(!shortWav().isEmpty());
    }

    void init()
    {
        stop_test_app();
        QDir(m_data.path()).removeRecursively();
        QDir(m_cache.path()).removeRecursively();
        QFile::remove(m_config.filePath(QStringLiteral("flutterplayrc")));
        m_wallet->clear();
        m_wallet->set_failure(::rust::Str(""));
        m_wallet->set_silent(false);
        write_queue_timings(0, 0);
        scrobble_clock_fake(false);
        lyrics_lrclib_address(::rust::Str(""));
    }

    void cleanup()
    {
        stop_test_app();
        write_queue_timings(0, 0);
        scrobble_clock_fake(false);
    }

    void theManualChoiceStaysAcrossARestart()
    {
        FakeNavidrome server(1, 2, 3);
        QVERIFY(server.start());
        {
            ManualChoiceApp app(this, true);
            app.session->connectToServer(QString(), server.url().toString(), server.user, server.password);
            app.session->confirmPlainHttp();
            QTRY_COMPARE_WITH_TIMEOUT(app.session->getState(), SessionState::Ready, 15'000);
            QTRY_VERIFY_WITH_TIMEOUT(!app.session->getSyncing(), kLongWait);
            QTRY_VERIFY_WITH_TIMEOUT(app.session->getLastSyncTime().isValid(), kLongWait);

            QVERIFY(!app.mode().getOffline());
            QVERIFY(app.mode().setManualOffline(true));
            QTRY_VERIFY_WITH_TIMEOUT(app.mode().getManualOffline(), kLongWait);
            QVERIFY(app.mode().getOffline());
            QTRY_VERIFY_WITH_TIMEOUT(app.settings->manualOffline(), kLongWait);
        }
        server.clearHits();
        // A new start of the application with the same settings: the mode is the stored choice, and no request goes out.
        ManualChoiceApp app(this, false);
        QTRY_COMPARE_WITH_TIMEOUT(app.session->getState(), SessionState::Ready, 15'000);
        QTRY_COMPARE_WITH_TIMEOUT(app.mode().getState(), OfflineState::OfflineManual, kLongWait);
        QTest::qWait(300);
        QCOMPARE(server.hits(QStringLiteral("/rest/ping")), 0);
        QCOMPARE(server.hits(QStringLiteral("/rest/getScanStatus")), 0);
        QVERIFY(!app.session->getSyncing());
        QVERIFY(app.mode().getOffline());
        QVERIFY(!app.mode().getGroupAvailable());
        QTRY_VERIFY_WITH_TIMEOUT(!app.playback->getGroup()->availableValue(), kLongWait);

        // The user leaves the offline mode. The choice is stored, the server answers, and the sync runs.
        app.mode().goOnline();
        QTRY_VERIFY_WITH_TIMEOUT(!app.mode().getOffline(), kLongWait);
        QVERIFY(!app.mode().getManualOffline());
        QTRY_VERIFY_WITH_TIMEOUT(!app.settings->manualOffline(), kLongWait);
        QTRY_VERIFY_WITH_TIMEOUT(server.hits(QStringLiteral("/rest/getScanStatus")) > 0, kLongWait);
    }

    void theStartWithTheServerDownUsesTheCachedLibrary()
    {
        FakeNavidrome server(1, 2, 3);
        QVERIFY(server.start());
        {
            auto app = connectedApp(server);
            QCOMPARE(test_song_count(), 6);
        }
        server.http().stop();
        ModeApp app(this, false);
        QTRY_COMPARE_WITH_TIMEOUT(app.mode().getState(), OfflineState::OfflineAutomatic, kLongWait);
        QCOMPARE(app.session().getState(), SessionState::Ready);
        QVERIFY(app.session().getErrorMessage().isEmpty());
        QVERIFY(app.session().libraryOf() != nullptr);
        QCOMPARE(test_song_count(), 6);
        QVERIFY(!app.session().getSyncing());
        QVERIFY(app.mode().getOffline());

        // The server comes back. The probe finds it, and the sync runs.
        QVERIFY(server.http().start());
        QTRY_COMPARE_WITH_TIMEOUT(app.mode().getState(), OfflineState::Online, kLongWait);
        QVERIFY(!app.mode().getOffline());
        QTRY_VERIFY_WITH_TIMEOUT(server.hits(QStringLiteral("/rest/getScanStatus")) > 0, kLongWait);
    }

    void theStartWithTheServerDownAndNoCachedLibraryGivesAClearError()
    {
        FakeNavidrome server(1, 2, 3);
        QVERIFY(server.start());
        {
            // Only the profile and the password exist. The library never synced.
            auto app = connectedApp(server);
        }
        QVERIFY(library_forget_sync());
        server.http().stop();
        ModeApp app(this, false);
        // The state NoServer is also the state before the profile is read, so the test waits for the error text first.
        QTRY_VERIFY_WITH_TIMEOUT(!app.session().getErrorMessage().isEmpty(), kLongWait);
        QCOMPARE(app.session().getState(), SessionState::NoServer);
        QVERIFY(app.session().libraryOf() == nullptr);
        // The application does not probe a server that it dropped.
        QVERIFY(!app.mode().getProbing());
    }

    void failedRequestsSwitchToOfflineButNotInAGroupAndTheProbeGoesBack()
    {
        FakeNavidrome server(1, 2, 3);
        QVERIFY(server.start());
        auto app = connectedApp(server);
        Rust::GroupPlayback *group = app->playback().getGroup();
        // A group (the host) needs the server for the songs: the mode never switches by itself while it exists.
        QVERIFY(group->host(QStringLiteral("Room"), QStringLiteral("Room"), Rust::GroupPlayback::GroupPlaybackGroupMode::Equal));
        QTRY_VERIFY_WITH_TIMEOUT(group->inGroupValue(), kLongWait);
        server.http().stop();
        for (int i = 0; i < 6; ++i) {
            app->session().refresh(true);
            QTest::qWait(250);
        }
        QCOMPARE(app->mode().getState(), OfflineState::Online);
        QVERIFY(!app->mode().setManualOffline(true));
        group->leave();
        QTRY_VERIFY_WITH_TIMEOUT(!group->inGroupValue(), kLongWait);

        failRequests(*app);
        QCOMPARE(app->mode().getState(), OfflineState::OfflineAutomatic);
        QVERIFY(app->mode().getOffline());
        QVERIFY(!app->mode().getGroupAvailable());
        // A group cannot start in offline mode.
        QTRY_VERIFY_WITH_TIMEOUT(!group->availableValue(), kLongWait);
        QSignalSpy refused(group, &Rust::GroupPlayback::unavailable);
        QVERIFY(!group->host(QStringLiteral("Room"), QStringLiteral("Room"), Rust::GroupPlayback::GroupPlaybackGroupMode::Equal));
        group->join(QStringLiteral("127.0.0.1"), 1, QStringLiteral("key"), QStringLiteral("name"));
        QCOMPARE(refused.count(), 2);

        QVERIFY(server.http().start());
        QTRY_COMPARE_WITH_TIMEOUT(app->mode().getState(), OfflineState::Online, kLongWait);
        QVERIFY(app->mode().getGroupAvailable());
        QVERIFY(!app->mode().getOffline());
        QTRY_VERIFY_WITH_TIMEOUT(group->availableValue(), kLongWait);
    }

    void inOfflineModeNoPartOfTheApplicationSendsARequest()
    {
        FakeNavidrome server(1, 2, 3);
        prepare(server);
        server.lyrics.insert(QStringLiteral("s0-0-0"), {false, 0, {{0, QStringLiteral("a line")}}});
        QVERIFY(server.start());
        scrobble_clock_fake(true);
        auto app = connectedApp(server);
        // A song that is ready makes the play for the scrobble (the Rust program has no direct call for a scrobble).
        QVERIFY(pin(*app, Kind::Song, QStringLiteral("s0-0-0"), 1));
        QTest::qWait(500);
        app->mode().setManualOffline(true);
        QTRY_VERIFY_WITH_TIMEOUT(app->mode().getOffline(), kLongWait);
        QTest::qWait(200);
        server.http().clearRequests();

        app->session().refresh(true);
        app->search.search(QStringLiteral("Song"));
        QTRY_COMPARE_WITH_TIMEOUT(app->search.getState(), Rust::Search::SearchState::Done, kLongWait);
        // A cover that nothing cached gives an error at once and no request.
        CoverArtProvider provider;
        QVERIFY(!cover(provider, QStringLiteral("mf-s0-0-1"), 64).isValid());
        // Lyrics, the saved play queue, a scrobble, and a star.
        app->app.lyrics->setActive(true);
        app->playback().playSong(QVariant::fromValue(songOf(QStringLiteral("s0-0-0"))));
        waitForFile(*app, QStringLiteral("s0-0-0"));
        scripted_set_duration(200'000);
        scripted_set_position(500);
        QTRY_VERIFY_WITH_TIMEOUT(app->controller().property("positionMs").toLongLong() >= 500, kLongWait);
        // The lyrics of the song come from the offline record: the song is ready.
        QTRY_VERIFY_WITH_TIMEOUT(app->app.lyrics->property("hasLyrics").toBool(), kLongWait);
        app->playback().addSongToQueue(QVariant::fromValue(songOf(QStringLiteral("s0-0-1"))));
        scrobble_clock_advance(kHalfMs);
        QTRY_COMPARE_WITH_TIMEOUT(app->scrobbler.property("pendingCount").toInt(), 1, kLongWait);
        app->annotations.setStarred(QVariant::fromValue(songOf(QStringLiteral("s0-0-1"))), true);
        QTest::qWait(500);
        QCOMPARE(app->mode().getState(), OfflineState::OfflineManual);
        QVERIFY2(server.http().requests().isEmpty(), "a request went to the server in offline mode");
        // The gate did not count as a failure and no error is on the screen.
        QVERIFY(app->session().getSyncError().isEmpty());
        QVERIFY(app->annotations.getErrorMessage().isEmpty());
        QVERIFY(app->playback().property("errorMessage").toString().isEmpty());
    }

    void heartsRatingsScrobblesAndTheQueueOfTheUserWaitForTheServer()
    {
        FakeNavidrome server(1, 2, 3);
        prepare(server);
        QVERIFY(server.start());
        scrobble_clock_fake(true);
        auto app = connectedApp(server);
        QVERIFY(pin(*app, Kind::Song, QStringLiteral("s0-0-0"), 1));
        server.starredIds.remove(QStringLiteral("s0-0-0"));
        app->mode().setManualOffline(true);
        QTRY_VERIFY_WITH_TIMEOUT(app->mode().getOffline(), kLongWait);

        app->annotations.setStarred(QVariant::fromValue(songOf(QStringLiteral("s0-0-1"))), true);
        app->annotations.setRating(QVariant::fromValue(songOf(QStringLiteral("s0-0-2"))), 4);
        // The play of a song that is ready is the scrobble. The queue holds the song and then the next one.
        app->playback().playSong(QVariant::fromValue(songOf(QStringLiteral("s0-0-0"))));
        waitForFile(*app, QStringLiteral("s0-0-0"));
        scripted_set_duration(200'000);
        scripted_set_position(500);
        QTRY_VERIFY_WITH_TIMEOUT(app->controller().property("positionMs").toLongLong() >= 500, kLongWait);
        app->playback().addSongToQueue(QVariant::fromValue(songOf(QStringLiteral("s0-0-1"))));
        QTRY_COMPARE_WITH_TIMEOUT(queueIds(app->queue()), (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1")}), kLongWait);
        scrobble_clock_advance(kHalfMs);
        // The star and the rating change the cache at once. The queue holds the writes: star, rating, scrobble, and the play queue.
        QTRY_COMPARE_WITH_TIMEOUT(app->session().writeQueueOf()->getPendingCount(), 4, 15'000);
        QVERIFY(server.scrobbles.isEmpty());
        QVERIFY(!server.starredIds.contains(QStringLiteral("s0-0-1")));
        QTRY_VERIFY_WITH_TIMEOUT(!QString::fromStdString(std::string(library_starred_at(0, "s0-0-1"))).isEmpty(), kLongWait);
        QCOMPARE(app->scrobbler.property("pendingCount").toInt(), 1);

        // The server is there again. The queue goes out in order. The play keeps its time.
        app->mode().goOnline();
        QTRY_COMPARE_WITH_TIMEOUT(app->session().writeQueueOf()->getPendingCount(), 0, kLongWait);
        QVERIFY(server.starredIds.contains(QStringLiteral("s0-0-1")));
        QCOMPARE(server.ratings.value(QStringLiteral("s0-0-2")), 4);
        int submissions = 0;
        for (const auto &call : server.scrobbles) {
            if (call.submission) {
                ++submissions;
                QCOMPARE(call.playedAtMs, kBaseEpoch);
            }
        }
        QCOMPARE(submissions, 1);
        QCOMPARE(server.playQueue.ids, (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1")}));
    }

    void aConnectionFailureWhileOnlineKeepsTheHeartAndSendsItLater()
    {
        FakeNavidrome server(1, 2, 3);
        QVERIFY(server.start());
        write_queue_timings(100, 1);
        auto app = connectedApp(server);
        server.starredIds.remove(QStringLiteral("s0-0-1"));
        server.http().stop();
        app->annotations.setStarred(QVariant::fromValue(songOf(QStringLiteral("s0-0-1"))), true);
        QTRY_COMPARE_WITH_TIMEOUT(app->session().writeQueueOf()->getPendingCount(), 1, kLongWait);
        QVERIFY(app->annotations.getErrorMessage().isEmpty()); // The mark stays: no message and no rollback.
        QVERIFY(server.http().start());
        QTRY_COMPARE_WITH_TIMEOUT(app->session().writeQueueOf()->getPendingCount(), 0, kLongWait);
        QVERIFY(server.starredIds.contains(QStringLiteral("s0-0-1")));
    }

    void theSearchOfflineFindsOnlyWhatIsReady()
    {
        FakeNavidrome server(1, 2, 3);
        prepare(server);
        QVERIFY(server.start());
        auto app = connectedApp(server);
        QVERIFY(pin(*app, Kind::Album, QStringLiteral("al0-0"), 3));
        app->mode().setManualOffline(true);
        QTRY_VERIFY_WITH_TIMEOUT(app->mode().getOffline(), kLongWait);
        // The names of the first album and its songs hold "0000-0". The songs of the second album are not ready.
        app->search.search(QStringLiteral("0000-"));
        QTRY_COMPARE_WITH_TIMEOUT(app->search.getState(), Rust::Search::SearchState::Done, kLongWait);
        QCOMPARE(app->search.songsList().size(), 3);
        QCOMPARE(app->search.artistsList().size(), 0);
        QCOMPARE(app->search.albumsList().size(), 1);
        QVERIFY(app->search.songsList().first().value<Song>().id.startsWith(QStringLiteral("s0-0-")));
    }

    void cachedSongCoverAndLyricsKeepWorkingOffline()
    {
        FakeNavidrome server(1, 2, 3);
        prepare(server);
        server.lyrics.insert(QStringLiteral("s0-0-1"), {false, 0, {{0, QStringLiteral("stored line")}}});
        QVERIFY(server.start());
        auto app = connectedApp(server);
        QVERIFY(pin(*app, Kind::Album, QStringLiteral("al0-0"), 3));
        // The downloader stores the lyrics of a song after its file, and the covers come after the song files.
        const QString coverId = QStringLiteral("al-al0-0");
        QTRY_VERIFY_WITH_TIMEOUT(server.hits(QStringLiteral("/rest/getLyricsBySongId")) >= 3, kLongWait);
        QTRY_VERIFY_WITH_TIMEOUT(!std::string(Cover::cover_offline_path(::rust::Str(coverId.toUtf8().constData()))).empty(), kLongWait);
        QTest::qWait(300);
        app->mode().setManualOffline(true);
        QTRY_VERIFY_WITH_TIMEOUT(app->mode().getOffline(), kLongWait);
        QTest::qWait(200);
        server.http().clearRequests();

        // The song plays from its file. The lyrics come from the offline record.
        app->app.lyrics->setActive(true);
        app->playback().playSong(QVariant::fromValue(songOf(QStringLiteral("s0-0-1"))));
        waitForFile(*app, QStringLiteral("s0-0-1"));
        QTRY_VERIFY_WITH_TIMEOUT(app->app.lyrics->property("hasLyrics").toBool(), kLongWait);
        // The offline cover file answers. A song of an album pin has a cover file.
        CoverArtProvider provider;
        QVERIFY(cover(provider, coverId, 256).isValid());
        QVERIFY(server.http().requests().isEmpty());
    }

    void playingAnAlbumInTheOfflineModeQueuesOnlyTheReadySongs()
    {
        FakeNavidrome server(1, 2, 3);
        prepare(server);
        QVERIFY(server.start());
        auto app = connectedApp(server);
        // Two of the three songs of the second album are ready.
        QVERIFY(pin(*app, Kind::Song, QStringLiteral("s0-1-0"), 1));
        QVERIFY(pin(*app, Kind::Song, QStringLiteral("s0-1-2"), 2));
        app->mode().setManualOffline(true);
        QTRY_VERIFY_WITH_TIMEOUT(app->mode().getOffline(), kLongWait);
        server.clearHits();

        app->playback().addToQueue({{QStringLiteral("albumId"), QStringLiteral("al0-1")}});
        QTRY_COMPARE_WITH_TIMEOUT(app->queue().property("count").toInt(), 2, kLongWait);
        QCOMPARE(queueIds(app->queue()), (QStringList{QStringLiteral("s0-1-0"), QStringLiteral("s0-1-2")}));

        // Online the same list holds all songs of the album.
        app->mode().goOnline();
        QTRY_VERIFY_WITH_TIMEOUT(!app->mode().getOffline(), kLongWait);
        app->playback().addToQueue({{QStringLiteral("albumId"), QStringLiteral("al0-1")}});
        QTRY_COMPARE_WITH_TIMEOUT(app->queue().property("count").toInt(), 5, kLongWait);
    }

    void theQueueSkipsSongsThatAreNotReadyWithOneMessageForEachRun()
    {
        FakeNavidrome server(1, 2, 3);
        prepare(server);
        QVERIFY(server.start());
        auto app = connectedApp(server);
        QVERIFY(pin(*app, Kind::Album, QStringLiteral("al0-0"), 3));
        app->mode().setManualOffline(true);
        QTRY_VERIFY_WITH_TIMEOUT(app->mode().getOffline(), kLongWait);
        server.clearHits();
        scripted_url_log_clear();

        QStringList notices;
        connect(&app->playback(), &Rust::Playback::offlineNotice, this, [&notices](const QString &notice) { notices.append(notice); });
        // Ready: s0-0-*. Not ready: s0-1-*.
        QList<QVariant> queue;
        for (const char *id : {"s0-0-0", "s0-1-0", "s0-1-1", "s0-0-1", "s0-1-2", "s0-0-2"}) {
            queue.append(QVariant::fromValue(songOf(QString::fromLatin1(id))));
        }
        app->playback().playSongList(queue, 0);
        waitForFile(*app, QStringLiteral("s0-0-0"));
        QCOMPARE(app->queue().property("count").toInt(), 6); // The queue keeps all songs.
        QVERIFY(notices.isEmpty());

        // Next skips two songs with one message.
        app->controller().next();
        QTRY_COMPARE_WITH_TIMEOUT(currentId(app->queue()), QStringLiteral("s0-0-1"), kLongWait);
        QTRY_COMPARE_WITH_TIMEOUT(notices.size(), 1, kLongWait);
        QTest::qWait(300);
        QCOMPARE(notices.size(), 1);
        // The end of the song goes on to the next song that is ready. The player never gets the address of a song that is not ready.
        scripted_finish_song();
        QTRY_COMPARE_WITH_TIMEOUT(currentId(app->queue()), QStringLiteral("s0-0-2"), kLongWait);
        QTRY_COMPARE_WITH_TIMEOUT(notices.size(), 2, kLongWait);
        QTest::qWait(300);
        QCOMPARE(notices.size(), 2);
        // Previous skips the same way.
        app->controller().previous();
        QTRY_COMPARE_WITH_TIMEOUT(currentId(app->queue()), QStringLiteral("s0-0-1"), kLongWait);
        QTRY_COMPARE_WITH_TIMEOUT(notices.size(), 3, kLongWait);
        QTest::qWait(300);
        QCOMPARE(notices.size(), 3);
        QVERIFY(streamedIds().isEmpty());
        QVERIFY(onlyFilesOf({QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1"), QStringLiteral("s0-0-2")}));

        // A jump to a song that is not ready goes to the next song that is ready.
        app->controller().playIndex(1);
        QTRY_COMPARE_WITH_TIMEOUT(currentId(app->queue()), QStringLiteral("s0-0-1"), kLongWait);
        QTRY_COMPARE_WITH_TIMEOUT(notices.size(), 4, kLongWait);
        QTest::qWait(300);
        QCOMPARE(notices.size(), 4);
        QVERIFY(onlyFilesOf({QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1"), QStringLiteral("s0-0-2")}));
    }

    void aQueueWithNoSongThatIsReadyStopsWithOneMessage()
    {
        FakeNavidrome server(1, 2, 3);
        prepare(server);
        QVERIFY(server.start());
        auto app = connectedApp(server);
        app->mode().setManualOffline(true);
        QTRY_VERIFY_WITH_TIMEOUT(app->mode().getOffline(), kLongWait);
        server.clearHits();
        scripted_url_log_clear();
        QSignalSpy notices(&app->playback(), &Rust::Playback::offlineNotice);
        app->playback().playSongList({QVariant::fromValue(songOf(QStringLiteral("s0-1-0"))), QVariant::fromValue(songOf(QStringLiteral("s0-1-1")))}, 0);
        QTRY_COMPARE_WITH_TIMEOUT(notices.count(), 1, kLongWait);
        QTest::qWait(300);
        QCOMPARE(notices.count(), 1);
        QVERIFY(!app->controller().property("playing").toBool());
        QCOMPARE(app->queue().property("count").toInt(), 2);
        // The player never got an address.
        QVERIFY(loggedUrls().isEmpty());
    }

    void aSongThatIsNotReadyPlaysAgainWhenTheServerIsBack()
    {
        FakeNavidrome server(1, 2, 3);
        prepare(server);
        QVERIFY(server.start());
        auto app = connectedApp(server);
        app->mode().setManualOffline(true);
        QTRY_VERIFY_WITH_TIMEOUT(app->mode().getOffline(), kLongWait);
        scripted_url_log_clear();
        app->playback().playSongList({QVariant::fromValue(songOf(QStringLiteral("s0-1-0")))}, 0);
        QTest::qWait(300);
        QVERIFY(!app->controller().property("playing").toBool());
        QVERIFY(loggedUrls().isEmpty());
        app->mode().goOnline();
        QTRY_VERIFY_WITH_TIMEOUT(!app->mode().getOffline(), kLongWait);
        app->playback().playSongList({QVariant::fromValue(songOf(QStringLiteral("s0-1-0")))}, 0);
        QTRY_VERIFY_WITH_TIMEOUT(app->controller().property("playing").toBool(), kLongWait);
        // The player gets the stream of the server. (The server gets no request: the scripted player opens no URL.)
        QTRY_VERIFY_WITH_TIMEOUT(streamedIds().contains(QStringLiteral("s0-1-0")), kLongWait);
    }

    void aStartWithoutTheServerRestoresTheLocalCopyOfTheQueue()
    {
        FakeNavidrome server(1, 2, 3);
        prepare(server);
        QVERIFY(server.start());
        {
            auto app = connectedApp(server);
            QVERIFY(pin(*app, Kind::Album, QStringLiteral("al0-0"), 3));
            app->playback().playSongList({QVariant::fromValue(songOf(QStringLiteral("s0-0-0"))), QVariant::fromValue(songOf(QStringLiteral("s0-1-0"))),
                                          QVariant::fromValue(songOf(QStringLiteral("s0-0-1")))},
                                         1);
            QTRY_COMPARE_WITH_TIMEOUT(server.playQueueSaves, 1, kLongWait);
            QTRY_COMPARE_WITH_TIMEOUT(localCopy(), QStringLiteral("1|s0-0-0,s0-1-0,s0-0-1"), kLongWait);
        }
        // The next start has no server: the queue comes from the local copy, and the server gets no write.
        server.http().stop();
        server.playQueueSaves = 0;
        ModeApp app(this, true);
        QTRY_COMPARE_WITH_TIMEOUT(app.mode().getState(), OfflineState::OfflineAutomatic, kLongWait);
        QTRY_COMPARE_WITH_TIMEOUT(app.queue().property("count").toInt(), 3, kLongWait);
        QTRY_COMPARE_WITH_TIMEOUT(app.queue().property("currentIndex").toInt(), 1, kLongWait);
        QCOMPARE(currentId(app.queue()), QStringLiteral("s0-1-0"));
        QVERIFY(!app.controller().property("playing").toBool());
        QTest::qWait(300);
        QCOMPARE(server.playQueueSaves, 0);
    }

    void theQueueOfAReachableServerWinsOverTheLocalCopy()
    {
        FakeNavidrome server(1, 2, 3);
        QVERIFY(server.start());
        {
            auto app = connectedApp(server);
            app->playback().playSongList({QVariant::fromValue(songOf(QStringLiteral("s0-0-0"))), QVariant::fromValue(songOf(QStringLiteral("s0-0-1")))}, 0);
            QTRY_COMPARE_WITH_TIMEOUT(server.playQueueSaves, 1, kLongWait);
            QTRY_COMPARE_WITH_TIMEOUT(localCopy(), QStringLiteral("0|s0-0-0,s0-0-1"), kLongWait);
        }
        // Another device wrote a different queue in the meantime.
        server.playQueue.ids = {QStringLiteral("s0-1-0"), QStringLiteral("s0-1-1"), QStringLiteral("s0-1-2")};
        server.playQueue.current = 2;
        server.playQueueSaves = 0;
        ModeApp app(this, true);
        QTRY_VERIFY_WITH_TIMEOUT(app.queue().property("count").toInt() > 0, kLongWait);
        QTest::qWait(1000);
        QTRY_COMPARE_WITH_TIMEOUT(app.queue().property("count").toInt(), 3, 3000);
        QCOMPARE(currentId(app.queue()), QStringLiteral("s0-1-2"));
        // The local copy follows the queue of the server.
        QTRY_COMPARE_WITH_TIMEOUT(localCopy(), QStringLiteral("2|s0-1-0,s0-1-1,s0-1-2"), kLongWait);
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
            QVERIFY(pin(*app, Kind::Album, QStringLiteral("al0-0"), 3));
        }
        // The next start has no server. The stored queue cannot be read.
        server.http().stop();
        ModeApp app(this, true);
        QTRY_COMPARE_WITH_TIMEOUT(app.mode().getState(), OfflineState::OfflineAutomatic, kLongWait);
        // No local copy exists: the first app did not restore or write a queue. The queue stays empty until the server is back.
        QTest::qWait(300);
        QCOMPARE(app.queue().property("count").toInt(), 0);
        QVERIFY(server.http().start());
        QTRY_COMPARE_WITH_TIMEOUT(app.mode().getState(), OfflineState::Online, kLongWait);
        QTRY_COMPARE_WITH_TIMEOUT(app.queue().property("count").toInt(), 3, kLongWait);
        // Offline again: the queue keeps its three songs, and play starts at the first song that is ready from the current row on.
        app.mode().setManualOffline(true);
        QTRY_COMPARE_WITH_TIMEOUT(offline_ready_files(), 3, kLongWait);
        QCOMPARE(app.queue().property("currentIndex").toInt(), 1);
        app.controller().play();
        QTRY_COMPARE_WITH_TIMEOUT(currentId(app.queue()), QStringLiteral("s0-0-1"), kLongWait);
        QCOMPARE(app.queue().property("count").toInt(), 3);
    }

    void startPopulatesOfflineSettingsAndBackendStateImmediately()
    {
        {
            Rust::AppSettings saved;
            saved.setConfigPath(m_config.filePath(QStringLiteral("flutterplayrc")));
            saved.setOfflineSettings(root(), QStringLiteral("mp3@192"), true);
            saved.shutdown();
        }
        ManualChoiceApp app(this, false);
        // Immediately after session->start() returns (before connectToServer()), initial state is populated on the QObjects.
        QVERIFY(app.controller->property("storageChosen").toBool());
        QCOMPARE(app.controller->property("storageDirectory").toString(), root());
        QCOMPARE(app.controller->property("format").toString(), QStringLiteral("mp3"));
        QCOMPARE(app.controller->property("bitRate").toInt(), 192);
        QCOMPARE(app.session->getState(), SessionState::NoServer);
        QCOMPARE(app.mode().getState(), OfflineState::Online);
        QVERIFY(app.mode().getGroupAvailable());
    }
};

QTEST_MAIN(TestOfflineModeAppRs)
#include "tst_offlinemodeapp.moc"
