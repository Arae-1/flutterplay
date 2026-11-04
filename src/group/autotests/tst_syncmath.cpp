// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/syncmath.h"

#include <QTest>

using namespace Araeplay;

namespace
{
constexpr qint64 ms = 1'000'000;
constexpr qint64 second = 1'000'000'000;

StateMessage makeState(qint64 positionNs, qint64 hostTimeNs, double speed = 1.0)
{
    StateMessage state;
    state.positionNs = positionNs;
    state.hostTimeNs = hostTimeNs;
    state.playing = true;
    state.speed = speed;
    return state;
}
} // namespace

class TestSyncMath : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void targetMovesWithHostTime()
    {
        const StateMessage state = makeState(10 * second, 100 * second);
        QCOMPARE(targetPositionNs(state, 100 * second, 0), 10 * second);
        QCOMPARE(targetPositionNs(state, 103 * second, 0), 13 * second);
    }

    void targetBeforeStartIsNegative()
    {
        const StateMessage state = makeState(0, 100 * second);
        QCOMPARE(targetPositionNs(state, 99 * second, 0), -1 * second);
    }

    void targetUsesSpeed()
    {
        const StateMessage state = makeState(0, 0, 2.0);
        QCOMPARE(targetPositionNs(state, 3 * second, 0), 6 * second);
    }

    void targetAddsLatencyOffset()
    {
        const StateMessage state = makeState(0, 0);
        QCOMPARE(targetPositionNs(state, second, 120 * ms), second + 120 * ms);
        QCOMPARE(targetPositionNs(state, second, -30 * ms), second - 30 * ms);
    }

    void offsetOfReadingsAtTheSameTime()
    {
        const PositionReading reference{10 * second, 50 * second, 1.0};
        const PositionReading other{10 * second + 7 * ms, 50 * second, 1.0};
        QCOMPARE(offsetBetween(reference, other), 7 * ms);
    }

    void offsetMovesLaterReadingBack()
    {
        // The other reading is 2 ms later. At the time of the reference it showed 2 ms less.
        const PositionReading reference{10 * second, 50 * second, 1.0};
        const PositionReading other{10 * second + 2 * ms, 50 * second + 2 * ms, 1.0};
        QCOMPARE(offsetBetween(reference, other), 0);
    }

    void offsetMovesEarlierReadingForward()
    {
        const PositionReading reference{10 * second, 50 * second + 4 * ms, 1.0};
        const PositionReading other{10 * second, 50 * second, 1.0};
        QCOMPARE(offsetBetween(reference, other), 4 * ms);
    }

    void offsetUsesSpeedOfOtherReading()
    {
        const PositionReading reference{10 * second, 50 * second, 1.0};
        const PositionReading other{10 * second + 4 * ms, 50 * second + 2 * ms, 2.0};
        QCOMPARE(offsetBetween(reference, other), 0);
    }
};

QTEST_APPLESS_MAIN(TestSyncMath)
#include "tst_syncmath.moc"
