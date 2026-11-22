// SPDX-License-Identifier: GPL-3.0-or-later
// The port of tst_appsettings to the Rust object AppSettings (crate araeplay_desktop, src/app_settings.rs).
// The cases keep their names. The contract (AppSettings.json) is compared too.
#include "araeplay_desktop/src/app_settings.cxxqt.h"
#include "araeplay_desktop/src/backend.cxxqt.h"
#include "araeplay_desktop/src/equalizer.cxxqt.h"
#include "araeplay_desktop/src/lyrics.cxxqt.h"
#include "araeplay_desktop/src/play_queue_model.cxxqt.h"
#include "araeplay_desktop/src/playback.cxxqt.h"
#include "araeplay_desktop/src/playback_controller.cxxqt.h"
#include "araeplay_desktop/src/playback_modes.cxxqt.h"
#include "araeplay_desktop/src/replay_gain.cxxqt.h"
#include "araeplay_desktop/src/scrobbler.cxxqt.h"
#include "araeplay_desktop/src/testing.cxx.h"
#include "core/library/sortspec.h"
#include "core/player/replaygain.h"
#include "testing/metaobjectdump.h"
#include "ui/shim/enums.h"
#include "ui/shim/sortoptions.h"

#include <KConfigGroup>
#include <KLocalizedString>
#include <KSharedConfig>

#include <QDir>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QPoint>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>
#include <memory>
#include <string>

using namespace Araeplay;
using namespace Araeplay::Testing;
using Settings = Araeplay::Rust::AppSettings;
using QueueRepeatMode = Rust::PlayQueueModel::PlayQueueModelRepeatMode;
using ShuffleStyle = Rust::PlaybackModes::PlaybackModesShuffleStyle;

namespace
{
constexpr int kWaitMs = 15'000;
} // namespace

class TestAppSettingsRs : public QObject
{
    Q_OBJECT

private:
    std::unique_ptr<QTemporaryDir> m_data;
    std::unique_ptr<QTemporaryDir> m_cache;
    ::rust::Box<TestWallet> m_wallet = new_test_wallet();

    struct CoreApp {
        std::unique_ptr<Backend> session;
        std::unique_ptr<Rust::Playback> playback;
        std::unique_ptr<Rust::Scrobbler> scrobbler;
        std::unique_ptr<Rust::LyricsController> lyrics;
        std::unique_ptr<Settings> settings;

        ~CoreApp()
        {
            if (settings) {
                settings->unbindLyrics();
                settings->unbindPlayback();
                settings->shutdown();
            }
            settings.reset();
            lyrics.reset();
            scrobbler.reset();
            playback.reset();
            session.reset();
            stop_test_app();
        }
    };

    void startCoreApp(CoreApp &app, const QString &configFile)
    {
        stop_test_app();
        const std::string data = m_data->path().toStdString();
        const std::string cache = m_cache->path().toStdString();
        prepare_test_app(::rust::Str(data), ::rust::Str(cache), *m_wallet);

        app.session = std::make_unique<Backend>();
        app.playback = std::make_unique<Rust::Playback>();
        app.scrobbler = std::make_unique<Rust::Scrobbler>();
        app.lyrics = std::make_unique<Rust::LyricsController>();
        app.settings = std::make_unique<Settings>();

        app.settings->setConfigPath(configFile);
        app.settings->load();
        app.settings->bindCore();
        app.settings->bindPlayback(app.playback.get());
        app.settings->bindLyrics(app.lyrics.get());

        auto *settingsPtr = app.settings.get();
        auto *playbackPtr = app.playback.get();
        auto *lyricsPtr = app.lyrics.get();
        QObject::connect(playbackPtr, &Rust::Playback::restoreQueueChanged, settingsPtr, [settingsPtr, playbackPtr]() {
            settingsPtr->setRestoreQueue(playbackPtr->restoreQueueValue());
        });
        QObject::connect(playbackPtr, &Rust::Playback::queueWriteIntervalChanged, settingsPtr, [settingsPtr, playbackPtr]() {
            settingsPtr->setQueueWriteInterval(playbackPtr->queueWriteIntervalValue());
        });
        QObject::connect(playbackPtr, &Rust::Playback::maxStreamBitRateChanged, settingsPtr, [settingsPtr, playbackPtr]() {
            settingsPtr->setMaxStreamBitRate(playbackPtr->maxStreamBitRateValue());
        });
        QObject::connect(playbackPtr, &Rust::Playback::crossfadeSecondsChanged, settingsPtr, [settingsPtr, playbackPtr]() {
            settingsPtr->setCrossfadeSeconds(playbackPtr->crossfadeSecondsValue());
        });
        QObject::connect(playbackPtr->getEqualizer(), &Rust::Equalizer::presetsChanged, settingsPtr, [settingsPtr, playbackPtr]() {
            settingsPtr->syncEqualizerPresets(playbackPtr->getEqualizer());
        });
        QObject::connect(lyricsPtr, &Rust::LyricsController::lookupOnLrclibChanged, settingsPtr, [settingsPtr, lyricsPtr]() {
            settingsPtr->setLookupOnLrclib(lyricsPtr->lookupOnLrclibValue());
        });

        app.session->start();
        // Wait for the core to start and publish its initial state.
        QTest::qWait(100);
    }

