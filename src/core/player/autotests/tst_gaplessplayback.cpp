// SPDX-License-Identifier: GPL-3.0-or-later
// Gapless playback of the controller with a real mpv core on the null audio output.
// A gap in the audio cannot be measured here. The tests check the events of mpv and the state of the controller:
// when mpv goes on with the next file by itself, the player never shows the state Stopped or Loading between two songs,
// and the controller never leaves "playing".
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

class TestGaplessPlayback : public QObject
{
    Q_OBJECT

private:
    static constexpr int waitMs = 20000;
    static constexpr qint64 songMs = 2000;

    QTemporaryDir m_dir;

    /// Records what the user can see while a test runs.
    struct Fixture {
        MpvPlayer player;
        PlayQueueModel queue;
        std::unique_ptr<PlaybackController> controller;
        QList<PlaybackState> states; ///< The states of the player after the first state "Playing".
        QList<bool> continues; ///< The "continues" value of every end of a file.
        bool playingDropped = false; ///< The controller left "playing" after it had started.
        bool started = false;
    };

    static Song song(const QString &id)
    {
        Song result;
        result.id = id;
        result.title = id;
        result.durationMs = songMs;
        return result;
    }

    static QList<Song> songs(const QStringList &ids)
    {
        QList<Song> result;
        for (const QString &id : ids) {
            result.append(song(id));
        }
        return result;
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
        Fixture *raw = fixture.get();
        fixture->controller = std::make_unique<PlaybackController>(&fixture->player, &fixture->queue);
        fixture->controller->setStreamUrlProvider([this](const Song &song) {
            return m_dir.filePath(song.id + QStringLiteral(".wav"));
        });
        connect(&fixture->player, &MpvPlayer::stateChanged, this, [raw](PlaybackState state) {
            if (raw->started) {
                raw->states.append(state);
            } else if (state == PlaybackState::Playing) {
                raw->started = true;
            }
        });
        connect(&fixture->player, &MpvPlayer::fileEnded, this, [raw](MpvPlayer::EndReason, bool continues, const QString &) {
            raw->continues.append(continues);
        });
        connect(fixture->controller.get(), &PlaybackController::playingChanged, this, [raw]() {
            if (raw->started && !raw->controller->isPlaying()) {
                raw->playingDropped = true;
            }
        });
        return fixture;
    }

