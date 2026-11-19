// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of the measurement filter with the real libmpv. A synthetic signal plays through the null audio output, and the test reads
// the levels with MpvPlayer::requestAnalysis(), as the visualiser does.
#include "core/player/audioanalysis.h"
#include "core/player/barlevels.h"
#include "core/player/equalizer.h"
#include "core/player/mpvplayer.h"
#include "wavsupport.h"

#include <QElapsedTimer>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <algorithm>
#include <clocale>
#include <memory>
#include <optional>

using namespace Araeplay;

class TestAnalysisFilter : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_dir;
    int m_files = 0;

    struct Run {
        MpvPlayer player;
        std::optional<AnalysisFrame> newest;
        int frames = 0;

        Run()
        {
            MpvPlayer::Options options;
            options.audioOutput = QStringLiteral("null");
            QString error;
            if (!player.initialize(options, &error)) {
                qFatal("%s", qPrintable(error));
            }
            connect(&player, &MpvPlayer::analysisReady, &player, [this](const AnalysisFrame &frame) {
                newest = frame;
                ++frames;
            });
        }

        /// Ask for the levels for @p milliseconds, about 30 times a second.
        void poll(int milliseconds)
        {
            QElapsedTimer timer;
            timer.start();
            while (timer.elapsed() < milliseconds) {
                player.requestAnalysis();
                QTest::qWait(33);
            }
        }
    };

    QString file(const QList<Wav::Tone> &tones, double seconds = 6.0, bool square = false)
    {
        return Wav::writeTones(m_dir.filePath(QStringLiteral("tone%1.wav").arg(m_files++)), tones, seconds, square);
    }

    static int loudestBand(const AnalysisFrame &frame)
    {
        return static_cast<int>(std::max_element(frame.bandDb.begin(), frame.bandDb.end()) - frame.bandDb.begin());
    }

    /// Play a file with the filter on and give the levels after the first second.
    std::optional<AnalysisFrame> measure(const QString &path, const std::optional<EqualizerSettings> &equalizer = std::nullopt)
    {
        Run session;
        if (equalizer) {
            session.player.setEqualizer(*equalizer);
        }
        session.player.setAnalysisEnabled(true);
        session.player.load(path);
        session.poll(1800);
        return session.newest;
    }

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
        QVERIFY(m_dir.isValid());
    }

    void aSineLandsInItsBar()
    {
        for (const int band : {3, 12, 20, 29}) {
            const auto frame = measure(file({{AnalysisFrame::bandFrequency(band), 0.5}}));
            QVERIFY2(frame, qPrintable(QStringLiteral("no levels for band %1").arg(band)));
            QCOMPARE(loudestBand(*frame), band);
            // The RMS of a sine of the amplitude 0.5 is -9 dB. The file is mono: the change to stereo gives each channel -3 dB.
            // The band-pass filter has no loss at the centre.
            QVERIFY2(std::abs(frame->bandDb[band] + 12.0F) < 1.5F, qPrintable(QString::number(frame->bandDb[band])));
            // The bands that are far away have no part of the tone.
            QVERIFY(frame->bandDb[band] - frame->bandDb[(band + 16) % 32] > 40.0F);
        }
    }

    void twoTonesGiveTwoPeaks()
    {
        const auto frame = measure(file({{AnalysisFrame::bandFrequency(6), 0.4}, {AnalysisFrame::bandFrequency(24), 0.2}}));
        QVERIFY(frame);
        QCOMPARE(loudestBand(*frame), 6);
        // The second tone is 6 dB lower, and it is a clear peak above its neighbours.
        QVERIFY(std::abs((frame->bandDb[6] - frame->bandDb[24]) - 6.0F) < 1.5F);
        QVERIFY(frame->bandDb[24] > frame->bandDb[22] + 10.0F);
        QVERIFY(frame->bandDb[24] > frame->bandDb[26] + 10.0F);
    }

    void silenceGivesNoLevel()
    {
        const auto frame = measure(file({}));
        QVERIFY(frame);
        for (const float db : frame->bandDb) {
            QCOMPARE(db, AnalysisFrame::kSilenceDb);
        }
        QCOMPARE(frame->minimum, 0.0F);
        QCOMPARE(frame->maximum, 0.0F);
        BarLevels bars;
        bars.update(*frame, 0.033);
        QVERIFY(bars.isSilent());
    }

    void aFullScaleSineIsAtTheTopOfTheScale()
    {
        const auto frame = measure(file({{AnalysisFrame::bandFrequency(14), 1.0}}));
        QVERIFY(frame);
        QCOMPARE(loudestBand(*frame), 14);
        // The RMS of a full scale sine is -3 dB, and -6 dB after the change from mono to stereo. The extreme samples are 0.71 for the same reason.
        QVERIFY2(frame->bandDb[14] > -6.5F, qPrintable(QString::number(frame->bandDb[14])));
        QVERIFY(frame->maximum > 0.69F);
        QVERIFY(frame->minimum < -0.69F);
        QCOMPARE(BarLevels::heightFromDb(frame->bandDb[14]), 1.0F);
    }

    void aStereoFileKeepsItsLevel()
    {
        // The same tone in both channels: the mono mix has the full level. The RMS of a sine of the amplitude 0.5 is -9 dB.
        const QString path = Wav::writeTones(m_dir.filePath(QStringLiteral("stereo.wav")), {{AnalysisFrame::bandFrequency(9), 0.5}}, 6.0, false, 44100, 2);
        const auto frame = measure(path);
        QVERIFY(frame);
        QCOMPARE(loudestBand(*frame), 9);
        QVERIFY2(std::abs(frame->bandDb[9] + 9.0F) < 1.5F, qPrintable(QString::number(frame->bandDb[9])));
        QVERIFY(frame->maximum > 0.49F && frame->maximum < 0.51F);
    }

    void aClippedSignalStaysInTheRanges()
    {
        // Three loud tones add to a value far above full scale. The file clips.
        const auto frame = measure(file({{200.0, 1.0}, {1000.0, 1.0}, {5000.0, 1.0}}, 6.0, true));
        QVERIFY(frame);
        QVERIFY(frame->maximum <= 1.0F);
        QVERIFY(frame->minimum >= -1.0F);
        BarLevels bars;
        for (int step = 0; step < 20; ++step) {
            bars.update(*frame, 0.033);
        }
        for (const float height : bars.heights()) {
            QVERIFY(height >= 0.0F && height <= 1.0F);
        }
    }

    void theLevelsFollowTheEqualizer()
    {
        // The same tone with and without a boost of 12 dB at 1 kHz. The measurement comes after the equalizer.
        const QString tone = file({{1000.0, 0.1}});
        const auto flat = measure(tone);
        EqualizerSettings boost;
        boost.enabled = true;
        boost.autoHeadroom = false;
        boost.gainsDb[5] = 12.0; // The band at 1 kHz.
        const auto boosted = measure(tone, boost);
        QVERIFY(flat);
        QVERIFY(boosted);
        const int band = loudestBand(*flat);
        QCOMPARE(loudestBand(*boosted), band);
        QVERIFY2(std::abs((boosted->bandDb[band] - flat->bandDb[band]) - 12.0F) < 2.5F,
                 qPrintable(QStringLiteral("flat %1 boosted %2").arg(flat->bandDb[band]).arg(boosted->bandDb[band])));
    }

    void aLiveChangeOfTheEqualizerWorksWhileTheFilterIsOn()
    {
        Run session;
        EqualizerSettings settings;
        settings.enabled = true;
        settings.autoHeadroom = false;
        session.player.setEqualizer(settings);
        session.player.setAnalysisEnabled(true);
        session.player.load(file({{1000.0, 0.1}}, 12.0));
        session.poll(1500);
        QVERIFY(session.newest);
        const int band = loudestBand(*session.newest);
        const float before = session.newest->bandDb[band];

        settings.gainsDb[5] = 12.0;
        session.player.setEqualizer(settings);
        session.newest.reset();
        session.poll(1500);
        QVERIFY(session.newest);
        QVERIFY2(std::abs((session.newest->bandDb[band] - before) - 12.0F) < 2.5F,
                 qPrintable(QStringLiteral("before %1 after %2").arg(before).arg(session.newest->bandDb[band])));
    }

    void theFilterIsInTheChainOnlyWhileItIsOn()
    {
        Run session;
        QVERIFY(!session.player.analysisEnabled());
        session.player.load(file({{1000.0, 0.3}}, 12.0));
        session.poll(1500);
        QCOMPARE(session.frames, 0); // No filter: no data, and no request goes to mpv.

        session.player.setAnalysisEnabled(true);
        QVERIFY(session.player.analysisEnabled());
        session.poll(1500);
        QVERIFY(session.frames > 5);

        session.player.setAnalysisEnabled(false);
        QTest::qWait(300);
        const int framesBefore = session.frames;
        session.poll(1000);
        QCOMPARE(session.frames, framesBefore);
    }

    void theSoundKeepsPlayingWithTheFilterOn()
    {
        Run session;
        session.player.setAnalysisEnabled(true);
        QSignalSpy ended(&session.player, &MpvPlayer::fileEnded);
        session.player.load(file({{440.0, 0.3}}, 1.0));
        QVERIFY(ended.wait(20000));
        QCOMPARE(ended.first().first().value<MpvPlayer::EndReason>(), MpvPlayer::EndReason::EndOfFile);
    }

    void aSourceWithAnotherSampleRateWorks()
    {
        const QString path = Wav::writeTones(m_dir.filePath(QStringLiteral("rate22.wav")), {{AnalysisFrame::bandFrequency(10), 0.5}}, 6.0, false, 22050);
        const auto frame = measure(path);
        QVERIFY(frame);
        QCOMPARE(loudestBand(*frame), 10);
    }
};

QTEST_GUILESS_MAIN(TestAnalysisFilter)
#include "tst_analysisfilter.moc"
