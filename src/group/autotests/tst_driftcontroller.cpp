// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/driftcontroller.h"

#include <QTest>

using namespace Araeplay;
using Kind = DriftController::Action::Kind;

namespace
{
constexpr qint64 ms = 1'000'000;
constexpr qint64 second = 1'000'000'000;
} // namespace

class TestDriftController : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void doesNothingInsideTolerance()
    {
        DriftController controller;
        QVERIFY(!controller.update(0, 4 * ms));
        QVERIFY(!controller.update(second, -4 * ms));
    }

    void slowsDownMemberThatIsAhead()
    {
        DriftController controller;
        const auto action = controller.update(0, 20 * ms);
        QVERIFY(action);
        QCOMPARE(action->kind, Kind::SetSpeed);
        QVERIFY(qFuzzyCompare(action->speedFactor, 0.99));
    }

    void speedsUpMemberThatIsBehind()
    {
        DriftController controller;
        const auto action = controller.update(0, -20 * ms);
        QVERIFY(action);
        QCOMPARE(action->kind, Kind::SetSpeed);
        QVERIFY(qFuzzyCompare(action->speedFactor, 1.01));
    }

    void limitsSpeedChange()
    {
        DriftController controller;
        const auto action = controller.update(0, 100 * ms);
        QVERIFY(action);
        QVERIFY(qFuzzyCompare(action->speedFactor, 0.98));
        const auto other = DriftController().update(0, -149 * ms);
        QVERIFY(other);
        QVERIFY(qFuzzyCompare(other->speedFactor, 1.02));
    }

    void evaluatesOnlyAtTheInterval()
    {
        DriftController controller;
        QVERIFY(controller.update(0, 20 * ms));
        QVERIFY(!controller.update(400 * ms, 40 * ms));
        const auto action = controller.update(500 * ms, 40 * ms);
        QVERIFY(action);
        QVERIFY(qFuzzyCompare(action->speedFactor, 0.98));
    }

    void doesNotRepeatSameSpeed()
    {
        DriftController controller;
        QVERIFY(controller.update(0, 20 * ms));
        QVERIFY(!controller.update(second, 20 * ms));
    }

    void returnsToNormalSpeed()
    {
        DriftController controller;
        QVERIFY(controller.update(0, 20 * ms));
        const auto action = controller.update(second, 1 * ms);
        QVERIFY(action);
        QCOMPARE(action->kind, Kind::SetSpeed);
        QCOMPARE(action->speedFactor, 1.0);
        QCOMPARE(controller.speedFactor(), 1.0);
    }

    void seeksOnLargeError()
    {
        DriftController controller;
        const auto action = controller.update(0, 151 * ms);
        QVERIFY(action);
        QCOMPARE(action->kind, Kind::Seek);
        QCOMPARE(action->speedFactor, 1.0);
    }

    void seeksWhenBehind()
    {
        DriftController controller;
        const auto action = controller.update(0, -500 * ms);
        QVERIFY(action);
        QCOMPARE(action->kind, Kind::Seek);
    }

    void waitsAfterSeek()
    {
        DriftController controller;
        QVERIFY(controller.update(0, 300 * ms));
        QVERIFY(!controller.update(900 * ms, 300 * ms));
        const auto action = controller.update(second, 300 * ms);
        QVERIFY(action);
        QCOMPARE(action->kind, Kind::Seek);
    }

    void seekResetsSpeed()
    {
        DriftController controller;
        QVERIFY(controller.update(0, 20 * ms));
        QCOMPARE(controller.update(second, 300 * ms)->kind, Kind::Seek);
        QCOMPARE(controller.speedFactor(), 1.0);
        // The speed is already normal, so a small error after the seek needs no new action.
        QVERIFY(!controller.update(2 * second, 1 * ms));
    }

    void resetForgetsState()
    {
        DriftController controller;
        QVERIFY(controller.update(0, 300 * ms));
        controller.reset();
        QVERIFY(controller.update(100 * ms, 300 * ms));
    }
};

QTEST_APPLESS_MAIN(TestDriftController)
#include "tst_driftcontroller.moc"
