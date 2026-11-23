// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_playbackoffline.cpp to the Rust objects. The C++ test checks the playback from the offline cache.
// The core runs on the fake server and on temporary folders. The case names are the names of tst_playbackoffline.cpp (12 cases, with
// aSongThatIsNotPinnedStreams).
//
// The audio is the scripted player. It never opens a URL, and it has no audio position (no audioPts) and no signal playBegan. So a
// check of the player reads the URLs that the core gave to the player (scripted_url_log, scripted_current_url):
//  - "The server gets no stream request" is "No URL of the log is a stream (the path /rest/stream)".
//  - "The server gets a stream request for a song" is "A URL of the log is the stream of the song".
//  - "The song plays from its file" is "The URL that plays is the file of the song" (offline_song_path).
//  - "The position is more than 300 ms" is "The player plays, and the URL is the right one".
//  - "Two songs began (playBegan)" is "The log has the load of the first song and the next file, in order".
//  - "The audio position of a file is the position in the song" is "After the seek the player plays the same file, and the URL did
//    not change to a stream with an offset".
//
// DIFFERENCES FROM tst_playbackoffline.cpp:
//  - The Rust objects show the state that the core sends, so the checks wait (QTRY).
//  - The song values of a call reach the core as song ids. The core reads the songs from its library cache. So the bit rate of the song
//    comes from the cache (library_seed_song_bit_rate) and the length of the bar is the length of the song in the cache.
//  - The scripted player does not end a song after its length. The test ends it with scripted_finish_song().
//  - The report of the sync (songsChanged) is not visible. The case of the changed song checks the file and the log of the URLs.
//  - A sync starts with the sync of the library (refresh), and the hook offline_sync_starts counts the syncs of the pins.
#include "araeplay_desktop/src/group_playback.cxxqt.h"
#include "araeplay_desktop/src/play_queue_model.cxxqt.h"
#include "araeplay_desktop/src/playback_controller.cxxqt.h"
#include "core/api/records.h"
#include "core/player/clicktrack.h"
#include "offlineapp.h"
#include "testing/fakenavidrome.h"

#include <KLocalizedString>

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QSet>
#include <QTemporaryDir>
#include <QTest>
#include <QUrlQuery>

#include <memory>
#include <string>

using namespace Araeplay;
using namespace Araeplay::Testing;

namespace
{
using Kind = Rust::OfflineController::OfflineControllerKind;

constexpr int kLongWait = 30'000;

QByteArray contentOf(const QString &path)
{
    QFile file(path);
    return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray();
}

/// The number of different songs in a log of URLs. The core arms the next file more than once (set_next), and a stream URL has a new
/// salt each time. So a stream counts by its song id and a file by its path.
int distinctSongs(const QStringList &urls)
{
    QSet<QString> songs;
    for (const QString &url : urls) {
        songs.insert(isStreamUrl(url) ? QUrlQuery(QUrl(url)).queryItemValue(QStringLiteral("id")) : localPathOf(url));
    }
    return songs.size();
}

QString currentId(Rust::PlayQueueModel &queue)
{
    return queue.item(queue.property("currentIndex").toInt()).value<Song>().id;
}

Song songOf(const QString &id, qint64 durationMs)
{
    Song song;
    song.id = id;
    song.title = QStringLiteral("Song");
    song.durationMs = durationMs;
    return song;
}

/// A song record as the library gives it for the album al0-0 of the fake server (its album and ReplayGain values). The UI sends
/// this record on a play. A bare record gets these values from the library cache after the first prefetch, and a changed gain
/// makes the next song be set again.
Song libraryRecordOf(const QString &id, qint64 durationMs)
{
    Song song = songOf(id, durationMs);
    const int index = id.section(QLatin1Char('-'), 2).toInt();
    song.albumId = QStringLiteral("al0-0");
    song.albumName = QStringLiteral("Album 0000-0");
    song.artistName = QStringLiteral("Artist 0000");
    song.replayGainTrackGain = -4.5 - index;
    song.replayGainAlbumGain = -6.0;
    song.replayGainTrackPeak = 0.8 + 0.05 * index;
    song.replayGainAlbumPeak = 0.95;
    return song;
}
} // namespace

