// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_mpris.cpp to the Rust object MprisLink (crate flutterplay_desktop, module mpris_link).
// The tests use a private session bus (dbus-daemon), the fake server, and the scripted player.
#include "flutterplay_desktop/src/backend.cxxqt.h"
#include "flutterplay_desktop/src/group_playback.cxxqt.h"
#include "flutterplay_desktop/src/mpris_link.cxxqt.h"
#include "flutterplay_desktop/src/play_queue_model.cxxqt.h"
#include "flutterplay_desktop/src/playback.cxxqt.h"
#include "flutterplay_desktop/src/playback_controller.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "testing/fakenavidrome.h"
#include "ui/shim/enums.h"

#include <KLocalizedString>

#include <QCoreApplication>
#include <QDBusArgument>
#include <QDBusConnection>
#include <QDBusConnectionInterface>
#include <QDBusMessage>
#include <QDBusObjectPath>
#include <QDBusPendingCall>
#include <QDBusVariant>
#include <QDir>
#include <QFileInfo>
#include <QProcess>
#include <QSignalSpy>
#include <QStandardPaths>
#include <QTemporaryDir>
#include <QTest>
#include <QUrl>

#include <clocale>
#include <memory>
#include <string>

using namespace Flutterplay;
using namespace Flutterplay::Testing;

namespace
{
const QString kService = QStringLiteral("org.mpris.MediaPlayer2.flutterplay");
const QString kPath = QStringLiteral("/org/mpris/MediaPlayer2");
const QString kPlayer = QStringLiteral("org.mpris.MediaPlayer2.Player");
const QString kRoot = QStringLiteral("org.mpris.MediaPlayer2");
constexpr auto kNoTrack = "/org/mpris/MediaPlayer2/TrackList/NoTrack";
constexpr int waitMs = 15'000;

using QueueRepeatMode = Rust::PlayQueueModel::PlayQueueModelRepeatMode;

class Client : public QObject
{
    Q_OBJECT

public:
    struct Notice {
        QString interface;
        QVariantMap changed;
    };

    explicit Client(const QDBusConnection &bus)
        : m_bus(bus)
    {
        QVERIFY(m_bus.connect(kService,
                              kPath,
                              QStringLiteral("org.freedesktop.DBus.Properties"),
                              QStringLiteral("PropertiesChanged"),
                              this,
                              SLOT(onPropertiesChanged(QString, QVariantMap, QStringList))));
        QVERIFY(m_bus.connect(kService, kPath, kPlayer, QStringLiteral("Seeked"), this, SLOT(onSeeked(qlonglong))));
    }

    QList<Notice> notices;
    QList<qlonglong> seeks;

    QDBusMessage call(const QString &interface, const QString &method, const QVariantList &arguments = {})
    {
        QDBusMessage message = QDBusMessage::createMethodCall(kService, kPath, interface, method);
        message.setArguments(arguments);
        return wait(m_bus.asyncCall(message));
    }

    QVariant get(const QString &interface, const QString &name)
    {
        const QDBusMessage reply = call(QStringLiteral("org.freedesktop.DBus.Properties"), QStringLiteral("Get"), {interface, name});
        if (reply.type() != QDBusMessage::ReplyMessage) {
            return {};
        }
        return reply.arguments().value(0).value<QDBusVariant>().variant();
    }

    QVariantMap metadata()
    {
        return qdbus_cast<QVariantMap>(get(kPlayer, QStringLiteral("Metadata")).value<QDBusArgument>());
    }

