// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_trayicon.cpp to the Rust object TrayIcon (crate flutterplay_desktop, module tray) and CloseToTray.
// The tests use the fake server, the scripted player, a fake Tray backend, and a private session bus for the D-Bus availability check.
#include "flutterplay_desktop/src/app_settings.cxxqt.h"
#include "flutterplay_desktop/src/backend.cxxqt.h"
#include "flutterplay_desktop/src/play_queue_model.cxxqt.h"
#include "flutterplay_desktop/src/playback.cxxqt.h"
#include "flutterplay_desktop/src/playback_controller.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "flutterplay_desktop/src/tray.cxxqt.h"
#include "ui/shim/recordsdata.h"
#include "ui/shim/traywindow.h"
#include "testing/fakenavidrome.h"
#include "testing/metaobjectdump.h"
#include "ui/shim/closetotray.h"
#include "ui/shim/enums.h"

#include <KLocalizedString>

#include <QApplication>
#include <QDBusConnection>
#include <QDir>
#include <QFile>
#include <QGuiApplication>
#include <QIcon>
#include <QImage>
#include <QJsonDocument>
#include <QJsonObject>
#include <QProcess>
#include <QSignalSpy>
#include <QStandardPaths>
#include <QTemporaryDir>
#include <QTest>
#include <QWindow>

#include <clocale>
#include <memory>
#include <string>

using namespace Flutterplay;
using namespace Flutterplay::Testing;
using namespace Qt::StringLiterals;

namespace
{
constexpr int waitMs = 15'000;

/// Counts quit events of the application and blocks them so tests stay alive.
class QuitSpy : public QObject
{
public:
    QuitSpy()
    {
        QCoreApplication::instance()->installEventFilter(this);
    }
    ~QuitSpy() override
    {
        QCoreApplication::instance()->removeEventFilter(this);
    }
    int count = 0;

protected:
    bool eventFilter(QObject *, QEvent *event) override
    {
        if (event->type() == QEvent::Quit) {
            ++count;
            return true;
        }
        return false;
    }
};

Song song(int index)
{
    Song result;
    result.id = QStringLiteral("s0-0-%1").arg(index);
    result.title = QStringLiteral("Song 0000-0-0%1").arg(index);
    result.artistName = QStringLiteral("Artist 0000");
    result.albumName = QStringLiteral("Album 0000-0");
    result.durationMs = 200'000;
    return result;
}

QList<QVariant> songVariants(std::initializer_list<Song> songs)
{
    QList<QVariant> list;
    for (const Song &value : songs) {
        list.append(QVariant::fromValue(value));
    }
    return list;
}
} // namespace

