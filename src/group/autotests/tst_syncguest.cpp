// SPDX-License-Identifier: GPL-3.0-or-later
// SyncGuest with a scripted player: a player that cannot seek to every position, like the player of a stream from a transcoder.
#include "group/clock.h"
#include "group/syncguest.h"
#include "group/syncmath.h"
#include "group/syncplayer.h"

#include <QSignalSpy>
#include <QTest>

#include <cmath>
#include <functional>

using namespace Araeplay;

namespace
{
/// A player that records the calls. The test sets what it can seek to and what it reports.
class ScriptedPlayer : public SyncPlayer
{
public:
    void load(const QString &url, bool startPaused) override
    {
        loads.append(url);
        paused = startPaused;
    }
    void seek(double seconds) override { seeks.append(seconds); }
    void setPaused(bool value) override { paused = value; }
    void setSpeed(double value) override { speeds.append(value); }
    std::optional<double> audioPts() const override { return pts ? std::optional<double>(pts()) : std::nullopt; }
    bool canSeekTo(double seconds) const override { return seekable && (!seekableUntil || seconds <= *seekableUntil); }
    /// A transcoded stream starts at a whole second, at or after the position, when the player cannot seek there.
    std::optional<double> reloadStart(double seconds) const override
    {
        return transcoded && seconds > 0 && !canSeekTo(seconds) ? std::optional<double>(std::ceil(seconds)) : std::nullopt;
    }

    bool seekable = true;
    bool transcoded = false;
    std::optional<double> seekableUntil;
    std::function<double()> pts;
    bool paused = false;
    QStringList loads;
    QList<double> seeks;
    QList<double> speeds;
};

constexpr qint64 second = 1'000'000'000;
} // namespace

class TestSyncGuest : public QObject
{
    Q_OBJECT

private:
    SystemClock m_clock;

    static SyncGuest::Config quickConfig()
    {
        SyncGuest::Config config;
        config.burstIntervalMs = 1;
        config.pingIntervalMs = 20;
        config.controlIntervalMs = 20;
        config.waitIntervalMs = 20;
        config.waitLimitNs = 300'000'000;
        config.drift.evaluationIntervalNs = 20'000'000;
        config.drift.seekCooldownNs = 100'000'000;
        config.reloadLeadNs = 400'000'000;
        config.reloadLeadMinNs = 100'000'000;
        config.reloadLeadMaxNs = 800'000'000;
        config.reloadCooldownNs = 5'000'000'000;
        return config;
    }

    /// A guest whose clock estimate is settled (the host has the same clock), with a track that plays from `positionNs`.
    struct Rig {
        Rig(const Clock &clock, const SyncGuest::Config &config)
            : guest(clock, player, config)
        {
            QObject::connect(&guest, &SyncGuest::pingReady, &guest, [this](const PingMessage &ping) {
                guest.handlePong({ping.t1, ping.t1, ping.t1});
            });
            guest.start();
        }
        ScriptedPlayer player;
        SyncGuest guest;
    };

    StateMessage playingFrom(qint64 positionNs) const
    {
        StateMessage state;
        state.seq = 1;
        state.trackId = QStringLiteral("track");
        state.positionNs = positionNs;
        state.hostTimeNs = m_clock.nowNs();
        state.playing = true;
        return state;
    }

    /// Settle the clock estimate, send the state, and let the load end.
    void startTrack(Rig &rig, qint64 positionNs)
    {
        QTRY_VERIFY_WITH_TIMEOUT(rig.guest.clockSync().isSettled(), 3000);
        rig.guest.handleState(playingFrom(positionNs));
        QCOMPARE(rig.player.loads.size(), 1);
        Q_EMIT rig.player.restarted(); // the load is ready
    }

private Q_SLOTS:
    void aPlayerThatCannotSeekYetGetsNoSeekAndTheMemberWaits()
    {
        Rig rig(m_clock, quickConfig());
        rig.player.seekable = false;
        startTrack(rig, 60 * second);
        QTest::qWait(100);
        QVERIFY(rig.player.seeks.isEmpty());
        QCOMPARE(rig.guest.stats().waits, 1);
        QVERIFY(rig.player.paused);
    }

