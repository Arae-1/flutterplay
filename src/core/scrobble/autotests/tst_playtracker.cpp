// SPDX-License-Identifier: GPL-3.0-or-later
// The tracker runs on a fake clock that the test moves. No test waits for real time.
#include "core/scrobble/playtracker.h"

#include <QSignalSpy>
#include <QTest>

using namespace Araeplay;

namespace
{
Song makeSong(const QString &id, qint64 durationMs = 200'000)
{
    Song song;
    song.id = id;
    song.durationMs = durationMs;
    return song;
}
} // namespace

class TestPlayTracker : public QObject
{
    Q_OBJECT

private:
    qint64 m_now = 5'000; ///< The monotonic clock.
    qint64 m_epoch = 1'700'000'000'000; ///< The time of the day.

    PlayTracker::Clock clock()
    {
        return {[this]() {
                    return m_now;
                },
                [this]() {
                    return m_epoch;
                }};
    }

    void advance(qint64 ms)
    {
        m_now += ms;
        m_epoch += ms;
    }

private Q_SLOTS:
    void init()
    {
        m_now = 5'000;
        m_epoch = 1'700'000'000'000;
    }

    void aPlayStartsWhenTheAudioRuns()
    {
        PlayTracker tracker(clock());
        QSignalSpy started(&tracker, &PlayTracker::playStarted);
        tracker.begin(makeSong(QStringLiteral("a")));
        QVERIFY(tracker.hasPlay());
        // The song loads. Nothing runs yet.
        advance(1500);
        QCOMPARE(started.size(), 0);
        tracker.setRunning(true);
        QCOMPARE(started.size(), 1);
        QCOMPARE(started.first().at(0).value<Song>().id, QStringLiteral("a"));
        // The time of the play is the moment of the first audio and not the moment of begin().
        QCOMPARE(started.first().at(1).toLongLong(), m_epoch);
    }

    void aPlayThatStartsWhileAudioRunsStartsAtOnce()
    {
        // A gapless change: the audio never stopped.
        PlayTracker tracker(clock());
        tracker.setRunning(true);
        QSignalSpy started(&tracker, &PlayTracker::playStarted);
        tracker.begin(makeSong(QStringLiteral("a")));
        QCOMPARE(started.size(), 1);
        QCOMPARE(started.first().at(1).toLongLong(), m_epoch);
    }

