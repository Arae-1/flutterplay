// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_windowactivity.cpp to the Rust object WindowActivity (crate flutterplay_desktop, module notifier).
#include "flutterplay_desktop/src/notifier.cxxqt.h"

#include <QGuiApplication>
#include <QTest>
#include <QWindow>

using namespace Flutterplay;

class TestWindowActivityRs : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void noWindowIsNotActive()
    {
        Rust::WindowActivity activity;
        QVERIFY(!activity.isActive());
    }

    void anyWindowOfTheApplicationCounts()
    {
        Rust::WindowActivity activity;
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
        Rust::WindowActivity activity;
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

QTEST_MAIN(TestWindowActivityRs)

#include "tst_windowactivity.moc"
