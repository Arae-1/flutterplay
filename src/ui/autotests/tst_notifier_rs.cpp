// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_notifier.cpp to the Rust object Notifier (crate araeplay_desktop, module notifier).
// The tests use the fake server, the scripted player, a fake sender, a fake window state, and a private session bus for the D-Bus check.
#include "araeplay_desktop/src/annotations.cxxqt.h"
#include "araeplay_desktop/src/app_settings.cxxqt.h"
#include "araeplay_desktop/src/backend.cxxqt.h"
#include "araeplay_desktop/src/notifier.cxxqt.h"
#include "araeplay_desktop/src/play_queue_model.cxxqt.h"
#include "araeplay_desktop/src/playback.cxxqt.h"
#include "araeplay_desktop/src/playback_controller.cxxqt.h"
#include "araeplay_desktop/src/testing.cxx.h"
#include "testing/fakenavidrome.h"
#include "ui/glue/autotests/fakenotificationsender.h"
#include "ui/shim/enums.h"

#include <KLocalizedString>

#include <QDBusAbstractAdaptor>
#include <QDBusConnection>
#include <QDir>
#include <QProcess>
#include <QStandardPaths>
#include <QTemporaryDir>
#include <QTest>
#include <QUrl>

#include <clocale>
#include <memory>
#include <string>

using namespace Araeplay;
using namespace Araeplay::Testing;
using Kind = NotificationSender::Kind;

namespace
{
class FakeDbusNotifications : public QObject
{
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.freedesktop.Notifications")

public:
    struct Call {
        QString appName;
        uint replacesId = 0;
        QString icon;
        QString summary;
        QString body;
        QStringList actions;
        QVariantMap hints;
        int timeout = -1;
    };

    QList<Call> calls;

public Q_SLOTS:
    QStringList GetCapabilities() const
    {
        return {QStringLiteral("body"), QStringLiteral("body-markup")};
    }

    uint Notify(const QString &appName,
                uint replacesId,
                const QString &appIcon,
                const QString &summary,
                const QString &body,
                const QStringList &actions,
                const QVariantMap &hints,
                int expireTimeout)
    {
        calls.append({appName, replacesId, appIcon, summary, body, actions, hints, expireTimeout});
        return static_cast<uint>(calls.size());
    }
};

QList<QVariant> songVariants(std::initializer_list<Song> songs)
{
    QList<QVariant> list;
    for (const Song &value : songs) {
        list.append(QVariant::fromValue(value));
    }
    return list;
}
} // namespace

class TestNotifierRs : public QObject
{
    Q_OBJECT

private:
    static constexpr int waitMs = 15'000;
    static constexpr qint64 errorIntervalMs = 30'000;

    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    QTemporaryDir m_config;
    ::rust::Box<TestWallet> m_wallet = new_test_wallet();
    int m_configCounter = 0;

    struct Fixture {
        ~Fixture()
        {
            notifier.reset();
            annotations.reset();
            playback.reset();
            session.reset();
            stop_test_app();
        }
        std::unique_ptr<Backend> session;
        std::unique_ptr<Rust::Playback> playback;
        std::unique_ptr<Rust::Annotations> annotations;
        FakeWindowState window;
        FakeNotificationSender sender;
        std::unique_ptr<Rust::Notifier> notifier;
    };

