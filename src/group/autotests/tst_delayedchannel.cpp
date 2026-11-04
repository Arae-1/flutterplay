// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/clock.h"
#include "group/delayedchannel.h"

#include <QSignalSpy>
#include <QTest>

using namespace Araeplay;

namespace
{
constexpr qint64 ms = 1'000'000;
}

class TestDelayedChannel : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void deliversAfterTheDelay()
    {
        SystemClock clock;
        DelayedChannel channel(clock, {30 * ms, 0, 1});
        const qint64 sent = clock.nowNs();
        qint64 received = 0;
        channel.post([&] { received = clock.nowNs(); });
        QCOMPARE(received, 0);
        QTRY_VERIFY_WITH_TIMEOUT(received != 0, 2000);
        const qint64 delay = received - sent;
        QVERIFY2(delay >= 29 * ms && delay < 45 * ms, qPrintable(QString::number(delay)));
    }

    void keepsTheOrderWithJitter()
    {
        SystemClock clock;
        DelayedChannel channel(clock, {1 * ms, 30 * ms, 5});
        QList<int> received;
        for (int i = 0; i < 30; ++i) {
            channel.post([&received, i] { received.append(i); });
        }
        QTRY_COMPARE_WITH_TIMEOUT(received.size(), 30, 5000);
        for (int i = 0; i < 30; ++i) {
            QCOMPARE(received.at(i), i);
        }
    }

    void deliveryMayPostAgain()
    {
        SystemClock clock;
        DelayedChannel channel(clock, {5 * ms, 0, 1});
        QStringList log;
        channel.post([&] {
            log.append(QStringLiteral("first"));
            channel.post([&] { log.append(QStringLiteral("second")); });
        });
        QTRY_COMPARE_WITH_TIMEOUT(log.size(), 2, 2000);
        QCOMPARE(log, (QStringList{QStringLiteral("first"), QStringLiteral("second")}));
    }
};

QTEST_GUILESS_MAIN(TestDelayedChannel)
#include "tst_delayedchannel.moc"
