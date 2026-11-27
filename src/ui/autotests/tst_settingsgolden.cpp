// SPDX-License-Identifier: GPL-3.0-or-later
// Cross test of the settings file using Rust objects and KConfig. The golden files live in rust/crates/flutterplay-settings/tests/golden.
// The test uses a temporary XDG_CONFIG_HOME. It never touches the real settings file or overwrites the golden files.
#include "flutterplay_desktop/src/app_settings.cxxqt.h"
#include "flutterplay_desktop/src/app_shortcuts.cxxqt.h"
#include "flutterplay_desktop/src/backend.cxxqt.h"
#include "flutterplay_desktop/src/equalizer.cxxqt.h"
#include "flutterplay_desktop/src/lyrics.cxxqt.h"
#include "flutterplay_desktop/src/playback.cxxqt.h"
#include "flutterplay_desktop/src/replay_gain.cxxqt.h"
#include "flutterplay_desktop/src/scrobbler.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "ui/shim/shortcutparts.h"
#include "ui/shim/sortspec.h"

#include <KConfig>
#include <KConfigGroup>
#include <KLocalizedString>
#include <KSharedConfig>

#include <QDir>
#include <QFile>
#include <QPoint>
#include <QStandardPaths>
#include <QTemporaryDir>
#include <QTest>
#include <QVariantMap>

#include <clocale>
#include <memory>
#include <string>

using namespace Flutterplay;
using namespace Flutterplay::Testing;

namespace
{
const QString kFileName = QStringLiteral("flutterplayrc");
const QString kEscapesGroup = QStringLiteral("Escapes");
const QString kKConfigWritten = QStringLiteral("kconfig_cpp_written.ini");
const QString kRustWritten = QStringLiteral("rust_written.ini");

constexpr int kReplayGainTrack = 1;
constexpr int kWaitMs = 15'000;

void writeEscapesGroup(const KSharedConfig::Ptr &cfg)
{
    KConfigGroup escapes(cfg, kEscapesGroup);
    escapes.writeEntry(QStringLiteral("lead"), QStringLiteral(" a "));
    escapes.writeEntry(QStringLiteral("tab"), QStringLiteral("a\tb"));
    escapes.writeEntry(QStringLiteral("eq"), QStringLiteral("x=y"));
    escapes.writeEntry(QStringLiteral("bs"), QStringLiteral("a\\b"));
    escapes.writeEntry(QStringLiteral("list"), QStringList{QStringLiteral("a,b"), QStringLiteral("c\\d"), QString()});
    escapes.writeEntry(QStringLiteral("small"), 0.0001);
    escapes.writeEntry(QStringLiteral("odd"), 0.1 + 0.2);
    escapes.writeEntry(QStringLiteral(" k "), QStringLiteral("v"));
    escapes.writeEntry(QStringLiteral("[k]"), QStringLiteral("v"));
    escapes.writeEntry(QStringLiteral("a=b"), QStringLiteral("v"));
    cfg->sync();
}

void verifyEscapesGroup(const KSharedConfig::Ptr &cfg)
{
    const KConfigGroup escapes(cfg, kEscapesGroup);
    QCOMPARE(escapes.readEntry(QStringLiteral("lead"), QString()), QStringLiteral(" a "));
    QCOMPARE(escapes.readEntry(QStringLiteral("tab"), QString()), QStringLiteral("a\tb"));
    QCOMPARE(escapes.readEntry(QStringLiteral("eq"), QString()), QStringLiteral("x=y"));
    QCOMPARE(escapes.readEntry(QStringLiteral("bs"), QString()), QStringLiteral("a\\b"));
    QCOMPARE(escapes.readEntry(QStringLiteral("list"), QStringList()),
             (QStringList{QStringLiteral("a,b"), QStringLiteral("c\\d"), QString()}));
    QCOMPARE(escapes.readEntry(QStringLiteral("small"), 0.0), 0.0001);
    QCOMPARE(escapes.readEntry(QStringLiteral("odd"), 0.0), 0.1 + 0.2);
    QCOMPARE(escapes.readEntry(QStringLiteral(" k "), QString()), QStringLiteral("v"));
    QCOMPARE(escapes.readEntry(QStringLiteral("[k]"), QString()), QStringLiteral("v"));
    QCOMPARE(escapes.readEntry(QStringLiteral("a=b"), QString()), QStringLiteral("v"));
}
} // namespace

