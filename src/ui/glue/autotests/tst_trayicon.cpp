// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of the tray icon and of the close of the main window. The tray item is a fake one. The audio output is the null output.
#include "core/player/clicktrack.h"
#include "ui/glue/appsettings.h"
#include "ui/glue/closetotray.h"
#include "ui/glue/autotests/faketrayitem.h"
#include "ui/glue/kdetrayitem.h"
#include "ui/glue/trayicon.h"

#include <KLocalizedString>

#include <QApplication>
#include <QDBusConnection>
#include <QProcess>
#include <QSignalSpy>
#include <QStandardPaths>
#include <QTemporaryDir>
#include <QTest>
#include <QWindow>

#include <clocale>

using namespace Araeplay;
using namespace Araeplay::Testing;
using namespace Qt::StringLiterals;

namespace
{
/// Counts the quit events of the application and does not pass them on. So a test can ask for a quit and stay alive.
/// The object must exist before the object that the test looks at, because the last filter that was installed runs first.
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

Song song(const QString &id, const QString &title, const QString &artist)
{
    Song result;
    result.id = id;
    result.title = title;
    result.artistName = artist;
    result.durationMs = 20'000;
    return result;
}
} // namespace

class TestTrayIcon : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_audio;
    QTemporaryDir m_config;
    int m_configCounter = 0;

    /// A controller with a real player on the null audio output and the songs in the audio directory.
    struct Parts {
        Parts(const QString &audioDir)
        {
            MpvPlayer::Options options;
            options.audioOutput = QStringLiteral("null");
            QString error;
            if (!player.initialize(options, &error)) {
                qFatal("%s", qPrintable(error));
            }
            controller = std::make_unique<PlaybackController>(&player, &queue);
            controller->setStreamUrlProvider([audioDir](const Song &song) {
                return audioDir + QLatin1Char('/') + song.id + QStringLiteral(".wav");
            });
        }
        MpvPlayer player;
        PlayQueueModel queue;
        std::unique_ptr<PlaybackController> controller;
    };

    struct Fixture {
        Fixture(const QString &audioDir)
            : parts(audioDir)
        {
            auto fake = std::make_unique<FakeTrayItem>();
            item = fake.get();
            tray = std::make_unique<TrayIcon>(std::move(fake), parts.controller.get());
            window.resize(200, 100);
        }
        Parts parts;
        FakeTrayItem *item = nullptr;
        std::unique_ptr<TrayIcon> tray;
        QWindow window;
    };

    static QList<Song> songs()
    {
        return {song(QStringLiteral("a"), QStringLiteral("First"), QStringLiteral("Artist A")),
                song(QStringLiteral("b"), QStringLiteral("Second"), QString()),
                song(QStringLiteral("c"), QStringLiteral("Third"), QStringLiteral("Artist C"))};
    }

    std::unique_ptr<AppSettings> makeSettings()
    {
        return std::make_unique<AppSettings>(KSharedConfig::openConfig(m_config.filePath(QStringLiteral("rc%1").arg(++m_configCounter)), KConfig::SimpleConfig));
    }

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
        KLocalizedString::setApplicationDomain("araeplay");
        QVERIFY(m_audio.isValid());
        for (const char *name : {"a", "b", "c"}) {
            QVERIFY(writeClickTrack(m_audio.filePath(QString::fromLatin1(name) + QStringLiteral(".wav")), 20));
        }
    }

    void toolTipWithoutASongShowsTheName()
    {
        Fixture f(m_audio.path());
        QCOMPARE(f.item->toolTipTitle, QStringLiteral("araeplay"));
        QVERIFY(f.item->toolTipSubTitle.isEmpty());
    }

    void toolTipShowsTitleArtistAndState()
    {
        Fixture f(m_audio.path());
        f.parts.controller->playSongs(songs(), 0);
        QTRY_VERIFY(f.parts.controller->isPlaying());
        QCOMPARE(f.item->toolTipTitle, QStringLiteral("First"));
        QCOMPARE(f.item->toolTipSubTitle, QStringLiteral("Artist A · Playing"));

        f.parts.controller->pause();
        QCOMPARE(f.item->toolTipSubTitle, QStringLiteral("Artist A · Paused"));

        // A song without an artist shows only the state.
        f.parts.controller->playIndex(1);
        QTRY_COMPARE(f.item->toolTipTitle, QStringLiteral("Second"));
        QCOMPARE(f.item->toolTipSubTitle, QStringLiteral("Playing"));
    }

    void toolTipReturnsToTheNameWhenTheQueueIsEmpty()
    {
        Fixture f(m_audio.path());
        f.parts.controller->playSongs(songs(), 0);
        QTRY_COMPARE(f.item->toolTipTitle, QStringLiteral("First"));
        f.parts.queue.clear();
        QTRY_COMPARE(f.item->toolTipTitle, QStringLiteral("araeplay"));
    }

    void menuHasTheActionsInOrder()
    {
        Fixture f(m_audio.path());
        QStringList names;
        for (QAction *action : f.item->menu->actions()) {
            names.append(action->isSeparator() ? QStringLiteral("-") : action->objectName());
        }
        QCOMPARE(names, (QStringList{u"playPause"_s, u"next"_s, u"previous"_s, u"-"_s, u"toggleWindow"_s, u"miniPlayer"_s, u"settings"_s, u"quit"_s}));
    }

    void menuActionsReachTheController()
    {
        Fixture f(m_audio.path());
        QAction *playPause = f.item->action(QStringLiteral("playPause"));
        QVERIFY(!playPause->isEnabled()); // The queue is empty.
        f.parts.controller->playSongs(songs(), 0);
        QTRY_VERIFY(f.parts.controller->isPlaying());
        QVERIFY(playPause->isEnabled());
        QCOMPARE(playPause->text(), QStringLiteral("Pause"));

        playPause->trigger();
        QVERIFY(!f.parts.controller->isPlaying());
        QCOMPARE(playPause->text(), QStringLiteral("Play"));
        playPause->trigger();
        QVERIFY(f.parts.controller->isPlaying());

        f.item->action(QStringLiteral("next"))->trigger();
        QCOMPARE(f.parts.queue.currentIndex(), 1);
        f.item->action(QStringLiteral("previous"))->trigger();
        QCOMPARE(f.parts.queue.currentIndex(), 0);
    }

    void nextIsOffAtTheEndOfTheQueue()
    {
        Fixture f(m_audio.path());
        f.parts.controller->playSongs(songs(), 2);
        QTRY_VERIFY(f.parts.controller->isPlaying());
        QVERIFY(!f.item->action(QStringLiteral("next"))->isEnabled());
        QVERIFY(f.item->action(QStringLiteral("previous"))->isEnabled());
    }

    void settingsAndQuitSendSignals()
    {
        Fixture f(m_audio.path());
        QSignalSpy settings(f.tray.get(), &TrayIcon::settingsRequested);
        QSignalSpy quit(f.tray.get(), &TrayIcon::quitRequested);
        f.item->action(QStringLiteral("settings"))->trigger();
        QCOMPARE(settings.count(), 1);
        QCOMPARE(quit.count(), 0);
        f.item->action(QStringLiteral("quit"))->trigger();
        QCOMPARE(quit.count(), 1);
    }

    void theMiniPlayerItemSendsASignalAndKeepsTheMainWindow()
    {
        Fixture f(m_audio.path());
        f.tray->setWindow(&f.window);
        QSignalSpy miniPlayer(f.tray.get(), &TrayIcon::miniPlayerRequested);
        QAction *action = f.item->action(QStringLiteral("miniPlayer"));
        QCOMPARE(action->text(), QStringLiteral("Mini player"));
        QVERIFY(action->isEnabled());
        action->trigger();
        QCOMPARE(miniPlayer.count(), 1);
        QVERIFY(!f.window.isVisible());
    }

    void middleClickTogglesPlayAndPause()
    {
        Fixture f(m_audio.path());
        f.parts.controller->playSongs(songs(), 0);
        QTRY_VERIFY(f.parts.controller->isPlaying());
        Q_EMIT f.item->secondaryActivateRequested();
        QVERIFY(!f.parts.controller->isPlaying());
        Q_EMIT f.item->secondaryActivateRequested();
        QVERIFY(f.parts.controller->isPlaying());
    }

    void scrollChangesTheVolumeInSteps()
    {
        Fixture f(m_audio.path());
        f.parts.controller->setVolume(50);
        Q_EMIT f.item->scrollRequested(120);
        QCOMPARE(f.parts.controller->volume(), 55);
        Q_EMIT f.item->scrollRequested(-120);
        Q_EMIT f.item->scrollRequested(-120);
        QCOMPARE(f.parts.controller->volume(), 45);
        Q_EMIT f.item->scrollRequested(0);
        QCOMPARE(f.parts.controller->volume(), 45);
        // The volume stays between 0 and 100.
        f.parts.controller->setVolume(98);
        Q_EMIT f.item->scrollRequested(120);
        QCOMPARE(f.parts.controller->volume(), 100);
        f.parts.controller->setVolume(2);
        Q_EMIT f.item->scrollRequested(-120);
        QCOMPARE(f.parts.controller->volume(), 0);
    }

    void clickTogglesTheWindowAndTheMenuText()
    {
        Fixture f(m_audio.path());
        QAction *toggle = f.item->action(QStringLiteral("toggleWindow"));
        // Without a window, the commands do nothing.
        QVERIFY(!toggle->isEnabled());
        Q_EMIT f.item->activateRequested();

        f.tray->setWindow(&f.window);
        QVERIFY(toggle->isEnabled());
        QCOMPARE(toggle->text(), QStringLiteral("Show araeplay"));
        Q_EMIT f.item->activateRequested();
        QVERIFY(f.window.isVisible());
        QTRY_COMPARE(toggle->text(), QStringLiteral("Hide araeplay"));
        Q_EMIT f.item->activateRequested();
        QVERIFY(!f.window.isVisible());
        QTRY_COMPARE(toggle->text(), QStringLiteral("Show araeplay"));

        toggle->trigger();
        QVERIFY(f.window.isVisible());
        toggle->trigger();
        QVERIFY(!f.window.isVisible());
    }

    void aMinimizedWindowComesBack()
    {
        Fixture f(m_audio.path());
        f.tray->setWindow(&f.window);
        f.window.showMinimized();
        QVERIFY(!f.tray->isWindowShown());
        Q_EMIT f.item->activateRequested();
        QVERIFY(f.tray->isWindowShown());
    }

    void aHiddenWindowComesBackWhenTheTrayEnds()
    {
        Fixture f(m_audio.path());
        f.tray->setWindow(&f.window);
        QSignalSpy changed(f.tray.get(), &TrayIcon::availableChanged);
        QVERIFY(f.tray->isAvailable());
        f.item->setAvailable(false);
        QCOMPARE(changed.count(), 1);
        QVERIFY(!f.tray->isAvailable());
        QVERIFY(f.window.isVisible());

        // A window that is shown stays as it is when the tray comes back.
        f.item->setAvailable(true);
        QCOMPARE(changed.count(), 2);
        f.window.hide();
        f.item->setAvailable(false);
        QVERIFY(f.window.isVisible());
    }

    void closeWithTheOptionOnHidesAndDoesNotQuit()
    {
        Fixture f(m_audio.path());
        auto settings = makeSettings();
        settings->setCloseToTray(true);
        f.tray->setWindow(&f.window);
        CloseToTray guard(&f.window, settings.get(), f.tray.get());
        QSignalSpy quit(&guard, &CloseToTray::quitRequested);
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
    }

    void closeWithTheOptionOffQuits()
    {
        Fixture f(m_audio.path());
        auto settings = makeSettings();
        QVERIFY(!settings->closeToTray());
        f.tray->setWindow(&f.window);
        CloseToTray guard(&f.window, settings.get(), f.tray.get());
        QSignalSpy quit(&guard, &CloseToTray::quitRequested);
        f.window.show();
        QVERIFY(QTest::qWaitForWindowExposed(&f.window));

        f.window.close();
        QVERIFY(!f.window.isVisible());
        QCOMPARE(quit.count(), 1);
    }

    void closeQuitsEvenWhenAnotherWindowIsOpen()
    {
        Fixture f(m_audio.path());
        auto settings = makeSettings();
        f.tray->setWindow(&f.window);
        CloseToTray guard(&f.window, settings.get(), f.tray.get());
        QSignalSpy quit(&guard, &CloseToTray::quitRequested);
        QWindow other; // The settings window.
        other.show();
        f.window.show();
        QVERIFY(QTest::qWaitForWindowExposed(&f.window));
        QVERIFY(QTest::qWaitForWindowExposed(&other));

        f.window.close();
        QCOMPARE(quit.count(), 1);
        QVERIFY(other.isVisible());
    }

    void closingAnotherWindowNeverQuitsOrHidesTheMainWindow()
    {
        for (bool closeToTray : {false, true}) {
            Fixture f(m_audio.path());
            auto settings = makeSettings();
            settings->setCloseToTray(closeToTray);
            f.tray->setWindow(&f.window);
            CloseToTray guard(&f.window, settings.get(), f.tray.get());
            QSignalSpy quit(&guard, &CloseToTray::quitRequested);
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
        }
    }

    void aVisibleWindowStaysWhenTheMainWindowHidesToTheTray()
    {
        Fixture f(m_audio.path());
        auto settings = makeSettings();
        settings->setCloseToTray(true);
        f.tray->setWindow(&f.window);
        CloseToTray guard(&f.window, settings.get(), f.tray.get());
        QSignalSpy quit(&guard, &CloseToTray::quitRequested);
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
    }

    void aHiddenWindowDoesNotKeepTheApplicationAlive()
    {
        Fixture f(m_audio.path());
        auto settings = makeSettings();
        f.tray->setWindow(&f.window);
        CloseToTray guard(&f.window, settings.get(), f.tray.get());
        QSignalSpy quit(&guard, &CloseToTray::quitRequested);
        QWindow miniPlayer; // Made, never shown.
        f.window.show();
        QVERIFY(QTest::qWaitForWindowExposed(&f.window));

        // The close of the main window with the option off quits, whatever the other windows do.
        f.window.close();
        QCOMPARE(quit.count(), 1);
        QVERIFY(!miniPlayer.isVisible());
    }

    void closeWithTheOptionOnQuitsWhenNoTrayIsThere()
    {
        Fixture f(m_audio.path());
        f.item->setAvailable(false);
        auto settings = makeSettings();
        settings->setCloseToTray(true);
        f.tray->setWindow(&f.window);
        CloseToTray guard(&f.window, settings.get(), f.tray.get());
        QSignalSpy quit(&guard, &CloseToTray::quitRequested);
        f.window.show();
        QVERIFY(QTest::qWaitForWindowExposed(&f.window));

        f.window.close();
        QVERIFY(!f.window.isVisible());
        QCOMPARE(quit.count(), 1);
    }

    void aCloseThatNeedsAConfirmationKeepsTheWindowOpen()
    {
        for (bool confirm : {true, false}) {
            Fixture f(m_audio.path());
            auto settings = makeSettings();
            settings->setCloseToTray(false);
            f.tray->setWindow(&f.window);
            CloseToTray guard(&f.window, settings.get(), f.tray.get(), [confirm] { return confirm; });
            QSignalSpy quit(&guard, &CloseToTray::quitRequested);
            f.window.show();
            QVERIFY(QTest::qWaitForWindowExposed(&f.window));

            f.window.close();
            QCOMPARE(quit.count(), 1);
            QCOMPARE(f.window.isVisible(), confirm);
        }
    }

    void aQuitRequestIsNeverRefused()
    {
        QuitSpy quit;
        Fixture f(m_audio.path());
        auto settings = makeSettings();
        settings->setCloseToTray(true);
        f.tray->setWindow(&f.window);
        CloseToTray guard(&f.window, settings.get(), f.tray.get());
        f.window.show();
        QVERIFY(QTest::qWaitForWindowExposed(&f.window));

        // The application sends the quit event first, then it closes the windows.
        QEvent quitEvent(QEvent::Quit);
        QCoreApplication::sendEvent(QCoreApplication::instance(), &quitEvent);
        QCOMPARE(quit.count, 1);
        f.window.close();
        QVERIFY(!f.window.isVisible());
    }

    void theWatcherServiceDecidesTheAvailability()
    {
        const QString daemonPath = QStandardPaths::findExecutable(QStringLiteral("dbus-daemon"));
        if (daemonPath.isEmpty()) {
            QSKIP("dbus-daemon is not installed.");
        }
        QProcess daemon;
        daemon.start(daemonPath, {QStringLiteral("--session"), QStringLiteral("--nofork"), QStringLiteral("--print-address=1")});
        if (!daemon.waitForStarted(5000) || !daemon.waitForReadyRead(5000)) {
            QSKIP("The private session bus does not start.");
        }
        const QString address = QString::fromUtf8(daemon.readLine()).trimmed();
        QDBusConnection itemBus = QDBusConnection::connectToBus(address, QStringLiteral("tray-item"));
        QDBusConnection watcherBus = QDBusConnection::connectToBus(address, QStringLiteral("tray-watcher"));
        {
            KdeTrayItem item(QStringLiteral("multimedia-audio-player"), itemBus);
            QVERIFY(!item.isAvailable());
            QSignalSpy changed(&item, &TrayItem::availableChanged);

            QVERIFY(watcherBus.registerService(KdeTrayItem::watcherService()));
            QTRY_VERIFY(item.isAvailable());
            QCOMPARE(changed.count(), 1);

            QVERIFY(watcherBus.unregisterService(KdeTrayItem::watcherService()));
            QTRY_VERIFY(!item.isAvailable());
            QCOMPARE(changed.count(), 2);

            // An item that starts while the watcher is there is available at once.
            QVERIFY(watcherBus.registerService(KdeTrayItem::watcherService()));
            KdeTrayItem later(QStringLiteral("multimedia-audio-player"), itemBus);
            QVERIFY(later.isAvailable());
        }
        QDBusConnection::disconnectFromBus(QStringLiteral("tray-item"));
        QDBusConnection::disconnectFromBus(QStringLiteral("tray-watcher"));
        daemon.terminate();
        daemon.waitForFinished(5000);
    }
};

QTEST_MAIN(TestTrayIcon)
#include "tst_trayicon.moc"