    void makeFixture(FakeNavidrome &server, Fixture &f, bool restoreQueue = false)
    {
        stop_test_app();
        const std::string data = m_data.path().toStdString();
        const std::string cache = m_cache.path().toStdString();
        prepare_test_app_scripted(::rust::Str(data), ::rust::Str(cache), *m_wallet);

        f.session = std::make_unique<Backend>();
        f.playback = std::make_unique<Rust::Playback>();
        f.playback->setRestoreQueue(restoreQueue);
        f.annotations = std::make_unique<Rust::Annotations>();
        f.notifier = std::make_unique<Rust::Notifier>();
        f.notifier->setSender(&f.sender);
        f.notifier->setWindowState(&f.window);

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

    static Song song(int index, const QString &coverArtId = QString())
    {
        Song result;
        result.id = QStringLiteral("s0-0-%1").arg(index);
        result.title = QStringLiteral("Title %1").arg(index);
        result.artistName = QStringLiteral("Artist %1").arg(index);
        result.albumName = QStringLiteral("Album %1").arg(index);
        result.coverArtId = coverArtId;
        return result;
    }

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C");
        KLocalizedString::setApplicationDomain("araeplay");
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

    void settingIsOnByDefaultAndIsStored()
    {
        const QString file = m_config.filePath(QStringLiteral("setting-%1").arg(++m_configCounter));
        {
            Rust::AppSettings settings;
            settings.setConfigPath(file);
            settings.load();
            QVERIFY(settings.notifyOnSongChangeValue());
            settings.setNotifyOnSongChange(false);
            settings.shutdown();
        }
        Rust::AppSettings settings;
        settings.setConfigPath(file);
        settings.load();
        QVERIFY(!settings.notifyOnSongChangeValue());
        settings.shutdown();
    }

    void aSongChangeWithAnInactiveWindowSendsOneNotification()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        f.playback->playSongList(songVariants({song(1)}));
        QTRY_COMPARE_WITH_TIMEOUT(f.sender.calls.size(), 1, waitMs);
        const auto call = f.sender.calls.first();
        QCOMPARE(call.kind, Kind::Song);
        QCOMPARE(call.title, QStringLiteral("Song 0000-0-01"));
        QCOMPARE(call.text, QStringLiteral("Artist 0000 - Album 0000-0"));
        QVERIFY(!call.cover.isNull());
    }

