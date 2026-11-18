// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/player/clicktrack.h"
#include "core/player/mpvplayer.h"
#include "core/player/playbackcontroller.h"

#include <QHash>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>
#include <memory>

using namespace Araeplay;

// These tests start a real mpv core with the null audio output. The songs are WAV files in a temporary folder.
// The stream address of a song is the path of its file.
class TestPlaybackController : public QObject
{
    Q_OBJECT

private:
    static constexpr int waitMs = 15000;

    /// Records the commands that the controller gives to it.
    class RecordingDelegate : public TransportDelegate
    {
    public:
        QStringList calls;
        void play() override { calls << QStringLiteral("play"); }
        void pause() override { calls << QStringLiteral("pause"); }
        void next() override { calls << QStringLiteral("next"); }
        void previous() override { calls << QStringLiteral("previous"); }
        void seek(qint64 positionMs) override { calls << QStringLiteral("seek %1").arg(positionMs); }
        void playIndex(int row) override { calls << QStringLiteral("playIndex %1").arg(row); }
        void stop() override { calls << QStringLiteral("stop"); }
        void playSongs(const QList<Song> &songs, int startRow) override { calls << QStringLiteral("playSongs %1 %2").arg(songs.count()).arg(startRow); }
        void setShuffle(bool shuffle) override { calls << QStringLiteral("shuffle %1").arg(shuffle); }
        void setRepeat(PlayQueueModel::RepeatMode repeat) override { calls << QStringLiteral("repeat %1").arg(int(repeat)); }
    };

    QTemporaryDir m_dir;
    QHash<QString, QString> m_files; ///< song id -> file path

    struct Fixture {
        MpvPlayer player;
        PlayQueueModel queue;
        std::unique_ptr<PlaybackController> controller;
    };

    static Song song(const QString &id, qint64 durationMs)
    {
        Song result;
        result.id = id;
        result.title = id;
        result.durationMs = durationMs;
        return result;
    }

    QString addTrack(const QString &id, int seconds)
    {
        const QString path = m_dir.filePath(id + QStringLiteral(".wav"));
        QString error;
        if (!writeClickTrack(path, seconds, &error)) {
            qFatal("%s", qPrintable(error));
        }
        m_files.insert(id, path);
        return id;
    }

    std::unique_ptr<Fixture> makeFixture()
    {
        auto fixture = std::make_unique<Fixture>();
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        QString error;
        if (!fixture->player.initialize(options, &error)) {
            qFatal("%s", qPrintable(error));
        }
        fixture->controller = std::make_unique<PlaybackController>(&fixture->player, &fixture->queue);
        fixture->controller->setStreamUrlProvider([this](const Song &song) {
            // A song without a file gets the path of a file that does not exist. The player then reports an error.
            return m_files.value(song.id, m_dir.filePath(song.id + QStringLiteral(".wav")));
        });
        return fixture;
    }

