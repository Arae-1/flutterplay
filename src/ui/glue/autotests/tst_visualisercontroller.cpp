// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of the visualiser controller: the settings, the switch of the measurement filter, and the timer.
#include "core/player/mpvplayer.h"
#include "core/player/playbackcontroller.h"
#include "core/queue/playqueuemodel.h"
#include "core/theme/hct.h"
#include "ui/glue/visualisercontroller.h"

#include <KConfigGroup>

#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>
#include <memory>

using namespace Araeplay;

class TestVisualiserController : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_config;
    int m_counter = 0;

    struct Fixture {
        MpvPlayer player;
        PlayQueueModel queue;
        std::unique_ptr<PlaybackController> controller;
        std::unique_ptr<VisualiserController> visualiser;
    };

    QString newConfigPath() const
    {
        return m_config.filePath(QStringLiteral("rc%1").arg(m_counter));
    }

    std::unique_ptr<Fixture> makeFixture(const QString &path)
    {
        auto f = std::make_unique<Fixture>();
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        QString error;
        if (!f->player.initialize(options, &error)) {
            qFatal("%s", qPrintable(error));
        }
        f->controller = std::make_unique<PlaybackController>(&f->player, &f->queue);
        f->visualiser = std::make_unique<VisualiserController>(&f->player, f->controller.get(), KSharedConfig::openConfig(path, KConfig::SimpleConfig));
        return f;
    }

    static AnalysisFrame loudFrame()
    {
        AnalysisFrame frame = AnalysisFrame::silent();
        frame.bandDb[8] = -20.0F;
        frame.minimum = -0.5F;
        frame.maximum = 0.5F;
        return frame;
    }

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
        QVERIFY(m_config.isValid());
    }

    void init()
    {
        ++m_counter;
    }

    void defaultsAreOffWithTheThemeColour()
    {
        auto f = makeFixture(newConfigPath());
        QVERIFY(!f->visualiser->enabled());
        QCOMPARE(f->visualiser->style(), 0);
        QCOMPARE(f->visualiser->colourMode(), static_cast<int>(VisualiserController::ThemeColour));
        QVERIFY(!f->visualiser->gradient());
        QVERIFY(f->visualiser->customColour().isValid());
        QVERIFY(!f->visualiser->watching());
        QVERIFY(!f->visualiser->filterActive());
        QVERIFY(!f->visualiser->running());
        QVERIFY(f->visualiser->bars().isSilent());
        QCOMPARE(f->visualiser->styleNames().size(), kVisualiserStyleCount);
    }

    void theSettingsComeBackAfterARestart()
    {
        const QString path = newConfigPath();
        {
            auto f = makeFixture(path);
            f->visualiser->setEnabled(true);
            f->visualiser->setStyle(2);
            f->visualiser->setColourMode(VisualiserController::CustomColour);
            f->visualiser->setCustomColour(QColor(0x12, 0x34, 0x56));
            f->visualiser->setGradient(true);
            f->visualiser->setSecondColour(QColor(0xab, 0xcd, 0xef));
        }
        auto f = makeFixture(path);
        QVERIFY(f->visualiser->enabled());
        QCOMPARE(f->visualiser->style(), 2);
        QCOMPARE(f->visualiser->colourMode(), static_cast<int>(VisualiserController::CustomColour));
        QCOMPARE(f->visualiser->customColour(), QColor(0x12, 0x34, 0x56));
        QVERIFY(f->visualiser->gradient());
        QCOMPARE(f->visualiser->secondColour(), QColor(0xab, 0xcd, 0xef));
        // The view state is not stored.
        QVERIFY(!f->visualiser->watching());
    }

    void aWrongValueInTheFileGivesAValidSetting()
    {
        const QString path = newConfigPath();
        {
            KConfigGroup group(KSharedConfig::openConfig(path, KConfig::SimpleConfig), QStringLiteral("Visualiser"));
            group.writeEntry("Style", 99);
            group.writeEntry("ColourMode", -4);
            group.writeEntry("CustomColour", "not a colour");
            group.sync();
        }
        auto f = makeFixture(path);
        QCOMPARE(f->visualiser->style(), kVisualiserStyleCount - 1);
        QCOMPARE(f->visualiser->colourMode(), 0);
        QVERIFY(f->visualiser->customColour().isValid());
    }

    void theStyleGoesRoundAndIgnoresWrongNumbers()
    {
        auto f = makeFixture(newConfigPath());
        QSignalSpy changed(f->visualiser.get(), &VisualiserController::changed);
        f->visualiser->nextStyle();
        QCOMPARE(f->visualiser->style(), 1);
        f->visualiser->nextStyle();
        f->visualiser->nextStyle();
        QCOMPARE(f->visualiser->style(), 0);
        f->visualiser->setStyle(7);
        f->visualiser->setStyle(-1);
        QCOMPARE(f->visualiser->style(), 0);
        QCOMPARE(changed.size(), 3);
        QVERIFY(!f->visualiser->styleName().isEmpty());
    }

    void aColourThatIsNotValidIsIgnored()
    {
        auto f = makeFixture(newConfigPath());
        const QColor before = f->visualiser->customColour();
        f->visualiser->setCustomColour(QColor());
        f->visualiser->setSecondColour(QColor());
        QCOMPARE(f->visualiser->customColour(), before);
    }

    void theFilterIsInTheChainOnlyWhenTheVisualiserIsOnAndShown()
    {
        auto f = makeFixture(newConfigPath());
        f->visualiser->setWatching(true);
        QVERIFY(!f->visualiser->filterActive()); // The switch is off.
        f->visualiser->setEnabled(true);
        QVERIFY(f->visualiser->filterActive());
        f->visualiser->setWatching(false); // The window is minimised.
        QVERIFY(!f->visualiser->filterActive());
        f->visualiser->setWatching(true);
        QVERIFY(f->visualiser->filterActive());
        f->visualiser->setEnabled(false);
        QVERIFY(!f->visualiser->filterActive());
        QVERIFY(!f->player.analysisEnabled());
    }

    void noTimerRunsWhileNothingPlays()
    {
        auto f = makeFixture(newConfigPath());
        f->visualiser->setEnabled(true);
        f->visualiser->setWatching(true);
        QVERIFY(!f->visualiser->running());
    }

    void theBarsFallToZeroAfterThePlaybackStopsAndTheTimerStops()
    {
        auto f = makeFixture(newConfigPath());
        f->visualiser->setEnabled(true);
        f->visualiser->setWatching(true);
        for (int step = 0; step < 20; ++step) {
            f->visualiser->applyFrame(loudFrame(), 0.033);
        }
        QVERIFY(f->visualiser->bars().heights()[8] > 0.8F);
        QVERIFY(!f->visualiser->waveform().isSilent());
        QVERIFY(f->visualiser->running()); // Nothing plays, so the timer lets the picture fall.
        QSignalSpy frames(f->visualiser.get(), &VisualiserController::frameChanged);
        QTRY_VERIFY_WITH_TIMEOUT(!f->visualiser->running(), 8000);
        QVERIFY(frames.size() > 5);
        QVERIFY(f->visualiser->bars().isSilent());
        QVERIFY(f->visualiser->waveform().isSilent());
        // The picture stays still after the timer stopped.
        const auto count = frames.size();
        QTest::qWait(150);
        QCOMPARE(frames.size(), count);
    }

    void hidingTheVisualiserClearsThePictureAndStopsTheTimer()
    {
        auto f = makeFixture(newConfigPath());
        f->visualiser->setEnabled(true);
        f->visualiser->setWatching(true);
        f->visualiser->applyFrame(loudFrame(), 0.5);
        QVERIFY(f->visualiser->running());
        f->visualiser->setWatching(false);
        QVERIFY(!f->visualiser->running());
        QVERIFY(f->visualiser->bars().isSilent());
        QVERIFY(f->visualiser->waveform().isSilent());
    }

    void aFrameWhileHiddenDoesNotStartTheTimer()
    {
        auto f = makeFixture(newConfigPath());
        f->visualiser->setEnabled(true);
        f->visualiser->applyFrame(loudFrame(), 0.5);
        QVERIFY(!f->visualiser->running());
    }

    void reducedMotionSlowsTheTimer()
    {
        auto f = makeFixture(newConfigPath());
        f->visualiser->setReducedMotion(true);
        QVERIFY(f->visualiser->reducedMotion());
        f->visualiser->setEnabled(true);
        f->visualiser->setWatching(true);
        f->visualiser->applyFrame(loudFrame(), 0.5);
        QSignalSpy frames(f->visualiser.get(), &VisualiserController::frameChanged);
        QTest::qWait(1100);
        // The interval is 250 ms: at most 5 pictures in 1.1 seconds, not 33.
        QVERIFY(frames.size() <= 5);
        QVERIFY(frames.size() >= 2);
    }

    void aReadableColourHasTheContrast()
    {
        auto f = makeFixture(newConfigPath());
        const QColor background(250, 250, 250);
        const QColor yellow(255, 235, 59);
        const QColor adjusted = f->visualiser->readable(yellow, background);
        QVERIFY(ColorScience::contrastRatio(adjusted.rgb(), background.rgb()) >= 3.0);
        QCOMPARE(f->visualiser->readable(QColor(0, 0, 0), background), QColor(0, 0, 0));
    }

    void resetGoesBackToTheDefaultsAndKeepsTheSwitch()
    {
        auto f = makeFixture(newConfigPath());
        f->visualiser->setEnabled(true);
        f->visualiser->setStyle(2);
        f->visualiser->setColourMode(VisualiserController::CustomColour);
        f->visualiser->setGradient(true);
        f->visualiser->resetToDefaults();
        QVERIFY(f->visualiser->enabled());
        QCOMPARE(f->visualiser->style(), 0);
        QCOMPARE(f->visualiser->colourMode(), 0);
        QVERIFY(!f->visualiser->gradient());
    }

    void filterFollowsActivePlayerSwap()
    {
        auto f = makeFixture(newConfigPath());
        MpvPlayer secondary;
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        QVERIFY(secondary.initialize(options));
        f->controller->setSecondaryPlayer(&secondary);

        f->visualiser->setEnabled(true);
        f->visualiser->setWatching(true);
        QVERIFY(f->player.analysisEnabled());
        QVERIFY(!secondary.analysisEnabled());

        Q_EMIT f->controller->activePlayerChanged(&secondary);
        QVERIFY(!f->player.analysisEnabled());
        QVERIFY(secondary.analysisEnabled());
        QVERIFY(f->visualiser->filterActive());
    }
};

QTEST_GUILESS_MAIN(TestVisualiserController)
#include "tst_visualisercontroller.moc"