    void aSongWithOnlyOnePartOfTheDetailsShowsThatPart()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        QVERIFY(library_seed_custom_song(::rust::Str("custom-1"), ::rust::Str("Title 1"), ::rust::Str("Artist 1"), ::rust::Str(""), ::rust::Str("")));
        Song noAlbum;
        noAlbum.id = QStringLiteral("custom-1");
        noAlbum.title = QStringLiteral("Title 1");
        noAlbum.artistName = QStringLiteral("Artist 1");
        f.playback->playSongList(songVariants({noAlbum}));
        QTRY_COMPARE_WITH_TIMEOUT(f.sender.calls.size(), 1, waitMs);
        QCOMPARE(f.sender.calls.first().text, QStringLiteral("Artist 1"));
    }

    void theCoverComesFromTheCache()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        f.playback->playSongList(songVariants({song(1, QStringLiteral("al-1"))}));
        QTRY_COMPARE_WITH_TIMEOUT(f.sender.calls.size(), 1, waitMs);
        QVERIFY(!f.sender.calls.first().cover.isNull());
    }

    void aCoverThatFailsStillSendsTheNotification()
    {
        FakeNavidrome server(1, 1, 5);
        server.failingEndpoint = QStringLiteral("getCoverArt");
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        f.playback->playSongList(songVariants({song(1, QStringLiteral("none-1"))}));
        QTRY_COMPARE_WITH_TIMEOUT(f.sender.calls.size(), 1, waitMs);
        QVERIFY(f.sender.calls.first().cover.isNull());
    }

    void anActiveWindowGetsNoNotification()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        f.window.active = true;
        f.playback->playSongList(songVariants({song(1), song(2)}));
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), waitMs);
        controllerOf(f).next();
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("currentSong").value<Song>().id, song(2).id, waitMs);
        QTest::qWait(200);
        QVERIFY(f.sender.calls.isEmpty());
    }

    void theRestoreOfTheQueueAndItsPlaySendNothing()
    {
        FakeNavidrome server(1, 1, 5);
        server.playQueue = {{QStringLiteral("s0-0-1"), QStringLiteral("s0-0-2")}, 1, 0, {}, QStringLiteral("other app")};
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f, true);
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("count").toInt(), 2, waitMs);
        QCOMPARE(queueOf(f).property("currentIndex").toInt(), 1);
        QTest::qWait(200);
        QVERIFY(f.sender.calls.isEmpty());

        controllerOf(f).play();
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), waitMs);
        QTest::qWait(200);
        QVERIFY(f.sender.calls.isEmpty());
    }

    void theSameSongAgainSendsNothing()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        f.playback->playSongList(songVariants({song(1), song(2)}));
        QTRY_COMPARE_WITH_TIMEOUT(f.sender.calls.size(), 1, waitMs);

        controllerOf(f).pause();
        controllerOf(f).play();
        controllerOf(f).stop();
        controllerOf(f).play();
        controllerOf(f).playIndex(0);
        QTest::qWait(300);
        QCOMPARE(f.sender.calls.size(), 1);

        controllerOf(f).next();
        QTRY_COMPARE_WITH_TIMEOUT(f.sender.calls.size(), 2, waitMs);
        QCOMPARE(f.sender.calls.last().title, QStringLiteral("Song 0000-0-02"));
    }

    void aStepWhilePausedSendsNothing()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        f.playback->playSongList(songVariants({song(1), song(2)}));
        QTRY_COMPARE_WITH_TIMEOUT(f.sender.calls.size(), 1, waitMs);
        controllerOf(f).pause();
        QTRY_VERIFY_WITH_TIMEOUT(!controllerOf(f).property("playing").toBool(), waitMs);
        controllerOf(f).next();
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("currentIndex").toInt(), 1, waitMs);
        QTest::qWait(300);
        QCOMPARE(f.sender.calls.size(), 1);
    }

    void aQuickSecondChangeSendsTheNewSongOfTheSameKind()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        f.playback->playSongList(songVariants({song(1), song(2)}));
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("count").toInt(), 2, waitMs);
        controllerOf(f).next();
        QTRY_VERIFY_WITH_TIMEOUT(f.sender.count(Kind::Song) >= 1, waitMs);
        QTest::qWait(300);
        QCOMPARE(f.sender.calls.size(), f.sender.count(Kind::Song));
        QCOMPARE(f.sender.calls.last().title, QStringLiteral("Song 0000-0-02"));
    }

    void withTheSettingOffSongsSendNothingAndErrorsStillSend()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        f.notifier->setNotifyOnSongChange(false);
        f.playback->playSongList(songVariants({song(1), song(2)}));
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), waitMs);
        controllerOf(f).next();
        QTest::qWait(300);
        QVERIFY(f.sender.calls.isEmpty());

        server.failingEndpoint = QStringLiteral("star");
        f.annotations->setStarred(QVariant::fromValue(song(2)), true);
        QTRY_COMPARE_WITH_TIMEOUT(f.sender.count(Kind::Error), 1, waitMs);
    }

    void anErrorSendsAlsoWhenTheWindowIsActive()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        f.window.active = true;
        server.failingEndpoint = QStringLiteral("star");
        f.annotations->setStarred(QVariant::fromValue(song(1)), true);
        QTRY_COMPARE_WITH_TIMEOUT(f.sender.count(Kind::Error), 1, waitMs);
        const auto call = f.sender.calls.first();
        QVERIFY(!call.title.isEmpty());
        QVERIFY(call.text.contains(QStringLiteral("Title 1")));
    }

    void aSongThatCannotLoadSendsAnError()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        f.window.active = true;
        f.playback->playSongList(songVariants({song(1)}));
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), waitMs);
        scripted_fail_song("decoder failed");
        QTRY_VERIFY_WITH_TIMEOUT(f.sender.count(Kind::Error) >= 1, waitMs);
        QVERIFY(f.sender.calls.first().text.contains(QStringLiteral("cannot be played")));
    }

    void aServerThatDoesNotAnswerSendsAnError()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        server.offline = true;
        f.session->refresh(true);
        QTRY_VERIFY_WITH_TIMEOUT(f.sender.count(Kind::Error) >= 1, 30'000);
        QVERIFY(!f.sender.calls.first().text.isEmpty());
    }

    void theSameErrorSendsOnceInThirtySeconds()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        server.failingEndpoint = QStringLiteral("star");
        const auto fail = [&f]() {
            f.annotations->dismissError();
            f.annotations->setStarred(QVariant::fromValue(song(1)), true);
            QTRY_VERIFY_WITH_TIMEOUT(!f.annotations->getErrorMessage().isEmpty(), waitMs);
            QTest::qWait(50);
        };
        f.notifier->setTestClockMs(0);
        fail();
        QCOMPARE(f.sender.count(Kind::Error), 1);

        f.notifier->setTestClockMs(errorIntervalMs - 1);
        fail();
        QCOMPARE(f.sender.count(Kind::Error), 1);

        f.notifier->setTestClockMs(errorIntervalMs);
        fail();
        QCOMPARE(f.sender.count(Kind::Error), 2);
    }

    void aPrivateSessionBusReceivesSongAndErrorNotifications()
    {
        const QString daemonExec = QStandardPaths::findExecutable(QStringLiteral("dbus-daemon"));
        if (daemonExec.isEmpty()) {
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
        daemon.process.start(daemonExec, {QStringLiteral("--session"), QStringLiteral("--nofork"), QStringLiteral("--print-address=1")});
        if (!daemon.process.waitForStarted(5000) || !daemon.process.waitForReadyRead(5000)) {
            QSKIP("The private session bus does not start.");
        }
        const QString address = QString::fromUtf8(daemon.process.readLine()).trimmed();
        QVERIFY(!address.isEmpty());

        QDBusConnection bus = QDBusConnection::connectToBus(address, QStringLiteral("notify-server"));
        QVERIFY(bus.isConnected());
        FakeDbusNotifications fakeDaemon;
        QVERIFY(bus.registerService(QStringLiteral("org.freedesktop.Notifications")));
        QVERIFY(bus.registerObject(QStringLiteral("/org/freedesktop/Notifications"), &fakeDaemon, QDBusConnection::ExportAllSlots));

        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        QTemporaryDir imageDir;
        QVERIFY(imageDir.isValid());
        f.notifier->setImageDir(imageDir.path());
        QVERIFY2(f.notifier->startOnAddress(address), qPrintable(f.notifier->errorMessage()));

        f.playback->playSongList(songVariants({song(1, QStringLiteral("al-1"))}));
        QTRY_COMPARE_WITH_TIMEOUT(fakeDaemon.calls.size(), 1, waitMs);
        const auto songCall = fakeDaemon.calls.first();
        QCOMPARE(songCall.appName, QStringLiteral("araeplay"));
        QCOMPARE(songCall.icon, QStringLiteral("multimedia-audio-player"));
        QCOMPARE(songCall.summary, QStringLiteral("Song 0000-0-01"));
        QCOMPARE(songCall.body, QStringLiteral("Artist 0000 - Album 0000-0"));
        QCOMPARE(songCall.hints.value(QStringLiteral("x-kde-eventId")).toString(), QStringLiteral("songChanged"));
        QCOMPARE(songCall.hints.value(QStringLiteral("desktop-entry")).toString(), QStringLiteral("local.arae.araeplay"));
        QVERIFY(songCall.hints.contains(QStringLiteral("image-path")));

        server.failingEndpoint = QStringLiteral("star");
        f.annotations->setStarred(QVariant::fromValue(song(1)), true);
        QTRY_COMPARE_WITH_TIMEOUT(fakeDaemon.calls.size(), 2, waitMs);
        const auto errorCall = fakeDaemon.calls.last();
        QCOMPARE(errorCall.icon, QStringLiteral("dialog-error"));
        QCOMPARE(errorCall.summary, QStringLiteral("The change was not saved"));
        QCOMPARE(errorCall.hints.value(QStringLiteral("x-kde-eventId")).toString(), QStringLiteral("error"));

        f.notifier.reset();
        bus.unregisterObject(QStringLiteral("/org/freedesktop/Notifications"));
        bus.unregisterService(QStringLiteral("org.freedesktop.Notifications"));
        bus = QDBusConnection(QString());
        QDBusConnection::disconnectFromBus(QStringLiteral("notify-server"));
    }
};

QTEST_MAIN(TestNotifierRs)
#include "tst_notifier_rs.moc"