    static void initSettings(Settings &settings, const QString &file)
    {
        settings.setConfigPath(file);
        settings.load();
    }

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
        KLocalizedString::setApplicationDomain("araeplay");
    }

    void init()
    {
        stop_test_app();
        m_data = std::make_unique<QTemporaryDir>();
        m_cache = std::make_unique<QTemporaryDir>();
        QVERIFY(m_data->isValid());
        QVERIFY(m_cache->isValid());
        m_wallet->clear();
        m_wallet->set_failure(::rust::Str(""));
        m_wallet->set_silent(false);
    }

    void cleanup()
    {
        stop_test_app();
    }

    void theMiniPlayerIsHiddenByDefaultAndItsStateIsStored()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            Settings settings;
            initSettings(settings, file);
            QVERIFY(!settings.miniPlayerOpenValue());
            QVERIFY(!settings.miniPlayerKeepOnTopValue());
            QCOMPARE(settings.miniPlayerWidthValue(), 0);
            QVERIFY(!settings.miniPlayerHasPositionValue());

            QSignalSpy openSpy(&settings, &Settings::miniPlayerOpenChanged);
            QSignalSpy positionSpy(&settings, &Settings::miniPlayerPositionChanged);
            settings.setMiniPlayerOpen(true);
            settings.setMiniPlayerOpen(true);
            QCOMPARE(openSpy.size(), 1);
            settings.setMiniPlayerKeepOnTop(true);
            settings.setMiniPlayerWidth(480);
            settings.setMiniPlayerPosition(QPoint(0, 0));
            QVERIFY(settings.miniPlayerHasPositionValue());
            settings.setMiniPlayerPosition(QPoint(40, 25));
            settings.setMiniPlayerPosition(QPoint(40, 25));
            QCOMPARE(positionSpy.size(), 2);
        }
        {
            Settings settings;
            initSettings(settings, file);
            QVERIFY(settings.miniPlayerOpenValue());
            QVERIFY(settings.miniPlayerKeepOnTopValue());
            QCOMPARE(settings.miniPlayerWidthValue(), 480);
            QVERIFY(settings.miniPlayerHasPositionValue());
            QCOMPARE(settings.miniPlayerPositionValue(), QPoint(40, 25));

            // A negative width becomes 0 ("no width").
            settings.setMiniPlayerWidth(-5);
            QCOMPARE(settings.miniPlayerWidthValue(), 0);
            settings.setMiniPlayerOpen(false);
        }
        {
            Settings settings;
            initSettings(settings, file);
            QVERIFY(!settings.miniPlayerOpenValue());
            QCOMPARE(settings.miniPlayerWidthValue(), 0);
        }
    }

    void closeToTrayIsOffByDefaultAndIsStored()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            Settings settings;
            initSettings(settings, file);
            QVERIFY(!settings.closeToTrayValue());
            settings.setCloseToTray(true);
        }
        {
            Settings settings;
            initSettings(settings, file);
            QVERIFY(settings.closeToTrayValue());
        }
    }

    void artistImagesAreOffByDefaultAndAreStored()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            Settings settings;
            initSettings(settings, file);
            QVERIFY(!settings.artistImagesValue());
            QSignalSpy changed(&settings, &Settings::artistImagesChanged);
            settings.setArtistImages(true);
            settings.setArtistImages(true);
            QCOMPARE(changed.count(), 1);
        }
        {
            Settings settings;
            initSettings(settings, file);
            QVERIFY(settings.artistImagesValue());
        }
    }

    void artistInfoIsOffByDefaultAndIsStoredAndIsIndependentOfTheImages()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            Settings settings;
            initSettings(settings, file);
            QVERIFY(!settings.artistInfoValue());
            QSignalSpy changed(&settings, &Settings::artistInfoChanged);
            settings.setArtistInfo(true);
            settings.setArtistInfo(true);
            QCOMPARE(changed.count(), 1);
            // The two options are separate: the images stay off.
            QVERIFY(!settings.artistImagesValue());
        }
        {
            Settings settings;
            initSettings(settings, file);
            QVERIFY(settings.artistInfoValue());
            QVERIFY(!settings.artistImagesValue());
            settings.setArtistImages(true);
            settings.setArtistInfo(false);
        }
        Settings settings;
        initSettings(settings, file);
        QVERIFY(!settings.artistInfoValue());
        QVERIFY(settings.artistImagesValue());
    }

    void dynamicThemeIsOffByDefaultAndIsStored()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            Settings settings;
            initSettings(settings, file);
            QVERIFY(!settings.dynamicThemeValue());
            QSignalSpy changed(&settings, &Settings::dynamicThemeChanged);
            settings.setDynamicTheme(true);
            settings.setDynamicTheme(true);
            QCOMPARE(changed.count(), 1);
        }
        {
            Settings settings;
            initSettings(settings, file);
            QVERIFY(settings.dynamicThemeValue());
        }
    }

    void playbackKeepsItsDefaultsWithoutAFile()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        CoreApp app;
        startCoreApp(app, dir.filePath(QStringLiteral("rc")));

        auto *controller = app.playback->getController();
        auto *queue = app.playback->getQueue();
        auto *modes = queue->getModes();
        QCOMPARE(controller->property("volume").toInt(), 100);
        QCOMPARE(controller->property("speed").toDouble(), 1.0);
        QCOMPARE(controller->property("pitchCorrection").toBool(), true);
        QVERIFY(!queue->property("shuffle").toBool());
        QCOMPARE(queue->property("repeat").value<QueueRepeatMode>(), QueueRepeatMode::RepeatOff);
        QCOMPARE(modes->property("shuffleStyle").value<ShuffleStyle>(), ShuffleStyle::ShuffleRandom);
        QVERIFY(!modes->property("autoContinue").toBool());
        QCOMPARE(modes->property("repeatCount").toInt(), 1);
    }

    void remembersTheVolumeAndThePlayModes()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            CoreApp app;
            startCoreApp(app, file);
            auto *controller = app.playback->getController();
            auto *queue = app.playback->getQueue();
            auto *modes = queue->getModes();

            controller->setVolume(35);
            queue->setShuffle(true);
            queue->setRepeat(QueueRepeatMode::RepeatAll);
            modes->setShuffleStyle(ShuffleStyle::ShuffleWeighted);
            modes->setAutoContinue(true);
            modes->setRepeatCount(3);
            modes->setStopAfterCurrent(true);

            QTRY_COMPARE_WITH_TIMEOUT(controller->property("volume").toInt(), 35, kWaitMs);
            QTRY_VERIFY_WITH_TIMEOUT(queue->property("shuffle").toBool(), kWaitMs);
            QTRY_COMPARE_WITH_TIMEOUT(queue->property("repeat").value<QueueRepeatMode>(), QueueRepeatMode::RepeatAll, kWaitMs);
            QTRY_COMPARE_WITH_TIMEOUT(modes->property("shuffleStyle").value<ShuffleStyle>(), ShuffleStyle::ShuffleWeighted, kWaitMs);
            QTRY_VERIFY_WITH_TIMEOUT(modes->property("autoContinue").toBool(), kWaitMs);
            QTRY_COMPARE_WITH_TIMEOUT(modes->property("repeatCount").toInt(), 3, kWaitMs);
            QTest::qWait(100);
        }
        {
            CoreApp app;
            startCoreApp(app, file);
            auto *controller = app.playback->getController();
            auto *queue = app.playback->getQueue();
            auto *modes = queue->getModes();

            QTRY_COMPARE_WITH_TIMEOUT(controller->property("volume").toInt(), 35, kWaitMs);
            QTRY_VERIFY_WITH_TIMEOUT(queue->property("shuffle").toBool(), kWaitMs);
            QTRY_COMPARE_WITH_TIMEOUT(queue->property("repeat").value<QueueRepeatMode>(), QueueRepeatMode::RepeatAll, kWaitMs);
            QTRY_COMPARE_WITH_TIMEOUT(modes->property("shuffleStyle").value<ShuffleStyle>(), ShuffleStyle::ShuffleWeighted, kWaitMs);
            QTRY_VERIFY_WITH_TIMEOUT(modes->property("autoContinue").toBool(), kWaitMs);
            QTRY_COMPARE_WITH_TIMEOUT(modes->property("repeatCount").toInt(), 3, kWaitMs);
            // The mode that stops once is not stored.
            QVERIFY(!modes->property("stopAfterCurrent").toBool());
        }
    }

    void remembersTheSpeedAndThePitchCorrection()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            CoreApp app;
            startCoreApp(app, file);
            auto *controller = app.playback->getController();
            controller->setSpeed(1.35);
            controller->setPitchCorrection(false);
            QTRY_COMPARE_WITH_TIMEOUT(controller->property("speed").toDouble(), 1.35, kWaitMs);
            QTRY_COMPARE_WITH_TIMEOUT(controller->property("pitchCorrection").toBool(), false, kWaitMs);
            QTest::qWait(100);
        }
        {
            CoreApp app;
            startCoreApp(app, file);
            auto *controller = app.playback->getController();
            QTRY_COMPARE_WITH_TIMEOUT(controller->property("speed").toDouble(), 1.35, kWaitMs);
            QTRY_COMPARE_WITH_TIMEOUT(controller->property("pitchCorrection").toBool(), false, kWaitMs);
        }
        // A value out of range goes to the nearest limit.
        KSharedConfig::Ptr config = KSharedConfig::openConfig(file, KConfig::SimpleConfig);
        config->reparseConfiguration();
        KConfigGroup group(config, QStringLiteral("Playback"));
        group.writeEntry("Speed", 50.0);
        config->sync();

        CoreApp app;
        startCoreApp(app, file);
        auto *controller = app.playback->getController();
        QTRY_COMPARE_WITH_TIMEOUT(controller->property("speed").toDouble(), 4.0, kWaitMs);
    }

    void doesNotStoreRepeatOneAndIgnoresBadValues()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            CoreApp app;
            startCoreApp(app, file);
            app.playback->getQueue()->setRepeat(QueueRepeatMode::RepeatOne);
            QTRY_COMPARE_WITH_TIMEOUT(app.playback->getQueue()->property("repeat").value<QueueRepeatMode>(), QueueRepeatMode::RepeatOne, kWaitMs);
            QTest::qWait(100);
        }
        {
            CoreApp app;
            startCoreApp(app, file);
            QTRY_COMPARE_WITH_TIMEOUT(app.playback->getQueue()->property("repeat").value<QueueRepeatMode>(), QueueRepeatMode::RepeatOff, kWaitMs);
        }
        // Values that are out of range give the defaults or the nearest value.
        KSharedConfig::Ptr config = KSharedConfig::openConfig(file, KConfig::SimpleConfig);
        config->reparseConfiguration();
        KConfigGroup group(config, QStringLiteral("Playback"));
        group.writeEntry("ShuffleStyle", 99);
        group.writeEntry("Volume", 250);
        group.writeEntry("RepeatCount", 0);
        config->sync();

        CoreApp app;
        startCoreApp(app, file);
        auto *controller = app.playback->getController();
        auto *modes = app.playback->getQueue()->getModes();
        QTRY_COMPARE_WITH_TIMEOUT(modes->property("shuffleStyle").value<ShuffleStyle>(), ShuffleStyle::ShuffleRandom, kWaitMs);
        QTRY_COMPARE_WITH_TIMEOUT(controller->property("volume").toInt(), 100, kWaitMs);
        QTRY_COMPARE_WITH_TIMEOUT(modes->property("repeatCount").toInt(), 1, kWaitMs);
    }

    void equalizerKeepsItsDefaultsWithoutAFile()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        CoreApp app;
        startCoreApp(app, dir.filePath(QStringLiteral("rc")));

        auto *equalizer = app.playback->getEqualizer();
        QVERIFY(!equalizer->enabledValue());
        QVERIFY(equalizer->autoHeadroomValue());
        QCOMPARE(equalizer->preampValue(), 0.0);
        QCOMPARE(equalizer->currentPresetId(), QStringLiteral("flat"));
        QCOMPARE(app.settings->equalizerUserPresetCount(), 0);
    }

    void remembersTheEqualizerAndItsPresets()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            CoreApp app;
            startCoreApp(app, file);
            auto *equalizer = app.playback->getEqualizer();
            equalizer->setEnabled(true);
            equalizer->setAutoHeadroom(false);
            equalizer->setPreampDb(-3.5);
            equalizer->setGain(0, 6.0);
            equalizer->setGain(9, -4.25);
            QVERIFY(equalizer->savePreset(QStringLiteral("Warm")));
            equalizer->applyPreset(QStringLiteral("rock"));
            QVERIFY(equalizer->savePreset(QStringLiteral("Names = with [odd] characters")));
            QVERIFY(equalizer->savePreset(QStringLiteral("To delete")));
            equalizer->deletePreset(QStringLiteral("user:To delete"));
            equalizer->setGain(4, 1.5);

            QTRY_VERIFY_WITH_TIMEOUT(app.settings->equalizerEnabled(), kWaitMs);
            QTRY_VERIFY_WITH_TIMEOUT(!app.settings->equalizerAutoHeadroom(), kWaitMs);
            QTRY_COMPARE_WITH_TIMEOUT(app.settings->equalizerGainDb(4), 1.5, kWaitMs);
            // The settings object flushes pending writes on shutdown.
        }
        CoreApp app;
        startCoreApp(app, file);
        auto *equalizer = app.playback->getEqualizer();
        QVERIFY(equalizer->enabledValue());
        QVERIFY(!equalizer->autoHeadroomValue());
        QCOMPARE(equalizer->preampValue(), 0.0);
        QCOMPARE(equalizer->gainsList().at(0).toDouble(), 4.0);
        QCOMPARE(equalizer->gainsList().at(4).toDouble(), 1.5);
        QCOMPARE(app.settings->equalizerUserPresetCount(), 2);
        QCOMPARE(app.settings->equalizerUserPresetName(0), QStringLiteral("Warm"));
        QCOMPARE(app.settings->equalizerUserPresetPreampDb(0), -3.5);
        QCOMPARE(app.settings->equalizerUserPresetGainDb(0, 0), 6.0);
        QCOMPARE(app.settings->equalizerUserPresetGainDb(0, 9), -4.25);
        QCOMPARE(app.settings->equalizerUserPresetName(1), QStringLiteral("Names = with [odd] characters"));
    }

    void equalizerIgnoresBadValues()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        KSharedConfig::Ptr config = KSharedConfig::openConfig(file, KConfig::SimpleConfig);
        KConfigGroup group(config, QStringLiteral("Equalizer"));
        group.writeEntry("Preamp", 99.0);
        group.writeEntry("Gains", QStringList{QStringLiteral("50"), QStringLiteral("-50"), QStringLiteral("x")});
        KConfigGroup bad = group.group(QStringLiteral("Preset0"));
        bad.writeEntry("Name", QStringLiteral("Flat"));
        KConfigGroup unnamed = group.group(QStringLiteral("Preset1"));
        unnamed.writeEntry("Preamp", 1.0);
        KConfigGroup short1 = group.group(QStringLiteral("Preset2"));
        short1.writeEntry("Name", QStringLiteral("Short"));
        short1.writeEntry("Gains", QStringList{QStringLiteral("1")});
        config->sync();

        CoreApp app;
        startCoreApp(app, file);
        auto *equalizer = app.playback->getEqualizer();
        QCOMPARE(equalizer->preampValue(), 12.0);
        QCOMPARE(equalizer->gainsList().at(0).toDouble(), 0.0);
        QCOMPARE(app.settings->equalizerUserPresetCount(), 1);
        QCOMPARE(app.settings->equalizerUserPresetName(0), QStringLiteral("Short"));
        QCOMPARE(app.settings->equalizerUserPresetGainDb(0, 0), 0.0);
    }

    void offlineSettingsHaveDefaultsAndAreStored()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            Settings settings;
            initSettings(settings, file);
            QVERIFY(settings.offlineStorageDirectory().isEmpty());
            QCOMPARE(settings.offlineQualityKey(), QStringLiteral("original"));
            QVERIFY(!settings.offlineStorageChosen());

            QSignalSpy changed(&settings, &Settings::offlineSettingsChanged);
            settings.setOfflineSettings(QStringLiteral("/data/offline/"), QStringLiteral("opus@192"), true);
            QCOMPARE(changed.count(), 1);
            settings.setOfflineSettings(QStringLiteral("/data/offline"), QStringLiteral("opus@192"), true);
            QCOMPARE(changed.count(), 1);
        }
        Settings settings;
        initSettings(settings, file);
        QCOMPARE(settings.offlineStorageDirectory(), QStringLiteral("/data/offline"));
        QCOMPARE(settings.offlineQualityKey(), QStringLiteral("opus@192"));
        QVERIFY(settings.offlineStorageChosen());
    }

    void storedOfflineValuesThatAreNotValidGiveTheDefaults()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            KSharedConfig::Ptr config = KSharedConfig::openConfig(file, KConfig::SimpleConfig);
            KConfigGroup group(config, QStringLiteral("Offline"));
            group.writeEntry("StorageDirectory", QStringLiteral("relative/path"));
            group.writeEntry("Quality", QStringLiteral("mp3@7"));
            config->sync();
        }
        Settings settings;
        initSettings(settings, file);
        QVERIFY(settings.offlineStorageDirectory().isEmpty());
        QCOMPARE(settings.offlineQualityKey(), QStringLiteral("original"));
    }

    void manualOfflineIsOffByDefaultAndIsStored()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            CoreApp app;
            startCoreApp(app, file);
            QVERIFY(!app.settings->manualOffline());
            QVERIFY(app.session->offlineModeOf()->setManualOffline(true));
            QTRY_VERIFY_WITH_TIMEOUT(app.settings->manualOffline(), kWaitMs);
        }
        {
            CoreApp app;
            startCoreApp(app, file);
            QVERIFY(app.settings->manualOffline());
            QTRY_VERIFY_WITH_TIMEOUT(app.session->offlineModeOf()->property("manualOffline").toBool(), kWaitMs);
        }
    }

    void streamingKeepsTheOriginalFileByDefault()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        CoreApp app;
        startCoreApp(app, dir.filePath(QStringLiteral("rc")));
        QCOMPARE(app.playback->maxStreamBitRateValue(), 0);
        QCOMPARE(app.playback->crossfadeSecondsValue(), 0);
    }

    void remembersCrossfadeSecondsAndClampsBadValues()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            CoreApp app;
            startCoreApp(app, file);
            app.playback->setCrossfadeSeconds(7);
            QTRY_COMPARE_WITH_TIMEOUT(app.settings->crossfadeSeconds(), 7, kWaitMs);
        }
        {
            CoreApp app;
            startCoreApp(app, file);
            QCOMPARE(app.playback->crossfadeSecondsValue(), 7);
            KSharedConfig::Ptr config = KSharedConfig::openConfig(file, KConfig::SimpleConfig);
            config->reparseConfiguration();
            QCOMPARE(KConfigGroup(config, QStringLiteral("Audio")).readEntry("CrossfadeSeconds", 0), 7);
        }
        KSharedConfig::Ptr config = KSharedConfig::openConfig(file, KConfig::SimpleConfig);
        config->reparseConfiguration();
        KConfigGroup(config, QStringLiteral("Audio")).writeEntry("CrossfadeSeconds", 99);
        config->sync();

        CoreApp app;
        startCoreApp(app, file);
        QCOMPARE(app.playback->crossfadeSecondsValue(), app.playback->maxCrossfadeSecondsValue());
    }

    void remembersTheMaximumStreamBitRate()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            CoreApp app;
            startCoreApp(app, file);
            app.playback->setMaxStreamBitRate(192);
            QCOMPARE(app.settings->maxStreamBitRate(), 192);
        }
        CoreApp app;
        startCoreApp(app, file);
        QCOMPARE(app.playback->maxStreamBitRateValue(), 192);
    }

    void aStoredBitRateThatIsNotAllowedGivesTheDefault()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            KSharedConfig::Ptr config = KSharedConfig::openConfig(file, KConfig::SimpleConfig);
            KConfigGroup(config, QStringLiteral("Streaming")).writeEntry("MaxBitRate", 100);
            config->sync();
        }
        CoreApp app;
        startCoreApp(app, file);
        QCOMPARE(app.playback->maxStreamBitRateValue(), 0);
    }

    void replayGainKeepsItsDefaultsWithoutAFile()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        CoreApp app;
        startCoreApp(app, dir.filePath(QStringLiteral("rc")));

        auto *rg = app.playback->getReplayGain();
        QCOMPARE(rg->modeValue(), static_cast<int>(ReplayGainSettings::Mode::Auto));
        QCOMPARE(rg->preampValue(), 0.0);
        QCOMPARE(rg->fallbackValue(), 0.0);
        QVERIFY(rg->preventValue());
    }

    void aStoredReplayGainModeStaysAsItIs()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            KSharedConfig::Ptr config = KSharedConfig::openConfig(file, KConfig::SimpleConfig);
            KConfigGroup(config, QStringLiteral("ReplayGain")).writeEntry("Mode", QStringLiteral("off"));
            config->sync();
        }
        CoreApp app;
        startCoreApp(app, file);
        QCOMPARE(app.playback->getReplayGain()->modeValue(), static_cast<int>(ReplayGainSettings::Mode::Off));
    }

    void queueOptionsKeepTheirDefaultsWithoutAFile()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        CoreApp app;
        startCoreApp(app, dir.filePath(QStringLiteral("rc")));
        QVERIFY(app.playback->restoreQueueValue());
        QCOMPARE(app.playback->queueWriteIntervalValue(), 15);
    }

    void remembersTheQueueOptions()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            CoreApp app;
            startCoreApp(app, file);
            app.playback->setRestoreQueue(false);
            app.playback->setQueueWriteInterval(30);
        }
        CoreApp app;
        startCoreApp(app, file);
        QVERIFY(!app.playback->restoreQueueValue());
        QCOMPARE(app.playback->queueWriteIntervalValue(), 30);
    }

    void aStoredWriteIntervalThatIsNotAllowedGivesTheDefault()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            KSharedConfig::Ptr config = KSharedConfig::openConfig(file, KConfig::SimpleConfig);
            KConfigGroup(config, QStringLiteral("Queue")).writeEntry("WriteInterval", 7);
            config->sync();
        }
        CoreApp app;
        startCoreApp(app, file);
        QCOMPARE(app.playback->queueWriteIntervalValue(), 15);
        app.playback->setQueueWriteInterval(0);
        QCOMPARE(app.playback->queueWriteIntervalValue(), 15);
    }

    void everyPageGoesBackToItsDefaults()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            CoreApp app;
            startCoreApp(app, file);
            QVERIFY(!app.lyrics->lookupOnLrclibValue());
            app.lyrics->setLookupOnLrclib(true);
            QVERIFY(app.settings->lookupOnLrclib());

            app.playback->setRestoreQueue(false);
            app.settings->setCloseToTray(true);
            app.settings->setArtistImages(true);
            app.settings->setArtistInfo(true);
            app.settings->setDynamicTheme(true);
            app.playback->setQueueWriteInterval(60);
            app.scrobbler->setEnabled(false);
            app.scrobbler->setPrivateMode(true);
            app.settings->setNotifyOnSongChange(false);
            app.settings->setNotifyGroupEvents(false);
            app.playback->setMaxStreamBitRate(128);
            app.playback->setCrossfadeSeconds(6);
            app.playback->getReplayGain()->setMode(0);
            app.playback->getReplayGain()->setPreampDb(3.0);

            QTRY_VERIFY_WITH_TIMEOUT(!app.settings->scrobbleEnabled(), kWaitMs);
            QTRY_VERIFY_WITH_TIMEOUT(app.settings->scrobblePrivateMode(), kWaitMs);
            QTRY_COMPARE_WITH_TIMEOUT(app.settings->replayGainMode(), 0, kWaitMs);

            // A page resets only its own options.
            app.settings->resetGeneral();
            QVERIFY(app.playback->restoreQueueValue());
            QVERIFY(!app.settings->closeToTrayValue());
            QVERIFY(!app.settings->artistImagesValue());
            QVERIFY(!app.settings->artistInfoValue());
            QVERIFY(!app.settings->dynamicThemeValue());
            QCOMPARE(app.playback->queueWriteIntervalValue(), 60);
            QVERIFY(!app.scrobbler->property("enabled").toBool());
            QVERIFY(!app.settings->notifyOnSongChangeValue());
            QCOMPARE(app.playback->maxStreamBitRateValue(), 128);
            QCOMPARE(app.playback->crossfadeSecondsValue(), 6);

            app.settings->resetPlayback();
            QVERIFY(app.settings->notifyOnSongChangeValue());
            QVERIFY(app.settings->notifyGroupEventsValue());
            QCOMPARE(app.playback->queueWriteIntervalValue(), 15);
            QTRY_VERIFY_WITH_TIMEOUT(app.scrobbler->property("enabled").toBool(), kWaitMs);
            QTRY_VERIFY_WITH_TIMEOUT(!app.scrobbler->property("privateMode").toBool(), kWaitMs);
            QVERIFY(!app.lyrics->lookupOnLrclibValue());
            QCOMPARE(app.playback->maxStreamBitRateValue(), 128);
            QCOMPARE(app.playback->crossfadeSecondsValue(), 6);

            app.settings->resetAudio();
            QCOMPARE(app.playback->maxStreamBitRateValue(), 0);
            QCOMPARE(app.playback->crossfadeSecondsValue(), 0);
            QCOMPARE(app.playback->getReplayGain()->modeValue(), static_cast<int>(ReplayGainSettings::Mode::Auto));
            QCOMPARE(app.playback->getReplayGain()->preampValue(), 0.0);
        }
        // The defaults are in the file too.
        CoreApp app;
        startCoreApp(app, file);
        QVERIFY(app.playback->restoreQueueValue());
        QCOMPARE(app.playback->queueWriteIntervalValue(), 15);
        QCOMPARE(app.playback->maxStreamBitRateValue(), 0);
        QCOMPARE(app.playback->crossfadeSecondsValue(), 0);
        QCOMPARE(app.playback->getReplayGain()->modeValue(), static_cast<int>(ReplayGainSettings::Mode::Auto));
    }

    void remembersReplayGain()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            CoreApp app;
            startCoreApp(app, file);
            auto *rg = app.playback->getReplayGain();
            rg->setMode(static_cast<int>(ReplayGainSettings::Mode::Auto));
            rg->setPreampDb(-2.5);
            rg->setFallbackDb(-7.0);
            rg->setPreventClipping(false);
            QTRY_COMPARE_WITH_TIMEOUT(app.settings->replayGainPreampDb(), -2.5, kWaitMs);
            QTRY_COMPARE_WITH_TIMEOUT(app.settings->replayGainFallbackDb(), -7.0, kWaitMs);
            QTRY_VERIFY_WITH_TIMEOUT(!app.settings->replayGainPreventClipping(), kWaitMs);
            // CoreApp destructor calls shutdown() which flushes pending writes.
        }
        CoreApp app;
        startCoreApp(app, file);
        auto *rg = app.playback->getReplayGain();
        QCOMPARE(rg->modeValue(), static_cast<int>(ReplayGainSettings::Mode::Auto));
        QCOMPARE(rg->preampValue(), -2.5);
        QCOMPARE(rg->fallbackValue(), -7.0);
        QVERIFY(!rg->preventValue());
    }

    void replayGainIsWrittenAfterAShortDelay()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        CoreApp app;
        startCoreApp(app, file);
        app.playback->getReplayGain()->setMode(static_cast<int>(ReplayGainSettings::Mode::Album));
        QTRY_VERIFY_WITH_TIMEOUT(app.settings->hasPendingWrites(), kWaitMs);
        KSharedConfig::Ptr second = KSharedConfig::openConfig(file, KConfig::SimpleConfig);
        QTRY_VERIFY_WITH_TIMEOUT((second->reparseConfiguration(), KConfigGroup(second, QStringLiteral("ReplayGain")).readEntry("Mode", QString()) == QStringLiteral("album")), 5000);
    }

    void replayGainIgnoresBadValues()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            KSharedConfig::Ptr config = KSharedConfig::openConfig(file, KConfig::SimpleConfig);
            KConfigGroup group(config, QStringLiteral("ReplayGain"));
            group.writeEntry("Mode", QStringLiteral("loud"));
            group.writeEntry("Preamp", 99.0);
            group.writeEntry("Fallback", -99.0);
            config->sync();
        }
        CoreApp app;
        startCoreApp(app, file);
        auto *rg = app.playback->getReplayGain();
        QCOMPARE(rg->modeValue(), static_cast<int>(ReplayGainSettings::Mode::Off));
        QCOMPARE(rg->preampValue(), ReplayGainSettings::kMaxPreampDb);
        QCOMPARE(rg->fallbackValue(), ReplayGainSettings::kMinFallbackDb);
    }

    void defaults()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        Settings settings;
        initSettings(settings, dir.filePath(QStringLiteral("rc")));
        QVERIFY(!settings.sidePanelVisibleValue());
        QVERIFY(settings.sidePanelModuleValue().isEmpty());
        QVERIFY(!settings.queueClockTimesValue());
        QVERIFY(settings.notifyOnSongChangeValue());
        QVERIFY(settings.notifyGroupEventsValue());
    }

    void remembersTheSidePanel()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            Settings settings;
            initSettings(settings, file);
            QSignalSpy visibleSpy(&settings, &Settings::sidePanelVisibleChanged);
            QSignalSpy moduleSpy(&settings, &Settings::sidePanelModuleChanged);
            settings.setSidePanelVisible(true);
            settings.setSidePanelVisible(true);
            settings.setSidePanelModule(QStringLiteral("nowplaying"));
            QSignalSpy widthSpy(&settings, &Settings::columnWidthChanged);
            QCOMPARE(settings.columnWidth(QStringLiteral("SidePanel")), 0);
            settings.setColumnWidth(QStringLiteral("SidePanel"), 420);
            settings.setColumnWidth(QStringLiteral("SidePanel"), 420);
            settings.setColumnWidth(QStringLiteral("Sidebar"), 300);
            settings.setColumnWidth(QStringLiteral("Sidebar"), -5);
            settings.setColumnWidth(QString(), 100);
            QCOMPARE(settings.columnWidth(QStringLiteral("Sidebar")), 0);
            QCOMPARE(widthSpy.size(), 3);
            QCOMPARE(visibleSpy.size(), 1);
            QCOMPARE(moduleSpy.size(), 1);
        }
        Settings settings;
        initSettings(settings, file);
        QVERIFY(settings.sidePanelVisibleValue());
        QCOMPARE(settings.sidePanelModuleValue(), QStringLiteral("nowplaying"));
        QCOMPARE(settings.columnWidth(QStringLiteral("SidePanel")), 420);
        QCOMPARE(settings.columnWidth(QStringLiteral("Sidebar")), 0);
    }

    void theSortOrderOfEachKindOfListIsStoredAndIsEmptyByDefault()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            Settings settings;
            initSettings(settings, file);
            QVERIFY(settings.getAlbumsSort().isEmpty());
            QVERIFY(settings.getArtistsSort().isEmpty());
            QVERIFY(settings.getSongsSort().isEmpty());
            QVERIFY(settings.getPlaylistsSort().isEmpty());
            QVERIFY(settings.getHistorySort().isEmpty());
            QSignalSpy albums(&settings, &Settings::albumsSortChanged);
            QSignalSpy songs(&settings, &Settings::songsSortChanged);
            settings.setAlbumsSort(SortSpec{SortField::Year, true});
            settings.setAlbumsSort(SortSpec{SortField::Year, true});
            settings.setArtistsSort(SortSpec{SortField::Plays, false});
            settings.setSongsSort(SortSpec{SortField::Duration, true});
            settings.setPlaylistsSort(SortSpec{SortField::Changed, true});
            QSignalSpy history(&settings, &Settings::historySortChanged);
            settings.setHistorySort(SortSpec{SortField::Time, false});
            settings.setHistorySort(SortSpec{SortField::Time, false});
            QCOMPARE(history.size(), 1);
            QCOMPARE(albums.size(), 1);
            QCOMPARE(songs.size(), 1);
            QCOMPARE(settings.getSongsSort(), (SortSpec{SortField::Duration, true}));
            QCOMPARE(settings.getAlbumsSort(), (SortSpec{SortField::Year, true}));
        }
        Settings settings;
        initSettings(settings, file);
        QCOMPARE(settings.getAlbumsSort(), (SortSpec{SortField::Year, true}));
        QCOMPARE(settings.getArtistsSort(), (SortSpec{SortField::Plays, false}));
        QCOMPARE(settings.getSongsSort(), (SortSpec{SortField::Duration, true}));
        QCOMPARE(settings.getPlaylistsSort(), (SortSpec{SortField::Changed, true}));
        QCOMPARE(settings.getHistorySort(), (SortSpec{SortField::Time, false}));
    }

    /// The Rust object has the contract of the C++ class (AppSettings.json).
    void theContractOfAppSettingsStaysTheSame()
    {
        QFile file(QStringLiteral(ARAEPLAY_CONTRACT_DIR "/AppSettings.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "AppSettings.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        const QByteArray actualText = QJsonDocument(Testing::dumpContract(Settings::staticMetaObject)).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }
};

QTEST_GUILESS_MAIN(TestAppSettingsRs)
#include "tst_appsettings_rs.moc"
