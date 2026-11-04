// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/scrobble/scrobblerule.h"

#include <QTest>

class TestScrobbleRule : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void isScrobbleDue_data()
    {
        QTest::addColumn<qint64>("played");
        QTest::addColumn<qint64>("duration");
        QTest::addColumn<bool>("due");

        QTest::newRow("short song") << qint64(30'000) << qint64(30'000) << false;
        QTest::newRow("before half") << qint64(59'000) << qint64(120'000) << false;
        QTest::newRow("at half") << qint64(60'000) << qint64(120'000) << true;
        QTest::newRow("long song before 4 minutes") << qint64(239'000) << qint64(600'000) << false;
        QTest::newRow("long song at 4 minutes") << qint64(240'000) << qint64(600'000) << true;
    }

    void isScrobbleDue()
    {
        QFETCH(qint64, played);
        QFETCH(qint64, duration);
        QFETCH(bool, due);
        QCOMPARE(Araeplay::isScrobbleDue(played, duration), due);
    }
};

QTEST_APPLESS_MAIN(TestScrobbleRule)
#include "tst_scrobblerule.moc"
