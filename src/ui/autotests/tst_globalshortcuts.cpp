// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_globalshortcuts.cpp to the Rust object GlobalShortcuts (crate flutterplay_desktop, module global_shortcuts).
// The tests use the fake server, the scripted player, a fake Shortcuts backend, and a private session bus for the portal availability check.
#include "flutterplay_desktop/src/backend.cxxqt.h"
#include "flutterplay_desktop/src/global_shortcuts.cxxqt.h"
#include "flutterplay_desktop/src/play_queue_model.cxxqt.h"
#include "flutterplay_desktop/src/playback.cxxqt.h"
#include "flutterplay_desktop/src/playback_controller.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "flutterplay_desktop/src/tray.cxxqt.h"
#include "testing/fakenavidrome.h"
#include "testing/metaobjectdump.h"
#include "ui/shim/enums.h"
#include "ui/shim/recordsdata.h"

#include <KLocalizedString>

#include <QCoreApplication>
#include <QDBusConnection>
#include <QDBusContext>
#include <QDBusMessage>
#include <QDBusObjectPath>
#include <QDBusVariant>
#include <QDir>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QProcess>
#include <QSignalSpy>
#include <QStandardPaths>
#include <QTemporaryDir>
#include <QTest>
#include <QThread>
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
constexpr int kVolumeStep = 5;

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

/// Minimal mock of `org.freedesktop.portal.GlobalShortcuts` on a worker thread so D-Bus calls answer while the main thread runs `startOnAddress`.
class FakePortalService : public QObject, protected QDBusContext
{
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.freedesktop.portal.GlobalShortcuts")
    Q_PROPERTY(uint version READ version CONSTANT)

public:
    explicit FakePortalService(QDBusConnection bus, QObject *parent = nullptr)
        : QObject(parent)
        , m_bus(std::move(bus))
    {
    }

    uint version() const
    {
        return 2;
    }

public Q_SLOTS:
    QDBusObjectPath CreateSession(const QVariantMap &options)
    {
        QString sender = message().service();
        if (sender.startsWith(QLatin1Char(':'))) {
            sender = sender.mid(1);
        }
        sender.replace(QLatin1Char('.'), QLatin1Char('_'));
        const QString handleToken = options.value(QStringLiteral("handle_token")).toString();
        const QString sessionToken = options.value(QStringLiteral("session_handle_token")).toString();
        const QString requestPath = QStringLiteral("/org/freedesktop/portal/desktop/request/%1/%2").arg(sender, handleToken);
        const QString sessionPath = QStringLiteral("/org/freedesktop/portal/desktop/session/%1/%2").arg(sender, sessionToken);

        QDBusMessage response = QDBusMessage::createSignal(requestPath, QStringLiteral("org.freedesktop.portal.Request"), QStringLiteral("Response"));
        QVariantMap results;
        results.insert(QStringLiteral("session_handle"), QVariant::fromValue(QDBusObjectPath(sessionPath)));
        response << static_cast<uint>(0) << results;
        m_bus.send(response);
        return QDBusObjectPath(requestPath);
    }

    QDBusObjectPath BindShortcuts(const QDBusObjectPath &, const QDBusVariant &, const QString &, const QVariantMap &options)
    {
        QString sender = message().service();
        if (sender.startsWith(QLatin1Char(':'))) {
            sender = sender.mid(1);
        }
        sender.replace(QLatin1Char('.'), QLatin1Char('_'));
        const QString handleToken = options.value(QStringLiteral("handle_token")).toString();
        const QString requestPath = QStringLiteral("/org/freedesktop/portal/desktop/request/%1/%2").arg(sender, handleToken);

        QDBusMessage response = QDBusMessage::createSignal(requestPath, QStringLiteral("org.freedesktop.portal.Request"), QStringLiteral("Response"));
        response << static_cast<uint>(0) << QVariantMap{};
        m_bus.send(response);
        return QDBusObjectPath(requestPath);
    }

private:
    QDBusConnection m_bus;
};
} // namespace