class TestTrayIconRs : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    QTemporaryDir m_config;
    ::rust::Box<TestWallet> m_wallet = new_test_wallet();
    int m_configCounter = 0;

    struct Fixture {
        Fixture()
        {
            tray = std::make_unique<Rust::TrayIcon>();
            tray->fakeUse(true);
            window.resize(200, 100);
        }
        ~Fixture()
        {
            tray.reset();
            playback.reset();
            session.reset();
            stop_test_app();
        }
        std::unique_ptr<Backend> session;
        std::unique_ptr<Rust::Playback> playback;
        std::unique_ptr<Rust::TrayIcon> tray;
        QWindow window;
    };

    void startCore(FakeNavidrome &server, Fixture &f)
    {
        stop_test_app();
        const std::string data = m_data.path().toStdString();
        const std::string cache = m_cache.path().toStdString();
        prepare_test_app_scripted(::rust::Str(data), ::rust::Str(cache), *m_wallet);

        f.session = std::make_unique<Backend>();
        f.playback = std::make_unique<Rust::Playback>();
        f.playback->setRestoreQueue(false);
        // The tray steps the volume of the controller, as the C++ tray does (its constructor takes the controller).
        f.tray->bindController(f.playback->getController());
        f.session->start();
        f.session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        f.session->confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(f.session->getState(), Backend::BackendState::Ready, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!f.session->getSyncing() && f.session->getLastSyncTime().isValid(), 30'000);
    }

    static Rust::PlaybackController &controllerOf(Fixture &f)
    {
        return *f.playback->getController();
    }

    static Rust::PlayQueueModel &queueOf(Fixture &f)
    {
        return *f.playback->getQueue();
    }

    std::unique_ptr<Rust::AppSettings> makeSettings()
    {
        auto settings = std::make_unique<Rust::AppSettings>();
        settings->setConfigPath(m_config.filePath(QStringLiteral("rc%1").arg(++m_configCounter)));
        settings->load();
        return settings;
    }

private Q_SLOTS:
    /// The pixmap of the tray icon has the order alpha, red, green, blue and the size that the host asked for.
    void theIconPixmapIsArgbAtTheAskedSize()
    {
        QTemporaryDir icons;
        QVERIFY(icons.isValid());
        QImage image(8, 8, QImage::Format_ARGB32);
        image.fill(qRgba(10, 20, 30, 200));
        QVERIFY(image.save(icons.filePath(u"trayicontest.png"_s)));
        QIcon::setFallbackSearchPaths({icons.path()});

        const QByteArray bytes = Flutterplay::Shim::trayIconArgb(u"trayicontest"_s, 4);
        QCOMPARE(bytes.size(), 4 * 4 * 4);
        // Qt draws with premultiplied alpha, so a color can differ by one step after the conversion.
        const auto near = [&bytes](int index, int expected) {
            return qAbs(static_cast<quint8>(bytes[index]) - expected) <= 2;
        };
        for (int pixel = 0; pixel < 16; ++pixel) {
            QVERIFY(near(pixel * 4 + 0, 200));
            QVERIFY(near(pixel * 4 + 1, 10));
            QVERIFY(near(pixel * 4 + 2, 20));
            QVERIFY(near(pixel * 4 + 3, 30));
        }
        QVERIFY(Flutterplay::Shim::trayIconArgb(u"no-such-icon-name"_s, 4).isEmpty());
    }

    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C");
        KLocalizedString::setApplicationDomain("flutterplay");
        QVERIFY(m_data.isValid());
        QVERIFY(m_cache.isValid());
        QVERIFY(m_config.isValid());
    }

    void init()
    {
        stop_test_app();
        QDir(m_data.path()).removeRecursively();
        QDir(m_cache.path()).removeRecursively();
        m_wallet->clear();
        m_wallet->set_failure(::rust::Str(""));
        m_wallet->set_silent(false);
    }

    void cleanup()
    {
        stop_test_app();
    }

    void toolTipWithoutASongShowsTheName()
    {
        Fixture f;
        QCOMPARE(f.tray->fakeTooltipTitle(), QStringLiteral("flutterplay"));
        QVERIFY(f.tray->fakeTooltipSubtitle().isEmpty());
    }

    void toolTipShowsTitleArtistAndState()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        startCore(server, f);

        QVERIFY(library_seed_custom_song(::rust::Str("no-artist"), ::rust::Str("Second"), ::rust::Str(""), ::rust::Str(""), ::rust::Str("")));
        Song second;
        second.id = QStringLiteral("no-artist");
        second.title = QStringLiteral("Second");

        f.playback->playSongList(songVariants({song(0), second}));
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(f.tray->fakeTooltipTitle(), QStringLiteral("Song 0000-0-00"), waitMs);
        QCOMPARE(f.tray->fakeTooltipSubtitle(), QStringLiteral("Artist 0000 · Playing"));

        controllerOf(f).pause();
        QTRY_COMPARE_WITH_TIMEOUT(f.tray->fakeTooltipSubtitle(), QStringLiteral("Artist 0000 · Paused"), waitMs);

        // A song without an artist shows only the state.
        controllerOf(f).playIndex(1);
        QTRY_COMPARE_WITH_TIMEOUT(f.tray->fakeTooltipTitle(), QStringLiteral("Second"), waitMs);
        QCOMPARE(f.tray->fakeTooltipSubtitle(), QStringLiteral("Playing"));
    }

    void toolTipReturnsToTheNameWhenTheQueueIsEmpty()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        Fixture f;
        startCore(server, f);

        f.playback->playSongList(songVariants({song(0)}));
        QTRY_COMPARE_WITH_TIMEOUT(f.tray->fakeTooltipTitle(), QStringLiteral("Song 0000-0-00"), waitMs);
        queueOf(f).clear();
        QTRY_COMPARE_WITH_TIMEOUT(f.tray->fakeTooltipTitle(), QStringLiteral("flutterplay"), waitMs);
        QVERIFY(f.tray->fakeTooltipSubtitle().isEmpty());
    }

    void menuHasTheActionsInOrder()
    {
        Fixture f;
        QCOMPARE(f.tray->fakeMenuIds(),
                 (QStringList{u"playPause"_s, u"next"_s, u"previous"_s, u"-"_s, u"toggleWindow"_s, u"miniPlayer"_s, u"settings"_s, u"quit"_s}));
    }

    void menuActionsReachTheController()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        Fixture f;
        startCore(server, f);

        QVERIFY(!f.tray->fakeMenuEnabled(QStringLiteral("playPause")));
        f.playback->playSongList(songVariants({song(0), song(1)}));
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(f.tray->fakeMenuEnabled(QStringLiteral("playPause")), waitMs);
        QCOMPARE(f.tray->fakeMenuLabel(QStringLiteral("playPause")), QStringLiteral("Pause"));

        f.tray->fakeTriggerMenu(QStringLiteral("playPause"));
        QTRY_VERIFY_WITH_TIMEOUT(!controllerOf(f).property("playing").toBool(), waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(f.tray->fakeMenuLabel(QStringLiteral("playPause")), QStringLiteral("Play"), waitMs);

        f.tray->fakeTriggerMenu(QStringLiteral("playPause"));
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), waitMs);

        f.tray->fakeTriggerMenu(QStringLiteral("next"));
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("currentIndex").toInt(), 1, waitMs);
        f.tray->fakeTriggerMenu(QStringLiteral("previous"));
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("currentIndex").toInt(), 0, waitMs);
    }

    void nextIsOffAtTheEndOfTheQueue()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        Fixture f;
        startCore(server, f);

        f.playback->playSongList(songVariants({song(0), song(1), song(2)}));
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), waitMs);
        controllerOf(f).playIndex(2);
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("currentIndex").toInt(), 2, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!f.tray->fakeMenuEnabled(QStringLiteral("next")), waitMs);
        QVERIFY(f.tray->fakeMenuEnabled(QStringLiteral("previous")));
    }

    void settingsAndQuitSendSignals()
    {
        Fixture f;
        QSignalSpy settings(f.tray.get(), &Rust::TrayIcon::settingsRequested);
        QSignalSpy quit(f.tray.get(), &Rust::TrayIcon::quitRequested);
        f.tray->fakeTriggerMenu(QStringLiteral("settings"));
        QCOMPARE(settings.count(), 1);
        QCOMPARE(quit.count(), 0);
        f.tray->fakeTriggerMenu(QStringLiteral("quit"));
        QCOMPARE(quit.count(), 1);
    }

    void theMiniPlayerItemSendsASignalAndKeepsTheMainWindow()
    {
        Fixture f;
        f.tray->setWindow(&f.window);
        QSignalSpy miniPlayer(f.tray.get(), &Rust::TrayIcon::miniPlayerRequested);
        QCOMPARE(f.tray->fakeMenuLabel(QStringLiteral("miniPlayer")), QStringLiteral("Mini player"));
        QVERIFY(f.tray->fakeMenuEnabled(QStringLiteral("miniPlayer")));
        f.tray->fakeTriggerMenu(QStringLiteral("miniPlayer"));
        QCOMPARE(miniPlayer.count(), 1);
        QVERIFY(!f.window.isVisible());
    }

    void middleClickTogglesPlayAndPause()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        Fixture f;
        startCore(server, f);

        f.playback->playSongList(songVariants({song(0)}));
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), waitMs);
        f.tray->fakeSecondaryActivate();
        QTRY_VERIFY_WITH_TIMEOUT(!controllerOf(f).property("playing").toBool(), waitMs);
        f.tray->fakeSecondaryActivate();
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), waitMs);
    }

    void scrollChangesTheVolumeInSteps()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        Fixture f;
        startCore(server, f);

        const auto setAndWaitVolume = [&](int target) {
            controllerOf(f).setVolume(target);
            QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("volume").toInt(), target, waitMs);
            // Allow TrayIcon to receive the matching Update::Player dispatch.
            QCoreApplication::processEvents();
        };

        setAndWaitVolume(50);
        f.tray->fakeScroll(120);
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("volume").toInt(), 55, waitMs);
        QCoreApplication::processEvents();

        f.tray->fakeScroll(-120);
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("volume").toInt(), 50, waitMs);
        QCoreApplication::processEvents();

        f.tray->fakeScroll(-120);
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("volume").toInt(), 45, waitMs);
        QCoreApplication::processEvents();

        f.tray->fakeScroll(0);
        QTest::qWait(50);
        QCOMPARE(controllerOf(f).property("volume").toInt(), 45);

        // The volume stays between 0 and 100.
        setAndWaitVolume(98);
        f.tray->fakeScroll(120);
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("volume").toInt(), 100, waitMs);

        setAndWaitVolume(2);
        f.tray->fakeScroll(-120);
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("volume").toInt(), 0, waitMs);
    }

    void clickTogglesTheWindowAndTheMenuText()
    {
        Fixture f;
        // Without a window, the commands do nothing.
        QVERIFY(!f.tray->fakeMenuEnabled(QStringLiteral("toggleWindow")));
        f.tray->fakeActivate();

        f.tray->setWindow(&f.window);
        QVERIFY(f.tray->fakeMenuEnabled(QStringLiteral("toggleWindow")));
        QCOMPARE(f.tray->fakeMenuLabel(QStringLiteral("toggleWindow")), QStringLiteral("Show flutterplay"));
        f.tray->fakeActivate();
        QVERIFY(f.window.isVisible());
        QTRY_COMPARE(f.tray->fakeMenuLabel(QStringLiteral("toggleWindow")), QStringLiteral("Hide flutterplay"));
        f.tray->fakeActivate();
        QVERIFY(!f.window.isVisible());
        QTRY_COMPARE(f.tray->fakeMenuLabel(QStringLiteral("toggleWindow")), QStringLiteral("Show flutterplay"));

        f.tray->fakeTriggerMenu(QStringLiteral("toggleWindow"));
        QVERIFY(f.window.isVisible());
        f.tray->fakeTriggerMenu(QStringLiteral("toggleWindow"));
        QVERIFY(!f.window.isVisible());
    }

    void aMinimizedWindowComesBack()
    {
        Fixture f;
        f.tray->setWindow(&f.window);
        f.window.showMinimized();
        QVERIFY(!f.tray->isWindowShown());
        f.tray->fakeActivate();
        QVERIFY(f.tray->isWindowShown());
    }

    void aHiddenWindowComesBackWhenTheTrayEnds()
    {
        Fixture f;
        f.tray->setWindow(&f.window);
        QSignalSpy changed(f.tray.get(), &Rust::TrayIcon::availableChanged);
        QVERIFY(f.tray->isAvailable());
        f.tray->fakeSetAvailable(false);
        QCOMPARE(changed.count(), 1);
        QVERIFY(!f.tray->isAvailable());
        QVERIFY(f.window.isVisible());

        // A window that is shown stays as it is when the tray comes back.
        f.tray->fakeSetAvailable(true);
        QCOMPARE(changed.count(), 2);
        f.window.hide();
        f.tray->fakeSetAvailable(false);
        QVERIFY(f.window.isVisible());
    }

    void closeWithTheOptionOnHidesAndDoesNotQuit()
    {
        Fixture f;
        auto settings = makeSettings();
        settings->setCloseToTray(true);
        f.tray->setWindow(&f.window);
        Shim::CloseToTray guard(&f.window, settings.get(), f.tray.get());
        QSignalSpy quit(&guard, &Shim::CloseToTray::quitRequested);
        f.window.show();
        QVERIFY(QTest::qWaitForWindowExposed(&f.window));

        f.window.close();
        QVERIFY(!f.window.isVisible());
        QTest::qWait(50);
        QCOMPARE(quit.count(), 0);

        // The window comes back and closes again.
        f.tray->showWindow();
        QVERIFY(f.window.isVisible());
        f.window.close();
        QVERIFY(!f.window.isVisible());
        QTest::qWait(50);
        QCOMPARE(quit.count(), 0);
        settings->shutdown();
    }

    void closeWithTheOptionOffQuits()
    {
        Fixture f;
        auto settings = makeSettings();
        QVERIFY(!settings->closeToTrayValue());
        f.tray->setWindow(&f.window);
        Shim::CloseToTray guard(&f.window, settings.get(), f.tray.get());
        QSignalSpy quit(&guard, &Shim::CloseToTray::quitRequested);
        f.window.show();
        QVERIFY(QTest::qWaitForWindowExposed(&f.window));

        f.window.close();
        QVERIFY(!f.window.isVisible());
        QCOMPARE(quit.count(), 1);
        settings->shutdown();
    }

    void closeQuitsEvenWhenAnotherWindowIsOpen()
    {
        Fixture f;
        auto settings = makeSettings();
        f.tray->setWindow(&f.window);
        Shim::CloseToTray guard(&f.window, settings.get(), f.tray.get());
        QSignalSpy quit(&guard, &Shim::CloseToTray::quitRequested);
        QWindow other;
        other.show();
        f.window.show();
        QVERIFY(QTest::qWaitForWindowExposed(&f.window));
        QVERIFY(QTest::qWaitForWindowExposed(&other));

        f.window.close();
        QCOMPARE(quit.count(), 1);
        QVERIFY(other.isVisible());
        settings->shutdown();
    }

    void closingAnotherWindowNeverQuitsOrHidesTheMainWindow()
    {
        for (bool closeToTray : {false, true}) {
            Fixture f;
            auto settings = makeSettings();
            settings->setCloseToTray(closeToTray);
            f.tray->setWindow(&f.window);
            Shim::CloseToTray guard(&f.window, settings.get(), f.tray.get());
            QSignalSpy quit(&guard, &Shim::CloseToTray::quitRequested);
            QWindow miniPlayer;
            miniPlayer.show();
            f.window.show();
            QVERIFY(QTest::qWaitForWindowExposed(&f.window));
            QVERIFY(QTest::qWaitForWindowExposed(&miniPlayer));

            miniPlayer.close();
            QVERIFY(!miniPlayer.isVisible());
            QVERIFY(f.window.isVisible());
            QTest::qWait(50);
            QCOMPARE(quit.count(), 0);
            QVERIFY(!QGuiApplication::quitOnLastWindowClosed());
            settings->shutdown();
        }
    }

    void aVisibleWindowStaysWhenTheMainWindowHidesToTheTray()
    {
        Fixture f;
        auto settings = makeSettings();
        settings->setCloseToTray(true);
        f.tray->setWindow(&f.window);
        Shim::CloseToTray guard(&f.window, settings.get(), f.tray.get());
        QSignalSpy quit(&guard, &Shim::CloseToTray::quitRequested);
        QWindow miniPlayer;
        miniPlayer.show();
        f.window.show();
        QVERIFY(QTest::qWaitForWindowExposed(&f.window));
        QVERIFY(QTest::qWaitForWindowExposed(&miniPlayer));

        f.window.close();
        QVERIFY(!f.window.isVisible());
        QVERIFY(miniPlayer.isVisible());
        QTest::qWait(50);
        QCOMPARE(quit.count(), 0);
        settings->shutdown();
    }

    void aHiddenWindowDoesNotKeepTheApplicationAlive()
    {
        Fixture f;
        auto settings = makeSettings();
        f.tray->setWindow(&f.window);
        Shim::CloseToTray guard(&f.window, settings.get(), f.tray.get());
        QSignalSpy quit(&guard, &Shim::CloseToTray::quitRequested);
        QWindow miniPlayer;
        f.window.show();
        QVERIFY(QTest::qWaitForWindowExposed(&f.window));

        f.window.close();
        QCOMPARE(quit.count(), 1);
        QVERIFY(!miniPlayer.isVisible());
        settings->shutdown();
    }

    void closeWithTheOptionOnQuitsWhenNoTrayIsThere()
    {
        Fixture f;
        f.tray->fakeSetAvailable(false);
        auto settings = makeSettings();
        settings->setCloseToTray(true);
        f.tray->setWindow(&f.window);
        Shim::CloseToTray guard(&f.window, settings.get(), f.tray.get());
        QSignalSpy quit(&guard, &Shim::CloseToTray::quitRequested);
        f.window.show();
        QVERIFY(QTest::qWaitForWindowExposed(&f.window));

        f.window.close();
        QVERIFY(!f.window.isVisible());
        QCOMPARE(quit.count(), 1);
        settings->shutdown();
    }

    void aCloseThatNeedsAConfirmationKeepsTheWindowOpen()
    {
        for (bool confirm : {true, false}) {
            Fixture f;
            auto settings = makeSettings();
            settings->setCloseToTray(false);
            f.tray->setWindow(&f.window);
            Shim::CloseToTray guard(&f.window, settings.get(), f.tray.get(), [confirm] { return confirm; });
            QSignalSpy quit(&guard, &Shim::CloseToTray::quitRequested);
            f.window.show();
            QVERIFY(QTest::qWaitForWindowExposed(&f.window));

            f.window.close();
            QCOMPARE(quit.count(), 1);
            QCOMPARE(f.window.isVisible(), confirm);
            settings->shutdown();
        }
    }

    void aQuitRequestIsNeverRefused()
    {
        QuitSpy quit;
        Fixture f;
        auto settings = makeSettings();
        settings->setCloseToTray(true);
        f.tray->setWindow(&f.window);
        Shim::CloseToTray guard(&f.window, settings.get(), f.tray.get());
        f.window.show();
        QVERIFY(QTest::qWaitForWindowExposed(&f.window));

        QEvent quitEvent(QEvent::Quit);
        QCoreApplication::sendEvent(QCoreApplication::instance(), &quitEvent);
        QCOMPARE(quit.count, 1);
        f.window.close();
        QVERIFY(!f.window.isVisible());
        settings->shutdown();
    }

    void theWatcherServiceDecidesTheAvailability()
    {
        const QString daemonPath = QStandardPaths::findExecutable(QStringLiteral("dbus-daemon"));
        if (daemonPath.isEmpty()) {
            QSKIP("dbus-daemon is not installed.");
        }
        struct DaemonGuard {
            QProcess process;
            ~DaemonGuard()
            {
                if (process.state() != QProcess::NotRunning) {
                    process.terminate();
                    if (!process.waitForFinished(2000)) {
                        process.kill();
                        process.waitForFinished(2000);
                    }
                }
            }
        } daemon;
        daemon.process.start(daemonPath, {QStringLiteral("--session"), QStringLiteral("--nofork"), QStringLiteral("--print-address=1")});
        if (!daemon.process.waitForStarted(5000) || !daemon.process.waitForReadyRead(5000)) {
            QSKIP("The private session bus does not start.");
        }
        const QString address = QString::fromUtf8(daemon.process.readLine()).trimmed();
        QDBusConnection watcherBus = QDBusConnection::connectToBus(address, QStringLiteral("tray-watcher-rs"));
        const QString watcherService = QStringLiteral("org.kde.StatusNotifierWatcher");
        {
            Rust::TrayIcon tray;
            QVERIFY2(tray.startOnAddress(address), qPrintable(tray.errorMessage()));
            QVERIFY(!tray.isAvailable());
            QSignalSpy changed(&tray, &Rust::TrayIcon::availableChanged);

            QVERIFY(watcherBus.registerService(watcherService));
            QTRY_VERIFY(tray.isAvailable());
            QCOMPARE(changed.count(), 1);

            QVERIFY(watcherBus.unregisterService(watcherService));
            QTRY_VERIFY(!tray.isAvailable());
            QCOMPARE(changed.count(), 2);

            // An item that starts while the watcher is there is available at once.
            QVERIFY(watcherBus.registerService(watcherService));
            Rust::TrayIcon later;
            QVERIFY2(later.startOnAddress(address), qPrintable(later.errorMessage()));
            QVERIFY(later.isAvailable());
        }
        watcherBus = QDBusConnection(QString());
        QDBusConnection::disconnectFromBus(QStringLiteral("tray-watcher-rs"));
    }

    void theContractOfTrayIconStaysTheSame()
    {
        QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/TrayIcon.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "TrayIcon.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        const QByteArray actualText = QJsonDocument(Testing::dumpContract(Rust::TrayIcon::staticMetaObject)).toJson();
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }
};

QTEST_MAIN(TestTrayIconRs)
#include "tst_trayicon.moc"
