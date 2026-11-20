// SPDX-License-Identifier: GPL-3.0-or-later
// Calls the Rust crate araeplay-hello through cxx. This test proves the link between C++ and Rust.
#include "araeplay_hello/src/lib.cxx.h"

#include <QTest>

class TestRustHello : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void greeting()
    {
        QCOMPARE(araeplay::hello::greeting(QStringLiteral("araeplay")), QStringLiteral("Hello, araeplay"));
    }
};

QTEST_GUILESS_MAIN(TestRustHello)
#include "tst_rusthello.moc"