    void theMemberSeeksAndStartsWhenTheDataIsThere()
    {
        Rig rig(m_clock, quickConfig());
        rig.player.seekable = false;
        startTrack(rig, 60 * second);
        QTest::qWait(100);
        QVERIFY(rig.player.seeks.isEmpty());

        rig.player.seekable = true;
        QTRY_COMPARE_WITH_TIMEOUT(rig.player.seeks.size(), 1, 2000);
        // The held position is ahead of the target. The target moved on while the member waited.
        QVERIFY2(rig.player.seeks.first() > 60.1, qPrintable(QString::number(rig.player.seeks.first())));
        QVERIFY(rig.player.paused);
        Q_EMIT rig.player.restarted(); // the seek is done
        QTRY_VERIFY_WITH_TIMEOUT(!rig.player.paused, 2000);
    }

    void theMemberWaitsForTheTargetNotForTheEndOfTheStream()
    {
        Rig rig(m_clock, quickConfig());
        // The player has read up to 60.05 s. The target is 60 s, so the held position is out of the range, and later the range grows.
        rig.player.seekableUntil = 60.05;
        startTrack(rig, 60 * second);
        QTest::qWait(60);
        QVERIFY(rig.player.seeks.isEmpty());
        rig.player.seekableUntil = 90.0;
        QTRY_COMPARE_WITH_TIMEOUT(rig.player.seeks.size(), 1, 2000);
    }

    void aMemberThatWaitsTooLongPlaysFromThePositionOfThePlayer()
    {
        Rig rig(m_clock, quickConfig());
        rig.player.seekable = false;
        rig.player.pts = [] { return 0.0; };
        startTrack(rig, 60 * second);
        // After the limit the member plays, and it does not seek.
        QTRY_VERIFY_WITH_TIMEOUT(!rig.player.paused, 2000);
        QVERIFY(rig.player.seeks.isEmpty());
        // The error is large and the player cannot seek: the member uses the largest change of the speed. It never seeks.
        QTRY_VERIFY_WITH_TIMEOUT(!rig.player.speeds.isEmpty() && rig.player.speeds.last() > 1.019, 2000);
        QTest::qWait(300);
        QVERIFY(rig.player.seeks.isEmpty());
        QCOMPARE(rig.guest.stats().seeks, 0);

        // When the data is there, the control loop seeks.
        rig.player.seekable = true;
        QTRY_VERIFY_WITH_TIMEOUT(!rig.player.seeks.isEmpty(), 2000);
        QCOMPARE(rig.guest.stats().seeks, 1);
    }

    void aPausedHostAndAPlayerThatCannotSeekWaitsAsWell()
    {
        Rig rig(m_clock, quickConfig());
        rig.player.seekable = false;
        QTRY_VERIFY_WITH_TIMEOUT(rig.guest.clockSync().isSettled(), 3000);
        StateMessage state = playingFrom(30 * second);
        state.playing = false;
        rig.guest.handleState(state);
        Q_EMIT rig.player.restarted();
        QTest::qWait(100);
        QVERIFY(rig.player.seeks.isEmpty());
        QCOMPARE(rig.guest.stats().waits, 1);
        // A paused member does not start to play after the limit.
        QTest::qWait(400);
        QVERIFY(rig.player.paused);
        rig.player.seekable = true;
        QTRY_COMPARE_WITH_TIMEOUT(rig.player.seeks.size(), 1, 2000);
        QCOMPARE(rig.player.seeks.first(), 30.0);
    }

    void aSmallErrorIsASpeedChangeAndNeverASeek()
    {
        Rig rig(m_clock, quickConfig());
        const qint64 start = m_clock.nowNs();
        // The player is 100 ms behind the host all the time.
        rig.player.pts = [this, start] { return double(m_clock.nowNs() - start - 100'000'000) / 1e9; };
        StateMessage state = playingFrom(0);
        state.hostTimeNs = start;
        QTRY_VERIFY_WITH_TIMEOUT(rig.guest.clockSync().isSettled(), 3000);
        rig.guest.handleState(state);
        Q_EMIT rig.player.restarted();
        Q_EMIT rig.player.restarted(); // the hold ends
        QTRY_VERIFY_WITH_TIMEOUT(!rig.player.paused, 2000);
        QTest::qWait(500);
        QVERIFY(!rig.player.speeds.isEmpty());
        QCOMPARE(rig.guest.stats().seeks, 0);
        QVERIFY(rig.guest.stats().speedChanges >= 1);
    }

