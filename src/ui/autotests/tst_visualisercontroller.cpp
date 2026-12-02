// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_visualisercontroller.cpp to the Rust object VisualiserController (crate flutterplay_desktop, module
// visualiser). The case names are the names of the C++ test. The core runs with the scripted audio player, as in the application.
//
// DIFFERENCES FROM tst_visualisercontroller.cpp:
//  - The C++ test reads the player (MpvPlayer::analysisEnabled). The Rust object sends commands to the core, so the test reads the
//    scripted player (scripted_analysis_enabled) and waits for it (QTRY).
//  - filterFollowsActivePlayerSwap swaps the decks with a real crossfade of the scripted players. The C++ test emits the signal
//    activePlayerChanged by hand. The move of the filter in the controller of the core is also a case of the Rust crate flutterplay_playback
//    (tests/crossfade.rs, the_measurement_follows_the_active_deck).
//  - The timer is a thread of the object, not a QTimer. The cases that wait for the timer use the real time, as the C++ cases do.
//  - Two cases are new: the levels of the player reach the picture, and the contract of the type.
#include "flutterplay_desktop/src/backend.cxxqt.h"
#include "flutterplay_desktop/src/play_queue_model.cxxqt.h"
#include "flutterplay_desktop/src/playback.cxxqt.h"
#include "flutterplay_desktop/src/playback_modes.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "flutterplay_desktop/src/visualiser.cxxqt.h"
#include "testing/fakenavidrome.h"
#include "testing/metaobjectdump.h"
#include "ui/shim/enums.h"
#include "ui/shim/recordsdata.h"
#include "ui/shim/visualiserparts.h"

#include <KConfigGroup>
#include <KLocalizedString>

#include <QColor>
#include <QDir>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <memory>
#include <string>

using namespace Flutterplay;
using namespace Flutterplay::Testing;

namespace
{
constexpr int waitMs = 15'000;
constexpr int kStyleCount = 10;
constexpr int kBars = 32;

Rust::LevelFrame silentFrame()
{
    Rust::LevelFrame frame{};
    frame.band_db.fill(-120.0F);
    return frame;
}

Rust::LevelFrame loudFrame()
{
    Rust::LevelFrame frame = silentFrame();
    frame.band_db[8] = -20.0F;
    frame.minimum = -0.5F;
    frame.maximum = 0.5F;
    return frame;
}

Song song(const QString &id, qint64 durationMs)
{
    Song result;
    result.id = id;
    result.title = id;
    result.albumId = QStringLiteral("al0-0");
    result.durationMs = durationMs;
    return result;
}
} // namespace

