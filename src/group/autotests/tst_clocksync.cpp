// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/clocksync.h"

#include <QTest>

#include <algorithm>
#include <cmath>
#include <random>
#include <vector>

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
    for (int i = 0; i < 16; ++i) {
        estimator.addSample(makeSample(offset, 5 * ms, 5 * ms));
    }
}

struct ErrorStats {
    double meanMs = 0;
    double p95Ms = 0;
    double maxMs = 0;
};

/// Run the estimator over a link with the delay 80 ms plus a random jitter in each direction.
/// A burst of 16 pings (50 ms apart) is followed by one ping every 2 s. The result is the error of the estimate
/// when the burst is over and when @p pings pings are done. The seeds are fixed, so the result is the same each time.
void simulateLink(qint64 trueOffset, bool normalJitter, int seeds, ErrorStats &afterBurst, ErrorStats &afterWindow)
{
    std::vector<double> burstErrors;
    std::vector<double> windowErrors;
    for (int seed = 0; seed < seeds; ++seed) {
        std::mt19937_64 random(seed);
        std::uniform_real_distribution<double> uniform(-20, 20);
        std::normal_distribution<double> normal(0, 20);
        const auto delay = [&]() {
            const double jitter = normalJitter ? std::clamp(normal(random), -40.0, 40.0) : uniform(random);
            return qint64((80 + jitter) * ms);
        };
        std::vector<ClockSample> samples;
        for (int i = 0; i < 16 + 30; ++i) {
            ClockSample sample;
            sample.t1 = 1'000 * ms + (i < 16 ? i * 50 * ms : 750 * ms + (i - 15) * 2'000 * ms);
            sample.t2 = sample.t1 + delay() + trueOffset;
            sample.t3 = sample.t2;
            sample.t4 = sample.t3 - trueOffset + delay();
            samples.push_back(sample);
        }
        std::sort(samples.begin(), samples.end(), [](const auto &a, const auto &b) { return a.t4 < b.t4; });
        ClockSyncEstimator estimator;
        for (size_t i = 0; i < samples.size(); ++i) {
            estimator.addSample(samples[i]);
            if (i == 15) {
                burstErrors.push_back(std::abs(double(estimator.offsetNs() - trueOffset)) / ms);
            }
        }
        windowErrors.push_back(std::abs(double(estimator.offsetNs() - trueOffset)) / ms);
    }
    const auto stats = [](std::vector<double> &errors) {
        std::sort(errors.begin(), errors.end());
        double sum = 0;
        for (double error : errors) {
            sum += error;
        }
        return ErrorStats{sum / double(errors.size()), errors[errors.size() * 95 / 100], errors.back()};
    };
    afterBurst = stats(burstErrors);
    afterWindow = stats(windowErrors);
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

    void settlesWhenEnoughSamplesArrived()
    {
        ClockSyncEstimator estimator;
        for (int i = 0; i < 15; ++i) {
            estimator.addSample(makeSample(100 * ms, 5 * ms, 5 * ms));
            QVERIFY(!estimator.isSettled());
        }
        estimator.addSample(makeSample(100 * ms, 5 * ms, 5 * ms));
        QVERIFY(estimator.isSettled());
    }

    void dropsSamplesWithHighestDelay()
    {
        ClockSyncEstimator estimator;
        // The sample with the delay 100 ms has a wrong offset. The others have the true offset.
        estimator.addSample(makeSample(100 * ms, 5 * ms, 5 * ms));
        estimator.addSample(makeSample(100 * ms, 90 * ms, 10 * ms));
        estimator.addSample(makeSample(100 * ms, 5 * ms, 5 * ms));
        estimator.addSample(makeSample(100 * ms, 5 * ms, 5 * ms));
        QCOMPARE(estimator.offsetNs(), 100 * ms);
        QCOMPARE(estimator.bestDelayNs(), 10 * ms);
    }

    void averagesTheOffsetsOfTheSamples()
    {
        ClockSyncEstimator estimator;
        // The errors of the two samples are +4 ms and -4 ms. The mean has no error.
        estimator.addSample(makeSample(100 * ms, 14 * ms, 6 * ms));
        estimator.addSample(makeSample(100 * ms, 6 * ms, 14 * ms));
        QCOMPARE(estimator.offsetNs(), 100 * ms);
    }

    void movesInSmallStepsAfterSettling()
    {
        ClockSyncEstimator estimator;
        settle(estimator, 100 * ms);
        QCOMPARE(estimator.offsetNs(), 100 * ms);

        // One sample, 3 ms away, changes the mean by less than 0.3 ms.
        estimator.addSample(makeSample(103 * ms, 5 * ms, 5 * ms));
        QVERIFY(estimator.offsetNs() > 100 * ms);
        QVERIFY(estimator.offsetNs() < 100 * ms + 300'000);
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
        for (int i = 0; i < 14; ++i) {
            estimator.addSample(makeSample(0, 3 * ms, 3 * ms));
        }
        QVERIFY(estimator.isSettled());
        QCOMPARE(estimator.offsetNs(), 0);
    }

    void errorOnJitteryLinkStaysSmall_data()
    {
        QTest::addColumn<qint64>("trueOffset");
        QTest::addColumn<bool>("normalJitter");
        QTest::newRow("uniform, offset 0") << 0LL << false;
        QTest::newRow("uniform, offset 5 s") << 5'000 * ms << false;
        QTest::newRow("normal, offset 0") << 0LL << true;
        QTest::newRow("normal, offset 5 s") << 5'000 * ms << true;
    }

    void errorOnJitteryLinkStaysSmall()
    {
        QFETCH(qint64, trueOffset);
        QFETCH(bool, normalJitter);
        ErrorStats burst;
        ErrorStats window;
        simulateLink(trueOffset, normalJitter, 500, burst, window);
        qInfo("after the burst: mean %.2f ms, p95 %.2f ms, max %.2f ms", burst.meanMs, burst.p95Ms, burst.maxMs);
        qInfo("after the window: mean %.2f ms, p95 %.2f ms, max %.2f ms", window.meanMs, window.p95Ms, window.maxMs);
        // The budget of the whole sync is 20 ms.
        QVERIFY(burst.p95Ms < 9);
        QVERIFY(burst.maxMs < 18);
        QVERIFY(window.p95Ms < 7);
        QVERIFY(window.maxMs < 13);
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
