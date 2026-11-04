// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/offline/cachepolicy.h"

#include <QTest>

class TestCachePolicy : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void bytesToFree_data()
    {
        QTest::addColumn<qint64>("used");
        QTest::addColumn<qint64>("incoming");
        QTest::addColumn<qint64>("expected");

        QTest::newRow("fits") << qint64(100) << qint64(50) << qint64(0);
        QTest::newRow("exact") << qint64(150) << qint64(50) << qint64(0);
        QTest::newRow("over") << qint64(180) << qint64(50) << qint64(30);
    }

    void bytesToFree()
    {
        QFETCH(qint64, used);
        QFETCH(qint64, incoming);
        QFETCH(qint64, expected);

        const Araeplay::CachePolicy policy{200};
        QCOMPARE(policy.bytesToFree(used, incoming), expected);
    }
};

QTEST_APPLESS_MAIN(TestCachePolicy)
#include "tst_cachepolicy.moc"