class TestGlobalShortcutsRs : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    ::rust::Box<TestWallet> m_wallet = new_test_wallet();

    struct Fixture {
        explicit Fixture(bool available = true, bool portalMode = false)
        {
            shortcuts = std::make_unique<Rust::GlobalShortcuts>();
            shortcuts->fakeUse(available, portalMode);
            window.resize(200, 100);
        }
        ~Fixture()
        {
            shortcuts.reset();
            playback.reset();
            session.reset();
            stop_test_app();
        }
        std::unique_ptr<Backend> session;
        std::unique_ptr<Rust::Playback> playback;
        std::unique_ptr<Rust::GlobalShortcuts> shortcuts;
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
        // The volume shortcuts step the controller, as the C++ shortcuts do (their constructor takes the controller).
        f.shortcuts->bindController(f.playback->getController());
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

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C");
        KLocalizedString::setApplicationDomain("flutterplay");
        QVERIFY(m_data.isValid());
        QVERIFY(m_cache.isValid());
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

    void theActionsHaveTheNamesAndTextsAndNoKey()
    {
        Fixture f;
        QStringList ids;
        QStringList labels;
        for (int row = 0; row < f.shortcuts->rowCount(QModelIndex()); ++row) {
            const QModelIndex idx = f.shortcuts->index(row, 0);
            ids.append(f.shortcuts->data(idx, 257).toString());
            labels.append(f.shortcuts->data(idx, 258).toString());
            QVERIFY(f.shortcuts->data(idx, 259).toString().isEmpty());
        }
        const QStringList expectedIds{u"playPause"_s,
                                      u"next"_s,
                                      u"previous"_s,
                                      u"stop"_s,
                                      u"volumeUp"_s,
                                      u"volumeDown"_s,
                                      u"speedUp"_s,
                                      u"speedDown"_s,
                                      u"showWindow"_s,
                                      u"showMiniPlayer"_s,
                                      u"sleepTimer"_s};
        const QStringList expectedLabels{u"Play/Pause"_s,
                                         u"Next Song"_s,
                                         u"Previous Song"_s,
                                         u"Stop"_s,
                                         u"Volume Up"_s,
                                         u"Volume Down"_s,
                                         u"Speed Up"_s,
                                         u"Speed Down"_s,
                                         u"Show Flutterplay"_s,
                                         u"Show Mini Player"_s,
                                         u"Sleep Timer"_s};
        QCOMPARE(ids, expectedIds);
        QCOMPARE(labels, expectedLabels);
        QCOMPARE(f.shortcuts->fakeRegisteredIds(), expectedIds);
        for (int i = 0; i < expectedIds.size(); ++i) {
            QCOMPARE(f.shortcuts->fakeRegisteredLabel(expectedIds.at(i)), expectedLabels.at(i));
        }
    }

    void thePlaybackActionsReachTheController()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        Fixture f;
        startCore(server, f);

        f.playback->playSongList(songVariants({song(0), song(1), song(2)}));
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), waitMs);

        // Release events do nothing.
        f.shortcuts->fakeTrigger(QStringLiteral("playPause"), false);
        QTest::qWait(50);
        QVERIFY(controllerOf(f).property("playing").toBool());

        f.shortcuts->fakeTrigger(QStringLiteral("playPause"), true);
        QTRY_VERIFY_WITH_TIMEOUT(!controllerOf(f).property("playing").toBool(), waitMs);
        f.shortcuts->fakeTrigger(QStringLiteral("playPause"), true);
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), waitMs);

        f.shortcuts->fakeTrigger(QStringLiteral("next"), true);
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("currentIndex").toInt(), 1, waitMs);
        f.shortcuts->fakeTrigger(QStringLiteral("previous"), true);
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("currentIndex").toInt(), 0, waitMs);

        f.shortcuts->fakeTrigger(QStringLiteral("stop"), true);
        QTRY_VERIFY_WITH_TIMEOUT(!controllerOf(f).property("playing").toBool(), waitMs);
    }

    void theSpeedActionsStepAndClamp()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        Fixture f;
        startCore(server, f);

        const auto setAndWaitSpeed = [&](double target) {
            controllerOf(f).setSpeed(target);
            QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("speed").toDouble(), target, waitMs);
            QCoreApplication::processEvents();
        };

        setAndWaitSpeed(1.0);
        f.shortcuts->fakeTrigger(QStringLiteral("speedUp"), true);
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("speed").toDouble(), 1.05, waitMs);
        QCoreApplication::processEvents();

        f.shortcuts->fakeTrigger(QStringLiteral("speedDown"), true);
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("speed").toDouble(), 1.0, waitMs);
        QCoreApplication::processEvents();

        f.shortcuts->fakeTrigger(QStringLiteral("speedDown"), true);
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("speed").toDouble(), 0.95, waitMs);

        setAndWaitSpeed(4.0);
        f.shortcuts->fakeTrigger(QStringLiteral("speedUp"), true);
        QTest::qWait(50);
        QCOMPARE(controllerOf(f).property("speed").toDouble(), 4.0);
    }

    void rapidSpeedActionsStepFromLiveControllerAndReconcile()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        Fixture f;
        startCore(server, f);

        controllerOf(f).setSpeed(1.0);
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("speed").toDouble(), 1.0, waitMs);
        QCoreApplication::processEvents();

        // Rapid presses without waiting for core must step from live controller speed, not a stale snapshot.
        f.shortcuts->fakeTrigger(QStringLiteral("speedUp"), true);
        QCOMPARE(controllerOf(f).property("speed").toDouble(), 1.05);
        f.shortcuts->fakeTrigger(QStringLiteral("speedUp"), true);
        QCOMPARE(controllerOf(f).property("speed").toDouble(), 1.10);
        f.shortcuts->fakeTrigger(QStringLiteral("speedUp"), true);
        QCOMPARE(controllerOf(f).property("speed").toDouble(), 1.15);

        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("speed").toDouble(), 1.15, waitMs);
        QTest::qWait(50);
        QCOMPARE(controllerOf(f).property("speed").toDouble(), 1.15);

        // Rapid up then down-down must also step from live optimistic state and settle cleanly.
        f.shortcuts->fakeTrigger(QStringLiteral("speedUp"), true);
        QCOMPARE(controllerOf(f).property("speed").toDouble(), 1.20);
        f.shortcuts->fakeTrigger(QStringLiteral("speedDown"), true);
        QCOMPARE(controllerOf(f).property("speed").toDouble(), 1.15);
        f.shortcuts->fakeTrigger(QStringLiteral("speedDown"), true);
        QCOMPARE(controllerOf(f).property("speed").toDouble(), 1.10);

        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("speed").toDouble(), 1.10, waitMs);
        QTest::qWait(50);
        QCOMPARE(controllerOf(f).property("speed").toDouble(), 1.10);
    }

    void theVolumeActionsStepAndClamp()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        Fixture f;
        startCore(server, f);

        const auto setAndWaitVolume = [&](int target) {
            controllerOf(f).setVolume(target);
            QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("volume").toInt(), target, waitMs);
            QCoreApplication::processEvents();
        };

        setAndWaitVolume(50);
        f.shortcuts->fakeTrigger(QStringLiteral("volumeUp"), true);
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("volume").toInt(), 55, waitMs);
        QCoreApplication::processEvents();

        f.shortcuts->fakeTrigger(QStringLiteral("volumeDown"), true);
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("volume").toInt(), 50, waitMs);
        QCoreApplication::processEvents();

        f.shortcuts->fakeTrigger(QStringLiteral("volumeDown"), true);
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("volume").toInt(), 45, waitMs);

        setAndWaitVolume(98);
        f.shortcuts->fakeTrigger(QStringLiteral("volumeUp"), true);
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("volume").toInt(), 100, waitMs);

        setAndWaitVolume(3);
        f.shortcuts->fakeTrigger(QStringLiteral("volumeDown"), true);
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("volume").toInt(), 0, waitMs);
        QCoreApplication::processEvents();

        f.shortcuts->fakeTrigger(QStringLiteral("volumeDown"), true);
        QTest::qWait(50);
        QCOMPARE(controllerOf(f).property("volume").toInt(), 0);
    }

    void theVolumeStepIsTheStepOfTheTray()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        Fixture f;
        startCore(server, f);

        Rust::TrayIcon tray;
        tray.fakeUse(true);
        tray.bindController(f.playback->getController());

        const auto setAndWaitVolume = [&](int target) {
            controllerOf(f).setVolume(target);
            QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("volume").toInt(), target, waitMs);
            QCoreApplication::processEvents();
        };

        setAndWaitVolume(50);
        tray.fakeScroll(120);
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("volume").toInt(), 50 + kVolumeStep, waitMs);
        const int afterScroll = controllerOf(f).property("volume").toInt();

        setAndWaitVolume(50);
        f.shortcuts->fakeTrigger(QStringLiteral("volumeUp"), true);
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("volume").toInt(), afterScroll, waitMs);
    }

    void showMiniPlayerSendsTheSignal()
    {
        Fixture f;
        QSignalSpy requested(f.shortcuts.get(), &Rust::GlobalShortcuts::miniPlayerRequested);
        f.shortcuts->fakeTrigger(QStringLiteral("showMiniPlayer"), true);
        QCOMPARE(requested.count(), 1);
        f.shortcuts->fakeTrigger(QStringLiteral("showMiniPlayer"), true);
        QCOMPARE(requested.count(), 2);
        QVERIFY(!f.window.isVisible());
    }

    void sleepTimerSendsTheSignal()
    {
        Fixture f;
        QSignalSpy requested(f.shortcuts.get(), &Rust::GlobalShortcuts::sleepTimerRequested);
        f.shortcuts->fakeTrigger(QStringLiteral("sleepTimer"), true);
        QCOMPARE(requested.count(), 1);
    }

    void showWindowShowsTheWindow()
    {
        Fixture f;
        f.shortcuts->fakeTrigger(QStringLiteral("showWindow"), true);
        QVERIFY(!f.window.isVisible());

        f.shortcuts->setWindow(&f.window);
        QVERIFY(!f.window.isVisible());
        f.shortcuts->fakeTrigger(QStringLiteral("showWindow"), true);
        QVERIFY(f.window.isVisible());

        f.window.showMinimized();
        QCOMPARE(f.window.visibility(), QWindow::Minimized);
        f.shortcuts->fakeTrigger(QStringLiteral("showWindow"), true);
        QVERIFY(f.window.visibility() != QWindow::Minimized);
    }

    void withoutTheServiceNothingIsRegistered()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        Fixture f(false);
        startCore(server, f);

        QVERIFY(f.shortcuts->fakeRegisteredIds().isEmpty());
        QVERIFY(!f.shortcuts->isAvailable());
        QVERIFY(!f.shortcuts->setGlobalShortcut(QStringLiteral("playPause"), QStringLiteral("Meta+P")));
        f.shortcuts->resetAll();
        QCOMPARE(f.shortcuts->rowCount(QModelIndex()), 11);

        controllerOf(f).setVolume(50);
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("volume").toInt(), 50, waitMs);
        QCoreApplication::processEvents();
        f.shortcuts->fakeTrigger(QStringLiteral("volumeUp"), true);
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("volume").toInt(), 55, waitMs);
    }

    void globalShortcutsCanBeReadSetClearedAndReset()
    {
        Fixture f(true, false);
        QVERIFY(f.shortcuts->isAvailable());
        QCOMPARE(f.shortcuts->rowCount(QModelIndex()), 11);
        QCOMPARE(f.shortcuts->property("entries").toList().size(), 11);
        QCOMPARE(f.shortcuts->sequence(QStringLiteral("playPause")), QString());

        QSignalSpy entriesSpy(f.shortcuts.get(), &Rust::GlobalShortcuts::entriesChanged);
        QVERIFY(f.shortcuts->setGlobalShortcut(QStringLiteral("playPause"), QStringLiteral("Meta+P")));
        QCOMPARE(f.shortcuts->sequence(QStringLiteral("playPause")), QStringLiteral("Meta+P"));
        QCOMPARE(f.shortcuts->fakeSequence(QStringLiteral("playPause")), QStringLiteral("Meta+P"));
        QCOMPARE(entriesSpy.count(), 1);
        QCOMPARE(f.shortcuts->property("entries").toList().first().toMap().value(QStringLiteral("sequence")).toString(), QStringLiteral("Meta+P"));

        // An external change updates the model and the exposed entries.
        f.shortcuts->fakeSimulateChanged(QStringLiteral("next"), QStringLiteral("Meta+N"));
        QCOMPARE(f.shortcuts->sequence(QStringLiteral("next")), QStringLiteral("Meta+N"));
        QCOMPARE(entriesSpy.count(), 2);

        // Clear one shortcut.
        QVERIFY(f.shortcuts->setGlobalShortcut(QStringLiteral("playPause"), QString()));
        QCOMPARE(f.shortcuts->sequence(QStringLiteral("playPause")), QString());
        QCOMPARE(f.shortcuts->sequence(QStringLiteral("next")), QStringLiteral("Meta+N"));

        // Reset all global shortcuts.
        f.shortcuts->resetAll();
        QCOMPARE(f.shortcuts->sequence(QStringLiteral("next")), QString());
        QVERIFY(f.shortcuts->fakeSequence(QStringLiteral("next")).isEmpty());
    }

    void portalClearAndResetOpenConfigure()
    {
        Fixture f(true, true);
        QVERIFY(f.shortcuts->setGlobalShortcut(QStringLiteral("playPause"), QStringLiteral("Meta+P")));
        QCOMPARE(f.shortcuts->fakeConfigureCount(), 0);
        QVERIFY(!f.shortcuts->setGlobalShortcut(QStringLiteral("playPause"), QString()));
        QCOMPARE(f.shortcuts->fakeConfigureCount(), 1);
        QCOMPARE(f.shortcuts->sequence(QStringLiteral("playPause")), QStringLiteral("Meta+P"));
        f.shortcuts->resetAll();
        QCOMPARE(f.shortcuts->fakeConfigureCount(), 2);
    }

    void theRegistryWithoutABusIsNotAvailable()
    {
        Rust::GlobalShortcuts shortcuts;
        QVERIFY(!shortcuts.startOnAddress(QStringLiteral("unix:path=/nonexistent")));
        QVERIFY(!shortcuts.isAvailable());
        QVERIFY(!shortcuts.errorMessage().isEmpty());
    }

    void theServiceOnThePrivateBusDecidesTheAvailability()
    {
        const QString daemonPath = QStandardPaths::findExecutable(QStringLiteral("dbus-daemon"));
        if (daemonPath.isEmpty()) {
            QSKIP("dbus-daemon is not installed.");
        }
        QTemporaryDir busDir;
        QVERIFY(busDir.isValid());
        const QString socketPath = busDir.filePath(QStringLiteral("bus"));
        const QString confPath = busDir.filePath(QStringLiteral("bus.conf"));
        {
            QFile conf(confPath);
            QVERIFY(conf.open(QIODevice::WriteOnly | QIODevice::Truncate));
            const QByteArray xml = QStringLiteral(
                                       "<busconfig><type>session</type><listen>unix:path=%1</listen><auth>EXTERNAL</auth>"
                                       "<policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/>"
                                       "<allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>")
                                       .arg(socketPath)
                                       .toUtf8();
            conf.write(xml);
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
        daemon.process.start(daemonPath, {QStringLiteral("--config-file=") + confPath, QStringLiteral("--nofork"), QStringLiteral("--print-address=1")});
        if (!daemon.process.waitForStarted(5000) || !daemon.process.waitForReadyRead(5000)) {
            QSKIP("The private session bus does not start.");
        }
        const QString address = QString::fromUtf8(daemon.process.readLine()).trimmed();
        QVERIFY(!address.isEmpty());

        {
            Rust::GlobalShortcuts withoutPortal;
            QVERIFY2(withoutPortal.startOnAddress(address), qPrintable(withoutPortal.errorMessage()));
            QVERIFY(!withoutPortal.isAvailable());
        }

        // Run a minimal fake portal on a worker thread because startOnAddress blocks the calling thread.
        struct ThreadGuard {
            QThread thread;
            QObject *worker = nullptr;
            QString busName;
            ~ThreadGuard()
            {
                if (worker && thread.isRunning()) {
                    QMetaObject::invokeMethod(
                        worker,
                        [&]() {
                            QDBusConnection bus(busName);
                            if (bus.isConnected()) {
                                bus.unregisterObject(QStringLiteral("/org/freedesktop/portal/desktop"));
                                bus.unregisterService(QStringLiteral("org.freedesktop.portal.Desktop"));
                            }
                            QDBusConnection::disconnectFromBus(busName);
                            delete worker;
                            worker = nullptr;
                        },
                        Qt::BlockingQueuedConnection);
                }
                thread.quit();
                thread.wait(5000);
            }
        } service;
        service.busName = QStringLiteral("portal-service-rs");
        service.worker = new QObject();
        service.worker->moveToThread(&service.thread);
        service.thread.start();
        bool connected = false;
        bool serviceRegistered = false;
        bool objectRegistered = false;
        QString busError;
        QMetaObject::invokeMethod(
            service.worker,
            [&]() {
                QDBusConnection bus = QDBusConnection::connectToBus(address, service.busName);
                auto *portal = new FakePortalService(bus, service.worker);
                connected = bus.isConnected();
                if (!connected) {
                    busError = bus.lastError().message();
                    return;
                }
                serviceRegistered = bus.registerService(QStringLiteral("org.freedesktop.portal.Desktop"));
                if (!serviceRegistered) {
                    busError = bus.lastError().message();
                    return;
                }
                objectRegistered = bus.registerObject(QStringLiteral("/org/freedesktop/portal/desktop"),
                                                      portal,
                                                      QDBusConnection::ExportAllSlots | QDBusConnection::ExportAllProperties);
                if (!objectRegistered) {
                    busError = bus.lastError().message();
                }
            },
            Qt::BlockingQueuedConnection);
        QVERIFY2(connected, qPrintable(busError));
        QVERIFY2(serviceRegistered, qPrintable(busError));
        QVERIFY2(objectRegistered, qPrintable(busError));

        {
            Rust::GlobalShortcuts withPortal;
            QVERIFY2(withPortal.startOnAddress(address), qPrintable(withPortal.errorMessage()));
            QVERIFY(withPortal.isAvailable());
        }
    }

    void theContractOfGlobalShortcutsStaysTheSame()
    {
        QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/GlobalShortcuts.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "GlobalShortcuts.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        const QJsonObject roles = golden.take(QStringLiteral("roles")).toObject();
        golden.remove(QStringLiteral("qml"));
        const QByteArray actualText = QJsonDocument(Testing::dumpContract(Rust::GlobalShortcuts::staticMetaObject)).toJson();
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));

        Rust::GlobalShortcuts shortcuts;
        QCOMPARE(QJsonDocument(Testing::dumpRoles(shortcuts)).toJson(), QJsonDocument(roles).toJson());
    }
};

QTEST_MAIN(TestGlobalShortcutsRs)
#include "tst_globalshortcuts.moc"
