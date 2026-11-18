// SPDX-License-Identifier: GPL-3.0-or-later
// These tests use a private session bus (a dbus-daemon that the test starts) and the fake server only.
// When no private bus can start, the tests skip.
#include "core/player/clicktrack.h"
#include "testing/fakenavidrome.h"
#include "testing/memorycredentialstore.h"
#include "ui/glue/mpris.h"
#include "ui/glue/mprisexporter.h"
#include "ui/glue/playback.h"
#include "ui/glue/session.h"

#include <KLocalizedString>

#include <QDBusArgument>
#include <QDBusConnection>
#include <QDBusConnectionInterface>
#include <QDBusMessage>
#include <QDBusObjectPath>
#include <QDBusPendingCall>
#include <QDBusPendingReply>
#include <QDBusVariant>
#include <QProcess>
#include <QSignalSpy>
#include <QStandardPaths>
#include <QTemporaryDir>
#include <QTest>
#include <QUrl>

#include <clocale>

using namespace Araeplay;
using namespace Araeplay::Testing;

namespace
{
const QString kPlayer = QStringLiteral("org.mpris.MediaPlayer2.Player");
const QString kRoot = QStringLiteral("org.mpris.MediaPlayer2");
constexpr auto kNoTrack = "/org/mpris/MediaPlayer2/TrackList/NoTrack";

/// A client of the service. Its calls do not block, because the service lives in the same thread.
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
        QVERIFY(m_bus.connect(MprisExporter::serviceName(),
                              MprisExporter::objectPath(),
                              QStringLiteral("org.freedesktop.DBus.Properties"),
                              QStringLiteral("PropertiesChanged"),
                              this,
                              SLOT(onPropertiesChanged(QString, QVariantMap, QStringList))));
        QVERIFY(m_bus.connect(MprisExporter::serviceName(), MprisExporter::objectPath(), kPlayer, QStringLiteral("Seeked"), this, SLOT(onSeeked(qlonglong))));
    }

    QList<Notice> notices;
    QList<qlonglong> seeks;

    QDBusMessage call(const QString &interface, const QString &method, const QVariantList &arguments = {})
    {
        QDBusMessage message = QDBusMessage::createMethodCall(MprisExporter::serviceName(), MprisExporter::objectPath(), interface, method);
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

class TestMpris : public QObject
{
    Q_OBJECT

private:
    QProcess m_daemon;
    QString m_address;
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    QTemporaryDir m_audio;
    MemoryCredentialStore m_credentials;

    struct Fixture {
        explicit Fixture(TestMpris *test)
            : session(test->m_data.path(), test->m_cache.path(), &test->m_credentials)
            , playback(&session)
            , bus(QDBusConnection::connectToBus(test->m_address, QStringLiteral("mpris-service-%1").arg(++counter)))
        {
        }
        ~Fixture()
        {
            exporter.reset();
            mpris.reset();
            const QString name = bus.name();
            bus = QDBusConnection(QString());
            QDBusConnection::disconnectFromBus(name);
        }
        Session session;
        Playback playback;
        QDBusConnection bus;
        std::unique_ptr<Mpris> mpris;
        std::unique_ptr<MprisExporter> exporter;
        static inline int counter = 0;
    };

    /// A playback object without a server. The song ids are the names of the audio files. The exporter is running.
    std::unique_ptr<Fixture> makeFixture()
    {
        auto fixture = std::make_unique<Fixture>(this);
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        QString error;
        if (!fixture->playback.initialize(options, &error)) {
            qFatal("%s", qPrintable(error));
        }
        fixture->playback.controller()->setStreamUrlProvider([this](const Song &song) {
            return m_audio.filePath(song.id + QStringLiteral(".wav"));
        });
        fixture->mpris = std::make_unique<Mpris>(&fixture->playback, &fixture->session);
        fixture->exporter = std::make_unique<MprisExporter>(fixture->mpris.get(), fixture->bus);
        QString startError;
        if (!fixture->exporter->start(&startError)) {
            qFatal("%s", qPrintable(startError));
        }
        return fixture;
    }

    static Song song(const QString &id, const QString &title)
    {
        Song result;
        result.id = id;
        result.title = title;
        result.durationMs = 20'000;
        return result;
    }

    static QList<Song> songs()
    {
        return {song(QStringLiteral("a"), QStringLiteral("First")), song(QStringLiteral("b"), QStringLiteral("Second")), song(QStringLiteral("c"), QStringLiteral("Third"))};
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

    void cleanupTestCase()
    {
        m_daemon.terminate();
        m_daemon.waitForFinished(5000);
    }

    void theRootInterfaceDescribesTheApplication()
    {
        auto f = makeFixture();
        Client client(f->bus);
        QCOMPARE(client.get(kRoot, QStringLiteral("Identity")).toString(), QStringLiteral("araeplay"));
        QCOMPARE(client.get(kRoot, QStringLiteral("DesktopEntry")).toString(), QStringLiteral("local.arae.araeplay"));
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
        QSignalSpy raise(f->mpris.get(), &Mpris::raiseRequested);
        QSignalSpy quit(f->mpris.get(), &Mpris::quitRequested);
        client.call(kRoot, QStringLiteral("Raise"));
        QCOMPARE(raise.count(), 1);
        client.call(kRoot, QStringLiteral("Quit"));
        QCOMPARE(quit.count(), 1);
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
        auto f = makeFixture();
        Client client(f->bus);
        Song first = song(QStringLiteral("a"), QStringLiteral("First"));
        first.albumName = QStringLiteral("An album");
        first.artistName = QStringLiteral("An artist");
        first.trackNumber = 3;
        first.discNumber = 2;
        first.genre = QStringLiteral("Jazz");
        first.rating = 4;
        f->playback.controller()->restore({first, song(QStringLiteral("b"), QStringLiteral("Second"))}, 0, 0);
        QTRY_VERIFY(!client.notices.isEmpty());

        const QVariantMap metadata = client.metadata();
        const QString trackId = metadata.value(QStringLiteral("mpris:trackid")).value<QDBusObjectPath>().path();
        QVERIFY(QDBusObjectPath(trackId).path() == trackId); // The path is valid, or the constructor would give an empty path.
        QVERIFY(trackId.startsWith(QStringLiteral("/local/arae/araeplay/track/")));
        QCOMPARE(metadata.value(QStringLiteral("xesam:title")).toString(), QStringLiteral("First"));
        QCOMPARE(metadata.value(QStringLiteral("xesam:album")).toString(), QStringLiteral("An album"));
        QCOMPARE(metadata.value(QStringLiteral("xesam:artist")).toStringList(), QStringList{QStringLiteral("An artist")});
        QCOMPARE(metadata.value(QStringLiteral("xesam:trackNumber")).toInt(), 3);
        QCOMPARE(metadata.value(QStringLiteral("xesam:discNumber")).toInt(), 2);
        QCOMPARE(metadata.value(QStringLiteral("xesam:genre")).toStringList(), QStringList{QStringLiteral("Jazz")});
        QCOMPARE(metadata.value(QStringLiteral("xesam:userRating")).toDouble(), 0.8);
        QCOMPARE(metadata.value(QStringLiteral("mpris:length")).toLongLong(), 20'000'000);
        QVERIFY(!metadata.contains(QStringLiteral("mpris:artUrl")));

        // The next song has another track id.
        f->playback.controller()->next();
        QTRY_VERIFY(client.metadata().value(QStringLiteral("xesam:title")).toString() == QStringLiteral("Second"));
        QVERIFY(client.metadata().value(QStringLiteral("mpris:trackid")).value<QDBusObjectPath>().path() != trackId);
    }

    void aSongTwiceInTheQueueHasTwoTrackIds()
    {
        auto f = makeFixture();
        Client client(f->bus);
        const Song a = song(QStringLiteral("a"), QStringLiteral("First"));
        f->playback.controller()->restore({a, a}, 0, 0);
        QTRY_VERIFY(client.metadata().contains(QStringLiteral("xesam:title")));
        const QString first = client.metadata().value(QStringLiteral("mpris:trackid")).value<QDBusObjectPath>().path();
        f->playback.controller()->next();
        QTRY_VERIFY(client.metadata().value(QStringLiteral("mpris:trackid")).value<QDBusObjectPath>().path() != first);
    }

    void thePlaybackStatusFollowsThePlayer()
    {
        auto f = makeFixture();
        Client client(f->bus);
        f->playback.controller()->restore(songs(), 0, 0);
        QTRY_COMPARE(client.get(kPlayer, QStringLiteral("PlaybackStatus")).toString(), QStringLiteral("Stopped"));
        QCOMPARE(client.get(kPlayer, QStringLiteral("CanPlay")).toBool(), true);

        client.call(kPlayer, QStringLiteral("Play"));
        QTRY_COMPARE(client.get(kPlayer, QStringLiteral("PlaybackStatus")).toString(), QStringLiteral("Playing"));
        QTRY_VERIFY(f->playback.controller()->positionMs() > 300);

        client.call(kPlayer, QStringLiteral("Pause"));
        QTRY_COMPARE(client.get(kPlayer, QStringLiteral("PlaybackStatus")).toString(), QStringLiteral("Paused"));

        client.call(kPlayer, QStringLiteral("PlayPause"));
        QTRY_COMPARE(client.get(kPlayer, QStringLiteral("PlaybackStatus")).toString(), QStringLiteral("Playing"));

        client.call(kPlayer, QStringLiteral("Stop"));
        QTRY_COMPARE(client.get(kPlayer, QStringLiteral("PlaybackStatus")).toString(), QStringLiteral("Stopped"));

        // The change reached the client as a notice.
        bool sawPlaying = false;
        for (const Client::Notice &notice : std::as_const(client.notices)) {
            sawPlaying |= notice.changed.value(QStringLiteral("PlaybackStatus")).toString() == QStringLiteral("Playing");
        }
        QVERIFY(sawPlaying);
    }

    void nextAndPreviousReachTheController()
    {
        auto f = makeFixture();
        Client client(f->bus);
        f->playback.controller()->restore(songs(), 0, 0);
        QCOMPARE(client.get(kPlayer, QStringLiteral("CanGoNext")).toBool(), true);
        client.call(kPlayer, QStringLiteral("Next"));
        QCOMPARE(f->playback.queue()->currentIndex(), 1);
        client.call(kPlayer, QStringLiteral("Next"));
        QCOMPARE(f->playback.queue()->currentIndex(), 2);
        QTRY_COMPARE(client.get(kPlayer, QStringLiteral("CanGoNext")).toBool(), false);
        client.call(kPlayer, QStringLiteral("Previous"));
        QCOMPARE(f->playback.queue()->currentIndex(), 1);
    }

    void seekAndSetPositionUseTheLogicalPosition()
    {
        auto f = makeFixture();
        Client client(f->bus);
        PlaybackController *controller = f->playback.controller();
        controller->restore(songs(), 0, 5000);
        QCOMPARE(client.get(kPlayer, QStringLiteral("Position")).toLongLong(), 5'000'000);

        client.call(kPlayer, QStringLiteral("Seek"), {QVariant::fromValue<qlonglong>(2'000'000)});
        QCOMPARE(controller->positionMs(), 7000);
        QTRY_COMPARE(client.seeks.size(), 1);
        QCOMPARE(client.seeks.last(), 7'000'000);
        QCOMPARE(client.get(kPlayer, QStringLiteral("Position")).toLongLong(), 7'000'000);

        // A seek before the start gives the start.
        client.call(kPlayer, QStringLiteral("Seek"), {QVariant::fromValue<qlonglong>(-60'000'000)});
        QCOMPARE(controller->positionMs(), 0);

        const QDBusObjectPath current(client.metadata().value(QStringLiteral("mpris:trackid")).value<QDBusObjectPath>().path());
        client.call(kPlayer, QStringLiteral("SetPosition"), {QVariant::fromValue(current), QVariant::fromValue<qlonglong>(9'000'000)});
        QCOMPARE(controller->positionMs(), 9000);
        QTRY_COMPARE(client.seeks.last(), 9'000'000);

        // A wrong track id, a negative position, and a position after the end do nothing.
        const int seekCount = client.seeks.size();
        client.call(kPlayer, QStringLiteral("SetPosition"), {QVariant::fromValue(QDBusObjectPath(QStringLiteral("/local/arae/araeplay/track/999"))), QVariant::fromValue<qlonglong>(1'000'000)});
        client.call(kPlayer, QStringLiteral("SetPosition"), {QVariant::fromValue(current), QVariant::fromValue<qlonglong>(-1)});
        client.call(kPlayer, QStringLiteral("SetPosition"), {QVariant::fromValue(current), QVariant::fromValue<qlonglong>(21'000'000)});
        QCOMPARE(controller->positionMs(), 9000);
        QTest::qWait(100);
        QCOMPARE(client.seeks.size(), seekCount);

        // A seek past the end goes to the next song.
        client.call(kPlayer, QStringLiteral("Seek"), {QVariant::fromValue<qlonglong>(60'000'000)});
        QCOMPARE(f->playback.queue()->currentIndex(), 1);
    }

    void aSeekInTheApplicationSendsSeeked()
    {
        auto f = makeFixture();
        Client client(f->bus);
        f->playback.controller()->restore(songs(), 0, 0);
        f->playback.controller()->seek(12'000);
        QTRY_COMPARE(client.seeks.size(), 1);
        QCOMPARE(client.seeks.first(), 12'000'000);
    }

    void theVolumeWorksBothWays()
    {
        auto f = makeFixture();
        Client client(f->bus);
        QVERIFY(client.set(QStringLiteral("Volume"), 0.25).type() == QDBusMessage::ReplyMessage);
        QCOMPARE(f->playback.controller()->volume(), 25);
        QVERIFY(client.set(QStringLiteral("Volume"), 7.0).type() == QDBusMessage::ReplyMessage);
        QCOMPARE(f->playback.controller()->volume(), 100);
        QVERIFY(client.set(QStringLiteral("Volume"), -1.0).type() == QDBusMessage::ReplyMessage);
        QCOMPARE(f->playback.controller()->volume(), 0);

        client.notices.clear();
        f->playback.controller()->setVolume(60);
        QTRY_COMPARE(client.notices.size(), 1);
        QCOMPARE(client.notices.first().changed.value(QStringLiteral("Volume")).toDouble(), 0.6);
        QCOMPARE(client.get(kPlayer, QStringLiteral("Volume")).toDouble(), 0.6);
    }

    void theRateWorksBothWaysWithinTheLimits()
    {
        auto f = makeFixture();
        Client client(f->bus);
        QVERIFY(client.set(QStringLiteral("Rate"), 1.5).type() == QDBusMessage::ReplyMessage);
        QCOMPARE(f->playback.controller()->speed(), 1.5);
        QVERIFY(client.set(QStringLiteral("Rate"), 9.0).type() == QDBusMessage::ReplyMessage);
        QCOMPARE(f->playback.controller()->speed(), 4.0);
        QVERIFY(client.set(QStringLiteral("Rate"), 0.0).type() == QDBusMessage::ReplyMessage);
        QCOMPARE(f->playback.controller()->speed(), 0.25);

        client.notices.clear();
        f->playback.controller()->setSpeed(2.0);
        QTRY_COMPARE(client.notices.size(), 1);
        QCOMPARE(client.notices.first().changed.value(QStringLiteral("Rate")).toDouble(), 2.0);
        QCOMPARE(client.get(kPlayer, QStringLiteral("Rate")).toDouble(), 2.0);
    }

    void aGroupLocksTheRateToTheNormalSpeed()
    {
        auto f = makeFixture();
        Client client(f->bus);
        f->playback.controller()->setSpeed(2.0);
        f->playback.controller()->setExternalSequencing(true);
        QTRY_COMPARE(client.get(kPlayer, QStringLiteral("Rate")).toDouble(), 1.0);
        QCOMPARE(client.get(kPlayer, QStringLiteral("MinimumRate")).toDouble(), 1.0);
        QCOMPARE(client.get(kPlayer, QStringLiteral("MaximumRate")).toDouble(), 1.0);
        QVERIFY(client.set(QStringLiteral("Rate"), 3.0).type() == QDBusMessage::ReplyMessage);
        QCOMPARE(f->playback.controller()->speed(), 2.0);
        f->playback.controller()->setExternalSequencing(false);
        QTRY_COMPARE(client.get(kPlayer, QStringLiteral("Rate")).toDouble(), 2.0);
    }

    void loopStatusAndShuffleWorkBothWays()
    {
        auto f = makeFixture();
        Client client(f->bus);
        PlayQueueModel *queue = f->playback.queue();

        client.set(QStringLiteral("LoopStatus"), QStringLiteral("Track"));
        QCOMPARE(queue->repeat(), PlayQueueModel::RepeatOne);
        client.set(QStringLiteral("LoopStatus"), QStringLiteral("Playlist"));
        QCOMPARE(queue->repeat(), PlayQueueModel::RepeatAll);
        client.set(QStringLiteral("LoopStatus"), QStringLiteral("None"));
        QCOMPARE(queue->repeat(), PlayQueueModel::RepeatOff);
        // A wrong value does nothing.
        client.set(QStringLiteral("LoopStatus"), QStringLiteral("Sometimes"));
        QCOMPARE(queue->repeat(), PlayQueueModel::RepeatOff);
        client.set(QStringLiteral("Shuffle"), true);
        QVERIFY(queue->shuffle());

        queue->setShuffle(false);
        queue->setRepeat(PlayQueueModel::RepeatOne);
        QTRY_COMPARE(client.get(kPlayer, QStringLiteral("LoopStatus")).toString(), QStringLiteral("Track"));
        QCOMPARE(client.get(kPlayer, QStringLiteral("Shuffle")).toBool(), false);
        queue->setRepeat(PlayQueueModel::RepeatAll);
        QTRY_COMPARE(client.get(kPlayer, QStringLiteral("LoopStatus")).toString(), QStringLiteral("Playlist"));
    }

    void oneChangeBatchGivesOneNotice()
    {
        auto f = makeFixture();
        Client client(f->bus);
        client.get(kPlayer, QStringLiteral("Shuffle")); // The client is connected.
        client.notices.clear();

        f->playback.queue()->setRepeat(PlayQueueModel::RepeatAll);
        f->playback.queue()->setShuffle(true);
        f->playback.controller()->setVolume(40);
        QTRY_VERIFY(!client.notices.isEmpty());
        QTest::qWait(200);
        QCOMPARE(client.notices.size(), 1);
        const QVariantMap changed = client.notices.first().changed;
        QCOMPARE(client.notices.first().interface, kPlayer);
        QCOMPARE(changed.keys(), (QStringList{QStringLiteral("LoopStatus"), QStringLiteral("Shuffle"), QStringLiteral("Volume")}));

        // A change that gives the same values gives no notice.
        client.notices.clear();
        f->playback.queue()->setShuffle(true);
        f->playback.controller()->setVolume(40);
        QTest::qWait(200);
        QVERIFY(client.notices.isEmpty());
    }

    void aSongChangeGivesOneNoticeWithTheNewSong()
    {
        auto f = makeFixture();
        Client client(f->bus);
        f->playback.controller()->restore(songs(), 0, 0);
        QTRY_VERIFY(!client.notices.isEmpty());
        QTest::qWait(200);
        client.notices.clear();

        f->playback.controller()->next();
        QTRY_VERIFY(!client.notices.isEmpty());
        QTest::qWait(200);
        QCOMPARE(client.notices.size(), 1);
        QVERIFY(client.notices.first().changed.contains(QStringLiteral("Metadata")));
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
        QCOMPARE(f->exporter->registeredName(), MprisExporter::serviceName());
        // A second process would have its own connection and its own objects.
        QDBusConnection other = QDBusConnection::connectToBus(m_address, QStringLiteral("mpris-second"));
        {
            Mpris second(&f->playback, &f->session);
            MprisExporter exporter(&second, other);
            QString error;
            QVERIFY2(exporter.start(&error), qPrintable(error));
            QCOMPARE(exporter.registeredName(), MprisExporter::instanceName(QCoreApplication::applicationPid()));
            QVERIFY(exporter.registeredName().startsWith(MprisExporter::serviceName() + QStringLiteral(".instance")));
            // A client sees both players on the bus.
            const QStringList names = f->bus.interface()->registeredServiceNames().value();
            QVERIFY(names.contains(MprisExporter::serviceName()));
            QVERIFY(names.contains(exporter.registeredName()));

            // The name with the process id is not free any more: a third instance in the same process runs without MPRIS.
            QDBusConnection third = QDBusConnection::connectToBus(m_address, QStringLiteral("mpris-third"));
            {
                Mpris last(&f->playback, &f->session);
                MprisExporter lastExporter(&last, third);
                QVERIFY(!lastExporter.start(&error));
                QVERIFY(!error.isEmpty());
                QVERIFY(lastExporter.registeredName().isEmpty());
            }
            third = QDBusConnection(QString());
            QDBusConnection::disconnectFromBus(QStringLiteral("mpris-third"));
        }
        // The first service still answers.
        Client client(f->bus);
        QCOMPARE(client.get(kRoot, QStringLiteral("Identity")).toString(), QStringLiteral("araeplay"));
        other = QDBusConnection(QString());
        QDBusConnection::disconnectFromBus(QStringLiteral("mpris-second"));
    }

    void aBusThatIsNotConnectedGivesAnErrorNotACrash()
    {
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        Playback playback(&session);
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        QVERIFY(playback.initialize(options));
        Mpris mpris(&playback, &session);
        MprisExporter exporter(&mpris, QDBusConnection::connectToBus(QStringLiteral("unix:path=/nonexistent"), QStringLiteral("mpris-none")));
        QString error;
        QVERIFY(!exporter.start(&error));
        QVERIFY(!error.isEmpty());
        QDBusConnection::disconnectFromBus(QStringLiteral("mpris-none"));
    }

    void theCoverFileOfTheSongIsInTheMetadataWhenItArrives()
    {
        FakeNavidrome server(1, 1, 2);
        QVERIFY(server.start());
        auto f = makeFixture();
        f->session.start();
        f->session.connectToServer(QString(), server.url().toString(), server.user, server.password);
        f->session.confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(f->session.state(), Session::Ready, 15'000);
        Client client(f->bus);

        Song first = song(QStringLiteral("a"), QStringLiteral("First"));
        first.coverArtId = QStringLiteral("mf-cover1");
        f->playback.controller()->restore({first}, 0, 0);
        QTRY_VERIFY_WITH_TIMEOUT(client.metadata().contains(QStringLiteral("mpris:artUrl")), 10'000);
        const QUrl url(client.metadata().value(QStringLiteral("mpris:artUrl")).toString());
        QCOMPARE(url.scheme(), QStringLiteral("file"));
        QVERIFY(QFileInfo::exists(url.toLocalFile()));
        QVERIFY(url.toLocalFile().startsWith(m_cache.path()));
        // The notice for the new cover came.
        bool sawCover = false;
        for (const Client::Notice &notice : std::as_const(client.notices)) {
            sawCover |= qdbus_cast<QVariantMap>(notice.changed.value(QStringLiteral("Metadata")).value<QDBusArgument>()).contains(QStringLiteral("mpris:artUrl"));
        }
        QVERIFY(sawCover);
    }
};

QTEST_MAIN(TestMpris)
#include "tst_mpris.moc"