    void aSongThatNeverRunsSendsNothing()
    {
        PlayTracker tracker(clock());
        QSignalSpy started(&tracker, &PlayTracker::playStarted);
        QSignalSpy counted(&tracker, &PlayTracker::playCounted);
        tracker.begin(makeSong(QStringLiteral("a")));
        advance(500'000);
        tracker.end();
        QCOMPARE(started.size(), 0);
        QCOMPARE(counted.size(), 0);
    }

    void aPlayAtDoubleSpeedCountsAtHalfOfTheSongInHalfTheWallTime()
    {
        PlayTracker tracker(clock());
        QSignalSpy counted(&tracker, &PlayTracker::playCounted);
        tracker.setSpeed(2.0);
        tracker.setRunning(true);
        tracker.begin(makeSong(QStringLiteral("a"), 100'000));
        advance(24'999);
        tracker.check();
        QCOMPARE(counted.size(), 0);
        QCOMPARE(tracker.playedMs(), 49'998);
        advance(1);
        tracker.check();
        QCOMPARE(counted.size(), 1);
    }

    void aPlayAtHalfSpeedNeedsDoubleTheWallTime()
    {
        PlayTracker tracker(clock());
        QSignalSpy counted(&tracker, &PlayTracker::playCounted);
        tracker.setSpeed(0.5);
        tracker.setRunning(true);
        tracker.begin(makeSong(QStringLiteral("a"), 100'000));
        advance(99'998);
        tracker.check();
        QCOMPARE(counted.size(), 0);
        advance(1);
        tracker.check();
        QCOMPARE(counted.size(), 1);
    }

    void aSpeedChangeCountsTheEarlierPartWithTheOldSpeed()
    {
        PlayTracker tracker(clock());
        tracker.setRunning(true);
        tracker.begin(makeSong(QStringLiteral("a"), 100'000));
        advance(10'000); // 10 s of the song at the speed 1
        tracker.setSpeed(3.0);
        advance(10'000); // 30 s of the song at the speed 3
        QCOMPARE(tracker.playedMs(), 40'000);
        tracker.setSpeed(0.5);
        advance(10'000); // 5 s of the song at the speed 0.5
        QCOMPARE(tracker.playedMs(), 45'000);
    }

    void aPauseAtAnySpeedAddsNothing()
    {
        PlayTracker tracker(clock());
        tracker.setSpeed(4.0);
        tracker.setRunning(true);
        tracker.begin(makeSong(QStringLiteral("a"), 100'000));
        advance(1'000);
        tracker.setRunning(false);
        advance(60'000);
        QCOMPARE(tracker.playedMs(), 4'000);
    }

    void aSongWithTheSpeedOfThePlayCountsOnceAtAnySpeed()
    {
        for (const double speed : {0.25, 1.0, 1.7, 4.0}) {
            PlayTracker tracker(clock());
            QSignalSpy counted(&tracker, &PlayTracker::playCounted);
            tracker.setSpeed(speed);
            tracker.setRunning(true);
            tracker.begin(makeSong(QStringLiteral("a"), 100'000));
            const qint64 wallForHalf = qint64(50'000 / speed) + 1;
            advance(wallForHalf - 10);
            tracker.check();
            QCOMPARE(counted.size(), 0);
            advance(10);
            tracker.check();
            QCOMPARE(counted.size(), 1);
            tracker.end();
        }
    }

    void aPlayCountsAtHalfOfTheSong()
    {
        PlayTracker tracker(clock());
        QSignalSpy counted(&tracker, &PlayTracker::playCounted);
        tracker.setRunning(true);
        tracker.begin(makeSong(QStringLiteral("a"), 100'000));
        const qint64 startedAt = m_epoch;
        advance(49'999);
        tracker.check();
        QCOMPARE(counted.size(), 0);
        advance(1);
        tracker.check();
        QCOMPARE(counted.size(), 1);
        QCOMPARE(counted.first().at(1).toLongLong(), startedAt);
        // Once for each play.
        advance(50'000);
        tracker.check();
        tracker.end();
        QCOMPARE(counted.size(), 1);
    }

    void aLongSongCountsAtFourMinutes()
    {
        PlayTracker tracker(clock());
        QSignalSpy counted(&tracker, &PlayTracker::playCounted);
        tracker.setRunning(true);
        tracker.begin(makeSong(QStringLiteral("a"), 20 * 60 * 1000));
        advance(239'999);
        tracker.check();
        QCOMPARE(counted.size(), 0);
        advance(1);
        tracker.check();
        QCOMPARE(counted.size(), 1);
    }

    void aShortSongNeverCounts()
    {
        PlayTracker tracker(clock());
        QSignalSpy counted(&tracker, &PlayTracker::playCounted);
        tracker.setRunning(true);
        tracker.begin(makeSong(QStringLiteral("a"), 30'000));
        advance(30'000);
        tracker.end();
        QCOMPARE(counted.size(), 0);
        // A song without a known length does not count either.
        tracker.begin(makeSong(QStringLiteral("b"), 0));
        advance(600'000);
        tracker.end();
        QCOMPARE(counted.size(), 0);
    }

    void aPauseAddsNoTime()
    {
        PlayTracker tracker(clock());
        QSignalSpy counted(&tracker, &PlayTracker::playCounted);
        tracker.setRunning(true);
        tracker.begin(makeSong(QStringLiteral("a"), 100'000));
        advance(30'000);
        tracker.setRunning(false);
        QCOMPARE(tracker.playedMs(), qint64(30'000));
        advance(3'600'000); // A long pause.
        tracker.check();
        QCOMPARE(counted.size(), 0);
        tracker.setRunning(true);
        advance(19'999);
        tracker.check();
        QCOMPARE(counted.size(), 0);
        advance(1);
        tracker.check();
        QCOMPARE(counted.size(), 1);
    }

    void theEndOfThePlayChecksTheTime()
    {
        // No timer tick came before the end. The end must still count the play.
        PlayTracker tracker(clock());
        QSignalSpy counted(&tracker, &PlayTracker::playCounted);
        tracker.setRunning(true);
        tracker.begin(makeSong(QStringLiteral("a"), 100'000));
        advance(60'000);
        tracker.end();
        QCOMPARE(counted.size(), 1);
        QVERIFY(!tracker.hasPlay());
    }

    void theStopOfTheAudioChecksTheTime()
    {
        PlayTracker tracker(clock());
        QSignalSpy counted(&tracker, &PlayTracker::playCounted);
        tracker.setRunning(true);
        tracker.begin(makeSong(QStringLiteral("a"), 100'000));
        advance(60'000);
        tracker.setRunning(false);
        QCOMPARE(counted.size(), 1);
    }

    void aNewPlayEndsTheOpenPlay()
    {
        // A gapless change: the first play ran long enough, and the next play begins at once.
        PlayTracker tracker(clock());
        QSignalSpy counted(&tracker, &PlayTracker::playCounted);
        QSignalSpy started(&tracker, &PlayTracker::playStarted);
        tracker.setRunning(true);
        tracker.begin(makeSong(QStringLiteral("a"), 100'000));
        advance(100'000);
        tracker.begin(makeSong(QStringLiteral("b"), 100'000));
        QCOMPARE(counted.size(), 1);
        QCOMPARE(counted.first().at(0).value<Song>().id, QStringLiteral("a"));
        QCOMPARE(started.size(), 2);
        QCOMPARE(tracker.playedMs(), qint64(0));
        advance(10'000);
        QCOMPARE(tracker.playedMs(), qint64(10'000));
    }

    void theSameSongAgainIsANewPlay()
    {
        PlayTracker tracker(clock());
        QSignalSpy counted(&tracker, &PlayTracker::playCounted);
        QSignalSpy started(&tracker, &PlayTracker::playStarted);
        tracker.setRunning(true);
        for (int i = 0; i < 3; ++i) {
            tracker.begin(makeSong(QStringLiteral("a"), 100'000));
            advance(100'000);
        }
        tracker.end();
        QCOMPARE(started.size(), 3);
        QCOMPARE(counted.size(), 3);
        // The three plays have three different times.
        QCOMPARE(started.at(1).at(1).toLongLong() - started.at(0).at(1).toLongLong(), qint64(100'000));
        QCOMPARE(counted.at(2).at(1).toLongLong() - counted.at(0).at(1).toLongLong(), qint64(200'000));
    }

    void anEarlyEndDoesNotCount()
    {
        PlayTracker tracker(clock());
        QSignalSpy counted(&tracker, &PlayTracker::playCounted);
        tracker.setRunning(true);
        tracker.begin(makeSong(QStringLiteral("a"), 100'000));
        advance(49'000);
        tracker.end();
        QCOMPARE(counted.size(), 0);
    }

    void aSongWithoutAnIdIsNoPlay()
    {
        PlayTracker tracker(clock());
        QSignalSpy started(&tracker, &PlayTracker::playStarted);
        tracker.setRunning(true);
        tracker.begin(Song());
        QVERIFY(!tracker.hasPlay());
        QCOMPARE(started.size(), 0);
    }

    void theTimerChecksOnItsOwn()
    {
        // The clock is fake and the timer is real. The play is long enough after the clock moves, and the timer of one second
        // finds it.
        PlayTracker tracker(clock());
        QSignalSpy counted(&tracker, &PlayTracker::playCounted);
        tracker.setRunning(true);
        tracker.begin(makeSong(QStringLiteral("a"), 100'000));
        advance(50'000);
        QCOMPARE(counted.size(), 0);
        QTRY_COMPARE_WITH_TIMEOUT(counted.size(), 1, 3000);
    }
};

QTEST_MAIN(TestPlayTracker)
#include "tst_playtracker.moc"
