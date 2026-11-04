// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/song.h"

#include <QTest>

using namespace Araeplay;

class TestSong : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void formatDuration_data()
    {
        QTest::addColumn<qint64>("ms");
        QTest::addColumn<QString>("text");

        QTest::newRow("zero") << qint64(0) << "0:00";
        QTest::newRow("negative") << qint64(-5) << "0:00";
        QTest::newRow("seconds") << qint64(7'400) << "0:07";
        QTest::newRow("minutes") << qint64(185'000) << "3:05";
        QTest::newRow("hours") << qint64(3'725'000) << "1:02:05";
    }

    void formatDuration()
    {
        QFETCH(qint64, ms);
        QFETCH(QString, text);
        QCOMPARE(Araeplay::formatDuration(ms), text);
    }
};

QTEST_APPLESS_MAIN(TestSong)
#include "tst_song.moc"
