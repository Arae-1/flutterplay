// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/clock.h"

#include <QTest>

using namespace Araeplay;

class TestClock : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void systemClockNeverGoesBack()
    {
        SystemClock clock;
        qint64 last = clock.nowNs();
        for (int i = 0; i < 1000; ++i) {
            const qint64 now = clock.nowNs();
            QVERIFY(now >= last);
            last = now;
        }
    }

    void skewedClockAddsOffset()
    {
        ManualClock base;
        SkewedClock clock(base, 5'000'000'000, 0);
        base.setNowNs(1'000'000'000);
        QCOMPARE(clock.nowNs(), 6'000'000'000);
    }

    void skewedClockRunsFastOrSlow()
    {
        ManualClock base;
        SkewedClock fast(base, 0, 100);
        SkewedClock slow(base, 0, -100);
        base.setNowNs(10'000'000'000);
        QCOMPARE(fast.nowNs(), 10'001'000'000);
        QCOMPARE(slow.nowNs(), 9'999'000'000);
    }

    void manualClockAdvances()
    {
        ManualClock clock;
        clock.setNowNs(10);
        clock.advanceNs(5);
        QCOMPARE(clock.nowNs(), 15);
    }
};

QTEST_APPLESS_MAIN(TestClock)
#include "tst_clock.moc"