    QDBusMessage set(const QString &name, const QVariant &value)
    {
        return call(QStringLiteral("org.freedesktop.DBus.Properties"), QStringLiteral("Set"), {kPlayer, name, QVariant::fromValue(QDBusVariant(value))});
    }

private Q_SLOTS:
    void onPropertiesChanged(const QString &interface, const QVariantMap &changed, const QStringList &)
    {
        notices.append({interface, changed});
    }
    void onSeeked(qlonglong position)
    {
        seeks.append(position);
    }

private:
    QDBusMessage wait(const QDBusPendingCall &pending)
    {
        if (!QTest::qWaitFor([&pending]() {
                return pending.isFinished();
            }, 10'000)) {
            qWarning("A D-Bus call did not end.");
        }
        return pending.reply();
    }

    QDBusConnection m_bus;
};
} // namespace

class TestMprisRs : public QObject
{
    Q_OBJECT

private:
    QProcess m_daemon;
    QString m_address;
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    ::rust::Box<TestWallet> m_wallet = new_test_wallet();

    struct Fixture {
        explicit Fixture(const QString &address)
            : bus(QDBusConnection::connectToBus(address, QStringLiteral("mpris-client-%1").arg(++counter)))
        {
        }
        ~Fixture()
        {
            mpris.reset();
            playback.reset();
            session.reset();
            const QString name = bus.name();
            bus = QDBusConnection(QString());
            QDBusConnection::disconnectFromBus(name);
            stop_test_app();
        }
        QDBusConnection bus;
        std::unique_ptr<Backend> session;
        std::unique_ptr<Rust::Playback> playback;
        std::unique_ptr<Rust::MprisLink> mpris;
        static inline int counter = 0;
    };

    std::unique_ptr<Fixture> makeFixture(FakeNavidrome *server = nullptr, bool restoreQueue = true)
    {
        stop_test_app();
        const std::string data = m_data.path().toStdString();
        const std::string cache = m_cache.path().toStdString();
        prepare_test_app_scripted(::rust::Str(data), ::rust::Str(cache), *m_wallet);
        auto f = std::make_unique<Fixture>(m_address);
        f->session = std::make_unique<Backend>();
        f->playback = std::make_unique<Rust::Playback>();
        f->playback->setRestoreQueue(restoreQueue);
        f->mpris = std::make_unique<Rust::MprisLink>();
        if (!f->mpris->startOnAddress(m_address)) {
            qFatal("%s", qPrintable(f->mpris->errorMessage()));
        }
        f->session->start();
        if (server) {
            f->session->connectToServer(QString(), server->url().toString(), server->user, server->password);
            f->session->confirmPlainHttp();
        }
        return f;
    }