    /// A state that the user sees as a stop or a load between songs.
    static bool hasGap(const Fixture &f)
    {
        return f.states.contains(PlaybackState::Stopped) || f.states.contains(PlaybackState::Loading);
    }

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C");
        QVERIFY(m_dir.isValid());
        for (const QString &id : {QStringLiteral("t1"), QStringLiteral("t2"), QStringLiteral("t3"), QStringLiteral("t4")}) {
            QVERIFY(writeClickTrack(m_dir.filePath(id + QStringLiteral(".wav")), 2));
        }
    }

    void theNextSongStartsWithoutAStop()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("t1"), QStringLiteral("t2"), QStringLiteral("t3")}));
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->queue.currentIndex(), 2, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(f->controller->positionMs() > 300, waitMs);
        QVERIFY(!hasGap(*f));
        QVERIFY(!f->playingDropped);
        QVERIFY(f->controller->isPlaying());
        QVERIFY(!f->controller->isLoading());
        QCOMPARE(f->continues, (QList<bool>{true, true}));
        // The last song ends. Nothing follows, so the player stops.
        QTRY_VERIFY_WITH_TIMEOUT(!f->controller->isPlaying(), waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Stopped, waitMs);
        QCOMPARE(f->continues, (QList<bool>{true, true, false}));
        QVERIFY(!f->player.hasNext());
    }

    void everySongOfAGaplessChangeIsAPlay()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("t1"), QStringLiteral("t2")}));
        QStringList began;
        int ended = 0;
        connect(f->controller.get(), &PlaybackController::playBegan, this, [&began](const Song &song) {
            began.append(song.id);
        });
        connect(f->controller.get(), &PlaybackController::playEnded, this, [&ended]() {
            ++ended;
        });
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->queue.currentIndex(), 1, waitMs);
        // The second song began without a gap, and the first play did not end on its own: only the next play ends it.
        QCOMPARE(began, (QStringList{QStringLiteral("t1"), QStringLiteral("t2")}));
        QCOMPARE(ended, 0);
        QVERIFY(!hasGap(*f));
        // The queue ends.
        QTRY_COMPARE_WITH_TIMEOUT(ended, 1, waitMs);
        QCOMPARE(began.size(), 2);
    }

    void aGaplessRepeatIsANewPlayOfTheSameSong()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("t1"), QStringLiteral("t2")}));
        QStringList began;
        connect(f->controller.get(), &PlaybackController::playBegan, this, [&began](const Song &song) {
            began.append(song.id);
        });
        f->controller->play();
        f->queue.setRepeat(PlayQueueModel::RepeatOne);
        QTRY_VERIFY_WITH_TIMEOUT(f->continues.size() == 2, waitMs);
        // t1, t1 again (repeat once), then t2.
        QCOMPARE(began, (QStringList{QStringLiteral("t1"), QStringLiteral("t1"), QStringLiteral("t2")}));
        QVERIFY(!hasGap(*f));
    }

    void theNextFileIsSetForTheSongThatFollows()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("t1")}));
        f->controller->play();
        QVERIFY(!f->player.hasNext());
        f->queue.append(songs({QStringLiteral("t2")}));
        QVERIFY(f->player.hasNext());
        f->queue.removeAt(1);
        QVERIFY(!f->player.hasNext());
    }

    void removingTheNextSongSetsTheSongAfterIt()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("t1"), QStringLiteral("t2"), QStringLiteral("t3")}));
        f->controller->play();
        QVERIFY(f->player.hasNext());
        f->queue.removeAt(1);
        QVERIFY(f->player.hasNext());
        QTRY_VERIFY_WITH_TIMEOUT(f->continues.size() == 1, waitMs);
        QCOMPARE(f->queue.currentSong().id, QStringLiteral("t3"));
        QCOMPARE(f->queue.currentIndex(), 1);
        QVERIFY(!hasGap(*f));
        QVERIFY(f->controller->isPlaying());
    }

    void movingTheNextSongSetsTheNewNextSong()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("t1"), QStringLiteral("t2"), QStringLiteral("t3")}));
        f->controller->play();
        f->queue.move(2, 1);
        QTRY_VERIFY_WITH_TIMEOUT(f->continues.size() == 1, waitMs);
        QCOMPARE(f->queue.currentSong().id, QStringLiteral("t3"));
        QVERIFY(!hasGap(*f));
    }

    void playNextSetsTheNewNextSong()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("t1"), QStringLiteral("t2")}));
        f->controller->play();
        f->queue.playNext(songs({QStringLiteral("t4")}));
        QTRY_VERIFY_WITH_TIMEOUT(f->continues.size() == 1, waitMs);
        QCOMPARE(f->queue.currentSong().id, QStringLiteral("t4"));
        QVERIFY(!hasGap(*f));
    }

    void shuffleChangesTheNextSong()
    {
        auto f = makeFixture();
        f->queue.seedRandom(7);
        f->queue.append(songs({QStringLiteral("t1"), QStringLiteral("t2"), QStringLiteral("t3"), QStringLiteral("t4")}));
        f->controller->play();
        f->queue.setShuffle(true);
        QVERIFY(f->player.hasNext());
        const QString expected = f->queue.songAt(f->queue.nextIndex()).id;
        QTRY_VERIFY_WITH_TIMEOUT(f->continues.size() == 1, waitMs);
        QCOMPARE(f->queue.currentSong().id, expected);
        QVERIFY(!hasGap(*f));
        // The shuffle goes off again. The order of the rows gives the next song.
        f->queue.setShuffle(false);
        const QString rowOrderNext = f->queue.songAt(f->queue.nextIndex()).id;
        QTRY_VERIFY_WITH_TIMEOUT(f->continues.size() == 2, waitMs);
        QCOMPARE(f->queue.currentSong().id, rowOrderNext);
        QVERIFY(!hasGap(*f));
    }

    void anotherShuffleStyleChangesTheNextSong()
    {
        auto f = makeFixture();
        f->queue.seedRandom(3);
        f->queue.append(songs({QStringLiteral("t1"), QStringLiteral("t2"), QStringLiteral("t3"), QStringLiteral("t4")}));
        f->queue.setShuffle(true);
        f->controller->play();
        f->queue.modes()->setShuffleStyle(PlaybackModes::ShuffleByAlbum);
        const QString expected = f->queue.songAt(f->queue.nextIndex()).id;
        QTRY_VERIFY_WITH_TIMEOUT(f->continues.size() == 1, waitMs);
        QCOMPARE(f->queue.currentSong().id, expected);
        QVERIFY(!hasGap(*f));
    }

    void repeatOneRepeatsWithoutAStop()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("t1"), QStringLiteral("t2")}));
        f->controller->play();
        f->queue.setRepeat(PlayQueueModel::RepeatOne);
        QVERIFY(f->player.hasNext());
        QTRY_VERIFY_WITH_TIMEOUT(f->continues.size() == 1, waitMs);
        // The song repeats. The queue stays on the first song.
        QCOMPARE(f->queue.currentIndex(), 0);
        QCOMPARE(f->queue.repeat(), PlayQueueModel::RepeatOne);
        // The repeat is done. The mode is off and the next song follows.
        QTRY_VERIFY_WITH_TIMEOUT(f->continues.size() == 2, waitMs);
        QCOMPARE(f->queue.currentIndex(), 1);
        QCOMPARE(f->queue.repeat(), PlayQueueModel::RepeatOff);
        QVERIFY(!hasGap(*f));
        QVERIFY(!f->playingDropped);
    }

    void repeatCountChangesThePrefetchedRepeats()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("t1"), QStringLiteral("t2")}));
        f->queue.setRepeat(PlayQueueModel::RepeatOne);
        f->controller->play();
        f->queue.modes()->setRepeatCount(2);
        QTRY_VERIFY_WITH_TIMEOUT(f->continues.size() == 2, waitMs);
        QCOMPARE(f->queue.currentIndex(), 0);
        QTRY_VERIFY_WITH_TIMEOUT(f->continues.size() == 3, waitMs);
        QCOMPARE(f->queue.currentIndex(), 1);
        QCOMPARE(f->queue.repeat(), PlayQueueModel::RepeatOff);
        QVERIFY(!hasGap(*f));
    }

    void repeatAllWithOneSongRepeatsWithoutAStop()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("t1")}));
        f->controller->play();
        QVERIFY(!f->player.hasNext());
        f->queue.setRepeat(PlayQueueModel::RepeatAll);
        QVERIFY(f->player.hasNext());
        QTRY_VERIFY_WITH_TIMEOUT(f->continues.size() == 2, waitMs);
        QCOMPARE(f->queue.currentIndex(), 0);
        QVERIFY(f->controller->isPlaying());
        QVERIFY(!hasGap(*f));
    }

    void repeatAllGoesBackToTheFirstSongWithoutAStop()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("t1"), QStringLiteral("t2")}));
        f->queue.setRepeat(PlayQueueModel::RepeatAll);
        f->queue.setCurrentIndex(1);
        f->controller->play();
        QVERIFY(f->player.hasNext());
        QTRY_VERIFY_WITH_TIMEOUT(f->continues.size() == 1, waitMs);
        QCOMPARE(f->queue.currentIndex(), 0);
        QVERIFY(!hasGap(*f));
    }

    void stopAfterCurrentRemovesTheNextFile()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("t1"), QStringLiteral("t2")}));
        f->controller->play();
        QVERIFY(f->player.hasNext());
        f->queue.modes()->setStopAfterCurrent(true);
        QVERIFY(!f->player.hasNext());
        QTRY_VERIFY_WITH_TIMEOUT(!f->controller->isPlaying(), waitMs);
        QCOMPARE(f->queue.currentIndex(), 1);
        QVERIFY(!f->queue.modes()->stopAfterCurrent());
        QCOMPARE(f->continues, (QList<bool>{false}));
    }

    void clearingStopAfterCurrentSetsTheNextFileAgain()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("t1"), QStringLiteral("t2")}));
        f->queue.modes()->setStopAfterCurrent(true);
        f->controller->play();
        QVERIFY(!f->player.hasNext());
        f->queue.modes()->setStopAfterCurrent(false);
        QVERIFY(f->player.hasNext());
        QTRY_VERIFY_WITH_TIMEOUT(f->continues.size() == 1, waitMs);
        QCOMPARE(f->queue.currentIndex(), 1);
        QVERIFY(!hasGap(*f));
    }

    void theEndOfTheQueueHasNoNextFile()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("t1"), QStringLiteral("t2")}));
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->queue.currentIndex(), 1, waitMs);
        QVERIFY(!f->player.hasNext());
        f->queue.removeAt(0);
        QVERIFY(!f->player.hasNext());
    }

    void autoContinueAsksAtTheEndOfTheQueue()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("t1")}));
        f->queue.modes()->setAutoContinue(true);
        QSignalSpy wanted(f->controller.get(), &PlaybackController::moreSongsNeeded);
        f->controller->play();
        QVERIFY(!f->player.hasNext());
        QTRY_COMPARE_WITH_TIMEOUT(wanted.count(), 1, waitMs);
        f->controller->continueWith(songs({QStringLiteral("t2")}));
        QCOMPARE(f->queue.currentIndex(), 1);
        QVERIFY(f->controller->isPlaying());
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Playing, waitMs);
    }

    void aJumpSetsTheSongAfterTheNewSong()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("t1"), QStringLiteral("t2"), QStringLiteral("t3"), QStringLiteral("t4")}));
        f->controller->play();
        f->controller->playIndex(2);
        QVERIFY(f->player.hasNext());
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Playing, waitMs);
        f->states.clear();
        QTRY_COMPARE_WITH_TIMEOUT(f->queue.currentIndex(), 3, waitMs);
        QVERIFY(!hasGap(*f));
        QVERIFY(!f->player.hasNext());
    }

    void clearingTheQueueStopsAndLeavesNoNextFile()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("t1"), QStringLiteral("t2")}));
        f->controller->play();
        QVERIFY(f->player.hasNext());
        f->queue.clear();
        QVERIFY(!f->player.hasNext());
        QVERIFY(!f->controller->isPlaying());
    }

    void pausingKeepsTheNextFile()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("t1"), QStringLiteral("t2")}));
        f->controller->play();
        f->controller->pause();
        QVERIFY(f->player.hasNext());
        f->controller->play();
        QTRY_VERIFY_WITH_TIMEOUT(f->continues.size() == 1, waitMs);
        QCOMPARE(f->queue.currentIndex(), 1);
        QVERIFY(f->controller->isPlaying());
    }

    void aSongThatFailsInThePrefetchIsSkipped()
    {
        auto f = makeFixture();
        // "gone" has no file. The player opens it as the next file, and it fails.
        f->queue.append(songs({QStringLiteral("t1"), QStringLiteral("gone"), QStringLiteral("t3")}));
        QSignalSpy errors(f->controller.get(), &PlaybackController::errorOccurred);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->queue.currentIndex(), 2, waitMs);
        QVERIFY(!errors.isEmpty());
        QVERIFY(f->controller->isPlaying());
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Playing, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(f->controller->positionMs() > 300, waitMs);
        // The last song ends and the queue stops.
        QTRY_VERIFY_WITH_TIMEOUT(!f->controller->isPlaying(), waitMs);
    }

    void aSongThatFailsAtTheEndOfTheQueueStops()
    {
        auto f = makeFixture();
        f->queue.append(songs({QStringLiteral("t1"), QStringLiteral("gone")}));
        f->controller->play();
        QTRY_VERIFY_WITH_TIMEOUT(!f->controller->isPlaying(), waitMs);
        QCOMPARE(f->queue.currentIndex(), 1);
        QTRY_COMPARE_WITH_TIMEOUT(f->player.state(), PlaybackState::Stopped, waitMs);
        QVERIFY(!f->player.hasNext());
    }
};

QTEST_GUILESS_MAIN(TestGaplessPlayback)
#include "tst_gaplessplayback.moc"
