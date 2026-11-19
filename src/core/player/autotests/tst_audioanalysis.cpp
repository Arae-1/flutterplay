// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of the pure parts of the visualiser data: the filter entry, the reading of the metadata, the heights of the bars, and the waveform history.
#include "core/player/audioanalysis.h"
#include "core/player/barlevels.h"
#include "core/player/waveformhistory.h"

#include <QRegularExpression>
#include <QTest>

#include <cmath>

using namespace Araeplay;

namespace
{
/// The metadata that the filter writes for a block, with the same level in each band.
AnalysisMetadata metadataWith(float bandDb, float minimum = -0.5F, float maximum = 0.5F)
{
    AnalysisMetadata metadata;
    metadata.insert(QStringLiteral("lavfi.astats.1.Min_level"), QString::number(minimum));
    metadata.insert(QStringLiteral("lavfi.astats.1.Max_level"), QString::number(maximum));
    for (int band = 0; band < AnalysisFrame::kBands; ++band) {
        metadata.insert(QStringLiteral("lavfi.astats.%1.RMS_level").arg(band + 2), QString::number(bandDb));
    }
    return metadata;
}

AnalysisFrame frameWithBand(int band, float db)
{
    AnalysisFrame frame = AnalysisFrame::silent();
    frame.bandDb[band] = db;
    return frame;
}
} // namespace