    static void waitForLibrary(Backend &session)
    {
        QTRY_COMPARE_WITH_TIMEOUT(session.getState(), Backend::BackendState::Ready, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!session.getSyncing() && session.getLastSyncTime().isValid(), 30'000);
    }

    static Rust::PlayQueueModel &queueOf(std::unique_ptr<Fixture> &f)
    {
        return *f->playback->getQueue();
    }

    static Rust::PlaybackController &controllerOf(std::unique_ptr<Fixture> &f)
    {
        return *f->playback->getController();
    }

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C");
        KLocalizedString::setApplicationDomain("flutterplay");
        QVERIFY(m_data.isValid());
        QVERIFY(m_cache.isValid());

        const QString daemon = QStandardPaths::findExecutable(QStringLiteral("dbus-daemon"));
        if (daemon.isEmpty()) {
            QSKIP("dbus-daemon is not installed.");
        }
        m_daemon.start(daemon, {QStringLiteral("--session"), QStringLiteral("--nofork"), QStringLiteral("--print-address=1")});
        if (!m_daemon.waitForStarted(5000) || !m_daemon.waitForReadyRead(5000)) {
            QSKIP("The private session bus does not start.");
        }
        m_address = QString::fromUtf8(m_daemon.readLine()).trimmed();
        if (m_address.isEmpty()) {
            QSKIP("The private session bus gave no address.");
        }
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

    void cleanupTestCase()
    {
        m_daemon.terminate();
        m_daemon.waitForFinished(5000);
    }

    void theRootInterfaceDescribesTheApplication()
    {
        auto f = makeFixture();
        Client client(f->bus);
        QCOMPARE(client.get(kRoot, QStringLiteral("Identity")).toString(), QStringLiteral("flutterplay"));
        QCOMPARE(client.get(kRoot, QStringLiteral("DesktopEntry")).toString(), QStringLiteral("local.arae.flutterplay"));
        QCOMPARE(client.get(kRoot, QStringLiteral("HasTrackList")).toBool(), false);
        QCOMPARE(client.get(kRoot, QStringLiteral("CanQuit")).toBool(), true);
        QCOMPARE(client.get(kRoot, QStringLiteral("CanRaise")).toBool(), true);
        QCOMPARE(client.get(kPlayer, QStringLiteral("Rate")).toDouble(), 1.0);
        QCOMPARE(client.get(kPlayer, QStringLiteral("MinimumRate")).toDouble(), 0.25);
        QCOMPARE(client.get(kPlayer, QStringLiteral("MaximumRate")).toDouble(), 4.0);
        QCOMPARE(client.get(kPlayer, QStringLiteral("CanControl")).toBool(), true);
    }

    void raiseAndQuitReachTheApplication()
    {
        auto f = makeFixture();
        Client client(f->bus);
        QSignalSpy raise(f->mpris.get(), &Rust::MprisLink::raiseRequested);
        QSignalSpy quit(f->mpris.get(), &Rust::MprisLink::quitRequested);
        client.call(kRoot, QStringLiteral("Raise"));
        QTRY_COMPARE(raise.count(), 1);
        client.call(kRoot, QStringLiteral("Quit"));
        QTRY_COMPARE(quit.count(), 1);
    }

    void noSongGivesEmptyMetadataWithTheNoTrackId()
    {
        auto f = makeFixture();
        Client client(f->bus);
        const QVariantMap metadata = client.metadata();
        QCOMPARE(metadata.size(), 1);
        QCOMPARE(metadata.value(QStringLiteral("mpris:trackid")).value<QDBusObjectPath>().path(), QString::fromLatin1(kNoTrack));
        QCOMPARE(client.get(kPlayer, QStringLiteral("PlaybackStatus")).toString(), QStringLiteral("Stopped"));
        QCOMPARE(client.get(kPlayer, QStringLiteral("CanPlay")).toBool(), false);
        QCOMPARE(client.get(kPlayer, QStringLiteral("CanSeek")).toBool(), false);
        QCOMPARE(client.get(kPlayer, QStringLiteral("CanGoNext")).toBool(), false);
    }

    void theMetadataHoldsTheFieldsOfTheSong()
    {
        FakeNavidrome server(1, 1, 3);
        server.ratings[QStringLiteral("s0-0-0")] = 4;
        server.failingEndpoint = QStringLiteral("getCoverArt");
        server.playQueue = {{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1")}, 0, 0, {}, QStringLiteral("other app")};
        QVERIFY(server.start());
        auto f = makeFixture(&server);
        waitForLibrary(*f->session);
        Client client(f->bus);
        QTRY_COMPARE_WITH_TIMEOUT(client.metadata().value(QStringLiteral("xesam:title")).toString(), QStringLiteral("Song 0000-0-00"), waitMs);

        const QVariantMap metadata = client.metadata();
        const QString trackId = metadata.value(QStringLiteral("mpris:trackid")).value<QDBusObjectPath>().path();
        QVERIFY(QDBusObjectPath(trackId).path() == trackId);
        QVERIFY(trackId.startsWith(QStringLiteral("/local/arae/flutterplay/track/")));
        QCOMPARE(metadata.value(QStringLiteral("xesam:title")).toString(), QStringLiteral("Song 0000-0-00"));
        QCOMPARE(metadata.value(QStringLiteral("xesam:album")).toString(), QStringLiteral("Album 0000-0"));
        QCOMPARE(metadata.value(QStringLiteral("xesam:artist")).toStringList(), QStringList{QStringLiteral("Artist 0000")});
        QCOMPARE(metadata.value(QStringLiteral("xesam:trackNumber")).toInt(), 1);
        QCOMPARE(metadata.value(QStringLiteral("xesam:discNumber")).toInt(), 1);
        QCOMPARE(metadata.value(QStringLiteral("xesam:genre")).toStringList(), QStringList{QStringLiteral("Rock")});
        QCOMPARE(metadata.value(QStringLiteral("xesam:userRating")).toDouble(), 0.8);
        QCOMPARE(metadata.value(QStringLiteral("mpris:length")).toLongLong(), 200'000'000);
        QVERIFY(!metadata.contains(QStringLiteral("mpris:artUrl")));

        controllerOf(f).next();
        QTRY_COMPARE_WITH_TIMEOUT(client.metadata().value(QStringLiteral("xesam:title")).toString(), QStringLiteral("Song 0000-0-01"), waitMs);
        QVERIFY(client.metadata().value(QStringLiteral("mpris:trackid")).value<QDBusObjectPath>().path() != trackId);
    }

    void aSongTwiceInTheQueueHasTwoTrackIds()
    {
        FakeNavidrome server(1, 1, 3);
        server.playQueue = {{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-0")}, 0, 0, {}, QStringLiteral("other app")};
        QVERIFY(server.start());
        auto f = makeFixture(&server);
        waitForLibrary(*f->session);
        Client client(f->bus);
        QTRY_VERIFY_WITH_TIMEOUT(client.metadata().contains(QStringLiteral("xesam:title")), waitMs);
        const QString first = client.metadata().value(QStringLiteral("mpris:trackid")).value<QDBusObjectPath>().path();
        controllerOf(f).next();
        QTRY_VERIFY_WITH_TIMEOUT(client.metadata().value(QStringLiteral("mpris:trackid")).value<QDBusObjectPath>().path() != first, waitMs);
    }

    void thePlaybackStatusFollowsThePlayer()
    {
        FakeNavidrome server(1, 1, 3);
        server.playQueue = {{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1"), QStringLiteral("s0-0-2")}, 0, 0, {}, QStringLiteral("other app")};
        QVERIFY(server.start());
        auto f = makeFixture(&server);
        waitForLibrary(*f->session);
        Client client(f->bus);
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("count").toInt(), 3, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(client.get(kPlayer, QStringLiteral("PlaybackStatus")).toString(), QStringLiteral("Stopped"), waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(client.get(kPlayer, QStringLiteral("CanPlay")).toBool(), true, waitMs);

        client.call(kPlayer, QStringLiteral("Play"));
        QTRY_COMPARE_WITH_TIMEOUT(client.get(kPlayer, QStringLiteral("PlaybackStatus")).toString(), QStringLiteral("Playing"), waitMs);
        scripted_set_position(400);
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("positionMs").toLongLong() >= 400, waitMs);

        client.call(kPlayer, QStringLiteral("Pause"));
        QTRY_COMPARE_WITH_TIMEOUT(client.get(kPlayer, QStringLiteral("PlaybackStatus")).toString(), QStringLiteral("Paused"), waitMs);

        client.call(kPlayer, QStringLiteral("PlayPause"));
        QTRY_COMPARE_WITH_TIMEOUT(client.get(kPlayer, QStringLiteral("PlaybackStatus")).toString(), QStringLiteral("Playing"), waitMs);

        client.call(kPlayer, QStringLiteral("Stop"));
        QTRY_COMPARE_WITH_TIMEOUT(client.get(kPlayer, QStringLiteral("PlaybackStatus")).toString(), QStringLiteral("Stopped"), waitMs);

        bool sawPlaying = false;
        for (const Client::Notice &notice : std::as_const(client.notices)) {
            sawPlaying |= notice.changed.value(QStringLiteral("PlaybackStatus")).toString() == QStringLiteral("Playing");
        }
        QVERIFY(sawPlaying);
    }

    void nextAndPreviousReachTheController()
    {
        FakeNavidrome server(1, 1, 3);
        server.playQueue = {{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1"), QStringLiteral("s0-0-2")}, 0, 0, {}, QStringLiteral("other app")};
        QVERIFY(server.start());
        auto f = makeFixture(&server);
        waitForLibrary(*f->session);
        Client client(f->bus);
        QTRY_COMPARE_WITH_TIMEOUT(client.get(kPlayer, QStringLiteral("CanGoNext")).toBool(), true, waitMs);

        client.call(kPlayer, QStringLiteral("Next"));
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("currentIndex").toInt(), 1, waitMs);
        client.call(kPlayer, QStringLiteral("Next"));
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("currentIndex").toInt(), 2, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(client.get(kPlayer, QStringLiteral("CanGoNext")).toBool(), false, waitMs);
        client.call(kPlayer, QStringLiteral("Previous"));
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("currentIndex").toInt(), 1, waitMs);
    }

    void seekAndSetPositionUseTheLogicalPosition()
    {
        FakeNavidrome server(1, 1, 3);
        server.playQueue = {{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1"), QStringLiteral("s0-0-2")}, 0, 5000, {}, QStringLiteral("other app")};
        QVERIFY(server.start());
        auto f = makeFixture(&server);
        waitForLibrary(*f->session);
        Client client(f->bus);
        QTRY_COMPARE_WITH_TIMEOUT(client.get(kPlayer, QStringLiteral("Position")).toLongLong(), 5'000'000, waitMs);

        client.call(kPlayer, QStringLiteral("Seek"), {QVariant::fromValue<qlonglong>(2'000'000)});
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("positionMs").toLongLong(), 7000, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(client.seeks.size(), 1, waitMs);
        QCOMPARE(client.seeks.last(), 7'000'000);
        QTRY_COMPARE_WITH_TIMEOUT(client.get(kPlayer, QStringLiteral("Position")).toLongLong(), 7'000'000, waitMs);

        // A seek before the start gives the start.
        client.call(kPlayer, QStringLiteral("Seek"), {QVariant::fromValue<qlonglong>(-60'000'000)});
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("positionMs").toLongLong(), 0, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(client.seeks.size(), 2, waitMs);

        const QDBusObjectPath current(client.metadata().value(QStringLiteral("mpris:trackid")).value<QDBusObjectPath>().path());
        client.call(kPlayer, QStringLiteral("SetPosition"), {QVariant::fromValue(current), QVariant::fromValue<qlonglong>(9'000'000)});
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("positionMs").toLongLong(), 9000, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(client.seeks.last(), 9'000'000, waitMs);

        // A wrong track id, a negative position, and a position after the end do nothing.
        const int seekCount = client.seeks.size();
        client.call(kPlayer, QStringLiteral("SetPosition"), {QVariant::fromValue(QDBusObjectPath(QStringLiteral("/local/arae/flutterplay/track/999"))), QVariant::fromValue<qlonglong>(1'000'000)});
        client.call(kPlayer, QStringLiteral("SetPosition"), {QVariant::fromValue(current), QVariant::fromValue<qlonglong>(-1)});
        client.call(kPlayer, QStringLiteral("SetPosition"), {QVariant::fromValue(current), QVariant::fromValue<qlonglong>(201'000'000)});
        QTest::qWait(150);
        QCOMPARE(controllerOf(f).property("positionMs").toLongLong(), 9000);
        QCOMPARE(client.seeks.size(), seekCount);

        // A seek past the end goes to the next song.
        client.call(kPlayer, QStringLiteral("Seek"), {QVariant::fromValue<qlonglong>(250'000'000)});
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("currentIndex").toInt(), 1, waitMs);
    }

    void aSeekInTheApplicationSendsSeeked()
    {
        FakeNavidrome server(1, 1, 3);
        server.playQueue = {{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1")}, 0, 0, {}, QStringLiteral("other app")};
        QVERIFY(server.start());
        auto f = makeFixture(&server);
        waitForLibrary(*f->session);
        Client client(f->bus);
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("count").toInt(), 2, waitMs);

        controllerOf(f).seek(12'000);
        QTRY_COMPARE_WITH_TIMEOUT(client.seeks.size(), 1, waitMs);
        QCOMPARE(client.seeks.first(), 12'000'000);
    }

    void theVolumeWorksBothWays()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        auto f = makeFixture(&server);
        waitForLibrary(*f->session);
        Client client(f->bus);

        QCOMPARE(client.set(QStringLiteral("Volume"), 0.25).type(), QDBusMessage::ReplyMessage);
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("volume").toInt(), 25, waitMs);
        QCOMPARE(client.set(QStringLiteral("Volume"), 7.0).type(), QDBusMessage::ReplyMessage);
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("volume").toInt(), 100, waitMs);
        QCOMPARE(client.set(QStringLiteral("Volume"), -1.0).type(), QDBusMessage::ReplyMessage);
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("volume").toInt(), 0, waitMs);

        client.notices.clear();
        controllerOf(f).setProperty("volume", 60);
        QTRY_COMPARE_WITH_TIMEOUT(client.notices.size(), 1, waitMs);
        QCOMPARE(client.notices.first().changed.value(QStringLiteral("Volume")).toDouble(), 0.6);
        QCOMPARE(client.get(kPlayer, QStringLiteral("Volume")).toDouble(), 0.6);
    }

    void theRateWorksBothWaysWithinTheLimits()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        auto f = makeFixture(&server);
        waitForLibrary(*f->session);
        Client client(f->bus);

        QCOMPARE(client.set(QStringLiteral("Rate"), 1.5).type(), QDBusMessage::ReplyMessage);
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("speed").toDouble(), 1.5, waitMs);
        QCOMPARE(client.set(QStringLiteral("Rate"), 9.0).type(), QDBusMessage::ReplyMessage);
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("speed").toDouble(), 4.0, waitMs);
        QCOMPARE(client.set(QStringLiteral("Rate"), 0.0).type(), QDBusMessage::ReplyMessage);
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("speed").toDouble(), 0.25, waitMs);

        client.notices.clear();
        controllerOf(f).setProperty("speed", 2.0);
        QTRY_COMPARE_WITH_TIMEOUT(client.notices.size(), 1, waitMs);
        QCOMPARE(client.notices.first().changed.value(QStringLiteral("Rate")).toDouble(), 2.0);
        QCOMPARE(client.get(kPlayer, QStringLiteral("Rate")).toDouble(), 2.0);
    }

    void aGroupLocksTheRateToTheNormalSpeed()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        auto f = makeFixture(&server);
        waitForLibrary(*f->session);
        Client client(f->bus);

        controllerOf(f).setProperty("speed", 2.0);
        QTRY_COMPARE_WITH_TIMEOUT(client.get(kPlayer, QStringLiteral("Rate")).toDouble(), 2.0, waitMs);

        QVERIFY(f->playback->getGroup()->host(QStringLiteral("Room"), QStringLiteral("Me"), Rust::GroupPlayback::GroupPlaybackGroupMode::Equal, 0));
        QTRY_COMPARE_WITH_TIMEOUT(client.get(kPlayer, QStringLiteral("Rate")).toDouble(), 1.0, waitMs);
        QCOMPARE(client.get(kPlayer, QStringLiteral("MinimumRate")).toDouble(), 1.0);
        QCOMPARE(client.get(kPlayer, QStringLiteral("MaximumRate")).toDouble(), 1.0);
        QCOMPARE(client.set(QStringLiteral("Rate"), 3.0).type(), QDBusMessage::ReplyMessage);
        QTest::qWait(100);
        QCOMPARE(controllerOf(f).property("speed").toDouble(), 2.0);

        f->playback->getGroup()->leave();
        QTRY_COMPARE_WITH_TIMEOUT(client.get(kPlayer, QStringLiteral("Rate")).toDouble(), 2.0, waitMs);
    }

    void loopStatusAndShuffleWorkBothWays()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        auto f = makeFixture(&server);
        waitForLibrary(*f->session);
        Client client(f->bus);

        client.set(QStringLiteral("LoopStatus"), QStringLiteral("Track"));
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("repeat").toInt(), static_cast<int>(QueueRepeatMode::RepeatOne), waitMs);
        client.set(QStringLiteral("LoopStatus"), QStringLiteral("Playlist"));
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("repeat").toInt(), static_cast<int>(QueueRepeatMode::RepeatAll), waitMs);
        client.set(QStringLiteral("LoopStatus"), QStringLiteral("None"));
        QTRY_COMPARE_WITH_TIMEOUT(queueOf(f).property("repeat").toInt(), static_cast<int>(QueueRepeatMode::RepeatOff), waitMs);
        // A wrong value does nothing.
        client.set(QStringLiteral("LoopStatus"), QStringLiteral("Sometimes"));
        QTest::qWait(100);
        QCOMPARE(queueOf(f).property("repeat").toInt(), static_cast<int>(QueueRepeatMode::RepeatOff));
        client.set(QStringLiteral("Shuffle"), true);
        QTRY_VERIFY_WITH_TIMEOUT(queueOf(f).property("shuffle").toBool(), waitMs);