    static QList<Song> songs(const QStringList &ids, qint64 durationMs)
    {
        QList<Song> result;
        for (const QString &id : ids) {
            result.append(song(id, durationMs));
        }
        return result;
    }

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
        QVERIFY(m_dir.isValid());
        addTrack(QStringLiteral("a"), 1);
        addTrack(QStringLiteral("b"), 1);
        addTrack(QStringLiteral("c"), 1);
        addTrack(QStringLiteral("long"), 30);
    }

    void startsStopped()
    {
        auto f = makeFixture();
        QVERIFY(!f->controller->isPlaying());
        QVERIFY(!f->controller->hasSong());
        QVERIFY(!f->controller->hasNext());
        QCOMPARE(f->controller->positionMs(), 0);
        QCOMPARE(f->controller->volume(), 100);
        f->controller->play();
        QVERIFY(!f->controller->isPlaying());
    }

    void streamInfoBelongsToTheSongThatPlays()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("long"), QStringLiteral("b")}, 30000));
        QVERIFY(f->controller->property("streamInfo").value<StreamInfo>().isEmpty());
        QSignalSpy changed(f->controller.get(), &PlaybackController::streamInfoChanged);
        f->controller->play();
        QTRY_VERIFY_WITH_TIMEOUT(f->controller->property("streamInfo").value<StreamInfo>().bitRate > 0, waitMs);
        QCOMPARE(f->controller->property("streamInfo").value<StreamInfo>().sampleRate, 8000);
        // Another song: the information of the old song is gone before the new song has its own.
        changed.clear();
        f->controller->next();
        QVERIFY(f->controller->property("streamInfo").value<StreamInfo>().isEmpty());
        QVERIFY(!changed.isEmpty());
        QTRY_VERIFY_WITH_TIMEOUT(f->controller->property("streamInfo").value<StreamInfo>().bitRate > 0, waitMs);
        // Stop: no song plays, so there is no information.
        f->controller->stop();
        QVERIFY(f->controller->property("streamInfo").value<StreamInfo>().isEmpty());
    }

    void playsTheCurrentSong()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("long")}, 30000));
        QSignalSpy playing(f->controller.get(), &PlaybackController::playingChanged);
        f->controller->play();
        QVERIFY(f->controller->isPlaying());
        QCOMPARE(playing.count(), 1);
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Playing, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(f->controller->positionMs() > 300, waitMs);
        QVERIFY(qAbs(f->controller->durationMs() - 30000) < 50);
        QVERIFY(!f->controller->isLoading());
    }

    void refreshNextAsksForTheAddressOfTheNextSongAgain()
    {
        auto f = makeFixture();
        QStringList asked;
        f->controller->setStreamUrlProvider([this, &asked](const Song &song) {
            asked.append(song.id);
            return m_files.value(song.id);
        });
        f->queue.append(songs({QStringLiteral("long"), QStringLiteral("a")}, 30000));
        f->controller->play();
        QTRY_VERIFY_WITH_TIMEOUT(f->controller->positionMs() > 300, waitMs);
        // The song that plays and the next song asked once.
        QCOMPARE(asked, (QStringList{QStringLiteral("long"), QStringLiteral("a")}));
        // Only the next song asks again. The song that plays keeps its address.
        f->controller->refreshNext();
        QCOMPARE(asked, (QStringList{QStringLiteral("long"), QStringLiteral("a"), QStringLiteral("a")}));
    }

    void aLocalFileComesBeforeTheAddress()
    {
        auto f = makeFixture();
        QStringList streams;
        QStringList files;
        f->controller->setStreamUrlProvider([&streams](const Song &song) {
            streams.append(song.id);
            return QString(); // A song that would stream cannot play here.
        });
        f->controller->setLocalFileProvider([this, &files](const Song &song) {
            files.append(song.id);
            return m_files.value(song.id);
        });
        f->queue.append(songs({QStringLiteral("a"), QStringLiteral("b")}, 1000));
        f->controller->play();
        // The current song and the next song play from the files. The address is never asked.
        QTRY_COMPARE_WITH_TIMEOUT(f->queue.currentIndex(), 1, waitMs);
        QVERIFY(f->controller->isPlaying());
        QVERIFY(streams.isEmpty());
        QVERIFY(files.contains(QStringLiteral("a")));
        QVERIFY(files.contains(QStringLiteral("b")));
        QTRY_VERIFY_WITH_TIMEOUT(!f->controller->isPlaying(), waitMs);
    }

    void aSongWithoutALocalFileUsesTheAddressAndTheNextSongCanBeLocal()
    {
        auto f = makeFixture();
        QStringList streams;
        f->controller->setStreamUrlProvider([this, &streams](const Song &song) {
            streams.append(song.id);
            return m_files.value(song.id);
        });
        f->controller->setLocalFileProvider([this](const Song &song) {
            return song.id == QLatin1String("b") ? m_files.value(song.id) : QString();
        });
        f->queue.append(songs({QStringLiteral("a"), QStringLiteral("b")}, 1000));
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->queue.currentIndex(), 1, waitMs);
        QCOMPARE(streams, (QStringList{QStringLiteral("a")}));
        QTRY_VERIFY_WITH_TIMEOUT(!f->controller->isPlaying(), waitMs);
    }

    void aSeekInALocalFileSeeksInTheFileAndAsksNoOffsetStream()
    {
        auto f = makeFixture();
        QList<int> asked;
        setOffsetStreams(*f->controller, asked);
        f->controller->setLocalFileProvider([this](const Song &song) {
            return m_files.value(song.id);
        });
        f->queue.append(songs({QStringLiteral("long")}, 30000));
        QSignalSpy loaded(&f->player, &MpvPlayer::fileLoaded);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Playing, waitMs);
        f->controller->seek(20500);
        QVERIFY(asked.isEmpty());
        QTRY_VERIFY_WITH_TIMEOUT(f->controller->positionMs() >= 20400, waitMs);
        QCOMPARE(loaded.count(), 1);
        QVERIFY(f->controller->isPlaying());
    }

    void aSongThatGetsALocalFileWhilePlayingChangesToTheFileAtTheSeek()
    {
        auto f = makeFixture();
        bool hasFile = false;
        f->controller->setLocalFileProvider([this, &hasFile](const Song &song) {
            return hasFile ? m_files.value(song.id) : QString();
        });
        f->queue.append(songs({QStringLiteral("long")}, 30000));
        QSignalSpy loaded(&f->player, &MpvPlayer::fileLoaded);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Playing, waitMs);
        hasFile = true;
        f->controller->seek(20500);
        QTRY_COMPARE_WITH_TIMEOUT(loaded.count(), 2, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(f->controller->positionMs() >= 20400, waitMs);
        // The file is a local file now. The next seek stays in it.
        f->controller->seek(10000);
        QTRY_VERIFY_WITH_TIMEOUT(f->controller->positionMs() >= 9900 && f->controller->positionMs() < 12000, waitMs);
        QCOMPARE(loaded.count(), 2);
    }

    void theExternalSequencingNeverUsesALocalFile()
    {
        auto f = makeFixture();
        bool asked = false;
        f->controller->setLocalFileProvider([&asked](const Song &) {
            asked = true;
            return QString(QStringLiteral("/does/not/exist.wav"));
        });
        f->queue.append(songs({QStringLiteral("a"), QStringLiteral("b")}, 1000));
        f->controller->setExternalSequencing(true);
        f->controller->setUpcoming(f->queue.songAt(1));
        QSignalSpy finished(f->controller.get(), &PlaybackController::songFinished);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(finished.count(), 1, waitMs);
        QVERIFY(!asked);
        QCOMPARE(finished.first().at(1).toBool(), true); // The player went on with the upcoming song from the address.
    }

    void theLengthOfTheServerComesBeforeTheLengthOfTheStream()
    {
        auto f = makeFixture();
        // The file runs 1 s. The server says 20 s, as for a transcoded stream of which the length is not exact.
        f->queue.append(songs({QStringLiteral("a")}, 20000));
        f->controller->play();
        QTRY_VERIFY_WITH_TIMEOUT(f->player.duration().has_value(), waitMs);
        QCOMPARE(f->controller->durationMs(), 20000);
    }

    void aSongWithoutALengthGetsTheLengthOfTheStream()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("long")}, 0));
        f->controller->play();
        QTRY_VERIFY_WITH_TIMEOUT(qAbs(f->controller->durationMs() - 30000) < 50, waitMs);
    }

    void pauseAndResume()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("long")}, 30000));
        f->controller->play();
        QTRY_VERIFY_WITH_TIMEOUT(f->controller->positionMs() > 300, waitMs);
        f->controller->togglePlayPause();
        QVERIFY(!f->controller->isPlaying());
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Paused, waitMs);
        f->controller->togglePlayPause();
        QVERIFY(f->controller->isPlaying());
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Playing, waitMs);
    }

    void stopResetsThePosition()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("long")}, 30000));
        f->controller->play();
        QTRY_VERIFY_WITH_TIMEOUT(f->controller->positionMs() > 300, waitMs);
        f->controller->stop();
        QVERIFY(!f->controller->isPlaying());
        QCOMPARE(f->controller->positionMs(), 0);
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Stopped, waitMs);
        QVERIFY(f->controller->hasSong());
    }

    void seekMovesThePosition()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("long")}, 30000));
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Playing, waitMs);
        f->controller->seek(12000);
        QCOMPARE(f->controller->positionMs(), 12000);
        QTRY_VERIFY_WITH_TIMEOUT(qAbs(f->controller->positionMs() - 12000) < 1500 && f->player.timePos().value_or(0) > 11.5, waitMs);
    }

    void seekAndRestartGiveTheSeekedSignal()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("long")}, 30000));
        f->controller->restore(songs({QStringLiteral("long")}, 30000), 0, 0);
        QSignalSpy seeked(f->controller.get(), &PlaybackController::seeked);
        f->controller->seek(12000);
        QCOMPARE(seeked.count(), 1);
        QCOMPARE(seeked.first().first().toLongLong(), 12000);
        // The previous command restarts a song that played longer than the threshold. That is a jump of the position, too.
        f->controller->previous();
        QCOMPARE(seeked.count(), 2);
        QCOMPARE(seeked.last().first().toLongLong(), 0);
    }

    void seekBeforeTheSongHasLoadedHappensAfterTheLoad()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("long")}, 30000));
        f->controller->seek(9000);
        f->controller->play();
        QTRY_VERIFY_WITH_TIMEOUT(f->player.timePos().value_or(0) > 8.9, waitMs);
    }

    void songEndsAndTheNextSongPlays()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("a"), QStringLiteral("b")}, 1000));
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->queue.currentIndex(), 1, waitMs);
        QVERIFY(f->controller->isPlaying());
        // The last song ends. The queue ends and the player stops.
        QTRY_VERIFY_WITH_TIMEOUT(!f->controller->isPlaying(), waitMs);
        QCOMPARE(f->queue.currentIndex(), 1);
        QCOMPARE(f->controller->positionMs(), 0);
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Stopped, waitMs);
    }

    void aPlayBeginsWhenTheSongLoadsAndEndsWhenThePlaybackStops()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("long"), QStringLiteral("a")}, 30000));
        QSignalSpy began(f->controller.get(), &PlaybackController::playBegan);
        QSignalSpy ended(f->controller.get(), &PlaybackController::playEnded);
        f->controller->play();
        QCOMPARE(began.count(), 1);
        QCOMPARE(began.first().at(0).value<Song>().id, QStringLiteral("long"));
        QTRY_VERIFY_WITH_TIMEOUT(f->controller->positionMs() > 200, waitMs);

        // A pause, a resume, and a seek are no new play.
        f->controller->pause();
        f->controller->play();
        f->controller->seek(5000);
        QCOMPARE(began.count(), 1);
        QCOMPARE(ended.count(), 0);

        f->controller->stop();
        QCOMPARE(ended.count(), 1);
        // The next start of the same song is a new play.
        f->controller->play();
        QCOMPARE(began.count(), 2);
        QCOMPARE(began.last().at(0).value<Song>().id, QStringLiteral("long"));
    }

    void aJumpIsANewPlayAndTheEndOfTheQueueEndsThePlay()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("long"), QStringLiteral("a")}, 30000));
        QSignalSpy began(f->controller.get(), &PlaybackController::playBegan);
        QSignalSpy ended(f->controller.get(), &PlaybackController::playEnded);
        f->controller->play();
        f->controller->next();
        QCOMPARE(began.count(), 2);
        QCOMPARE(began.last().at(0).value<Song>().id, QStringLiteral("a"));
        // The last song ends and nothing follows.
        QTRY_COMPARE_WITH_TIMEOUT(ended.count(), 1, waitMs);
        QVERIFY(!f->controller->isPlaying());
    }

    void clearingTheQueueEndsThePlay()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("long")}, 30000));
        QSignalSpy ended(f->controller.get(), &PlaybackController::playEnded);
        f->controller->play();
        f->queue.clear();
        QCOMPARE(ended.count(), 1);
    }

    void aSongThatFailsToLoadIsAPlayThatEnds()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("missing")}, 30000));
        QSignalSpy began(f->controller.get(), &PlaybackController::playBegan);
        QSignalSpy ended(f->controller.get(), &PlaybackController::playEnded);
        f->controller->play();
        QCOMPARE(began.count(), 1);
        QTRY_COMPARE_WITH_TIMEOUT(ended.count(), 1, waitMs);
    }

    void aRepeatThatIsNotGaplessIsANewPlay()
    {
        auto f = makeFixture();
        f->queue.setRepeat(PlayQueueModel::RepeatAll);
        f->queue.append(songs({QStringLiteral("a")}, 1000));
        QSignalSpy began(f->controller.get(), &PlaybackController::playBegan);
        f->controller->play();
        QTRY_VERIFY_WITH_TIMEOUT(began.count() >= 2, waitMs);
        QCOMPARE(began.at(1).at(0).value<Song>().id, QStringLiteral("a"));
    }

    void repeatAllStartsAgain()
    {
        auto f = makeFixture();
        f->queue.setRepeat(PlayQueueModel::RepeatAll);
        f->queue.append(songs({QStringLiteral("a"), QStringLiteral("b")}, 1000));
        f->queue.setCurrentIndex(1);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->queue.currentIndex(), 0, waitMs);
        QVERIFY(f->controller->isPlaying());
    }

    void repeatAllWithOneSongPlaysItAgain()
    {
        auto f = makeFixture();
        f->queue.setRepeat(PlayQueueModel::RepeatAll);
        f->queue.append(songs({QStringLiteral("a")}, 1000));
        QSignalSpy loaded(&f->player, &MpvPlayer::fileLoaded);
        f->controller->play();
        QTRY_VERIFY_WITH_TIMEOUT(loaded.count() >= 2, waitMs);
        QVERIFY(f->controller->isPlaying());
    }

    void repeatOneKeepsTheSongForTheRepeat()
    {
        auto f = makeFixture();
        f->queue.setRepeat(PlayQueueModel::RepeatOne);
        f->queue.append(songs({QStringLiteral("a"), QStringLiteral("b")}, 1000));
        QSignalSpy loaded(&f->player, &MpvPlayer::fileLoaded);
        f->controller->play();
        QTRY_VERIFY_WITH_TIMEOUT(loaded.count() >= 2, waitMs);
        QCOMPARE(f->queue.currentIndex(), 0);
        // The button for the next song still goes to the next song.
        f->controller->next();
        QCOMPARE(f->queue.currentIndex(), 1);
    }

    void repeatOneRepeatsOnceThenGoesOn()
    {
        auto f = makeFixture();
        f->queue.setRepeat(PlayQueueModel::RepeatOne);
        f->queue.append(songs({QStringLiteral("a"), QStringLiteral("b")}, 1000));
        QSignalSpy loaded(&f->player, &MpvPlayer::fileLoaded);
        f->controller->play();
        // The song "a" plays twice. Then the mode is off and the queue goes to "b".
        QTRY_COMPARE_WITH_TIMEOUT(f->queue.currentIndex(), 1, waitMs);
        QCOMPARE(f->queue.repeat(), PlayQueueModel::RepeatOff);
        QTRY_COMPARE_WITH_TIMEOUT(loaded.count(), 3, waitMs);
        QVERIFY(f->controller->isPlaying());
    }

    void repeatOneUsesTheCountOfTheModes()
    {
        auto f = makeFixture();
        f->queue.modes()->setRepeatCount(2);
        f->queue.setRepeat(PlayQueueModel::RepeatOne);
        f->queue.append(songs({QStringLiteral("a"), QStringLiteral("b")}, 1000));
        QSignalSpy loaded(&f->player, &MpvPlayer::fileLoaded);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->queue.currentIndex(), 1, waitMs);
        // Three plays of "a" and the first load of "b".
        QTRY_COMPARE_WITH_TIMEOUT(loaded.count(), 4, waitMs);
    }

    void stopAfterCurrentStopsAtTheNextSongAndClearsItself()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}, 1000));
        f->queue.modes()->setStopAfterCurrent(true);
        f->controller->play();
        QTRY_VERIFY_WITH_TIMEOUT(!f->controller->isPlaying(), waitMs);
        QCOMPARE(f->queue.currentIndex(), 1);
        QVERIFY(!f->queue.modes()->stopAfterCurrent());
        QCOMPARE(f->controller->positionMs(), 0);
        // The play command goes on with the next song, and then the playback runs on.
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->queue.currentIndex(), 2, waitMs);
        QVERIFY(f->controller->isPlaying());
    }

    void stopAfterCurrentWaitsForTheRepeats()
    {
        auto f = makeFixture();
        f->queue.setRepeat(PlayQueueModel::RepeatOne);
        f->queue.append(songs({QStringLiteral("a"), QStringLiteral("b")}, 1000));
        f->queue.modes()->setStopAfterCurrent(true);
        QSignalSpy loaded(&f->player, &MpvPlayer::fileLoaded);
        f->controller->play();
        QTRY_VERIFY_WITH_TIMEOUT(!f->controller->isPlaying(), waitMs);
        QCOMPARE(loaded.count(), 2);
        QCOMPARE(f->queue.currentIndex(), 1);
    }

    void autoContinueAsksForSongsAtTheEndOfTheQueue()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("a")}, 1000));
        f->queue.modes()->setAutoContinue(true);
        QSignalSpy wanted(f->controller.get(), &PlaybackController::moreSongsNeeded);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(wanted.count(), 1, waitMs);
        QCOMPARE(wanted.first().first().value<Song>().id, QStringLiteral("a"));
        // The controller waits and still counts as playing.
        QVERIFY(f->controller->isPlaying());
        f->controller->continueWith(songs({QStringLiteral("b"), QStringLiteral("c")}, 1000));
        QCOMPARE(f->queue.count(), 3);
        QCOMPARE(f->queue.currentIndex(), 1);
        QVERIFY(f->controller->isPlaying());
        // A second answer has no effect.
        f->controller->continueWith(songs({QStringLiteral("d")}, 1000));
        QCOMPARE(f->queue.count(), 3);
    }

    void autoContinueWithoutSongsStops()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("a")}, 1000));
        f->queue.modes()->setAutoContinue(true);
        QSignalSpy wanted(f->controller.get(), &PlaybackController::moreSongsNeeded);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(wanted.count(), 1, waitMs);
        f->controller->continueWith({});
        QVERIFY(!f->controller->isPlaying());
        QCOMPARE(f->queue.count(), 1);
    }

    void autoContinueWaitEndsWhenTheUserPicksAnotherSong()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("a")}, 1000));
        f->queue.modes()->setAutoContinue(true);
        QSignalSpy wanted(f->controller.get(), &PlaybackController::moreSongsNeeded);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(wanted.count(), 1, waitMs);
        f->controller->stop();
        f->controller->continueWith(songs({QStringLiteral("b")}, 1000));
        QCOMPARE(f->queue.count(), 1);
        QVERIFY(!f->controller->isPlaying());
    }

    void autoContinueDoesNotAskWhileSongsFollow()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("a"), QStringLiteral("b")}, 1000));
        f->queue.modes()->setAutoContinue(true);
        QSignalSpy wanted(f->controller.get(), &PlaybackController::moreSongsNeeded);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->queue.currentIndex(), 1, waitMs);
        QCOMPARE(wanted.count(), 0);
    }

    void nextAndPreviousMoveTheQueue()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("long"), QStringLiteral("a"), QStringLiteral("b")}, 30000));
        QVERIFY(f->controller->hasNext());
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Playing, waitMs);
        f->controller->next();
        QCOMPARE(f->queue.currentIndex(), 1);
        QVERIFY(f->controller->isPlaying());
        f->controller->next();
        QCOMPARE(f->queue.currentIndex(), 2);
        QVERIFY(!f->controller->hasNext());
        f->controller->next();
        QCOMPARE(f->queue.currentIndex(), 2);
    }

    void previousRestartsALongPlayedSong()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("a"), QStringLiteral("long")}, 30000));
        f->queue.setCurrentIndex(1);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Playing, waitMs);
        f->controller->seek(10000);
        QTRY_VERIFY_WITH_TIMEOUT(f->controller->positionMs() >= 9900, waitMs);
        f->controller->previous();
        QCOMPARE(f->queue.currentIndex(), 1);
        QCOMPARE(f->controller->positionMs(), 0);
        // Now the song has played shortly, so the next press goes to the previous song.
        f->controller->previous();
        QCOMPARE(f->queue.currentIndex(), 0);
    }

    /// The seek provider of a test: the stream that starts "offsetSeconds" into the song is the file of the song "<id>-from-<offset>".
    /// A test makes these files from the long track, and the file is 1 second long, so the stream ends soon after the start.
    void setOffsetStreams(PlaybackController &controller, QList<int> &asked, bool available = true)
    {
        controller.setSeekUrlProvider([this, &asked, available](const Song &, int offsetSeconds) {
            asked.append(offsetSeconds);
            return available ? m_files.value(QStringLiteral("a")) : QString();
        });
    }

    void seekLoadsAStreamThatStartsAtTheOffset()
    {
        auto f = makeFixture();
        QList<int> asked;
        setOffsetStreams(*f->controller, asked);
        f->queue.append(songs({QStringLiteral("long")}, 30000));
        QSignalSpy began(f->controller.get(), &PlaybackController::playBegan);
        QSignalSpy ended(f->controller.get(), &PlaybackController::playEnded);
        QSignalSpy loaded(&f->player, &MpvPlayer::fileLoaded);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Playing, waitMs);

        f->controller->seek(20500);
        QCOMPARE(asked, (QList<int>{20}));
        QCOMPARE(f->controller->positionMs(), 20500);
        QTRY_COMPARE_WITH_TIMEOUT(loaded.count(), 2, waitMs);
        // The position is the offset plus the position in the stream. The stream is a second long.
        QTRY_VERIFY_WITH_TIMEOUT(f->controller->positionMs() >= 20200, waitMs);
        QVERIFY(f->controller->positionMs() < 21100);
        QVERIFY(f->controller->isPlaying());
        QVERIFY(qAbs(f->controller->durationMs() - 30000) < 50);
        // The reload is no new play.
        QCOMPARE(began.count(), 1);
        QCOMPARE(ended.count(), 0);
    }

    void aSecondSeekReplacesTheFirstOffsetStream()
    {
        auto f = makeFixture();
        QList<int> asked;
        setOffsetStreams(*f->controller, asked);
        f->queue.append(songs({QStringLiteral("long")}, 30000));
        QSignalSpy loaded(&f->player, &MpvPlayer::fileLoaded);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Playing, waitMs);

        f->controller->seek(10000);
        QTRY_COMPARE_WITH_TIMEOUT(loaded.count(), 2, waitMs);
        f->controller->seek(25000);
        QCOMPARE(asked, (QList<int>{10, 25}));
        QTRY_COMPARE_WITH_TIMEOUT(loaded.count(), 3, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(f->controller->positionMs() >= 25000, waitMs);
        QVERIFY(f->controller->positionMs() < 26100);
    }

    void aSeekToTheStartAfterAnOffsetLoadsTheWholeSong()
    {
        auto f = makeFixture();
        QList<int> asked;
        setOffsetStreams(*f->controller, asked);
        f->queue.append(songs({QStringLiteral("long")}, 30000));
        QSignalSpy loaded(&f->player, &MpvPlayer::fileLoaded);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Playing, waitMs);
        f->controller->seek(20000);
        QTRY_COMPARE_WITH_TIMEOUT(loaded.count(), 2, waitMs);

        f->controller->seek(0);
        QTRY_COMPARE_WITH_TIMEOUT(loaded.count(), 3, waitMs);
        // The song has no offset stream for the start, so the whole file plays.
        QCOMPARE(asked, (QList<int>{20}));
        QTRY_VERIFY_WITH_TIMEOUT(f->controller->positionMs() > 300, waitMs);
        QVERIFY(f->controller->positionMs() < 3000);
        // A seek in the whole file is a normal seek again.
        f->controller->seek(500);
        QTest::qWait(300);
        QCOMPARE(loaded.count(), 3);
    }

    void seekWithoutAnOffsetStreamSeeksInTheStream()
    {
        auto f = makeFixture();
        QList<int> asked;
        setOffsetStreams(*f->controller, asked, false);
        f->queue.append(songs({QStringLiteral("long")}, 30000));
        QSignalSpy loaded(&f->player, &MpvPlayer::fileLoaded);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Playing, waitMs);

        f->controller->seek(10000);
        QTRY_VERIFY_WITH_TIMEOUT(f->controller->positionMs() >= 9900, waitMs);
        QCOMPARE(loaded.count(), 1);
        QCOMPARE(asked, (QList<int>{10}));
    }

    void restoredPositionStartsTheOffsetStream()
    {
        auto f = makeFixture();
        QList<int> asked;
        setOffsetStreams(*f->controller, asked);
        f->controller->restore(songs({QStringLiteral("long")}, 30000), 0, 12300);
        QCOMPARE(f->controller->positionMs(), 12300);
        QSignalSpy loaded(&f->player, &MpvPlayer::fileLoaded);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(loaded.count(), 1, waitMs);
        QCOMPARE(asked, (QList<int>{12}));
        QTRY_VERIFY_WITH_TIMEOUT(f->controller->positionMs() >= 12300 - 300, waitMs);
        QVERIFY(f->controller->positionMs() < 13300);
    }

    void theNextSongStillFollowsAfterAnOffsetReload()
    {
        auto f = makeFixture();
        QList<int> asked;
        setOffsetStreams(*f->controller, asked);
        f->queue.append(songs({QStringLiteral("long"), QStringLiteral("b"), QStringLiteral("c")}, 30000));
        QSignalSpy began(f->controller.get(), &PlaybackController::playBegan);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Playing, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(f->player.hasNext(), waitMs);

        QList<bool> continues;
        connect(&f->player, &MpvPlayer::fileEnded, this, [&continues](MpvPlayer::EndReason reason, bool follows, const QString &) {
            // The reload replaces the file that plays. That end has the reason "stopped".
            if (reason != MpvPlayer::EndReason::Stopped) {
                continues.append(follows);
            }
        });
        f->controller->seek(29000);
        QTRY_VERIFY_WITH_TIMEOUT(f->player.hasNext(), waitMs);
        // The stream of the offset ends, and the player goes on with the next file without a stop.
        QTRY_VERIFY_WITH_TIMEOUT(f->queue.currentIndex() >= 1, waitMs);
        QVERIFY(!continues.isEmpty());
        QVERIFY(!continues.contains(false));
        QVERIFY(began.count() >= 2);
        // The position is the one of the new song, with no offset of the old song.
        QVERIFY(f->controller->positionMs() < 2100);
    }

    void playIndexStartsThatSong()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("long"), QStringLiteral("a"), QStringLiteral("b")}, 30000));
        QSignalSpy loaded(&f->player, &MpvPlayer::fileLoaded);
        f->controller->playIndex(2);
        QCOMPARE(f->queue.currentIndex(), 2);
        QVERIFY(f->controller->isPlaying());
        QTRY_COMPARE_WITH_TIMEOUT(loaded.count(), 1, waitMs);
        // The same row again starts the song again.
        f->controller->playIndex(2);
        QTRY_COMPARE_WITH_TIMEOUT(loaded.count(), 2, waitMs);
    }

    void playSongsReplacesTheQueue()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("a")}, 1000));
        f->controller->playSongs(songs({QStringLiteral("long"), QStringLiteral("b")}, 30000), 1);
        QCOMPARE(f->queue.count(), 2);
        QCOMPARE(f->queue.currentSong().id, QStringLiteral("b"));
        QVERIFY(f->controller->isPlaying());
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Playing, waitMs);
    }

    void removingThePlayingSongPlaysTheNextSong()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("long"), QStringLiteral("a")}, 30000));
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Playing, waitMs);
        QSignalSpy loaded(&f->player, &MpvPlayer::fileLoaded);
        f->queue.removeAt(0);
        QCOMPARE(f->queue.currentSong().id, QStringLiteral("a"));
        QTRY_COMPARE_WITH_TIMEOUT(loaded.count(), 1, waitMs);
        QVERIFY(f->controller->isPlaying());
    }

    void clearingTheQueueStops()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("long")}, 30000));
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Playing, waitMs);
        f->queue.clear();
        QVERIFY(!f->controller->isPlaying());
        QVERIFY(!f->controller->hasSong());
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Stopped, waitMs);
    }

    void changingTheSongWhilePausedKeepsThePause()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("long"), QStringLiteral("a")}, 30000));
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Playing, waitMs);
        f->controller->pause();
        f->controller->next();
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Paused, waitMs);
        QVERIFY(!f->controller->isPlaying());
    }

    void unplayableSongIsSkipped()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("missing"), QStringLiteral("long")}, 30000));
        QSignalSpy errors(f->controller.get(), &PlaybackController::errorOccurred);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->queue.currentIndex(), 1, waitMs);
        QVERIFY(!errors.isEmpty());
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Playing, waitMs);
        QVERIFY(f->controller->isPlaying());
    }

    void stopsWhenNoSongPlays()
    {
        auto f = makeFixture();
        f->queue.setRepeat(PlayQueueModel::RepeatAll);
        f->queue.append(songs({QStringLiteral("missing1"), QStringLiteral("missing2")}, 1000));
        f->controller->play();
        // With repeat all the queue would loop for ever. The controller gives up after one round.
        QTRY_VERIFY_WITH_TIMEOUT(!f->controller->isPlaying(), waitMs);
    }

    void withoutAStreamAddressNothingPlays()
    {
        auto f = makeFixture();
        f->controller->setStreamUrlProvider({});
        f->queue.append(songs({QStringLiteral("a")}, 1000));
        QSignalSpy errors(f->controller.get(), &PlaybackController::errorOccurred);
        f->controller->play();
        QCOMPARE(errors.count(), 1);
        QVERIFY(!f->controller->isPlaying());
    }

    void externalSequencingReportsASongWithoutAStreamAddressAsFailed()
    {
        auto f = makeFixture();
        f->controller->setStreamUrlProvider([](const Song &) { return QString(); });
        f->queue.append(songs({QStringLiteral("a"), QStringLiteral("b")}, 1000));
        f->controller->setExternalSequencing(true);
        QSignalSpy failed(f->controller.get(), &PlaybackController::songFailed);
        f->controller->play();
        QCOMPARE(failed.count(), 1);
        QCOMPARE(failed.first().at(0).value<Song>().id, QStringLiteral("a"));
        QVERIFY(!failed.first().at(1).toString().isEmpty());
        QCOMPARE(failed.first().at(2).toBool(), false);
        QCOMPARE(f->queue.currentIndex(), 0);
        QVERIFY(!f->controller->isPlaying());
    }

    void restoreHoldsTheSongUntilPlay()
    {
        auto f = makeFixture();
        f->controller->restore(songs({QStringLiteral("a"), QStringLiteral("long")}, 30000), 1, 8000);
        QCOMPARE(f->queue.currentSong().id, QStringLiteral("long"));
        QCOMPARE(f->controller->positionMs(), 8000);
        QVERIFY(!f->controller->isPlaying());
        QCOMPARE(f->player.state(), PlaybackState::Stopped);

        f->controller->play();
        QTRY_VERIFY_WITH_TIMEOUT(f->player.timePos().value_or(0) > 7.9, waitMs);
        QVERIFY(f->controller->positionMs() >= 7900);
    }

    void restoreOfAnEmptyQueueClearsTheQueue()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("a")}, 1000));
        f->controller->restore({}, -1, 5000);
        QCOMPARE(f->queue.count(), 0);
        QCOMPARE(f->controller->positionMs(), 0);
    }

    void withoutDelegateShuffleAndRepeatReachTheQueue()
    {
        auto f = makeFixture();
        f->controller->setShuffle(true);
        f->controller->setRepeat(PlayQueueModel::RepeatAll);
        QVERIFY(f->queue.shuffle());
        QCOMPARE(f->queue.repeat(), PlayQueueModel::RepeatAll);
    }

    void delegateTakesTheTransportCommands()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("a"), QStringLiteral("b")}, 1000));
        RecordingDelegate delegate;
        f->controller->setTransportDelegate(&delegate);
        f->controller->play();
        f->controller->pause();
        f->controller->togglePlayPause();
        f->controller->next();
        f->controller->previous();
        f->controller->seek(500);
        f->controller->playIndex(1);
        f->controller->stop();
        f->controller->playSongs(songs({QStringLiteral("c")}, 1000), 0);
        f->controller->setShuffle(true);
        f->controller->setRepeat(PlayQueueModel::RepeatOne);
        const QStringList expected{QStringLiteral("play"),       QStringLiteral("pause"),   QStringLiteral("play"),
                                   QStringLiteral("next"),       QStringLiteral("previous"), QStringLiteral("seek 500"),
                                   QStringLiteral("playIndex 1"), QStringLiteral("stop"),    QStringLiteral("playSongs 1 0"),
                                   QStringLiteral("shuffle 1"),  QStringLiteral("repeat 2")};
        QCOMPARE(delegate.calls, expected);
        // The controller did nothing itself.
        QVERIFY(!f->controller->isPlaying());
        QCOMPARE(f->queue.count(), 2);
        QCOMPARE(f->queue.currentIndex(), 0);
        QVERIFY(!f->queue.shuffle());
        QCOMPARE(f->queue.repeat(), PlayQueueModel::RepeatOff);
    }

    void localFunctionsActWithADelegate()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("long"), QStringLiteral("b")}, 30000));
        RecordingDelegate delegate;
        f->controller->setTransportDelegate(&delegate);
        f->controller->localPlay();
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Playing, waitMs);
        QVERIFY(f->controller->isPlaying());
        f->controller->localNext();
        QCOMPARE(f->queue.currentIndex(), 1);
        f->controller->localStop();
        QVERIFY(!f->controller->isPlaying());
        QVERIFY(delegate.calls.isEmpty());
        // A delegate that is removed gives the control back.
        f->controller->setTransportDelegate(nullptr);
        f->controller->play();
        QVERIFY(f->controller->isPlaying());
    }

    void externalSequencingDoesNotAdvanceAtTheEndOfASong()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("a"), QStringLiteral("b")}, 1000));
        f->controller->setExternalSequencing(true);
        QSignalSpy finished(f->controller.get(), &PlaybackController::songFinished);
        QSignalSpy ended(f->controller.get(), &PlaybackController::playEnded);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(finished.count(), 1, waitMs);
        QCOMPARE(finished.first().at(0).value<Song>().id, QStringLiteral("a"));
        QCOMPARE(finished.first().at(1).toBool(), false);
        QCOMPARE(f->queue.currentIndex(), 0);
        QVERIFY(!f->controller->isPlaying());
        QCOMPARE(ended.count(), 1);
    }

    void externalSequencingPlaysTheUpcomingSongWithoutAGap()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("a"), QStringLiteral("b")}, 1000));
        f->controller->setExternalSequencing(true);
        f->controller->setUpcoming(f->queue.songAt(1));
        QSignalSpy finished(f->controller.get(), &PlaybackController::songFinished);
        QSignalSpy began(f->controller.get(), &PlaybackController::playBegan);
        f->controller->play();
        QTRY_VERIFY_WITH_TIMEOUT(f->player.hasNext(), waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(finished.count(), 1, waitMs);
        QCOMPARE(finished.first().at(1).toBool(), true);
        QCOMPARE(began.count(), 2);
        QCOMPARE(began.last().at(0).value<Song>().id, QStringLiteral("b"));
        QVERIFY(f->controller->isPlaying());
        QCOMPARE(f->queue.currentIndex(), 0);
        // The owner moves the queue to the song that plays. The controller loads nothing.
        f->controller->setUpcoming(std::nullopt);
        f->queue.setCurrentIndex(1);
        QCOMPARE(began.count(), 2);
        QVERIFY(f->controller->isPlaying());
        // The end of the last song gives songFinished again, and the playback stops.
        QTRY_COMPARE_WITH_TIMEOUT(finished.count(), 2, waitMs);
        QCOMPARE(finished.last().at(0).value<Song>().id, QStringLiteral("b"));
        QCOMPARE(finished.last().at(1).toBool(), false);
        QVERIFY(!f->controller->isPlaying());
    }

    void externalSequencingDoesNotSkipAFailedSong()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("missing"), QStringLiteral("b")}, 1000));
        f->controller->setExternalSequencing(true);
        QSignalSpy failed(f->controller.get(), &PlaybackController::songFailed);
        QSignalSpy finished(f->controller.get(), &PlaybackController::songFinished);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(failed.count(), 1, waitMs);
        QCOMPARE(failed.first().at(0).value<Song>().id, QStringLiteral("missing"));
        QVERIFY(!failed.first().at(1).toString().isEmpty());
        QCOMPARE(failed.first().at(2).toBool(), false);
        QCOMPARE(finished.count(), 0);
        QCOMPARE(f->queue.currentIndex(), 0);
        QVERIFY(!f->controller->isPlaying());
    }

    void clearingTheUpcomingSongRemovesThePrefetch()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("long"), QStringLiteral("b")}, 30000));
        f->controller->setExternalSequencing(true);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Playing, waitMs);
        QVERIFY(!f->player.hasNext()); // The queue has a next song, but the controller does not read it.
        f->controller->setUpcoming(f->queue.songAt(1));
        QVERIFY(f->player.hasNext());
        f->controller->setUpcoming(std::nullopt);
        QVERIFY(!f->player.hasNext());
        // Turning the mode off gives the prefetch back to the queue.
        f->controller->setExternalSequencing(false);
        QVERIFY(f->player.hasNext());
    }

    void externalSequencingSeeksInTheStreamThatPlaysWhenTheSongHasNoOffsetStream()
    {
        auto f = makeFixture();
        int seekUrlCalls = 0;
        f->controller->setSeekUrlProvider([&seekUrlCalls](const Song &, int) {
            ++seekUrlCalls;
            return QString();
        });
        f->queue.append(songs({QStringLiteral("long")}, 30000));
        f->controller->setExternalSequencing(true);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Playing, waitMs);
        f->controller->seek(5000);
        QVERIFY(seekUrlCalls <= 1); // The provider gives no address, so the seek stays in the stream.
        QVERIFY(f->controller->positionMs() >= 5000);
    }

    void volumeStaysInRange()
    {
        auto f = makeFixture();
        QSignalSpy changed(f->controller.get(), &PlaybackController::volumeChanged);
        f->controller->setVolume(40);
        QCOMPARE(f->controller->volume(), 40);
        f->controller->setVolume(250);
        QCOMPARE(f->controller->volume(), 100);
        f->controller->setVolume(-5);
        QCOMPARE(f->controller->volume(), 0);
        QCOMPARE(changed.count(), 3);
        f->controller->setVolume(0);
        QCOMPARE(changed.count(), 3);
    }

    void speedStaysInRangeAndGoesToThePlayer()
    {
        auto f = makeFixture();
        QSignalSpy changed(f->controller.get(), &PlaybackController::speedChanged);
        QCOMPARE(f->controller->speed(), 1.0);
        f->controller->setSpeed(1.25);
        QCOMPARE(f->controller->speed(), 1.25);
        QTRY_COMPARE_WITH_TIMEOUT(f->player.speed().value_or(0), 1.25, waitMs);
        f->controller->setSpeed(40.0);
        QCOMPARE(f->controller->speed(), 4.0);
        f->controller->setSpeed(0.01);
        QCOMPARE(f->controller->speed(), 0.25);
        f->controller->setSpeed(1.0 + 1e-9);
        QCOMPARE(f->controller->speed(), 1.0);
        QCOMPARE(changed.count(), 4);
        f->controller->setSpeed(1.0);
        QCOMPARE(changed.count(), 4);
        f->controller->stepSpeed(3);
        QCOMPARE(f->controller->speed(), 1.15);
        f->controller->stepSpeed(-4);
        QCOMPARE(f->controller->speed(), 0.95);
    }

    void pitchCorrectionIsOnByDefaultAndGoesToThePlayer()
    {
        auto f = makeFixture();
        QCOMPARE(f->controller->pitchCorrection(), true);
        QSignalSpy changed(f->controller.get(), &PlaybackController::pitchCorrectionChanged);
        f->controller->setPitchCorrection(false);
        QTRY_COMPARE_WITH_TIMEOUT(f->player.pitchCorrection().value_or(true), false, waitMs);
        f->controller->setPitchCorrection(false);
        QCOMPARE(changed.count(), 1);
        f->controller->setPitchCorrection(true);
        QTRY_COMPARE_WITH_TIMEOUT(f->player.pitchCorrection().value_or(false), true, waitMs);
    }

    void theSpeedStaysAfterAnotherSongStarts()
    {
        auto f = makeFixture();
        f->queue.append(songs({addTrack(QStringLiteral("sa"), 5), addTrack(QStringLiteral("sb"), 5)}, 5000));
        f->controller->setSpeed(1.5);
        f->controller->playIndex(0);
        QTRY_VERIFY_WITH_TIMEOUT(f->controller->isPlaying() && !f->controller->isLoading(), waitMs);
        f->controller->playIndex(1);
        QTRY_VERIFY_WITH_TIMEOUT(f->controller->isPlaying() && !f->controller->isLoading(), waitMs);
        QCOMPARE(f->player.speed().value_or(0), 1.5);
        QCOMPARE(f->controller->speed(), 1.5);
    }

    void theGroupOwnsTheSpeedAndTheUserSpeedReturns()
    {
        auto f = makeFixture();
        f->controller->setSpeed(2.0);
        f->controller->setPitchCorrection(false);
        QSignalSpy engine(f->controller.get(), &PlaybackController::engineSpeedChanged);
        QSignalSpy locked(f->controller.get(), &PlaybackController::speedLockedChanged);
        f->controller->setExternalSequencing(true);
        QCOMPARE(f->controller->speedLocked(), true);
        QCOMPARE(f->controller->engineSpeed(), 1.0);
        QTRY_COMPARE_WITH_TIMEOUT(f->player.pitchCorrection().value_or(false), true, waitMs);
        // The user cannot change the speed. The sync can.
        f->controller->setSpeed(3.0);
        f->controller->setPitchCorrection(true);
        QCOMPARE(f->controller->speed(), 2.0);
        QCOMPARE(f->controller->pitchCorrection(), false);
        f->controller->setSyncSpeed(0.99);
        QTRY_COMPARE_WITH_TIMEOUT(f->player.speed().value_or(0), 0.99, waitMs);
        QCOMPARE(f->controller->speed(), 2.0);
        f->controller->setExternalSequencing(false);
        QCOMPARE(f->controller->engineSpeed(), 2.0);
        QTRY_COMPARE_WITH_TIMEOUT(f->player.speed().value_or(0), 2.0, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(f->player.pitchCorrection().value_or(true), false, waitMs);
        QCOMPARE(locked.count(), 2);
        QVERIFY(engine.count() >= 3);
    }

    // Songs that cannot play (the offline mode): the controller skips them with one signal for each run.
    void aSongThatCannotPlayIsSkippedWhenTheSongBeforeItEnds()
    {
        auto f = makeFixture();
        const QSet<QString> blocked{QStringLiteral("b")};
        f->queue.setPlayableFilter([blocked](const Song &song) { return !blocked.contains(song.id); });
        QStringList asked;
        f->controller->setStreamUrlProvider([this, &asked](const Song &song) {
            asked.append(song.id);
            return m_files.value(song.id);
        });
        QSignalSpy skipped(f->controller.get(), &PlaybackController::songsSkipped);
        f->queue.append(songs({QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}, 1000));
        f->controller->play();
        // The player never gets the next file "b": the prefetch picks the next song that can play.
        QTRY_COMPARE_WITH_TIMEOUT(f->queue.currentIndex(), 2, waitMs);
        QVERIFY(!asked.contains(QStringLiteral("b")));
        QVERIFY(asked.contains(QStringLiteral("c")));
        QTRY_COMPARE_WITH_TIMEOUT(skipped.count(), 1, waitMs);
        QCOMPARE(skipped.first().first().toInt(), 1); // One song was passed. Gapless or not, the run is one signal.
    }

    void aCurrentSongThatCannotPlayGivesOneSignalForTheWholeRun()
    {
        auto f = makeFixture();
        f->queue.setPlayableFilter([](const Song &song) { return song.id == QStringLiteral("c"); });
        QSignalSpy skipped(f->controller.get(), &PlaybackController::songsSkipped);
        QSignalSpy nothing(f->controller.get(), &PlaybackController::noSongCanPlay);
        f->queue.append(songs({QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}, 30'000));
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->queue.currentIndex(), 2, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(f->controller->isPlaying(), waitMs);
        QCOMPARE(skipped.count(), 1);
        QCOMPARE(skipped.first().first().toInt(), 2);
        QCOMPARE(nothing.count(), 0);
    }

    void whenNoSongCanPlayTheControllerStopsWithOneSignal()
    {
        auto f = makeFixture();
        f->queue.setPlayableFilter([](const Song &) { return false; });
        QSignalSpy skipped(f->controller.get(), &PlaybackController::songsSkipped);
        QSignalSpy nothing(f->controller.get(), &PlaybackController::noSongCanPlay);
        f->queue.append(songs({QStringLiteral("a"), QStringLiteral("b")}, 1000));
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(nothing.count(), 1, waitMs);
        QVERIFY(!f->controller->isPlaying());
        QVERIFY(!f->controller->isActive());
        QCOMPARE(skipped.count(), 0);
        QCOMPARE(f->queue.count(), 2); // The queue keeps its songs.
        // A jump to a row does the same.
        f->controller->playIndex(1);
        QTRY_COMPARE_WITH_TIMEOUT(nothing.count(), 2, waitMs);
        QVERIFY(!f->controller->isPlaying());
    }

    void nextAndPreviousSkipTheSongsThatCannotPlay()
    {
        auto f = makeFixture();
        f->queue.setPlayableFilter([](const Song &song) { return song.id == QStringLiteral("a") || song.id == QStringLiteral("d"); });
        f->queue.append(songs({QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c"), QStringLiteral("d")}, 30'000));
        QVERIFY(f->controller->hasNext());
        QSignalSpy skipped(f->controller.get(), &PlaybackController::songsSkipped);
        f->controller->next();
        QCOMPARE(f->queue.currentIndex(), 3);
        QCOMPARE(skipped.count(), 1);
        QCOMPARE(skipped.last().first().toInt(), 2);
        QVERIFY(!f->controller->hasNext());
        f->controller->previous();
        QCOMPARE(f->queue.currentIndex(), 0);
        QCOMPARE(skipped.count(), 2);
        QCOMPARE(skipped.last().first().toInt(), 2);
    }

    void aChangeOfTheFilterChangesTheNextFileAndTheNextButton()
    {
        auto f = makeFixture();
        bool bCanPlay = false;
        f->queue.setPlayableFilter([&bCanPlay](const Song &song) { return song.id != QStringLiteral("b") || bCanPlay; });
        f->queue.append(songs({QStringLiteral("a"), QStringLiteral("b")}, 30'000));
        QVERIFY(!f->controller->hasNext());
        bCanPlay = true;
        f->queue.refreshPlayable();
        QVERIFY(f->controller->hasNext());
    }

    void repeatAllAndShuffleOnlyChooseSongsThatCanPlay()
    {
        auto f = makeFixture();
        f->queue.setPlayableFilter([](const Song &song) { return song.id != QStringLiteral("b"); });
        f->queue.append(songs({QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}, 30'000));
        f->queue.setRepeat(PlayQueueModel::RepeatAll);
        f->controller->next();
        QCOMPARE(f->queue.currentIndex(), 2);
        f->controller->next();
        QCOMPARE(f->queue.currentIndex(), 0); // The wrap passes no song that cannot play, and the order never stops at "b".
        f->queue.seedRandom(3);
        f->queue.setShuffle(true);
        for (int i = 0; i < 6; ++i) {
            f->controller->next();
            QVERIFY(f->queue.currentSong().id != QStringLiteral("b"));
        }
    }
};

QTEST_GUILESS_MAIN(TestPlaybackController)
#include "tst_playbackcontroller.moc"
