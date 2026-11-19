// SPDX-License-Identifier: GPL-3.0-or-later
// A measurement, not a test: the CPU time of the process while a synthetic stereo signal plays through the null output, without the
// measurement filter, with the filter and no requests, and with the filter and 30 requests a second (what the visualiser does).
// The test skips unless ARAEPLAY_COST is set, because it needs 40 seconds. Run: ARAEPLAY_COST=1 ./bin/tst_visualisercost
#include "core/player/autotests/wavsupport.h"
#include "core/player/barlevels.h"
#include "core/player/mpvplayer.h"

#include <QElapsedTimer>
#include <QFile>
#include <QTemporaryDir>
#include <QTest>
#include <QTimer>

#include <unistd.h>

#include <clocale>

using namespace Araeplay;

class TestVisualiserCost : public QObject
{
    Q_OBJECT

private:
    /// The CPU time of the process in seconds (user and system, all threads).
    static double processCpu()
    {
        QFile stat(QStringLiteral("/proc/self/stat"));
        if (!stat.open(QIODevice::ReadOnly)) {
            return 0.0;
        }
        const QByteArray line = stat.readAll();
        const QList<QByteArray> fields = line.mid(line.lastIndexOf(')') + 2).split(' ');
        // After ")" the first field is the state (field 3). The user time is field 14 and the system time is field 15.
        return (fields.value(11).toDouble() + fields.value(12).toDouble()) / static_cast<double>(sysconf(_SC_CLK_TCK));
    }

    /// The share of one CPU core that the process used while the file played for @p seconds.
    double measure(const QString &file, bool filter, bool requests, double seconds)
    {
        MpvPlayer player;
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        QString error;
        if (!player.initialize(options, &error)) {
            qFatal("%s", qPrintable(error));
        }
        BarLevels bars;
        player.setAnalysisEnabled(filter);
        connect(&player, &MpvPlayer::analysisReady, &player, [&bars](const AnalysisFrame &frame) {
            bars.update(frame, 0.033);
        });
        QTimer timer;
        timer.setInterval(33);
        connect(&timer, &QTimer::timeout, &player, [&player]() {
            player.requestAnalysis();
        });
        player.load(file);
        QTest::qWait(2000); // Let the file start.
        if (requests) {
            timer.start();
        }
        const double before = processCpu();
        QElapsedTimer clock;
        clock.start();
        QTest::qWait(static_cast<int>(seconds * 1000));
        const double used = processCpu() - before;
        player.stop();
        return used / (static_cast<double>(clock.elapsed()) / 1000.0) * 100.0;
    }

private Q_SLOTS:
    void measureTheCost()
    {
        if (qEnvironmentVariableIsEmpty("ARAEPLAY_COST")) {
            QSKIP("Set ARAEPLAY_COST to run the measurement.");
        }
        std::setlocale(LC_NUMERIC, "C");
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        // Music-like: some tones. Two channels.
        const QString file = Wav::writeTones(dir.filePath(QStringLiteral("signal.wav")),
                                             {{110.0, 0.2}, {440.0, 0.15}, {1760.0, 0.1}, {5000.0, 0.05}, {9000.0, 0.03}},
                                             40.0,
                                             false,
                                             44100,
                                             2);
        const double off = measure(file, false, false, 10.0);
        const double filterOnly = measure(file, true, false, 10.0);
        const double filterAndRequests = measure(file, true, true, 10.0);
        qInfo().noquote() << QStringLiteral("CPU of the process, in percent of one core: no filter %1, filter without requests %2, filter with 30 requests a second %3")
                                 .arg(off, 0, 'f', 1)
                                 .arg(filterOnly, 0, 'f', 1)
                                 .arg(filterAndRequests, 0, 'f', 1);
    }
};

QTEST_MAIN(TestVisualiserCost)
#include "tst_visualisercost.moc"
