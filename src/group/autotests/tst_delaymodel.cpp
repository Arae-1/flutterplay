// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/delaymodel.h"

#include <QTest>

using namespace Araeplay;

namespace
{
constexpr qint64 ms = 1'000'000;
}

class TestDelayModel : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void fixedDelayWithoutJitter()
    {
        DelayModel model({20 * ms, 0, 1});
        QCOMPARE(model.arrivalTimeNs(0), 20 * ms);
        QCOMPARE(model.arrivalTimeNs(100 * ms), 120 * ms);
    }

    void jitterStaysInRange()
    {
        DelayModel model({20 * ms, 5 * ms, 7});
        qint64 minimum = 100 * ms;
        qint64 maximum = 0;
        for (int i = 0; i < 1000; ++i) {
            const qint64 sendTime = qint64(i) * 100 * ms;
            const qint64 delay = model.arrivalTimeNs(sendTime) - sendTime;
            minimum = qMin(minimum, delay);
            maximum = qMax(maximum, delay);
        }
        QVERIFY(minimum >= 20 * ms);
        QVERIFY(maximum <= 25 * ms);
        // The values use most of the range.
        QVERIFY(minimum < 21 * ms);
        QVERIFY(maximum > 24 * ms);
    }

    void messagesNeverOvertake()
    {
        DelayModel model({0, 50 * ms, 3});
        qint64 last = 0;
        for (int i = 0; i < 1000; ++i) {
            const qint64 arrival = model.arrivalTimeNs(qint64(i) * ms);
            QVERIFY(arrival >= last);
            last = arrival;
        }
    }

    void sameSeedGivesSameDelays()
    {
        DelayModel first({10 * ms, 10 * ms, 42});
        DelayModel second({10 * ms, 10 * ms, 42});
        DelayModel other({10 * ms, 10 * ms, 43});
        bool differs = false;
        for (int i = 0; i < 20; ++i) {
            const qint64 sendTime = qint64(i) * 100 * ms;
            const qint64 a = first.arrivalTimeNs(sendTime);
            QCOMPARE(second.arrivalTimeNs(sendTime), a);
            differs = differs || other.arrivalTimeNs(sendTime) != a;
        }
        QVERIFY(differs);
    }
};

QTEST_APPLESS_MAIN(TestDelayModel)
#include "tst_delaymodel.moc"