class TestSettingsGoldenRs : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_configHome;
    std::unique_ptr<QTemporaryDir> m_data;
    std::unique_ptr<QTemporaryDir> m_cache;
    ::rust::Box<TestWallet> m_wallet = new_test_wallet();

    struct CoreApp {
        std::unique_ptr<Backend> session;
        std::unique_ptr<Rust::Playback> playback;
        std::unique_ptr<Rust::Scrobbler> scrobbler;
        std::unique_ptr<Rust::LyricsController> lyrics;
        std::unique_ptr<Rust::AppSettings> settings;

        ~CoreApp()
        {
            if (settings) {
                settings->unbindScrobbler();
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

    QString settingsPath() const
    {
        return m_configHome.filePath(kFileName);
    }

    KSharedConfig::Ptr config() const
    {
        return KSharedConfig::openConfig(kFileName, KConfig::NoGlobals);
    }

    static QString goldenPath(const QString &name)
    {
        return QStringLiteral(FLUTTERPLAY_SETTINGS_GOLDEN_DIR) + QLatin1Char('/') + name;
    }

    void startCoreApp(CoreApp &app, const QString &configFile)
    {
        stop_test_app();
        m_data = std::make_unique<QTemporaryDir>();
        m_cache = std::make_unique<QTemporaryDir>();
        QVERIFY(m_data->isValid());
        QVERIFY(m_cache->isValid());
        const std::string data = m_data->path().toStdString();
        const std::string cache = m_cache->path().toStdString();
        prepare_test_app(::rust::Str(data), ::rust::Str(cache), *m_wallet);

        app.session = std::make_unique<Backend>();
        app.playback = std::make_unique<Rust::Playback>();
        app.scrobbler = std::make_unique<Rust::Scrobbler>();
        app.lyrics = std::make_unique<Rust::LyricsController>();
        app.settings = std::make_unique<Rust::AppSettings>();

        app.settings->setConfigPath(configFile);
        app.settings->load();
        app.settings->bindCore();
        app.settings->bindPlayback(app.playback.get());
        app.settings->bindLyrics(app.lyrics.get());
        app.settings->bindScrobbler(app.scrobbler.get());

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
        QTest::qWait(100);
    }

    static void verifyRustReadsExpectedValues(CoreApp &app, const KSharedConfig::Ptr &cfg)
    {
        Rust::AppSettings &settings = *app.settings;
        QVERIFY(settings.sidePanelVisibleValue());
        QCOMPARE(settings.sidePanelModuleValue(), QStringLiteral("queue"));
        QVERIFY(settings.queueClockTimesValue());
        QVERIFY(settings.closeToTrayValue());
        QVERIFY(settings.artistImagesValue());
        QVERIFY(!settings.artistInfoValue());
        QVERIFY(settings.dynamicThemeValue());
        QVERIFY(!settings.notifyOnSongChangeValue());
        QVERIFY(settings.notifyGroupEventsValue());
        QCOMPARE(settings.getAlbumsSort(), (SortSpec{QStringLiteral("name"), true}));
        QVERIFY(settings.miniPlayerOpenValue());
        QVERIFY(settings.miniPlayerKeepOnTopValue());
        QCOMPARE(settings.miniPlayerWidthValue(), 320);
        QCOMPARE(settings.miniPlayerPositionValue(), QPoint(40, 60));
        QVERIFY(settings.miniPlayerHasPositionValue());
        QCOMPARE(settings.columnWidth(QStringLiteral("Title")), 240);
        QCOMPARE(settings.offlineStorageDirectory(), QStringLiteral("/data/music cache"));
        QCOMPARE(settings.offlineQualityKey(), QStringLiteral("original"));
        QVERIFY(settings.offlineStorageChosen());
        QVERIFY(settings.manualOffline());

        Rust::Equalizer *eq = app.playback->getEqualizer();
        QVERIFY(eq->enabledValue());
        QVERIFY(!eq->autoHeadroomValue());
        QCOMPARE(eq->preampValue(), -3.5);
        const QVariantList gains = eq->gainsList();
        QCOMPARE(gains.size(), 10);
        QCOMPARE(gains.at(0).toDouble(), 1.5);
        QCOMPARE(gains.at(9).toDouble(), -2.25);
        QVariantList userPresets;
        for (const QVariant &entry : eq->presetsList()) {
            const QVariantMap map = entry.toMap();
            if (!map.value(QStringLiteral("builtIn")).toBool()) {
                userPresets.append(map);
            }
        }
        QCOMPARE(userPresets.size(), 2);
        QCOMPARE(userPresets.at(0).toMap().value(QStringLiteral("name")).toString(), QStringLiteral("Warm"));
        QCOMPARE(userPresets.at(1).toMap().value(QStringLiteral("name")).toString(), QStringLiteral("Names = with [odd] characters"));
        QCOMPARE(settings.equalizerUserPresetCount(), 2);
        QCOMPARE(settings.equalizerUserPresetName(0), QStringLiteral("Warm"));
        QCOMPARE(settings.equalizerUserPresetPreampDb(0), 0.1);
        QCOMPARE(settings.equalizerUserPresetGainDb(0, 0), 1.5);
        QCOMPARE(settings.equalizerUserPresetName(1), QStringLiteral("Names = with [odd] characters"));
        QCOMPARE(settings.equalizerUserPresetPreampDb(1), -3.5);
        QCOMPARE(settings.equalizerUserPresetGainDb(1, 0), 1.5);
        QCOMPARE(settings.equalizerUserPresetGainDb(1, 9), -2.25);

        Rust::ReplayGain *rg = app.playback->getReplayGain();
        QCOMPARE(rg->modeValue(), kReplayGainTrack);
        QCOMPARE(rg->preampValue(), 1.5);
        QCOMPARE(rg->fallbackValue(), -0.1);
        QVERIFY(!rg->preventValue());

        QTRY_VERIFY_WITH_TIMEOUT(!app.scrobbler->property("enabled").toBool(), kWaitMs);
        QTRY_VERIFY_WITH_TIMEOUT(app.scrobbler->property("privateMode").toBool(), kWaitMs);
        QVERIFY(!settings.scrobbleEnabled());
        QVERIFY(settings.scrobblePrivateMode());

        QVERIFY(app.lyrics->lookupOnLrclibValue());
        QCOMPARE(app.playback->maxStreamBitRateValue(), 128);
        QCOMPARE(app.playback->crossfadeSecondsValue(), 3);
        QVERIFY(!app.playback->restoreQueueValue());
        QCOMPARE(app.playback->queueWriteIntervalValue(), 30);

        QObject owner;
        Rust::AppShortcuts *shortcuts = Shim::makeAppShortcuts(cfg, &owner);
        QCOMPARE(shortcuts->sequence(QStringLiteral("playPause")), QStringLiteral("Ctrl+Space"));

        verifyEscapesGroup(cfg);
    }

private Q_SLOTS:
    void initTestCase()
    {
        QVERIFY(m_configHome.isValid());
        qputenv("XDG_CONFIG_HOME", m_configHome.path().toUtf8());
        QVERIFY(QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation).startsWith(m_configHome.path()));
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
        KLocalizedString::setApplicationDomain("flutterplay");
    }

    void init()
    {
        stop_test_app();
    }

    void cleanup()
    {
        stop_test_app();
    }

    /// Both KConfig and the Rust settings objects read the file written by Rust (`rust_written.ini`).
    void kconfigReadsTheRustFile()
    {
        QFile::remove(settingsPath());
        QVERIFY(QFile::copy(goldenPath(kRustWritten), settingsPath()));
        config()->reparseConfiguration();

        CoreApp app;
        startCoreApp(app, settingsPath());
        verifyRustReadsExpectedValues(app, config());
    }

    /// Both the Rust settings objects and KConfig read the file written by C++ KConfig (`kconfig_cpp_written.ini`).
    void rustReadsTheKConfigFile()
    {
        QFile::remove(settingsPath());
        QVERIFY(QFile::copy(goldenPath(kKConfigWritten), settingsPath()));
        config()->reparseConfiguration();

        CoreApp app;
        startCoreApp(app, settingsPath());
        verifyRustReadsExpectedValues(app, config());
    }

    /// Round-trip write from Rust objects + KConfigGroup `[Escapes]` reads back cleanly with both KConfig and Rust objects.
    void rustRoundTripMatchesKConfig()
    {
        QTemporaryDir roundTripDir;
        QVERIFY(roundTripDir.isValid());
        const QString file = roundTripDir.filePath(kFileName);

        {
            CoreApp app;
            startCoreApp(app, file);
            Rust::AppSettings &settings = *app.settings;
            settings.setSidePanelVisible(true);
            settings.setSidePanelModule(QStringLiteral("queue"));
            settings.setQueueClockTimes(true);
            settings.setCloseToTray(true);
            settings.setArtistImages(true);
            settings.setArtistInfo(false);
            settings.setDynamicTheme(true);
            settings.setNotifyOnSongChange(false);
            settings.setNotifyGroupEvents(true);
            settings.setAlbumsSort(SortSpec{QStringLiteral("name"), true});
            settings.setMiniPlayerOpen(true);
            settings.setMiniPlayerKeepOnTop(true);
            settings.setMiniPlayerWidth(320);
            settings.setMiniPlayerPosition(QPoint(40, 60));
            settings.setColumnWidth(QStringLiteral("Title"), 240);
            settings.setOfflineSettings(QStringLiteral("/data/music cache"), QStringLiteral("original"), true);
            settings.setManualOffline(true);

            Rust::Equalizer *eq = app.playback->getEqualizer();
            eq->setEnabled(true);
            eq->setAutoHeadroom(false);
            eq->setPreampDb(0.1);
            eq->setGain(0, 1.5);
            QVERIFY(eq->savePreset(QStringLiteral("Warm")));
            eq->setPreampDb(-3.5);
            eq->setGain(0, 1.5);
            eq->setGain(9, -2.25);
            QVERIFY(eq->savePreset(QStringLiteral("Names = with [odd] characters")));

            Rust::ReplayGain *rg = app.playback->getReplayGain();
            rg->setMode(kReplayGainTrack);
            rg->setPreampDb(1.5);
            rg->setFallbackDb(-0.1);
            rg->setPreventClipping(false);

            app.scrobbler->setEnabled(false);
            app.scrobbler->setPrivateMode(true);
            app.lyrics->setLookupOnLrclib(true);
            app.playback->setMaxStreamBitRate(128);
            app.playback->setCrossfadeSeconds(3);
            app.playback->setRestoreQueue(false);
            app.playback->setQueueWriteInterval(30);

            QTRY_VERIFY_WITH_TIMEOUT(settings.equalizerEnabled(), kWaitMs);
            QTRY_VERIFY_WITH_TIMEOUT(!settings.equalizerAutoHeadroom(), kWaitMs);
            QTRY_COMPARE_WITH_TIMEOUT(settings.equalizerPreampDb(), -3.5, kWaitMs);
            QTRY_COMPARE_WITH_TIMEOUT(settings.equalizerGainDb(9), -2.25, kWaitMs);
            QTRY_COMPARE_WITH_TIMEOUT(settings.equalizerUserPresetCount(), 2, kWaitMs);
            QTRY_COMPARE_WITH_TIMEOUT(settings.replayGainMode(), kReplayGainTrack, kWaitMs);
            QTRY_COMPARE_WITH_TIMEOUT(settings.replayGainPreampDb(), 1.5, kWaitMs);
            QTRY_COMPARE_WITH_TIMEOUT(settings.replayGainFallbackDb(), -0.1, kWaitMs);
            QTRY_VERIFY_WITH_TIMEOUT(!settings.replayGainPreventClipping(), kWaitMs);
            QTRY_VERIFY_WITH_TIMEOUT(!settings.scrobbleEnabled(), kWaitMs);
            QTRY_VERIFY_WITH_TIMEOUT(settings.scrobblePrivateMode(), kWaitMs);
            QTRY_VERIFY_WITH_TIMEOUT(settings.manualOffline(), kWaitMs);

            settings.shutdown();
        }

        const KSharedConfig::Ptr roundTripCfg = KSharedConfig::openConfig(file, KConfig::NoGlobals);
        {
            QObject owner;
            Rust::AppShortcuts *shortcuts = Shim::makeAppShortcuts(roundTripCfg, &owner);
            shortcuts->setShortcut(QStringLiteral("playPause"), QStringLiteral("Ctrl+Space"));
        }
        writeEscapesGroup(roundTripCfg);

        roundTripCfg->reparseConfiguration();
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("SidePanel")).readEntry("Visible", false), true);
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("SidePanel")).readEntry("Module", QString()), QStringLiteral("queue"));
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("SidePanel")).readEntry("QueueClockTimes", false), true);
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("General")).readEntry("CloseToTray", false), true);
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("General")).readEntry("ArtistImages", false), true);
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("General")).readEntry("DynamicTheme", false), true);
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("Playback")).readEntry("NotifyOnSongChange", true), false);
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("Sort")).readEntry("albumsField", QString()), QStringLiteral("name"));
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("Sort")).readEntry("albumsDescending", false), true);
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("MiniPlayer")).readEntry("Open", false), true);
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("MiniPlayer")).readEntry("KeepOnTop", false), true);
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("MiniPlayer")).readEntry("Width", 0), 320);
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("MiniPlayer")).readEntry("X", 0), 40);
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("MiniPlayer")).readEntry("Y", 0), 60);
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("ColumnWidths")).readEntry("Title", 0), 240);
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("Offline")).readEntry("StorageDirectory", QString()), QStringLiteral("/data/music cache"));
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("Offline")).readEntry("Quality", QString()), QStringLiteral("original"));
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("Offline")).readEntry("StorageChosen", false), true);
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("Offline")).readEntry("ManualOffline", false), true);
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("Equalizer")).readEntry("Enabled", false), true);
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("Equalizer")).readEntry("AutoHeadroom", true), false);
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("Equalizer")).readEntry("Preamp", 0.0), -3.5);
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("Equalizer")).group(QStringLiteral("Preset0")).readEntry("Name", QString()), QStringLiteral("Warm"));
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("Equalizer")).group(QStringLiteral("Preset1")).readEntry("Name", QString()),
                 QStringLiteral("Names = with [odd] characters"));
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("ReplayGain")).readEntry("Mode", QString()), QStringLiteral("track"));
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("ReplayGain")).readEntry("Preamp", 0.0), 1.5);
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("ReplayGain")).readEntry("Fallback", 0.0), -0.1);
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("ReplayGain")).readEntry("PreventClipping", true), false);
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("Scrobbling")).readEntry("Enabled", true), false);
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("Scrobbling")).readEntry("PrivateMode", false), true);
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("Lyrics")).readEntry("LookupOnLrclib", false), true);
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("Streaming")).readEntry("MaxBitRate", 0), 128);
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("Audio")).readEntry("CrossfadeSeconds", 0), 3);
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("Queue")).readEntry("Restore", true), false);
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("Queue")).readEntry("WriteInterval", 0), 30);
        QCOMPARE(KConfigGroup(roundTripCfg, QStringLiteral("Shortcuts")).readEntry("playPause", QString()), QStringLiteral("Ctrl+Space"));

        CoreApp verifyApp;
        startCoreApp(verifyApp, file);
        verifyRustReadsExpectedValues(verifyApp, roundTripCfg);
    }
};

QTEST_GUILESS_MAIN(TestSettingsGoldenRs)
#include "tst_settingsgolden.moc"