    void aLateStartOnATranscodedStreamLoadsTheStreamAtAWholeSecondAheadAndStartsThere()
    {
        Rig rig(m_clock, quickConfig());
        rig.player.seekable = false;
        rig.player.transcoded = true;
        const qint64 start = m_clock.nowNs();
        // The position of the player is the position in the song: the stream starts at the second that the member gave.
        rig.player.pts = [this, &rig, start] { return rig.player.seeks.isEmpty() ? 0.0 : rig.player.seeks.last() + double(m_clock.nowNs() - start) / 1e9 - 1.0; };
        startTrack(rig, 60 * second);
        const qint64 stateAt = m_clock.nowNs(); // the state has the position 60 s at about this time
        QCOMPARE(rig.player.seeks.size(), 1);
        const double held = rig.player.seeks.first();
        QCOMPARE(held, std::floor(held));
        QVERIFY2(held >= 60.4 && held <= 61.5, qPrintable(QString::number(held)));
        QCOMPARE(rig.guest.stats().reloads, 1);
        QCOMPARE(rig.guest.stats().waits, 0);
        // The stream is ready. The member holds it paused until the target comes to the held position.
        Q_EMIT rig.player.restarted();
        QVERIFY(rig.player.paused);
        QTRY_VERIFY_WITH_TIMEOUT(!rig.player.paused, 3000);
        QVERIFY(std::abs(double(m_clock.nowNs() - stateAt) / 1e9 + 60.0 - held) < 0.1);
    }

    void aMemberDoesNotLoadTheStreamAgainForASmallErrorOrTooSoon()
    {
        Rig rig(m_clock, quickConfig());
        rig.player.seekable = false;
        rig.player.transcoded = true;
        const qint64 start = m_clock.nowNs();
        qint64 errorNs = 0;
        std::optional<qint64> playedFrom;
        rig.player.pts = [&] { return double(m_clock.nowNs() - start) / 1e9 + 60.0 + double(errorNs) / 1e9; };
        startTrack(rig, 60 * second);
        Q_EMIT rig.player.restarted();
        QTRY_VERIFY_WITH_TIMEOUT(!rig.player.paused, 3000);
        QCOMPARE(rig.guest.stats().reloads, 1);

        // An error of 1 s is below the threshold: the speed is the tool.
        errorNs = -1 * second;
        QTest::qWait(300);
        QCOMPARE(rig.guest.stats().reloads, 1);
        QVERIFY(rig.guest.stats().speedChanges >= 1);
        QCOMPARE(rig.guest.stats().seeks, 0);
        // An error of 3 s is above the threshold, but the last load was a moment ago: no new load, only the speed.
        errorNs = -3 * second;
        QTest::qWait(500);
        QCOMPARE(rig.guest.stats().reloads, 1);
        QCOMPARE(rig.player.seeks.size(), 1);
        QCOMPARE(rig.guest.stats().seeks, 0);
    }

    void aLargeErrorAfterTheCooldownLoadsTheStreamAgainAtTheTarget()
    {
        SyncGuest::Config config = quickConfig();
        config.reloadCooldownNs = 300'000'000;
        Rig rig(m_clock, config);
        rig.player.seekable = false;
        rig.player.transcoded = true;
        const qint64 start = m_clock.nowNs();
        qint64 errorNs = 0;
        rig.player.pts = [&] { return double(m_clock.nowNs() - start) / 1e9 + 60.0 + double(errorNs) / 1e9; };
        startTrack(rig, 60 * second);
        Q_EMIT rig.player.restarted();
        QTRY_VERIFY_WITH_TIMEOUT(!rig.player.paused, 3000);
        errorNs = -3 * second;
        QTRY_COMPARE_WITH_TIMEOUT(rig.guest.stats().reloads, 2, 3000);
        // The audio stops while the new stream loads, and the new position is ahead of the target by the lead.
        QVERIFY(rig.player.paused);
        QCOMPARE(rig.player.seeks.size(), 2);
        QVERIFY(rig.player.seeks.last() > 60.0 + double(m_clock.nowNs() - start) / 1e9);
        QCOMPARE(rig.player.seeks.last(), std::floor(rig.player.seeks.last()));
        QCOMPARE(rig.guest.stats().seeks, 0);
    }

    void aStreamThatCanSeekGetsNormalSeeksAndNoNewStream()
    {
        Rig rig(m_clock, quickConfig());
        rig.player.seekable = true; // direct play, or a transcode that is in the cache
        rig.player.transcoded = true;
        rig.player.pts = [] { return 0.0; };
        startTrack(rig, 60 * second);
        QTRY_COMPARE_WITH_TIMEOUT(rig.player.seeks.size(), 1, 2000);
        QVERIFY(rig.player.seeks.first() > 60.0 && rig.player.seeks.first() < 60.5);
        QVERIFY(rig.player.seeks.first() != std::floor(rig.player.seeks.first()));
        QCOMPARE(rig.guest.stats().reloads, 0);
    }
};

QTEST_MAIN(TestSyncGuest)
#include "tst_syncguest.moc"
