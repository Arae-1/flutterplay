// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of WindowActivity with real windows on the offscreen platform.
#include "ui/glue/windowstate.h"

#include <QGuiApplication>
#include <QTest>
#include <QWindow>

using namespace Araeplay;

class TestWindowActivity : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void noWindowIsNotActive()
    {
        WindowActivity activity;
        QVERIFY(!activity.isActive());
    }

    void anyWindowOfTheApplicationCounts()
    {
        WindowActivity activity;
        QWindow main;
        QWindow mini;
        QWindow settings;
        for (QWindow *window : {&main, &mini, &settings}) {
            window->resize(120, 80);
            window->show();
            window->requestActivate();
            QVERIFY(QTest::qWaitForWindowActive(window));
            QVERIFY(activity.isActive());
        }
    }

    void hiddenAndMinimizedWindowsAreNotActive()
    {
        WindowActivity activity;
        QWindow window;
        window.resize(120, 80);
        window.show();
        window.requestActivate();
        QVERIFY(QTest::qWaitForWindowActive(&window));
        QVERIFY(activity.isActive());

        window.hide();
        QTRY_VERIFY(!activity.isActive());

        window.showMinimized();
        QTRY_VERIFY(!activity.isActive());
    }
};

QTEST_MAIN(TestWindowActivity)

#include "tst_windowactivity.moc"