class TestVisualiserControllerRs : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_config;
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    int m_counter = 0;
    ::rust::Box<TestWallet> m_wallet = new_test_wallet();

    struct Fixture {
        std::unique_ptr<Backend> session;
        std::unique_ptr<QObject> owner = std::make_unique<QObject>();
        Rust::VisualiserController *visualiser = nullptr;
    };

    QString newConfigPath() const
    {
        return m_config.filePath(QStringLiteral("rc%1").arg(m_counter));
    }

    /// Start the core with the scripted player and make the visualiser of the configuration file. The core needs no server.
    void makeFixture(const QString &path, Fixture &f)
    {
        stop_test_app();
        const std::string data = m_data.path().toStdString();
        const std::string cache = m_cache.path().toStdString();
        prepare_test_app_scripted(::rust::Str(data), ::rust::Str(cache), *m_wallet);
        f.session = std::make_unique<Backend>();
        f.session->start();
        f.visualiser = Shim::makeVisualiserController(KSharedConfig::openConfig(path, KConfig::SimpleConfig), f.owner.get());
    }

    static bool propertyBool(const Fixture &f, const char *name)
    {
        return f.visualiser->property(name).toBool();
    }

    static int propertyInt(const Fixture &f, const char *name)
    {
        return f.visualiser->property(name).toInt();
    }

    static QColor propertyColour(const Fixture &f, const char *name)
    {
        return f.visualiser->property(name).value<QColor>();
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
        QVERIFY(m_config.isValid());
        QVERIFY(m_data.isValid());
        QVERIFY(m_cache.isValid());
    }

    void init()
    {
        ++m_counter;
        stop_test_app();
        QDir(m_data.path()).removeRecursively();
        QDir(m_cache.path()).removeRecursively();
    }

    void cleanup()
    {
        stop_test_app();
    }

    void defaultsAreOffWithTheThemeColour()
    {
        Fixture f;
        makeFixture(newConfigPath(), f);
        QVERIFY(!propertyBool(f, "enabled"));
        QCOMPARE(propertyInt(f, "style"), 0);
        QCOMPARE(propertyInt(f, "colourMode"), static_cast<int>(VisualiserEnums::ThemeColour));
        QVERIFY(!propertyBool(f, "gradient"));
        QVERIFY(propertyColour(f, "customColour").isValid());
        QVERIFY(!propertyBool(f, "watching"));
        QVERIFY(!f.visualiser->filterActive());
        QVERIFY(!f.visualiser->running());
        QVERIFY(f.visualiser->barsSilent());
        QVERIFY(propertyBool(f, "showInBottomBarBackdrop"));
        QVERIFY(!propertyBool(f, "showInBottomBarStrip"));
        QCOMPARE(f.visualiser->property("styleNames").toStringList().size(), kStyleCount);
    }

    void theSettingsComeBackAfterARestart()
    {
        const QString path = newConfigPath();
        {
            Fixture f;
            makeFixture(path, f);
            f.visualiser->setProperty("enabled", true);
            f.visualiser->setProperty("style", 2);
            f.visualiser->setProperty("colourMode", static_cast<int>(VisualiserEnums::CustomColour));
            f.visualiser->setProperty("customColour", QColor(0x12, 0x34, 0x56));
            f.visualiser->setProperty("gradient", true);
            f.visualiser->setProperty("secondColour", QColor(0xab, 0xcd, 0xef));
        }
        Fixture f;
        makeFixture(path, f);
        QVERIFY(propertyBool(f, "enabled"));
        QCOMPARE(propertyInt(f, "style"), 2);
        QCOMPARE(propertyInt(f, "colourMode"), static_cast<int>(VisualiserEnums::CustomColour));
        QCOMPARE(propertyColour(f, "customColour"), QColor(0x12, 0x34, 0x56));
        QVERIFY(propertyBool(f, "gradient"));
        QCOMPARE(propertyColour(f, "secondColour"), QColor(0xab, 0xcd, 0xef));
        // The view state is not stored.
        QVERIFY(!propertyBool(f, "watching"));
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
        Fixture f;
        makeFixture(path, f);
        QCOMPARE(propertyInt(f, "style"), kStyleCount - 1);
        QCOMPARE(propertyInt(f, "colourMode"), 0);
        QVERIFY(propertyColour(f, "customColour").isValid());
    }

    void theStyleGoesRoundAndIgnoresWrongNumbers()
    {
        Fixture f;
        makeFixture(newConfigPath(), f);
        QSignalSpy changed(f.visualiser, SIGNAL(changed()));
        for (int step = 1; step < kStyleCount; ++step) {
            f.visualiser->nextStyle();
            QCOMPARE(propertyInt(f, "style"), step);
        }
        f.visualiser->nextStyle();
        QCOMPARE(propertyInt(f, "style"), 0);
        f.visualiser->setProperty("style", kStyleCount + 5);
        f.visualiser->setProperty("style", -1);
        QCOMPARE(propertyInt(f, "style"), 0);
        QCOMPARE(changed.size(), kStyleCount);
        QVERIFY(!f.visualiser->property("styleName").toString().isEmpty());
    }

    void aColourThatIsNotValidIsIgnored()
    {
        Fixture f;
        makeFixture(newConfigPath(), f);
        const QColor before = propertyColour(f, "customColour");
        f.visualiser->setProperty("customColour", QColor());
        f.visualiser->setProperty("secondColour", QColor());
        QCOMPARE(propertyColour(f, "customColour"), before);
    }

    void theFilterIsInTheChainOnlyWhenTheVisualiserIsOnAndShown()
    {
        Fixture f;
        makeFixture(newConfigPath(), f);
        f.visualiser->setProperty("watching", true);
        QVERIFY(!f.visualiser->filterActive()); // The switch is off.
        f.visualiser->setProperty("enabled", true);
        QVERIFY(f.visualiser->filterActive());
        QTRY_VERIFY_WITH_TIMEOUT(scripted_analysis_enabled(), waitMs);
        f.visualiser->setProperty("watching", false); // The window is minimised.
        QVERIFY(!f.visualiser->filterActive());
        QTRY_VERIFY_WITH_TIMEOUT(!scripted_analysis_enabled(), waitMs);
        f.visualiser->setProperty("watching", true);
        QVERIFY(f.visualiser->filterActive());
        QTRY_VERIFY_WITH_TIMEOUT(scripted_analysis_enabled(), waitMs);
        f.visualiser->setProperty("enabled", false);
        QVERIFY(!f.visualiser->filterActive());
        QTRY_VERIFY_WITH_TIMEOUT(!scripted_analysis_enabled(), waitMs);
    }

    void noTimerRunsWhileNothingPlays()
    {
        Fixture f;
        makeFixture(newConfigPath(), f);
        f.visualiser->setProperty("enabled", true);
        f.visualiser->setProperty("watching", true);
        QVERIFY(!f.visualiser->running());
    }

    void theBarsFallToZeroAfterThePlaybackStopsAndTheTimerStops()
    {
        Fixture f;
        makeFixture(newConfigPath(), f);
        f.visualiser->setProperty("enabled", true);
        f.visualiser->setProperty("watching", true);
        for (int step = 0; step < 20; ++step) {
            f.visualiser->applyFrame(loudFrame(), 0.033);
        }
        QVERIFY(f.visualiser->barHeights().at(8) > 0.8F);
        QVERIFY(!f.visualiser->waveformSilent());
        QVERIFY(f.visualiser->running()); // Nothing plays, so the timer lets the picture fall.
        QSignalSpy frames(f.visualiser, SIGNAL(frameChanged()));
        QTRY_VERIFY_WITH_TIMEOUT(!f.visualiser->running(), 8000);
        QVERIFY(frames.size() > 5);
        QVERIFY(f.visualiser->barsSilent());
        QVERIFY(f.visualiser->waveformSilent());
        // The picture stays still after the timer stopped.
        const auto count = frames.size();
        QTest::qWait(150);
        QCOMPARE(frames.size(), count);
    }

    void hidingTheVisualiserClearsThePictureAndStopsTheTimer()
    {
        Fixture f;
        makeFixture(newConfigPath(), f);
        f.visualiser->setProperty("enabled", true);
        f.visualiser->setProperty("watching", true);
        f.visualiser->applyFrame(loudFrame(), 0.5);
        QVERIFY(f.visualiser->running());
        f.visualiser->setProperty("watching", false);
        QVERIFY(!f.visualiser->running());
        QVERIFY(f.visualiser->barsSilent());
        QVERIFY(f.visualiser->waveformSilent());
    }

    void aFrameWhileHiddenDoesNotStartTheTimer()
    {
        Fixture f;
        makeFixture(newConfigPath(), f);
        f.visualiser->setProperty("enabled", true);
        f.visualiser->applyFrame(loudFrame(), 0.5);
        QVERIFY(!f.visualiser->running());
    }

    void reducedMotionSlowsTheTimer()
    {
        Fixture f;
        makeFixture(newConfigPath(), f);
        f.visualiser->setProperty("reducedMotion", true);
        QVERIFY(propertyBool(f, "reducedMotion"));
        f.visualiser->setProperty("enabled", true);
        f.visualiser->setProperty("watching", true);
        f.visualiser->applyFrame(loudFrame(), 0.5);
        QSignalSpy frames(f.visualiser, SIGNAL(frameChanged()));
        QTest::qWait(1100);
        // The interval is 250 ms: at most 5 pictures in 1.1 seconds, not 33.
        QVERIFY(frames.size() <= 5);
        QVERIFY(frames.size() >= 2);
    }

    void aReadableColourHasTheContrast()
    {
        Fixture f;
        makeFixture(newConfigPath(), f);
        const QColor background(250, 250, 250);
        const QColor yellow(255, 235, 59);
        const QColor adjusted = f.visualiser->readable(yellow, background);
        QVERIFY(theme_contrast_ratio(adjusted.rgb(), background.rgb()) >= 3.0);
        QCOMPARE(f.visualiser->readable(QColor(0, 0, 0), background), QColor(0, 0, 0));
    }

    void resetGoesBackToTheDefaultsAndKeepsTheSwitch()
    {
        Fixture f;
        makeFixture(newConfigPath(), f);
        f.visualiser->setProperty("enabled", true);
        f.visualiser->setProperty("style", 2);
        f.visualiser->setProperty("colourMode", static_cast<int>(VisualiserEnums::CustomColour));
        f.visualiser->setProperty("gradient", true);
        f.visualiser->resetToDefaults();
        QVERIFY(propertyBool(f, "enabled"));
        QCOMPARE(propertyInt(f, "style"), 0);
        QCOMPARE(propertyInt(f, "colourMode"), 0);
        QVERIFY(!propertyBool(f, "gradient"));
    }

    void filterFollowsActivePlayerSwap()
    {
        FakeNavidrome server(1, 2, 3);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(newConfigPath(), f);
        f.session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        f.session->confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(f.session->getState(), Backend::BackendState::Ready, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!f.session->getSyncing(), 30'000);
        Rust::Playback playback;
        playback.getQueue()->followUpdates();
        playback.getQueue()->getModes()->followUpdates();
        playback.setCrossfadeSeconds(2);

        f.visualiser->setProperty("enabled", true);
        f.visualiser->setProperty("watching", true);
        QTRY_VERIFY_WITH_TIMEOUT(scripted_analysis_enabled(), waitMs);
        QVERIFY(!scripted_secondary_analysis_enabled());

        // Two songs of the fake server (200 seconds each). Near the end of the first song the crossfade of 2 seconds starts, and the
        // second player becomes the active player.
        QVariantList songs;
        for (const QString &id : {QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1")}) {
            songs.append(QVariant::fromValue(song(id, 200'000)));
        }
        playback.playSongList(songs);
        QTRY_VERIFY_WITH_TIMEOUT(playback.getController()->property("playing").toBool(), waitMs);
        scripted_set_position(199'000);
        QTRY_VERIFY_WITH_TIMEOUT(scripted_secondary_analysis_enabled(), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!scripted_analysis_enabled(), waitMs);
        QVERIFY(f.visualiser->filterActive());
    }

    /// New case: the levels that the player measures arrive at the object and show in the picture after the display delay.
    void theLevelsOfThePlayerReachThePicture()
    {
        FakeNavidrome server(1, 2, 3);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(newConfigPath(), f);
        f.session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        f.session->confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(f.session->getState(), Backend::BackendState::Ready, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!f.session->getSyncing(), 30'000);
        Rust::Playback playback;
        playback.getQueue()->followUpdates();
        playback.getQueue()->getModes()->followUpdates();
        f.visualiser->setProperty("enabled", true);
        f.visualiser->setProperty("watching", true);
        QVariantList songs;
        songs.append(QVariant::fromValue(song(QStringLiteral("s0-0-0"), 200'000)));
        playback.playSongList(songs);
        QTRY_VERIFY_WITH_TIMEOUT(playback.getController()->property("playing").toBool(), waitMs);
        // A song plays, so the timer runs and asks for the levels.
        QTRY_VERIFY_WITH_TIMEOUT(f.visualiser->running(), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(scripted_analysis_requests() > 0, waitMs);
        QVERIFY(f.visualiser->barsSilent());
        scripted_push_levels(8, -20.0F, -0.5F, 0.5F);
        QTRY_VERIFY_WITH_TIMEOUT(f.visualiser->barHeights().at(8) > 0.0F, waitMs);
        QVERIFY(!f.visualiser->waveformSilent());
    }

    /// New case: the Rust object has the contract of the C++ class (VisualiserController.json).
    void theContractOfVisualiserControllerStaysTheSame()
    {
        QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/VisualiserController.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "VisualiserController.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        const QByteArray actualText = QJsonDocument(dumpContract(Rust::VisualiserController::staticMetaObject, &VisualiserEnums::staticMetaObject)).toJson();
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }
};

QTEST_GUILESS_MAIN(TestVisualiserControllerRs)
#include "tst_visualisercontroller.moc"