        controllerOf(f).setShuffle(false);
        controllerOf(f).setRepeat(Rust::PlaybackController::PlaybackControllerRepeatMode::RepeatOne);
        QTRY_COMPARE_WITH_TIMEOUT(client.get(kPlayer, QStringLiteral("LoopStatus")).toString(), QStringLiteral("Track"), waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(client.get(kPlayer, QStringLiteral("Shuffle")).toBool(), false, waitMs);
        controllerOf(f).setRepeat(Rust::PlaybackController::PlaybackControllerRepeatMode::RepeatAll);
        QTRY_COMPARE_WITH_TIMEOUT(client.get(kPlayer, QStringLiteral("LoopStatus")).toString(), QStringLiteral("Playlist"), waitMs);
    }

    void oneChangeBatchGivesOneNotice()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        auto f = makeFixture(&server);
        waitForLibrary(*f->session);
        Client client(f->bus);
        QCOMPARE(client.get(kPlayer, QStringLiteral("Shuffle")).toBool(), false);
        client.notices.clear();

        controllerOf(f).setRepeat(Rust::PlaybackController::PlaybackControllerRepeatMode::RepeatAll);
        controllerOf(f).setShuffle(true);
        controllerOf(f).setProperty("volume", 40);
        QTRY_VERIFY_WITH_TIMEOUT(!client.notices.isEmpty(), waitMs);
        QTest::qWait(200);
        QVariantMap merged;
        for (const Client::Notice &notice : std::as_const(client.notices)) {
            QCOMPARE(notice.interface, kPlayer);
            for (auto it = notice.changed.cbegin(); it != notice.changed.cend(); ++it) {
                merged.insert(it.key(), it.value());
            }
        }
        QCOMPARE(merged.keys(), (QStringList{QStringLiteral("LoopStatus"), QStringLiteral("Shuffle"), QStringLiteral("Volume")}));

