// SPDX-License-Identifier: GPL-3.0-or-later
// Calls the Rust crate flutterplay-hello through cxx. This test proves the link between C++ and Rust.
#include "flutterplay_hello/src/lib.cxx.h"

#include <QTest>

class TestRustHello : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void greeting()
    {
        QCOMPARE(flutterplay::hello::greeting(QStringLiteral("flutterplay")), QStringLiteral("Hello, flutterplay"));
    }
};

QTEST_GUILESS_MAIN(TestRustHello)
#include "tst_rusthello.moc"
