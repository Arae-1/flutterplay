// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_visualisercost.cpp to Rust. A measurement, not a test: the CPU time of the process while a synthetic
// stereo signal plays through the null output, without the measurement filter, with the filter and no requests, and with the filter and
// 30 requests a second (what the visualiser does). The test skips unless ARAEPLAY_COST is set, because it needs 40 seconds.
// Run: ARAEPLAY_COST=1 ./bin/tst_visualisercost_rs
//
// DIFFERENCE FROM tst_visualisercost.cpp: the C++ test drives the C++ class MpvPlayer and a QTimer. The Rust player has no QTimer, so
// the function visualiser_cost_measure (crate araeplay_desktop, module visualiser_cost) drives the Rust player araeplay_mpv::MpvPlayer
// in a loop with the same rhythm: a request every 33 ms and an update of the bar levels for each answer. This is the port of the intent.
#include "araeplay_desktop/src/visualiser_cost.cxx.h"
#include "core/player/autotests/wavsupport.h"

#include <QTemporaryDir>
#include <QTest>

#include <clocale>

using namespace Araeplay::Testing;

class TestVisualiserCostRs : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void measureTheCost()
    {
        if (qEnvironmentVariableIsEmpty("ARAEPLAY_COST")) {
            QSKIP("Set ARAEPLAY_COST to run the measurement.");
        }
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        // Music-like: some tones. Two channels.
        const QString file = Wav::writeTones(dir.filePath(QStringLiteral("signal.wav")),
                                             {{110.0, 0.2}, {440.0, 0.15}, {1760.0, 0.1}, {5000.0, 0.05}, {9000.0, 0.03}},
                                             40.0,
                                             false,
                                             44100,
                                             2);
        const std::string path = file.toStdString();
        const double off = visualiser_cost_measure(::rust::Str(path), false, false, 10.0);
        const double filterOnly = visualiser_cost_measure(::rust::Str(path), true, false, 10.0);
        const double filterAndRequests = visualiser_cost_measure(::rust::Str(path), true, true, 10.0);
        QVERIFY2(off >= 0.0 && filterOnly >= 0.0 && filterAndRequests >= 0.0, "The Rust player did not start.");
        qInfo().noquote() << QStringLiteral("CPU of the process, in percent of one core: no filter %1, filter without requests %2, filter with 30 requests a second %3")
                                 .arg(off, 0, 'f', 1)
                                 .arg(filterOnly, 0, 'f', 1)
                                 .arg(filterAndRequests, 0, 'f', 1);
    }
};

QTEST_MAIN(TestVisualiserCostRs)
#include "tst_visualisercost_rs.moc"