class TestAudioAnalysis : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void thereAre32BandsFrom40HzTo16kHz()
    {
        QCOMPARE(AnalysisFrame::kBands, 32);
        // The first and the last centre are half a band from the ends of the range of the centres.
        QVERIFY(AnalysisFrame::bandFrequency(0) > AnalysisFrame::kLowHz);
        QVERIFY(AnalysisFrame::bandFrequency(31) < AnalysisFrame::kHighHz);
        for (int band = 1; band < AnalysisFrame::kBands; ++band) {
            const double ratio = AnalysisFrame::bandFrequency(band) / AnalysisFrame::bandFrequency(band - 1);
            QVERIFY(std::abs(ratio - std::pow(AnalysisFrame::kHighHz / AnalysisFrame::kLowHz, 1.0 / AnalysisFrame::kBands)) < 1e-9);
        }
    }

    void theFilterEntryHasItsOwnLabelAndOneBandPassForEachBand()
    {
        const QString spec = analysisFilterSpec();
        QVERIFY(spec.startsWith(QStringLiteral("@viz:lavfi=[")));
        QVERIFY(spec.endsWith(QLatin1Char(']')));
        QCOMPARE(analysisProperty(), QStringLiteral("af-metadata/viz"));
        // Two band-pass filters in a row for each band.
        QCOMPARE(spec.count(QStringLiteral("bandpass=")), 2 * AnalysisFrame::kBands);
        QCOMPARE(spec.count(QStringLiteral("astats=")), 1);
        // The brackets of the graph are balanced, so the list syntax of mpv reads the entry as one value.
        QCOMPARE(spec.count(QLatin1Char('[')), spec.count(QLatin1Char(']')));
        // The sound comes after the measurement channels: 33 measurement channels, so the sound is channel 33 and 34 (counting from 0).
        QVERIFY(spec.contains(QStringLiteral("pan=stereo|c0=c33|c1=c34")));
    }

    void theFilterEntryHasNoLocaleDependentNumbers()
    {
        const QString spec = analysisFilterSpec();
        // A decimal comma would split the filter. Every frequency has a decimal point.
        QVERIFY(!spec.contains(QRegularExpression(QStringLiteral("bandpass=f=\\d+,\\d"))));
        QVERIFY(spec.contains(QRegularExpression(QStringLiteral("bandpass=f=\\d+\\.\\d:"))));
    }

    void parsesTheMetadataOfOneBlock()
    {
        const auto frame = parseAnalysis(metadataWith(-30.0F, -0.25F, 0.5F));
        QVERIFY(frame);
        for (int band = 0; band < AnalysisFrame::kBands; ++band) {
            QCOMPARE(frame->bandDb[band], -30.0F);
        }
        QCOMPARE(frame->minimum, -0.25F);
        QCOMPARE(frame->maximum, 0.5F);
    }

    void theEmptyMetadataGivesNoFrame()
    {
        QVERIFY(!parseAnalysis({}));
    }

    void metadataWithAMissingBandGivesNoFrame()
    {
        AnalysisMetadata metadata = metadataWith(-30.0F);
        metadata.remove(QStringLiteral("lavfi.astats.17.RMS_level"));
        QVERIFY(!parseAnalysis(metadata));
        metadata = metadataWith(-30.0F);
        metadata.remove(QStringLiteral("lavfi.astats.1.Max_level"));
        QVERIFY(!parseAnalysis(metadata));
    }

    void silenceIsMinusInfinity()
    {
        AnalysisMetadata metadata = metadataWith(-30.0F, 0.0F, 0.0F);
        metadata.insert(QStringLiteral("lavfi.astats.5.RMS_level"), QStringLiteral("-inf"));
        metadata.insert(QStringLiteral("lavfi.astats.6.RMS_level"), QStringLiteral("-1000"));
        const auto frame = parseAnalysis(metadata);
        QVERIFY(frame);
        QCOMPARE(frame->bandDb[3], AnalysisFrame::kSilenceDb);
        QCOMPARE(frame->bandDb[4], AnalysisFrame::kSilenceDb);
    }

    void aValueThatIsNotANumberGivesNoFrame()
    {
        AnalysisMetadata metadata = metadataWith(-30.0F);
        metadata.insert(QStringLiteral("lavfi.astats.3.RMS_level"), QStringLiteral("text"));
        QVERIFY(!parseAnalysis(metadata));
    }

    void theExtremeSamplesStayInTheRange()
    {
        const auto frame = parseAnalysis(metadataWith(-6.0F, -4.0F, 7.0F));
        QVERIFY(frame);
        QCOMPARE(frame->minimum, -1.0F);
        QCOMPARE(frame->maximum, 1.0F);
    }

    void theHeightFollowsTheScaleOfDb()
    {
        QCOMPARE(BarLevels::heightFromDb(BarLevels::kFloorDb), 0.0F);
        QCOMPARE(BarLevels::heightFromDb(BarLevels::kCeilingDb), 1.0F);
        QCOMPARE(BarLevels::heightFromDb((BarLevels::kFloorDb + BarLevels::kCeilingDb) / 2), 0.5F);
        QCOMPARE(BarLevels::heightFromDb(AnalysisFrame::kSilenceDb), 0.0F);
        // Full scale and above is clipped to the top.
        QCOMPARE(BarLevels::heightFromDb(0.0F), 1.0F);
        QCOMPARE(BarLevels::heightFromDb(12.0F), 1.0F);
        QCOMPARE(BarLevels::heightFromDb(std::nanf("")), 0.0F);
    }

    void silenceGivesBarsOfHeightZero()
    {
        BarLevels bars;
        QVERIFY(bars.isSilent());
        bars.update(AnalysisFrame::silent(), 0.033);
        QVERIFY(bars.isSilent());
    }

    void aToneRaisesOnlyItsBar()
    {
        BarLevels bars;
        for (int step = 0; step < 30; ++step) {
            bars.update(frameWithBand(10, -20.0F), 0.033);
        }
        QVERIFY(bars.heights()[10] > 0.8F);
        for (int bar = 0; bar < BarLevels::kBars; ++bar) {
            if (bar != 10) {
                QCOMPARE(bars.heights()[bar], 0.0F);
            }
        }
    }

    void twoTonesRaiseTwoBars()
    {
        BarLevels bars;
        AnalysisFrame frame = frameWithBand(5, -25.0F);
        frame.bandDb[20] = -35.0F;
        for (int step = 0; step < 30; ++step) {
            bars.update(frame, 0.033);
        }
        QVERIFY(bars.heights()[5] > bars.heights()[20]);
        QVERIFY(bars.heights()[20] > 0.4F);
        QCOMPARE(bars.heights()[12], 0.0F);
    }

    void aLevelAboveTheCeilingClipsAtOne()
    {
        BarLevels bars;
        for (int step = 0; step < 60; ++step) {
            bars.update(frameWithBand(3, 6.0F), 0.033);
        }
        QVERIFY(bars.heights()[3] <= 1.0F);
        QVERIFY(bars.heights()[3] > 0.99F);
    }

    void aBarRisesFasterThanItFalls()
    {
        BarLevels rising;
        rising.update(frameWithBand(0, -15.0F), 0.033);
        const float afterOneStep = rising.heights()[0];
        QVERIFY(afterOneStep > 0.6F); // Fast attack: more than half in one picture.

        BarLevels falling;
        for (int step = 0; step < 60; ++step) {
            falling.update(frameWithBand(0, -15.0F), 0.033);
        }
        QCOMPARE(falling.heights()[0], 1.0F);
        falling.update(AnalysisFrame::silent(), 0.033);
        const float afterFall = falling.heights()[0];
        QVERIFY(afterFall < 1.0F);
        QVERIFY(afterFall > 0.7F); // Slow release: it keeps most of the height in one picture.
    }

    void theBarsFallToZeroAndStayThere()
    {
        BarLevels bars;
        for (int step = 0; step < 30; ++step) {
            bars.update(frameWithBand(7, -20.0F), 0.033);
        }
        QVERIFY(!bars.isSilent());
        float last = bars.heights()[7];
        int steps = 0;
        while (!bars.isSilent() && steps < 1000) {
            bars.fall(0.033);
            QVERIFY(bars.heights()[7] <= last);
            last = bars.heights()[7];
            ++steps;
        }
        QVERIFY(bars.isSilent());
        QVERIFY(steps < 150); // About 5 seconds at 30 pictures a second.
    }

    void aLongStepNeedsNoMoreThanOneStep()
    {
        BarLevels bars;
        bars.update(frameWithBand(2, -15.0F), 10.0);
        QCOMPARE(bars.heights()[2], 1.0F);
        bars.fall(10.0);
        QCOMPARE(bars.heights()[2], 0.0F);
    }

    void aNegativeStepChangesNothing()
    {
        BarLevels bars;
        bars.update(frameWithBand(2, -15.0F), -1.0);
        QCOMPARE(bars.heights()[2], 0.0F);
    }

    void resetClearsTheBars()
    {
        BarLevels bars;
        bars.update(frameWithBand(2, -15.0F), 1.0);
        bars.reset();
        QVERIFY(bars.isSilent());
        QCOMPARE(bars.heightList().size(), BarLevels::kBars);
    }

    void theWaveformKeepsTheNewestColumnsAtTheEnd()
    {
        WaveformHistory history;
        QVERIFY(history.isSilent());
        QCOMPARE(history.columns().size(), WaveformHistory::kColumns);
        history.push(-0.5F, 0.25F);
        history.push(-0.1F, 0.9F);
        const auto columns = history.columns();
        QCOMPARE(columns.size(), WaveformHistory::kColumns);
        QCOMPARE(columns.last().maximum, 0.9F);
        QCOMPARE(columns[columns.size() - 2].minimum, -0.5F);
        QVERIFY(!history.isSilent());
    }

    void theWaveformClipsAndOrdersTheValues()
    {
        WaveformHistory history;
        history.push(3.0F, -3.0F); // Wrong order, out of range.
        const auto column = history.columns().last();
        QCOMPARE(column.minimum, -1.0F);
        QCOMPARE(column.maximum, 1.0F);
        history.push(std::nanf(""), std::nanf(""));
        QCOMPARE(history.columns().last(), WaveformHistory::Column{});
    }

    void theWaveformBecomesSilentAfterEnoughSilence()
    {
        WaveformHistory history;
        history.push(-1.0F, 1.0F);
        for (int step = 0; step < WaveformHistory::kColumns; ++step) {
            history.pushSilence();
        }
        QVERIFY(history.isSilent());
        history.push(-1.0F, 1.0F);
        history.reset();
        QVERIFY(history.isSilent());
    }
};

QTEST_APPLESS_MAIN(TestAudioAnalysis)
#include "tst_audioanalysis.moc"
