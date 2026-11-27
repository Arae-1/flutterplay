// SPDX-License-Identifier: GPL-3.0-or-later
#include "integration/actionids.h"

#include <QTest>

class TestActionIds : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void idsAreUnique()
    {
        const QStringList ids = Flutterplay::globalActionIds();
        QVERIFY(!ids.isEmpty());
        QCOMPARE(QSet<QString>(ids.begin(), ids.end()).size(), ids.size());
    }
};

QTEST_APPLESS_MAIN(TestActionIds)
#include "tst_actionids.moc"