class TestPlaybackOfflineRs : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    QTemporaryDir m_config;
    QTemporaryDir m_audio;
    ::rust::Box<TestWallet> m_wallet = new_test_wallet();
    QByteArray m_shortWav; ///< 2 seconds.
    QByteArray m_longWav;  ///< 30 seconds.

    /// The folder of the offline cache of a fixture.
    QString m_root;

    Rust::PlayQueueModel &queueOf(OfflineApp &app) { return *app.playback->getQueue(); }
    Rust::PlaybackController &controllerOf(OfflineApp &app) { return *app.playback->getController(); }

    /// The application objects that the composition root makes, for a fake server. The fixture connects to the server and waits for the sync.
    std::unique_ptr<OfflineApp> makeFixture(FakeNavidrome &server, const QString &quality = QStringLiteral("original"), const QString &folder = QString())
    {
        m_root = folder.isEmpty() ? m_data.filePath(QStringLiteral("offline")) : folder;
        auto app = std::make_unique<OfflineApp>(OfflineApp::Dirs{m_data.path(), m_cache.path(), m_config.path(), &m_wallet},
                                                OfflineSettings::fromStored(m_root, quality, true), true);
        app->playback->setRestoreQueue(false);
        app->connectToServer(server);
        return app;
    }

    QString fileOf(const QString &songId) const
    {
        return offlineFileOf(m_root, songId);
    }

    /// Wait until the player plays the file of a song.
    void waitForFile(OfflineApp &app, const QString &songId)
    {
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(app).property("playing").toBool(), kLongWait);
        const QString file = fileOf(songId);
        QVERIFY(!file.isEmpty());
        QTRY_COMPARE_WITH_TIMEOUT(localPathOf(currentUrl()), file, kLongWait);
    }

    /// A server whose songs (one artist, one album) are WAV files. "longSongs" get the file of 30 seconds.
    void prepare(FakeNavidrome &server, const QStringList &longSongs = {})
    {
        server.serveSongFiles = true;
        for (int song = 0; song < server.totalSongs(); ++song) {
            const QString id = QStringLiteral("s0-0-%1").arg(song);
            server.songFiles.insert(id, longSongs.contains(id) ? m_longWav : m_shortWav);
        }
    }

    static QVariantMap albumList()
    {
        return {{QStringLiteral("albumId"), QStringLiteral("al0-0")}};
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
        QVERIFY(m_data.isValid() && m_cache.isValid() && m_config.isValid() && m_audio.isValid());
        QVERIFY(writeClickTrack(m_audio.filePath(QStringLiteral("short.wav")), 2));
        QVERIFY(writeClickTrack(m_audio.filePath(QStringLiteral("long.wav")), 30));
        m_shortWav = contentOf(m_audio.filePath(QStringLiteral("short.wav")));
        m_longWav = contentOf(m_audio.filePath(QStringLiteral("long.wav")));
        QVERIFY(!m_shortWav.isEmpty() && !m_longWav.isEmpty());
    }

    void init()
    {
        stop_test_app();
        QDir(m_data.path()).removeRecursively();
        QDir(m_cache.path()).removeRecursively();
        QFile::remove(m_config.filePath(QStringLiteral("araeplayrc")));
        m_wallet->clear();
        m_wallet->set_failure(::rust::Str(""));
        m_wallet->set_silent(false);
    }

    void cleanup()
    {
        stop_test_app();
    }

    void aSongThatIsNotPinnedStreams()
    {
        FakeNavidrome server(1, 1, 2);
        prepare(server);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        scripted_url_log_clear();

        f->playback->play(albumList(), 0);
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(*f).property("playing").toBool(), kLongWait);
        QTRY_VERIFY_WITH_TIMEOUT(streamedIds().contains(QStringLiteral("s0-0-0")), kLongWait);
    }

    void aPinnedSongPlaysFromItsFileAndTheServerGetsNoStreamRequest()
    {
        FakeNavidrome server(1, 1, 2);
        prepare(server);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        QVERIFY(f->pinAndWait(Kind::Album, QStringLiteral("al0-0"), 2));
        scripted_url_log_clear();

        f->playback->play(albumList(), 0);
        waitForFile(*f, QStringLiteral("s0-0-0"));
        QVERIFY(streamedIds().isEmpty());
        // The queue shows the same song data as for a stream.
        QCOMPARE(currentId(queueOf(*f)), QStringLiteral("s0-0-0"));
        QCOMPARE(queueOf(*f).item(0).value<Song>().title, QStringLiteral("Song 0000-0-00"));
        // The bar shows the length of the server.
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(*f).property("durationMs").toLongLong(), queueOf(*f).item(0).value<Song>().durationMs, kLongWait);
    }

    void aCachedFileIgnoresTheStreamingBitRate()
    {
        FakeNavidrome server(1, 1, 2);
        prepare(server, {QStringLiteral("s0-0-0")});
        QVERIFY(server.start());
        auto f = makeFixture(server);
        QVERIFY(f->pinAndWait(Kind::Song, QStringLiteral("s0-0-0"), 1));
        QCOMPARE(f->controller->property("format").toString(), QStringLiteral("original"));
        // A bit rate above the limit: a stream would be a transcode.
        QVERIFY(library_seed_song_bit_rate("s0-0-0", 900));
        scripted_url_log_clear();

        f->playback->setMaxStreamBitRate(64);
        f->playback->playSong(QVariant::fromValue(songOf(QStringLiteral("s0-0-0"), 30'000)));
        waitForFile(*f, QStringLiteral("s0-0-0"));
        // A seek in the file does not ask for a stream that starts later.
        controllerOf(*f).seek(20'000);
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(*f).property("positionMs").toLongLong() >= 19'900 && controllerOf(*f).property("positionMs").toLongLong() < 25'000,
                                 kLongWait);
        QVERIFY(streamedIds().isEmpty());
        QCOMPARE(localPathOf(currentUrl()), fileOf(QStringLiteral("s0-0-0")));
    }

    void aSeekInACachedFileStaysInTheFile()
    {
        FakeNavidrome server(1, 1, 2);
        prepare(server, {QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1")});
        QVERIFY(server.start());
        auto f = makeFixture(server);
        QVERIFY(f->pinAndWait(Kind::Album, QStringLiteral("al0-0"), 2));
        scripted_url_log_clear();

        f->playback->play(albumList(), 0);
        waitForFile(*f, QStringLiteral("s0-0-0"));
        controllerOf(*f).seek(12'000);
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(*f).property("positionMs").toLongLong() >= 11'900 && controllerOf(*f).property("positionMs").toLongLong() < 20'000,
                                 kLongWait);
        // The player plays the same file after the seek: the position of the engine is the position in the song.
        QVERIFY(controllerOf(*f).property("playing").toBool());
        QCOMPARE(localPathOf(currentUrl()), fileOf(QStringLiteral("s0-0-0")));
        QVERIFY(streamedIds().isEmpty());
        QCOMPARE(loggedUrls().size(), 2); // The file and the next file. No load for the seek.
    }

    void gaplessBetweenTwoCachedSongsNeedsNoStream()
    {
        FakeNavidrome server(1, 1, 2);
        prepare(server);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        QVERIFY(f->pinAndWait(Kind::Album, QStringLiteral("al0-0"), 2));
        scripted_url_log_clear();

        f->playback->play(albumList(), 0);
        // The core gives the first file to the player and sets the second file as the next one.
        QTRY_COMPARE_WITH_TIMEOUT(loggedUrls().size(), 2, kLongWait);
        scripted_finish_song();
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(*f).property("currentIndex").toInt(), 1, kLongWait);
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(*f).property("playing").toBool(), kLongWait);
        QCOMPARE(loggedUrls().size(), 2);
        QCOMPARE(localPathOf(loggedUrls().at(0)), fileOf(QStringLiteral("s0-0-0")));
        QCOMPARE(localPathOf(loggedUrls().at(1)), fileOf(QStringLiteral("s0-0-1")));
        QCOMPARE(localPathOf(currentUrl()), fileOf(QStringLiteral("s0-0-1")));
        scripted_finish_song();
        QTRY_VERIFY_WITH_TIMEOUT(!controllerOf(*f).property("playing").toBool(), kLongWait);
        QVERIFY(streamedIds().isEmpty());
    }

    void gaplessBetweenACachedAndAStreamedSongWorksInBothOrders()
    {
        FakeNavidrome server(1, 1, 2);
        prepare(server);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        QVERIFY(f->pinAndWait(Kind::Song, QStringLiteral("s0-0-0"), 1));

        for (const bool cachedFirst : {true, false}) {
            scripted_url_log_clear();
            QStringList ids{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1")};
            if (!cachedFirst) {
                ids.swapItemsAt(0, 1);
            }
            QList<QVariant> songs;
            for (const QString &id : ids) {
                songs.append(QVariant::fromValue(libraryRecordOf(id, 2000)));
            }
            f->playback->playSongList(songs, 0);
            // Both songs are known to the player when the log names two different songs.
            QTRY_COMPARE_WITH_TIMEOUT(distinctSongs(loggedUrls()), 2, kLongWait);
            scripted_finish_song();
            QTRY_COMPARE_WITH_TIMEOUT(queueOf(*f).property("currentIndex").toInt(), 1, kLongWait);
            QTRY_VERIFY_WITH_TIMEOUT(controllerOf(*f).property("playing").toBool(), kLongWait);
            scripted_finish_song();
            QTRY_VERIFY_WITH_TIMEOUT(!controllerOf(*f).property("playing").toBool(), kLongWait);
            // Only the song that is not pinned came from the server.
            QCOMPARE(streamedIds(), (QStringList{QStringLiteral("s0-0-1")}));
            // The pinned song came from its file.
            const QStringList urls = loggedUrls();
            QCOMPARE(localPathOf(urls.at(cachedFirst ? 0 : 1)), fileOf(QStringLiteral("s0-0-0")));
        }
    }

    void aMissingFileFallsBackToTheStreamAndIsMadeAgain()
    {
        FakeNavidrome server(1, 1, 2);
        prepare(server);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        QVERIFY(f->pinAndWait(Kind::Song, QStringLiteral("s0-0-0"), 1));
        const QString path = fileOf(QStringLiteral("s0-0-0"));
        QVERIFY(QFileInfo::exists(path));
        QVERIFY(QFile::remove(path));
        scripted_url_log_clear();

        f->playback->playSong(QVariant::fromValue(songOf(QStringLiteral("s0-0-0"), 2000)));
        // The song plays from the server. The cache makes the file again.
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(*f).property("playing").toBool(), kLongWait);
        QTRY_VERIFY_WITH_TIMEOUT(streamedIds().contains(QStringLiteral("s0-0-0")), kLongWait);
        QTRY_VERIFY_WITH_TIMEOUT(QFileInfo::exists(path) && !fileOf(QStringLiteral("s0-0-0")).isEmpty(), kLongWait);
        QCOMPARE(contentOf(path), server.fileOf(QStringLiteral("s0-0-0")));
    }

    void aCachedTranscodePlaysAndTheLengthMayDiffer()
    {
        FakeNavidrome server(1, 1, 2);
        prepare(server, {QStringLiteral("s0-0-0")});
        QVERIFY(server.start());
        auto f = makeFixture(server, QStringLiteral("mp3@64"));
        QVERIFY(f->pinAndWait(Kind::Song, QStringLiteral("s0-0-0"), 1));
        const QString path = fileOf(QStringLiteral("s0-0-0"));
        QVERIFY(path.endsWith(QLatin1String(".mp3")));
        // The fake transcoder keeps a part of the file. The file is shorter than the song of the server.
        QVERIFY(QFileInfo(path).size() < m_longWav.size());
        scripted_url_log_clear();

        f->playback->playSong(QVariant::fromValue(songOf(QStringLiteral("s0-0-0"), 30'000)));
        waitForFile(*f, QStringLiteral("s0-0-0"));
        QVERIFY(streamedIds().isEmpty());
        // The bar keeps the length of the server, also when the engine reports the shorter length of the file. The seek bar and the clamp
        // of a seek use it too.
        const qint64 serverLength = queueOf(*f).item(0).value<Song>().durationMs;
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(*f).property("durationMs").toLongLong(), serverLength, kLongWait);
        scripted_set_duration(1500);
        QTest::qWait(300);
        QCOMPARE(controllerOf(*f).property("durationMs").toLongLong(), serverLength);
        controllerOf(*f).seek(1000);
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(*f).property("positionMs").toLongLong() >= 900, kLongWait);
        // A seek behind the end of the file ends the song, and nothing breaks.
        controllerOf(*f).seek(29'000);
        scripted_finish_song();
        QTRY_VERIFY_WITH_TIMEOUT(!controllerOf(*f).property("playing").toBool(), kLongWait);
        QVERIFY(streamedIds().isEmpty());
    }

    void aFolderWithSpacesAndUnusualLettersWorks()
    {
        FakeNavidrome server(1, 1, 2);
        prepare(server);
        QVERIFY(server.start());
        const QString folder = m_data.filePath(QStringLiteral("Mü sic & more #1 100% [x], y=z/ä ö ß 音楽"));
        auto f = makeFixture(server, QStringLiteral("original"), folder);
        QVERIFY(f->pinAndWait(Kind::Album, QStringLiteral("al0-0"), 2));
        const QString path = fileOf(QStringLiteral("s0-0-0"));
        QVERIFY(path.startsWith(folder));
        QVERIFY(QFileInfo::exists(path));
        scripted_url_log_clear();

        f->playback->play(albumList(), 0);
        waitForFile(*f, QStringLiteral("s0-0-0"));
        QVERIFY(streamedIds().isEmpty());
        scripted_finish_song();
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(*f).property("currentIndex").toInt(), 1, kLongWait);
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(*f).property("playing").toBool(), kLongWait);
        QCOMPARE(localPathOf(currentUrl()), fileOf(QStringLiteral("s0-0-1")));
        QVERIFY(streamedIds().isEmpty());
    }

    void aGroupIgnoresTheCache()
    {
        FakeNavidrome server(1, 1, 2);
        prepare(server);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        QVERIFY(f->pinAndWait(Kind::Album, QStringLiteral("al0-0"), 2));
        scripted_url_log_clear();

        Rust::GroupPlayback *group = f->playback->getGroup();
        QVERIFY(group->host(QStringLiteral("Room"), QStringLiteral("Room"), Rust::GroupPlayback::GroupPlaybackGroupMode::Equal));
        QTRY_VERIFY_WITH_TIMEOUT(group->inGroupValue(), kLongWait);
        f->playback->play(albumList(), 0);
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(*f).property("playing").toBool(), kLongWait);
        QTRY_VERIFY_WITH_TIMEOUT(streamedIds().contains(QStringLiteral("s0-0-0")), kLongWait);
        // The next song streams too.
        scripted_finish_song();
        QTRY_VERIFY_WITH_TIMEOUT(streamedIds().contains(QStringLiteral("s0-0-1")), kLongWait);

        // Outside of the group the cache is used again.
        group->leave();
        QTRY_VERIFY_WITH_TIMEOUT(!group->inGroupValue(), kLongWait);
        scripted_url_log_clear();
        f->playback->play(albumList(), 0);
        waitForFile(*f, QStringLiteral("s0-0-0"));
        QVERIFY(streamedIds().isEmpty());
    }

    void aSongThatChangedOnTheServerStillPlaysTheOldFile()
    {
        FakeNavidrome server(1, 1, 2);
        prepare(server);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        QVERIFY(f->pinAndWait(Kind::Album, QStringLiteral("al0-0"), 2));
        const QString path = fileOf(QStringLiteral("s0-0-0"));
        const QByteArray before = contentOf(path);
        QVERIFY(!before.isEmpty());

        // The server has another file. The downloader waits, so the old file is the only file.
        f->controller->pause();
        QTRY_VERIFY_WITH_TIMEOUT(f->controller->property("paused").toBool(), kLongWait);
        server.songSizes.insert(QStringLiteral("s0-0-0"), 31'000'000);
        const int syncs = offline_sync_starts();
        f->session->refresh(true);
        QTRY_VERIFY_WITH_TIMEOUT(offline_sync_starts() > syncs, kLongWait);
        QTest::qWait(500);
        scripted_url_log_clear();

        f->playback->play(albumList(), 0);
        waitForFile(*f, QStringLiteral("s0-0-0"));
        QVERIFY(streamedIds().isEmpty());
        QCOMPARE(fileOf(QStringLiteral("s0-0-0")), path);
        QCOMPARE(contentOf(path), before);
    }

    void theSyncOfThePinsRunsAfterTheSyncOfTheLibrary()
    {
        FakeNavidrome server(1, 1, 2);
        prepare(server);
        QVERIFY(server.start());
        auto app = std::make_unique<OfflineApp>(OfflineApp::Dirs{m_data.path(), m_cache.path(), m_config.path(), &m_wallet},
                                                OfflineSettings::fromStored(m_data.filePath(QStringLiteral("offline")), QStringLiteral("original"), true), true);
        app->session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        app->session->confirmPlainHttp();
        // The sync of the pins starts once, and the library has synced by then.
        bool libraryHadSynced = false;
        QVERIFY(QTest::qWaitFor(
            [&]() {
                if (offline_sync_starts() > 0) {
                    libraryHadSynced = app->session->getLastSyncTime().isValid();
                    return true;
                }
                return false;
            },
            kLongWait));
        QVERIFY(libraryHadSynced);
        QTest::qWait(500);
        QCOMPARE(offline_sync_starts(), 1);
    }
};

QTEST_MAIN(TestPlaybackOfflineRs)
#include "tst_playbackoffline_rs.moc"