        // A change that gives the same values gives no notice.
        client.notices.clear();
        controllerOf(f).setShuffle(true);
        controllerOf(f).setProperty("volume", 40);
        QTest::qWait(200);
        QVERIFY(client.notices.isEmpty());
    }

    void aSongChangeGivesOneNoticeWithTheNewSong()
    {
        FakeNavidrome server(1, 1, 3);
        server.playQueue = {{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1"), QStringLiteral("s0-0-2")}, 0, 0, {}, QStringLiteral("other app")};
        QVERIFY(server.start());
        auto f = makeFixture(&server);
        Client client(f->bus);
        waitForLibrary(*f->session);
        QTRY_VERIFY_WITH_TIMEOUT(!client.notices.isEmpty(), waitMs);
        QTest::qWait(200);
        client.notices.clear();

        controllerOf(f).next();
        QTRY_VERIFY_WITH_TIMEOUT(!client.notices.isEmpty(), waitMs);
        QTest::qWait(200);
        bool sawMetadata = false;
        for (const Client::Notice &notice : std::as_const(client.notices)) {
            sawMetadata |= notice.changed.contains(QStringLiteral("Metadata"));
        }
        QVERIFY(sawMetadata);
    }

    void openUriGivesAnError()
    {
        auto f = makeFixture();
        Client client(f->bus);
        const QDBusMessage reply = client.call(kPlayer, QStringLiteral("OpenUri"), {QStringLiteral("file:///tmp/a.mp3")});
        QCOMPARE(reply.type(), QDBusMessage::ErrorMessage);
        QCOMPARE(reply.errorName(), QStringLiteral("org.freedesktop.DBus.Error.NotSupported"));
    }

    void aSecondInstanceUsesTheNameWithItsProcessId()
    {
        auto f = makeFixture();
        QCOMPARE(f->mpris->registeredName(), kService);
        {
            Rust::MprisLink second;
            QVERIFY2(second.startOnAddress(m_address), qPrintable(second.errorMessage()));
            const QString expected = kService + QStringLiteral(".instance") + QString::number(QCoreApplication::applicationPid());
            QCOMPARE(second.registeredName(), expected);
            const QStringList names = f->bus.interface()->registeredServiceNames().value();
            QVERIFY(names.contains(kService));
            QVERIFY(names.contains(expected));

            Rust::MprisLink third;
            QVERIFY(!third.startOnAddress(m_address));
            QVERIFY(!third.errorMessage().isEmpty());
            QVERIFY(third.registeredName().isEmpty());
        }
        Client client(f->bus);
        QCOMPARE(client.get(kRoot, QStringLiteral("Identity")).toString(), QStringLiteral("flutterplay"));
    }

    void aBusThatIsNotConnectedGivesAnErrorNotACrash()
    {
        auto f = makeFixture();
        Rust::MprisLink disconnected;
        QVERIFY(!disconnected.startOnAddress(QStringLiteral("unix:path=/nonexistent")));
        QVERIFY(!disconnected.errorMessage().isEmpty());
        QVERIFY(disconnected.registeredName().isEmpty());
    }

    void theCoverFileOfTheSongIsInTheMetadataWhenItArrives()
    {
        FakeNavidrome server(1, 1, 2);
        server.playQueue = {{QStringLiteral("s0-0-0")}, 0, 0, {}, QStringLiteral("other app")};
        QVERIFY(server.start());
        auto f = makeFixture(&server);
        Client client(f->bus);
        waitForLibrary(*f->session);

        QTRY_VERIFY_WITH_TIMEOUT(client.metadata().contains(QStringLiteral("mpris:artUrl")), 10'000);
        const QUrl url(client.metadata().value(QStringLiteral("mpris:artUrl")).toString());
        QCOMPARE(url.scheme(), QStringLiteral("file"));
        QVERIFY(QFileInfo::exists(url.toLocalFile()));
        QVERIFY(url.toLocalFile().startsWith(m_cache.path()));

        bool sawCover = false;
        for (const Client::Notice &notice : std::as_const(client.notices)) {
            sawCover |= qdbus_cast<QVariantMap>(notice.changed.value(QStringLiteral("Metadata")).value<QDBusArgument>()).contains(QStringLiteral("mpris:artUrl"));
        }
        QVERIFY(sawCover);
    }
};

QTEST_MAIN(TestMprisRs)
#include "tst_mpris.moc"
