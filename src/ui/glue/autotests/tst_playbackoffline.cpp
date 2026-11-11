// SPDX-License-Identifier: GPL-3.0-or-later
// Playback from the offline cache. These tests use the fake server and temporary folders only. The server holds WAV files that mpv
// can play, so a song that the server streams and a song from the cache sound the same. The tests count the requests of "stream".
#include "core/offline/offlinemanager.h"
#include "core/player/clicktrack.h"
#include "testing/fakediscovery.h"
#include "testing/fakenavidrome.h"
#include "testing/memorycredentialstore.h"
#include "ui/glue/appsettings.h"
#include "ui/glue/lyricscontroller.h"
#include "ui/glue/offlinebinding.h"
#include "ui/glue/playback.h"
#include "ui/glue/session.h"

#include <KLocalizedString>

#include <QDir>
#include <QFile>
#include <QFileInfo>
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
} // namespace

class TestPlaybackOffline : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    QTemporaryDir m_audio;
    QTemporaryDir m_config;
    MemoryCredentialStore m_credentials;
    QByteArray m_shortWav; ///< 2 seconds.
    QByteArray m_longWav; ///< 30 seconds.

    /// The application objects that the composition root makes, for a fake server.
    struct Fixture {
        Fixture(TestPlaybackOffline *test, const QString &configFile)
            : session(test->m_data.path(), test->m_cache.path(), &test->m_credentials)
            , offline(session.transport())
            , playback(&session)
            , settings(KSharedConfig::openConfig(configFile, KConfig::SimpleConfig))
            , lyrics(&session, &playback)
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
            binding = std::make_unique<OfflineBinding>(&session, &offline, lyrics.service(), &settings);
        }

        FakePublisher publisher;
        FakeBrowserBackend browserBackend;
        Session session;
        OfflineManager offline;
        Playback playback;
        AppSettings settings;
        LyricsController lyrics;
        std::unique_ptr<OfflineBinding> binding;
    };

    std::unique_ptr<Fixture> makeFixture(FakeNavidrome &server, const QString &quality = QStringLiteral("original"), const QString &folder = QString())
    {
        auto fixture = std::make_unique<Fixture>(this, m_config.filePath(QStringLiteral("araeplayrc")));
        const QString root = folder.isEmpty() ? m_data.filePath(QStringLiteral("offline")) : folder;
        fixture->settings.setOfflineSettings(OfflineSettings::fromStored(root, quality, true));
        fixture->session.start();
        fixture->session.connectToServer(QString(), server.url().toString(), server.user, server.password);
        fixture->session.confirmPlainHttp();
        return fixture;
    }

    static void waitForLibrary(Session &session)
    {
        QTRY_COMPARE_WITH_TIMEOUT(session.state(), Session::Ready, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(!session.isSyncing(), kLongWait);
    }

    /// Pin an item and wait until all of its files are on the disk and the index lists them.
    static bool pin(Fixture &f, PinKind kind, const QString &id, int expectedFiles)
    {
        QSignalSpy finished(&f.offline, &OfflineManager::pinFinished);
        f.offline.pin(kind, id);
        if (!QTest::qWaitFor([&]() { return !finished.isEmpty(); }, kLongWait) || finished.first().at(2).value<PinError>() != PinError::None) {
            return false;
        }
        return QTest::qWaitFor([&]() { return f.offline.downloader()->isIdle() && f.offline.localFiles()->count() == expectedFiles; }, kLongWait);
    }

    static QStringList streamed(const FakeNavidrome &server)
    {
        QStringList ids;
        for (const auto &call : server.streamCalls) {
            ids.append(call.songId);
        }
        return ids;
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

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
        KLocalizedString::setApplicationDomain("araeplay");
        QVERIFY(m_audio.isValid());
        QVERIFY(writeClickTrack(m_audio.filePath(QStringLiteral("short.wav")), 2));
        QVERIFY(writeClickTrack(m_audio.filePath(QStringLiteral("long.wav")), 30));
        m_shortWav = contentOf(m_audio.filePath(QStringLiteral("short.wav")));
        m_longWav = contentOf(m_audio.filePath(QStringLiteral("long.wav")));
        QVERIFY(!m_shortWav.isEmpty() && !m_longWav.isEmpty());
    }

    void init()
    {
        QDir(m_data.path()).removeRecursively();
        QDir(m_cache.path()).removeRecursively();
        QFile::remove(m_config.filePath(QStringLiteral("araeplayrc")));
        m_credentials.passwords.clear();
    }

    void aSongThatIsNotPinnedStreams()
    {
        FakeNavidrome server(1, 1, 2);
        prepare(server);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);

        f->playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTRY_VERIFY_WITH_TIMEOUT(f->playback.controller()->positionMs() > 300, kLongWait);
        QVERIFY(streamed(server).contains(QStringLiteral("s0-0-0")));
    }

    void aPinnedSongPlaysFromItsFileAndTheServerGetsNoStreamRequest()
    {
        FakeNavidrome server(1, 1, 2);
        prepare(server);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);
        QVERIFY(pin(*f, PinKind::Album, QStringLiteral("al0-0"), 2));
        server.streamCalls.clear();

        f->playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTRY_VERIFY_WITH_TIMEOUT(f->playback.controller()->positionMs() > 300, kLongWait);
        QVERIFY(f->playback.controller()->isPlaying());
        QVERIFY(server.streamCalls.isEmpty());
        // The queue shows the same song data as for a stream.
        QCOMPARE(f->playback.queue()->currentSong().id, QStringLiteral("s0-0-0"));
        QCOMPARE(f->playback.queue()->currentSong().title, QStringLiteral("Song 0000-0-00"));
        // The bar shows the length of the server.
        QCOMPARE(f->playback.controller()->durationMs(), f->playback.queue()->currentSong().durationMs);
    }

    void aCachedFileIgnoresTheStreamingBitRate()
    {
        FakeNavidrome server(1, 1, 2);
        prepare(server, {QStringLiteral("s0-0-0")});
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);
        QVERIFY(pin(*f, PinKind::Song, QStringLiteral("s0-0-0"), 1));
        QCOMPARE(f->offline.downloader()->quality().key(), QStringLiteral("original"));
        server.streamCalls.clear();

        f->playback.setMaxStreamBitRate(64);
        const Song song = [&]() {
            Song value;
            value.id = QStringLiteral("s0-0-0");
            value.title = QStringLiteral("Song");
            value.durationMs = 30'000;
            value.bitRate = 900; // Above the limit: a stream would be a transcode.
            return value;
        }();
        f->playback.playSong(QVariant::fromValue(song));
        QTRY_VERIFY_WITH_TIMEOUT(f->playback.controller()->positionMs() > 300, kLongWait);
        // A seek in the file does not ask for a stream that starts later.
        f->playback.controller()->seek(20'000);
        QTRY_VERIFY_WITH_TIMEOUT(f->playback.controller()->positionMs() >= 19'900 && f->playback.controller()->positionMs() < 25'000, kLongWait);
        QVERIFY(server.streamCalls.isEmpty());
    }

    void aSeekInACachedFileStaysInTheFile()
    {
        FakeNavidrome server(1, 1, 2);
        prepare(server, {QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1")});
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);
        QVERIFY(pin(*f, PinKind::Album, QStringLiteral("al0-0"), 2));
        server.streamCalls.clear();

        f->playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTRY_VERIFY_WITH_TIMEOUT(f->playback.controller()->positionMs() > 300, kLongWait);
        f->playback.controller()->seek(12'000);
        QTRY_VERIFY_WITH_TIMEOUT(f->playback.controller()->positionMs() >= 11'900 && f->playback.controller()->positionMs() < 20'000, kLongWait);
        // The audio position of a file is the position in the song.
        QTRY_VERIFY_WITH_TIMEOUT(f->playback.controller()->audioPts().has_value() && *f->playback.controller()->audioPts() >= 11.5, kLongWait);
        QVERIFY(f->playback.controller()->isPlaying());
        QVERIFY(server.streamCalls.isEmpty());
    }

    void gaplessBetweenTwoCachedSongsNeedsNoStream()
    {
        FakeNavidrome server(1, 1, 2);
        prepare(server);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);
        QVERIFY(pin(*f, PinKind::Album, QStringLiteral("al0-0"), 2));
        server.streamCalls.clear();

        QSignalSpy began(f->playback.controller(), &PlaybackController::playBegan);
        f->playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTRY_COMPARE_WITH_TIMEOUT(f->playback.queue()->currentIndex(), 1, kLongWait);
        QVERIFY(f->playback.controller()->isPlaying());
        QCOMPARE(began.count(), 2);
        QTRY_VERIFY_WITH_TIMEOUT(!f->playback.controller()->isPlaying(), kLongWait);
        QVERIFY(server.streamCalls.isEmpty());
    }

    void gaplessBetweenACachedAndAStreamedSongWorksInBothOrders()
    {
        FakeNavidrome server(1, 1, 2);
        prepare(server);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);
        QVERIFY(pin(*f, PinKind::Song, QStringLiteral("s0-0-0"), 1));

        for (const bool cachedFirst : {true, false}) {
            server.streamCalls.clear();
            QList<Song> songs;
            for (const char *id : {"s0-0-0", "s0-0-1"}) {
                Song song;
                song.id = QString::fromLatin1(id);
                song.title = song.id;
                song.durationMs = 2000;
                songs.append(song);
            }
            if (!cachedFirst) {
                songs.swapItemsAt(0, 1);
            }
            f->playback.controller()->playSongs(songs, 0);
            QTRY_COMPARE_WITH_TIMEOUT(f->playback.queue()->currentIndex(), 1, kLongWait);
            QVERIFY(f->playback.controller()->isPlaying());
            QTRY_VERIFY_WITH_TIMEOUT(!f->playback.controller()->isPlaying(), kLongWait);
            // Only the song that is not pinned came from the server.
            QCOMPARE(streamed(server), (QStringList{QStringLiteral("s0-0-1")}));
        }
    }

    void aMissingFileFallsBackToTheStreamAndIsMadeAgain()
    {
        FakeNavidrome server(1, 1, 2);
        prepare(server);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);
        QVERIFY(pin(*f, PinKind::Song, QStringLiteral("s0-0-0"), 1));
        const QString path = f->offline.localFiles()->songPath(QStringLiteral("s0-0-0"));
        QVERIFY(QFileInfo::exists(path));
        QVERIFY(QFile::remove(path));
        server.streamCalls.clear();

        Song song;
        song.id = QStringLiteral("s0-0-0");
        song.title = QStringLiteral("Song");
        song.durationMs = 2000;
        f->playback.playSong(QVariant::fromValue(song));
        QTRY_VERIFY_WITH_TIMEOUT(f->playback.controller()->positionMs() > 300, kLongWait);
        // The song plays from the server. The cache makes the file again.
        QVERIFY(!streamed(server).isEmpty());
        QVERIFY(!f->offline.localFiles()->hasSong(QStringLiteral("s0-0-0")) || QFileInfo::exists(path));
        QTRY_VERIFY_WITH_TIMEOUT(QFileInfo::exists(path) && f->offline.localFiles()->hasSong(QStringLiteral("s0-0-0")), kLongWait);
        QCOMPARE(contentOf(path), server.fileOf(QStringLiteral("s0-0-0")));
    }

    void aCachedTranscodePlaysAndTheLengthMayDiffer()
    {
        FakeNavidrome server(1, 1, 2);
        prepare(server, {QStringLiteral("s0-0-0")});
        QVERIFY(server.start());
        auto f = makeFixture(server, QStringLiteral("mp3@64"));
        waitForLibrary(f->session);
        QVERIFY(pin(*f, PinKind::Song, QStringLiteral("s0-0-0"), 1));
        const QString path = f->offline.localFiles()->songPath(QStringLiteral("s0-0-0"));
        QVERIFY(path.endsWith(QLatin1String(".mp3")));
        // The fake transcoder keeps a part of the file. The file is shorter than the song of the server.
        QVERIFY(QFileInfo(path).size() < m_longWav.size());
        server.streamCalls.clear();

        Song song;
        song.id = QStringLiteral("s0-0-0");
        song.title = QStringLiteral("Song");
        song.durationMs = 30'000;
        f->playback.playSong(QVariant::fromValue(song));
        QTRY_VERIFY_WITH_TIMEOUT(f->playback.controller()->positionMs() > 300, kLongWait);
        QVERIFY(server.streamCalls.isEmpty());
        // The bar keeps the length of the server. The seek bar and the clamp of a seek use it too.
        QCOMPARE(f->playback.controller()->durationMs(), 30'000);
        f->playback.controller()->seek(1000);
        QTRY_VERIFY_WITH_TIMEOUT(f->playback.controller()->positionMs() >= 900, kLongWait);
        // A seek behind the end of the file ends the song, and nothing breaks.
        f->playback.controller()->seek(29'000);
        QTRY_VERIFY_WITH_TIMEOUT(!f->playback.controller()->isPlaying(), kLongWait);
        QVERIFY(server.streamCalls.isEmpty());
    }

    void aFolderWithSpacesAndUnusualLettersWorks()
    {
        FakeNavidrome server(1, 1, 2);
        prepare(server);
        QVERIFY(server.start());
        const QString folder = m_data.filePath(QStringLiteral("Mü sic & more #1 100% [x], y=z/ä ö ß 音楽"));
        auto f = makeFixture(server, QStringLiteral("original"), folder);
        waitForLibrary(f->session);
        QVERIFY(pin(*f, PinKind::Album, QStringLiteral("al0-0"), 2));
        const QString path = f->offline.localFiles()->songPath(QStringLiteral("s0-0-0"));
        QVERIFY(path.startsWith(folder));
        QVERIFY(QFileInfo::exists(path));
        server.streamCalls.clear();

        f->playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTRY_VERIFY_WITH_TIMEOUT(f->playback.controller()->positionMs() > 300, kLongWait);
        QVERIFY(server.streamCalls.isEmpty());
        QTRY_COMPARE_WITH_TIMEOUT(f->playback.queue()->currentIndex(), 1, kLongWait);
        QVERIFY(f->playback.controller()->isPlaying());
        QVERIFY(server.streamCalls.isEmpty());
    }

    void aGroupIgnoresTheCache()
    {
        FakeNavidrome server(1, 1, 2);
        prepare(server);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);
        QVERIFY(pin(*f, PinKind::Album, QStringLiteral("al0-0"), 2));
        server.streamCalls.clear();

        GroupPlayback *group = f->playback.group();
        QVERIFY(group->host(QStringLiteral("Room"), QStringLiteral("Room"), GroupMode::Equal));
        f->playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTRY_VERIFY_WITH_TIMEOUT(f->playback.controller()->isPlaying(), kLongWait);
        QTRY_VERIFY_WITH_TIMEOUT(streamed(server).contains(QStringLiteral("s0-0-0")), kLongWait);
        // The next song streams too.
        QTRY_VERIFY_WITH_TIMEOUT(streamed(server).contains(QStringLiteral("s0-0-1")), kLongWait);

        // Outside of the group the cache is used again.
        group->leave();
        server.streamCalls.clear();
        f->playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTRY_VERIFY_WITH_TIMEOUT(f->playback.controller()->positionMs() > 300, kLongWait);
        QVERIFY(server.streamCalls.isEmpty());
    }

    void aSongThatChangedOnTheServerStillPlaysTheOldFile()
    {
        FakeNavidrome server(1, 1, 2);
        prepare(server);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        waitForLibrary(f->session);
        QVERIFY(pin(*f, PinKind::Album, QStringLiteral("al0-0"), 2));
        const QString path = f->offline.localFiles()->songPath(QStringLiteral("s0-0-0"));
        const QByteArray before = contentOf(path);

        // The server has another file. The downloader waits, so the old file is the only file.
        f->offline.downloader()->pause();
        server.songSizes.insert(QStringLiteral("s0-0-0"), 31'000'000);
        QSignalSpy synced(&f->offline, &OfflineManager::syncFinished);
        f->offline.sync();
        QTRY_COMPARE_WITH_TIMEOUT(synced.count(), 1, kLongWait);
        QCOMPARE(synced.first().first().value<OfflineSyncReport>().songsChanged, 1);
        server.streamCalls.clear();

        f->playback.play({{QStringLiteral("albumId"), QStringLiteral("al0-0")}}, 0);
        QTRY_VERIFY_WITH_TIMEOUT(f->playback.controller()->positionMs() > 300, kLongWait);
        QVERIFY(server.streamCalls.isEmpty());
        QCOMPARE(f->offline.localFiles()->songPath(QStringLiteral("s0-0-0")), path);
        QCOMPARE(contentOf(path), before);
    }

    void theSyncOfThePinsRunsAfterTheSyncOfTheLibrary()
    {
        FakeNavidrome server(1, 1, 2);
        prepare(server);
        QVERIFY(server.start());
        auto f = makeFixture(server);
        QSignalSpy started(&f->offline, &OfflineManager::syncStarted);
        waitForLibrary(f->session);
        QTRY_COMPARE_WITH_TIMEOUT(started.count(), 1, kLongWait);
    }
};

QTEST_MAIN(TestPlaybackOffline)
#include "tst_playbackoffline.moc"
