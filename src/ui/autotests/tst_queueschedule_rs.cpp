// SPDX-License-Identifier: GPL-3.0-or-later
// The port of the QueueSchedule cases of src/ui/autotests/tst_uiqueue.cpp to the Rust object QueueSchedule (crate araeplay_desktop, module
// queue_schedule). The C++ class has no test of its own; its cases are in tst_uiqueue, which drives the whole window. The cases here use
// the object alone: the queue and the player come from the feed hooks of testing.rs (play_queue_feed_*), in the order that the core sends them.
//
// The cases that show the times in the window (the footer, the rows and their toggle) need the QML window in rust mode. They are QSKIP
// until S29. The rules of the times are in araeplay_desktop_logic::queue_schedule, with its own tests.
//
// DIFFERENCES: the clock is set with setClockMs (milliseconds since the epoch); the C++ test passes a QDateTime. The texts are read
// after the Qt thread has run the updates (QTRY), because the object takes the updates through the event loop.
#include "araeplay_desktop/src/queue_schedule.cxxqt.h"
#include "araeplay_desktop/src/testing.cxx.h"
#include "testing/metaobjectdump.h"

#include <KLocalizedString>

#include <QDate>
#include <QDateTime>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocale>
#include <QTest>
#include <QTime>

#include <string>

using namespace Araeplay;
using namespace Araeplay::Testing;

namespace
{
/// The clock time of a start, as the object shows it: the short locale format of the time after `offsetMs`.
QString clockText(const QDateTime &start, qint64 offsetMs)
{
    return QLocale().toString(start.addMSecs(offsetMs).time(), QLocale::ShortFormat);
}
} // namespace

class TestQueueScheduleRs : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
    }

    void theScheduleCountsTheRestFromThePosition()
    {
        Rust::QueueSchedule schedule;
        const QDateTime start(QDate(2026, 11, 7), QTime(21, 0, 0));
        schedule.setClockMs(start.toMSecsSinceEpoch());
        // The songs of 200 s, 180 s and 60 s. The first song is current.
        play_queue_feed_reset(::rust::Str("a:200000,b:180000,c:60000"));
        play_queue_feed_player(0, false, 0);
        play_queue_feed_order(::rust::Str("1,2"));
        QTRY_COMPARE(schedule.totalMsValue(), 440'000);
        QCOMPARE(schedule.remainingMsValue(), 440'000);
        QVERIFY(schedule.lengthsCompleteValue());
        QCOMPARE(schedule.totalTextValue(), QStringLiteral("0:07:20"));
        QCOMPARE(schedule.startText(0), i18nc("@info the song plays now", "now"));
        QCOMPARE(schedule.startText(1), clockText(start, 200'000));
        QCOMPARE(schedule.startText(2), clockText(start, 380'000));
        QCOMPARE(schedule.lengthText(1), QStringLiteral("3:00"));

        // The songs before the current song do not play again.
        play_queue_feed_player(1, false, 0);
        play_queue_feed_order(::rust::Str("2"));
        QTRY_COMPARE(schedule.remainingMsValue(), 240'000);
        QCOMPARE(schedule.totalMsValue(), 440'000);
        QVERIFY(schedule.startText(0).isEmpty());
        QCOMPARE(schedule.startText(2), clockText(start, 180'000));
        QCOMPARE(schedule.startText(7), QString());
    }

    void theScheduleFollowsThePlayOrderOfTheShuffle()
    {
        Rust::QueueSchedule schedule;
        play_queue_feed_reset(::rust::Str("a:10000,b:20000,c:40000,d:80000"));
        play_queue_feed_player(0, true, 0);
        // The shuffle plays row 3, then row 1, then row 2 after the current row 0 (the order that the core sends).
        play_queue_feed_order(::rust::Str("3,1,2"));
        const QList<int> rowsInOrder{3, 1, 2};
        const QList<qint64> durations{10'000, 20'000, 40'000, 80'000};
        QTRY_COMPARE(schedule.startOffsetMs(3), qint64(10'000));
        qint64 offset = 10'000;
        for (const int row : rowsInOrder) {
            QCOMPARE(schedule.startOffsetMs(row), offset);
            offset += durations.at(row);
        }
        QCOMPARE(schedule.remainingMsValue(), 150'000);
    }

    void aSongWithoutLengthMakesTheSumsLowerLimits()
    {
        Rust::QueueSchedule schedule;
        play_queue_feed_reset(::rust::Str("a:60000,b:0"));
        play_queue_feed_player(0, false, 0);
        QTRY_VERIFY(!schedule.lengthsCompleteValue());
        QCOMPARE(schedule.totalTextValue(), QStringLiteral("0:01:00+"));
        QCOMPARE(schedule.remainingTextValue(), QStringLiteral("0:01:00+"));
        QVERIFY(schedule.lengthText(1).isEmpty());
    }

    void theFooterShowsTheCountAndTheTimeThatIsLeft()
    {
        QSKIP("needs S29: the footer of the queue is a QML item of the window in rust mode");
    }

    void theRowsShowTheLengthAndTheToggleShowsTheClockTimes()
    {
        QSKIP("needs S29: the rows and the toggle of the clock times are QML items of the window in rust mode");
    }

    void theContractOfQueueScheduleStaysTheSame()
    {
        QFile file(QStringLiteral(ARAEPLAY_CONTRACT_DIR "/QueueSchedule.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "QueueSchedule.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        const QByteArray actualText = QJsonDocument(Testing::dumpContract(Rust::QueueSchedule::staticMetaObject)).toJson();
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }
};

QTEST_GUILESS_MAIN(TestQueueScheduleRs)
#include "tst_queueschedule_rs.moc"
