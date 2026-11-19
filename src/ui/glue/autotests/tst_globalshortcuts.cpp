// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of the global shortcuts. The registry is a fake one. The audio output is the null output.
#include "core/player/clicktrack.h"
#include "core/player/mpvplayer.h"
#include "core/player/playbackcontroller.h"
#include "core/queue/playqueuemodel.h"
#include "ui/glue/autotests/fakeshortcutregistry.h"
#include "ui/glue/autotests/faketrayitem.h"
#include "ui/glue/globalshortcuts.h"
#include "ui/glue/kdeshortcutregistry.h"
#include "ui/glue/trayicon.h"

#include <KLocalizedString>

#include <QAction>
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
Song song(const QString &id)
{
    Song result;
    result.id = id;
    result.title = id;
    result.durationMs = 20'000;
    return result;
}
} // namespace

class TestGlobalShortcuts : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_audio;

    struct Fixture {
        explicit Fixture(const QString &audioDir, bool available = true)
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
            auto fake = std::make_unique<FakeShortcutRegistry>(available);
            registry = fake.get();
            shortcuts = std::make_unique<GlobalShortcuts>(std::move(fake), controller.get());
            window.resize(200, 100);
        }
        MpvPlayer player;
        PlayQueueModel queue;
        std::unique_ptr<PlaybackController> controller;
        FakeShortcutRegistry *registry = nullptr;
        std::unique_ptr<GlobalShortcuts> shortcuts;
        QWindow window;
    };

    static QList<Song> songs()
    {
        return {song(QStringLiteral("a")), song(QStringLiteral("b")), song(QStringLiteral("c"))};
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

    void theActionsHaveTheNamesAndTextsAndNoKey()
    {
        Fixture f(m_audio.path());
        QStringList names;
        QStringList texts;
        for (QAction *action : f.shortcuts->actions()) {
            names.append(action->objectName());
            texts.append(action->text());
            QVERIFY(action->shortcuts().isEmpty());
        }
        QCOMPARE(names, (QStringList{u"playPause"_s, u"next"_s, u"previous"_s, u"stop"_s, u"volumeUp"_s, u"volumeDown"_s, u"speedUp"_s, u"speedDown"_s, u"showWindow"_s, u"showMiniPlayer"_s, u"sleepTimer"_s}));
        QCOMPARE(texts,
                 (QStringList{u"Play/Pause"_s, u"Next Song"_s, u"Previous Song"_s, u"Stop"_s, u"Volume Up"_s, u"Volume Down"_s, u"Speed Up"_s, u"Speed Down"_s, u"Show araeplay"_s, u"Show Mini Player"_s, u"Sleep Timer"_s}));
        QCOMPARE(f.registry->registered, f.shortcuts->actions());
    }

    void thePlaybackActionsReachTheController()
    {
        Fixture f(m_audio.path());
        f.controller->playSongs(songs(), 0);
        QTRY_VERIFY(f.controller->isPlaying());

        f.shortcuts->action(QStringLiteral("playPause"))->trigger();
        QVERIFY(!f.controller->isPlaying());
        f.shortcuts->action(QStringLiteral("playPause"))->trigger();
        QVERIFY(f.controller->isPlaying());

        f.shortcuts->action(QStringLiteral("next"))->trigger();
        QCOMPARE(f.queue.currentIndex(), 1);
        f.shortcuts->action(QStringLiteral("previous"))->trigger();
        QCOMPARE(f.queue.currentIndex(), 0);

        f.shortcuts->action(QStringLiteral("stop"))->trigger();
        QVERIFY(!f.controller->isPlaying());
    }

    void theSpeedActionsStepAndClamp()
    {
        Fixture f(m_audio.path());
        QAction *up = f.shortcuts->action(QStringLiteral("speedUp"));
        QAction *down = f.shortcuts->action(QStringLiteral("speedDown"));
        up->trigger();
        QCOMPARE(f.controller->speed(), 1.05);
        down->trigger();
        down->trigger();
        QCOMPARE(f.controller->speed(), 0.95);
        f.controller->setSpeed(4.0);
        up->trigger();
        QCOMPARE(f.controller->speed(), 4.0);
    }

    void theVolumeActionsStepAndClamp()
    {
        Fixture f(m_audio.path());
        QAction *up = f.shortcuts->action(QStringLiteral("volumeUp"));
        QAction *down = f.shortcuts->action(QStringLiteral("volumeDown"));
        f.controller->setVolume(50);
        up->trigger();
        QCOMPARE(f.controller->volume(), 55);
        down->trigger();
        down->trigger();
        QCOMPARE(f.controller->volume(), 45);

        f.controller->setVolume(98);
        up->trigger();
        QCOMPARE(f.controller->volume(), 100);
        f.controller->setVolume(3);
        down->trigger();
        QCOMPARE(f.controller->volume(), 0);
        down->trigger();
        QCOMPARE(f.controller->volume(), 0);
    }

    void theVolumeStepIsTheStepOfTheTray()
    {
        Fixture f(m_audio.path());
        auto item = std::make_unique<FakeTrayItem>();
        FakeTrayItem *fakeItem = item.get();
        TrayIcon tray(std::move(item), f.controller.get());

        f.controller->setVolume(50);
        Q_EMIT fakeItem->scrollRequested(120);
        const int afterScroll = f.controller->volume();
        f.controller->setVolume(50);
        f.shortcuts->action(QStringLiteral("volumeUp"))->trigger();
        QCOMPARE(f.controller->volume(), afterScroll);
        QCOMPARE(afterScroll, 50 + PlaybackController::kVolumeStep);
    }

    void showMiniPlayerSendsTheSignal()
    {
        Fixture f(m_audio.path());
        QSignalSpy requested(f.shortcuts.get(), &GlobalShortcuts::miniPlayerRequested);
        f.shortcuts->action(QStringLiteral("showMiniPlayer"))->trigger();
        QCOMPARE(requested.count(), 1);
        f.shortcuts->action(QStringLiteral("showMiniPlayer"))->trigger();
        QCOMPARE(requested.count(), 2);
        // The main window is not touched.
        QVERIFY(!f.window.isVisible());
    }

    void sleepTimerSendsTheSignal()
    {
        Fixture f(m_audio.path());
        QSignalSpy requested(f.shortcuts.get(), &GlobalShortcuts::sleepTimerRequested);
        f.shortcuts->action(QStringLiteral("sleepTimer"))->trigger();
        QCOMPARE(requested.count(), 1);
    }

    void showWindowShowsTheWindow()
    {
        Fixture f(m_audio.path());
        QAction *show = f.shortcuts->action(QStringLiteral("showWindow"));
        show->trigger(); // Without a window, nothing happens.

        f.shortcuts->setWindow(&f.window);
        QVERIFY(!f.window.isVisible());
        show->trigger();
        QVERIFY(f.window.isVisible());

        f.window.showMinimized();
        QCOMPARE(f.window.visibility(), QWindow::Minimized);
        show->trigger();
        QVERIFY(f.window.visibility() != QWindow::Minimized);
    }

    void withoutTheServiceNothingIsRegistered()
    {
        Fixture f(m_audio.path(), false);
        QVERIFY(f.registry->registered.isEmpty());
        QVERIFY(!f.shortcuts->isAvailable());
        QVERIFY(!f.shortcuts->setGlobalShortcut(QStringLiteral("playPause"), QStringLiteral("Meta+P")));
        f.shortcuts->resetAll();
        QCOMPARE(f.shortcuts->actions().size(), 11); // The actions still work as normal actions.
        f.controller->setVolume(50);
        f.shortcuts->action(QStringLiteral("volumeUp"))->trigger();
        QCOMPARE(f.controller->volume(), 55);
    }

    void globalShortcutsCanBeReadSetClearedAndReset()
    {
        Fixture f(m_audio.path(), true);
        QVERIFY(f.shortcuts->isAvailable());
        QCOMPARE(f.shortcuts->rowCount(), 11);
        QCOMPARE(f.shortcuts->entries().size(), 11);
        QCOMPARE(f.shortcuts->sequence(QStringLiteral("playPause")), QString());

        QSignalSpy entriesSpy(f.shortcuts.get(), &GlobalShortcuts::entriesChanged);
        QVERIFY(f.shortcuts->setGlobalShortcut(QStringLiteral("playPause"), QStringLiteral("Meta+P")));
        QCOMPARE(f.shortcuts->sequence(QStringLiteral("playPause")), QStringLiteral("Meta+P"));
        QCOMPARE(f.registry->shortcut(f.shortcuts->action(QStringLiteral("playPause"))), QKeySequence(QStringLiteral("Meta+P")));
        QCOMPARE(entriesSpy.count(), 1);
        QCOMPARE(f.shortcuts->entries().first().toMap().value(QStringLiteral("sequence")).toString(), QStringLiteral("Meta+P"));

        // An external change updates the model and the exposed entries.
        f.registry->simulateShortcutChanged(f.shortcuts->action(QStringLiteral("next")), QKeySequence(QStringLiteral("Meta+N")));
        QCOMPARE(f.shortcuts->sequence(QStringLiteral("next")), QStringLiteral("Meta+N"));
        QCOMPARE(entriesSpy.count(), 2);

        // Clear one shortcut.
        QVERIFY(f.shortcuts->setGlobalShortcut(QStringLiteral("playPause"), QString()));
        QCOMPARE(f.shortcuts->sequence(QStringLiteral("playPause")), QString());
        QCOMPARE(f.shortcuts->sequence(QStringLiteral("next")), QStringLiteral("Meta+N"));

        // Reset all global shortcuts.
        f.shortcuts->resetAll();
        QCOMPARE(f.shortcuts->sequence(QStringLiteral("next")), QString());
        QVERIFY(f.registry->shortcut(f.shortcuts->action(QStringLiteral("next"))).isEmpty());
    }

    void theRegistryWithoutABusIsNotAvailable()
    {
        // The test has no session bus, and a connection that does not exist has no interface.
        KdeShortcutRegistry registry(QDBusConnection(QStringLiteral("no-such-connection")));
        QVERIFY(!registry.isAvailable());
    }

    void theServiceOnThePrivateBusDecidesTheAvailability()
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
        QDBusConnection clientBus = QDBusConnection::connectToBus(address, QStringLiteral("shortcuts-client"));
        QDBusConnection serviceBus = QDBusConnection::connectToBus(address, QStringLiteral("shortcuts-service"));
        {
            QVERIFY(!KdeShortcutRegistry(clientBus).isAvailable());
            QVERIFY(serviceBus.registerService(KdeShortcutRegistry::service()));
            QVERIFY(KdeShortcutRegistry(clientBus).isAvailable());
        }
        QDBusConnection::disconnectFromBus(QStringLiteral("shortcuts-client"));
        QDBusConnection::disconnectFromBus(QStringLiteral("shortcuts-service"));
        daemon.terminate();
        daemon.waitForFinished(5000);
    }
};

QTEST_MAIN(TestGlobalShortcuts)
#include "tst_globalshortcuts.moc"
