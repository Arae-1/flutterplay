// SPDX-License-Identifier: GPL-3.0-or-later
// The port of the QueueSchedule cases of src/ui/autotests/tst_uiqueue.cpp to the Rust object QueueSchedule (crate araeplay_desktop, module
// queue_schedule). The C++ class has no test of its own; its cases are in tst_uiqueue, which drives the whole window. The cases here use
// the object alone: the queue and the player come from the feed hooks of testing.rs (play_queue_feed_*), in the order that the core sends them.
//
// The cases that show the times in the window (the footer, the rows and their toggle) use the Rust window (RustUiApp in uifixture.h).
// The rules of the times are in araeplay_desktop_logic::queue_schedule, with its own tests.
//
// DIFFERENCES: the clock is set with setClockMs (milliseconds since the epoch); the C++ test passes a QDateTime. The texts are read
// after the Qt thread has run the updates (QTRY), because the object takes the updates through the event loop.
#include "uifixture.h"

#include "araeplay_desktop/src/queue_schedule.cxxqt.h"
#include "araeplay_desktop/src/testing.cxx.h"
#include "testing/metaobjectdump.h"

#include <KIconTheme>
#include <KLocalizedString>

#include <QApplication>
#include <QDate>
#include <QDateTime>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocale>
#include <QQuickItem>
#include <QQuickStyle>
#include <QTemporaryDir>
#include <QTest>
#include <QTime>

#include <clocale>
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

#if ARAEPLAY_UI_RUST
/// A song with an id and a length. The feed of the core needs only these two.
Song makeSong(int number, qint64 durationMs)
{
    Song song;
    song.id = QStringLiteral("s0-0-%1").arg(number);
    song.title = QStringLiteral("Song %1").arg(number);
    song.durationMs = durationMs;
    return song;
}

/// The songs of the window: "count" songs of the same length.
QList<Song> makeSongs(int count, qint64 durationMs)
{
    QList<Song> songs;
    for (int i = 0; i < count; ++i) {
        songs.append(makeSong(i, durationMs));
    }
    return songs;
}

/// The object of the schedule, which is a child of the playback object.
QObject *scheduleOf(RustUiApp &fixture)
{
    return child(fixture.playbackObject(), "schedule");
}
#endif
} // namespace

class TestQueueScheduleRs : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_config;

    QString windowConfig(const char *name) const
    {
        return m_config.filePath(QString::fromLatin1(name));
    }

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
#if ARAEPLAY_UI_RUST
        RustUiApp fixture(windowConfig("footer"));
        QVERIFY(fixture.load());
        QVERIFY(fixture.connectToServer());
        QVERIFY(fixture.activate());
        RustWindow::showQueue(fixture);
        QVERIFY(!RustWindow::itemNamed(fixture.window, QStringLiteral("queueFooter"))->isVisible());

        RustWindow::feedQueue({makeSong(0, 200'000)}, 0);
        QTRY_VERIFY(RustWindow::itemNamed(fixture.window, QStringLiteral("queueFooter"))->isVisible());
        QQuickItem *summary = RustWindow::itemNamed(fixture.window, QStringLiteral("queueSummary"));
        QVERIFY(summary);
        // The Rust window takes the view through its event loop. The first text waits. The C++ text is set at once.
        QTRY_COMPARE(summary->property("text").toString(), i18np("%1 song · %2 left", "%1 songs · %2 left", 1, QStringLiteral("0:03:20")));
        RustWindow::feedQueue(makeSongs(3, 200'000), 0);
        QTRY_COMPARE(summary->property("text").toString(), i18np("%1 song · %2 left", "%1 songs · %2 left", 3, QStringLiteral("0:10:00")));
        QVERIFY(RustWindow::saveWindowImage(fixture.window, QStringLiteral("queue-local")));
#else
        QSKIP("RustUiApp window checks run only in the Rust UI backend build.");
#endif
    }

    void theRowsShowTheLengthAndTheToggleShowsTheClockTimes()
    {
#if ARAEPLAY_UI_RUST
        const QString file = windowConfig("toggle");
        {
            RustUiApp fixture(file);
            QVERIFY(fixture.load());
            QVERIFY(fixture.connectToServer());
            QVERIFY(fixture.activate());
            fixture.window->resize(1000, 700);
            // A negative clock is the clock of the system.
            static_cast<Rust::QueueSchedule *>(scheduleOf(fixture))->setClockMs(-1);
            RustWindow::feedQueue({makeSong(0, 200'000), makeSong(1, 185'000), makeSong(2, 60'000)}, 0);
            RustWindow::showQueue(fixture);

            QTRY_COMPARE(RustWindow::itemsNamed(fixture.window, QStringLiteral("queueTime")).size(), 3);
            auto times = [&fixture]() {
                QStringList texts;
                for (QQuickItem *item : RustWindow::itemsNamed(fixture.window, QStringLiteral("queueTime"))) {
                    texts.append(item->property("text").toString());
                }
                return texts;
            };
            QStringList expected{QStringLiteral("3:20"), QStringLiteral("3:05"), QStringLiteral("1:00")};
            auto sorted = [](QStringList list) {
                list.sort();
                return list;
            };
            QCOMPARE(sorted(times()), sorted(expected));

            QQuickItem *toggle = RustWindow::itemNamed(fixture.window, QStringLiteral("queueClockToggle"));
            QVERIFY(toggle);
            QVERIFY(!prop<bool>(fixture.settingsObject(), "queueClockTimes"));
            RustWindow::clickItem(fixture.window, toggle);
            QTRY_VERIFY(prop<bool>(fixture.settingsObject(), "queueClockTimes"));
            // The first row says "now". The others show a clock time (a minute can pass between the lines of this test).
            QTRY_VERIFY(times().contains(i18nc("@info the song plays now", "now")));
            QVERIFY(!times().contains(QStringLiteral("3:05")));
            const QString second = QLocale().toString(QDateTime::currentDateTime().addMSecs(200'000).time(), QLocale::ShortFormat);
            const QString secondLater = QLocale().toString(QDateTime::currentDateTime().addMSecs(200'000 + 60'000).time(), QLocale::ShortFormat);
            QVERIFY2(times().contains(second) || times().contains(secondLater), qPrintable(times().join(QLatin1Char('|'))));
            QVERIFY(RustWindow::saveWindowImage(fixture.window, QStringLiteral("queue-clock-times")));
        }
        // The choice is saved.
        RustUiApp again(file);
        QVERIFY(again.load());
        QVERIFY(prop<bool>(again.settingsObject(), "queueClockTimes"));
#else
        QSKIP("RustUiApp window checks run only in the Rust UI backend build.");
#endif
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

int main(int argc, char *argv[])
{
    KIconTheme::initTheme();
    QApplication app(argc, argv);
    std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
    QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    QTEST_SET_MAIN_SOURCE_PATH
    TestQueueScheduleRs test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_queueschedule_rs.moc"
