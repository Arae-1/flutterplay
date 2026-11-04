// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/clocksync.h"

#include <QTest>

using namespace Araeplay;

namespace
{
constexpr qint64 ms = 1'000'000;

/// A sample for a host clock that is @p offset ahead of the member clock.
/// @p toHost and @p toMember are the delays of the two directions.
ClockSample makeSample(qint64 offset, qint64 toHost, qint64 toMember, qint64 t1 = 1'000 * ms)
{
    ClockSample sample;
    sample.t1 = t1;
    sample.t2 = t1 + toHost + offset;
    sample.t3 = sample.t2;
    sample.t4 = sample.t3 - offset + toMember;
    return sample;
}

/// Fill the estimator until it is settled, with samples of one offset and the delay 10 ms.
void settle(ClockSyncEstimator &estimator, qint64 offset)
{
    for (int i = 0; i < 8; ++i) {
        estimator.addSample(makeSample(offset, 5 * ms, 5 * ms));
    }
}
} // namespace

class TestClockSync : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void sampleMath()
    {
        const ClockSample sample = makeSample(1000 * ms, 10 * ms, 10 * ms);
        QCOMPARE(sample.offsetNs(), 1000 * ms);
        QCOMPARE(sample.delayNs(), 20 * ms);
    }

    void sampleMathIgnoresHostProcessingTime()
    {
        ClockSample sample = makeSample(500 * ms, 10 * ms, 10 * ms);
        sample.t3 += 3 * ms; // the host waited 3 ms before it answered
        sample.t4 += 3 * ms;
        QCOMPARE(sample.offsetNs(), 500 * ms);
        QCOMPARE(sample.delayNs(), 20 * ms);
    }

    void asymmetricDelayCausesHalfTheDifferenceAsError()
    {
        const ClockSample sample = makeSample(0, 30 * ms, 10 * ms);
        QCOMPARE(sample.offsetNs(), 10 * ms);
    }

    void hasNoEstimateAtFirst()
    {
        ClockSyncEstimator estimator;
        QVERIFY(!estimator.hasEstimate());
        QVERIFY(!estimator.isSettled());
    }

    void firstSampleGivesEstimate()
    {
        ClockSyncEstimator estimator;
        estimator.addSample(makeSample(-37'000 * ms, 5 * ms, 5 * ms));
        QVERIFY(estimator.hasEstimate());
        QCOMPARE(estimator.offsetNs(), -37'000 * ms);
        QCOMPARE(estimator.bestDelayNs(), 10 * ms);
    }

    void settlesWhenWindowIsFull()
    {
        ClockSyncEstimator estimator;
        for (int i = 0; i < 7; ++i) {
            estimator.addSample(makeSample(100 * ms, 5 * ms, 5 * ms));
            QVERIFY(!estimator.isSettled());
        }
        estimator.addSample(makeSample(100 * ms, 5 * ms, 5 * ms));
        QVERIFY(estimator.isSettled());
    }

    void usesSampleWithLowestDelay()
    {
        ClockSyncEstimator estimator;
        // The sample with the delay 4 ms has the true offset. The others have an asymmetric delay.
        estimator.addSample(makeSample(100 * ms, 20 * ms, 4 * ms));
        estimator.addSample(makeSample(100 * ms, 2 * ms, 2 * ms));
        estimator.addSample(makeSample(100 * ms, 4 * ms, 30 * ms));
        QCOMPARE(estimator.offsetNs(), 100 * ms);
        QCOMPARE(estimator.bestDelayNs(), 4 * ms);
    }

    void smoothsAfterSettling()
    {
        ClockSyncEstimator estimator;
        settle(estimator, 100 * ms);
        QCOMPARE(estimator.offsetNs(), 100 * ms);

        // A better sample, 3 ms away. The estimate moves 10 % of the way.
        estimator.addSample(makeSample(103 * ms, 1 * ms, 1 * ms));
        QCOMPARE(estimator.offsetNs(), 100 * ms + 300'000);
    }

    void holdsBackJumpUntilThreeSamplesAgree()
    {
        ClockSyncEstimator estimator;
        settle(estimator, 100 * ms);

        estimator.addSample(makeSample(200 * ms, 5 * ms, 5 * ms));
        estimator.addSample(makeSample(200 * ms, 5 * ms, 5 * ms));
        QCOMPARE(estimator.offsetNs(), 100 * ms);
        QVERIFY(estimator.isSettled());

        estimator.addSample(makeSample(200 * ms, 5 * ms, 5 * ms));
        QCOMPARE(estimator.offsetNs(), 200 * ms);
        QVERIFY(!estimator.isSettled());
    }

    void ignoresJumpWhenSamplesDisagree()
    {
        ClockSyncEstimator estimator;
        settle(estimator, 100 * ms);
        for (int i = 0; i < 12; ++i) {
            // Deviant values that are 10 ms apart from each other.
            estimator.addSample(makeSample(200 * ms + (i % 2) * 10 * ms, 5 * ms, 5 * ms));
        }
        QCOMPARE(estimator.offsetNs(), 100 * ms);
    }

    void normalSampleClearsHeldSamples()
    {
        ClockSyncEstimator estimator;
        settle(estimator, 100 * ms);
        estimator.addSample(makeSample(200 * ms, 5 * ms, 5 * ms));
        estimator.addSample(makeSample(200 * ms, 5 * ms, 5 * ms));
        estimator.addSample(makeSample(100 * ms, 5 * ms, 5 * ms)); // back to normal
        estimator.addSample(makeSample(200 * ms, 5 * ms, 5 * ms));
        estimator.addSample(makeSample(200 * ms, 5 * ms, 5 * ms));
        QCOMPARE(estimator.offsetNs(), 100 * ms);
    }

    void sampleWithLargeDelayIsNotHeldBack()
    {
        ClockSyncEstimator estimator;
        settle(estimator, 100 * ms);
        // The delay is 200 ms. The offset is far off, but the sample cannot win against the others.
        estimator.addSample(makeSample(100 * ms, 190 * ms, 10 * ms));
        QCOMPARE(estimator.offsetNs(), 100 * ms);
        QVERIFY(estimator.isSettled());
    }

    void everySampleCountsBeforeSettling()
    {
        ClockSyncEstimator estimator;
        // Big jitter at the start: offsets differ by more than the jump limit.
        estimator.addSample(makeSample(0, 40 * ms, 2 * ms));
        estimator.addSample(makeSample(0, 2 * ms, 40 * ms));
        for (int i = 0; i < 6; ++i) {
            estimator.addSample(makeSample(0, 3 * ms, 3 * ms));
        }
        QVERIFY(estimator.isSettled());
        QCOMPARE(estimator.offsetNs(), 0);
    }

    void ignoresNegativeDelay()
    {
        ClockSyncEstimator estimator;
        ClockSample bad = makeSample(0, 5 * ms, 5 * ms);
        bad.t4 = bad.t1 - 1;
        estimator.addSample(bad);
        QVERIFY(!estimator.hasEstimate());
    }

    void convertsTimes()
    {
        ClockSyncEstimator estimator;
        estimator.addSample(makeSample(1000 * ms, 5 * ms, 5 * ms));
        QCOMPARE(estimator.hostToLocal(5000 * ms), 4000 * ms);
        QCOMPARE(estimator.localToHost(4000 * ms), 5000 * ms);
    }
};

QTEST_APPLESS_MAIN(TestClockSync)
#include "tst_clocksync.moc"
