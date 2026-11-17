// SPDX-License-Identifier: GPL-3.0-or-later
// GroupPlayback with real players: a host and members in one process, on the localhost transport and the null audio output.
// The audio of a real sound card is not part of these tests. The positions are the positions that mpv reports.
// The server tests use the fake server only. No test talks to a real server.
#include "core/api/httptransport.h"
#include "core/player/clicktrack.h"
#include "core/player/mpvplayer.h"
#include "core/player/playbackcontroller.h"
#include "core/queue/playqueuesync.h"
#include "core/scrobble/playtracker.h"
#include "group/clock.h"
#include "group/discoverybackend.h"
#include "group/groupbrowser.h"
#include "group/groupplayback.h"
#include "group/syncmath.h"
#include "testing/fakediscovery.h"
#include "testing/fakenavidrome.h"
#include "testlink.h"

#include <QNetworkAccessManager>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <algorithm>
#include <clocale>
#include <functional>
#include <memory>

using namespace Araeplay;
using namespace Araeplay::Testing;
using namespace Qt::StringLiterals;

namespace
{
constexpr int waitMs = 20000;
constexpr qint64 songSeconds = 8;
constexpr qint64 nominalLengthMs = 60000; ///< The length that the resolver gives. The files are shorter.

Song makeSong(const QString &id)
{
    Song song;
    song.id = id;
    song.title = QStringLiteral("Title ") + id;
    song.artistName = QStringLiteral("Artist");
    song.albumName = QStringLiteral("Album");
    song.durationMs = nominalLengthMs;
    return song;
}
} // namespace

/// One device: its own player, queue, controller, and group object.
struct Device {
    Device(const QString &directory, const QStringList &failingSongs, const Clock *clock, DiscoveryPublisher *publisher = nullptr,
           DiscoveryBrowserBackend *browserBackend = nullptr, const std::function<void(GroupPlayback::Config &)> &configure = {})
    {
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        player.initialize(options);
        controller = std::make_unique<PlaybackController>(&player, &queue);
        controller->setStreamUrlProvider([directory, failingSongs](const Song &song) -> QString {
            const QString file = failingSongs.contains(song.id) ? QStringLiteral("missing") : song.id;
            return directory + QLatin1Char('/') + file + QStringLiteral(".wav");
        });
        GroupPlayback::Config config;
        config.clock = clock;
        config.publisher = publisher;
        config.browserBackend = browserBackend;
        if (configure) {
            configure(config);
        }
        config.songResolver = [](const SongInfo &info) {
            Song song = makeSong(info.songId);
            song.title = info.title;
            return song;
        };
        group = std::make_unique<GroupPlayback>(*controller, config);
        QObject::connect(&player, &MpvPlayer::stateChanged, &player, [this](PlaybackState state) { states.append(state); });
        QObject::connect(controller.get(), &PlaybackController::playBegan, controller.get(), [this](const Song &song) { began.append(song.id); });
    }

    bool playing(const QString &songId) const
    {
        return controller->isPlaying() && controller->queue()->currentSong().id == songId && player.state() == PlaybackState::Playing;
    }
    QString currentId() const
    {
        return controller->queue()->currentSong().id;
    }
    QStringList queueIds() const
    {
        QStringList ids;
        for (const Song &song : queue.songs()) {
            ids.append(song.id);
        }
        return ids;
    }
    /// True when the state Stopped or Loading showed up in the recorded states.
    bool sawGap() const
    {
        return states.contains(PlaybackState::Stopped) || states.contains(PlaybackState::Loading);
    }

    MpvPlayer player;
    PlayQueueModel queue;
    std::unique_ptr<PlaybackController> controller;
    std::unique_ptr<GroupPlayback> group;
    QList<PlaybackState> states;
    QStringList began;
};

class TestGroupPlayback : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_dir;
    SystemClock m_clock;
    // The clocks of the members have another start time, so that the clock sync has work to do.
    SkewedClock m_clockOne{m_clock, 12'345'000'000, 0.0};
    SkewedClock m_clockTwo{m_clock, -7'654'000'000, 0.0};

    /// Wait until every device plays past `positionMs`, then forget what the devices recorded. The seek makes states of its own.
    /// The records start after the seek. The wait follows the audio position and not the wall clock, so a slow machine cannot
    /// move the clear after the end of the song.
    static void forgetRecordsAfterSeek(const QList<Device *> &all, qint64 positionMs)
    {
        QTRY_VERIFY_WITH_TIMEOUT(std::all_of(all.cbegin(), all.cend(), [positionMs](const Device *d) { return d->controller->positionMs() >= positionMs; }), waitMs);
        for (Device *d : all) {
            d->states.clear();
            d->began.clear();
        }
    }

    std::unique_ptr<Device> device(const Clock *clock = nullptr, const QStringList &failing = {})
    {
        return std::make_unique<Device>(m_dir.path(), failing, clock ? clock : &m_clock);
    }

    /// A device with short times for the heartbeat and for the new tries after a loss. The values are the real values divided by 25 or more.
    std::unique_ptr<Device> quickDevice(int budgetMs = 20000)
    {
        return std::make_unique<Device>(m_dir.path(), QStringList(), &m_clock, nullptr, nullptr, [budgetMs](GroupPlayback::Config &config) {
            config.liveness = {50, 400};
            config.reconnectFirstDelayMs = 20;
            config.reconnectMaxDelayMs = 100;
            config.reconnectBudgetMs = budgetMs;
        });
    }

    static SongInfo info(const QString &id)
    {
        return {id, QStringLiteral("Title ") + id, QStringLiteral("Artist"), QStringLiteral("Album")};
    }

    /// Start a group on the host and let the members join.
    void formGroup(Device &host, const QList<Device *> &members, GroupMode mode)
    {
        QVERIFY(host.group->host(QStringLiteral("Party"), QStringLiteral("Party"), mode));
        QVERIFY(host.group->inGroup());
        QVERIFY(!host.group->joinKey().isEmpty());
        int index = 1;
        for (Device *member : members) {
            member->group->join(QStringLiteral("127.0.0.1"), host.group->port(), host.group->joinKey(), QStringLiteral("Member%1").arg(index++));
            QTRY_VERIFY_WITH_TIMEOUT(member->group->inGroup(), waitMs);
        }
        QTRY_COMPARE_WITH_TIMEOUT(int(host.group->state().members.size()), int(members.size()) + 1, waitMs);
    }

    void fillQueue(Device &host, const QStringList &ids)
    {
        for (const QString &id : ids) {
            host.group->add(makeSong(id));
        }
    }

    static void waitForQueue(const QList<Device *> &devices, const QStringList &ids)
    {
        for (Device *device : devices) {
            QTRY_COMPARE_WITH_TIMEOUT(device->queueIds(), ids, waitMs);
        }
    }

    std::optional<PositionReading> read(const Device &device) const
    {
        const auto pts = device.player.audioPts();
        const auto speed = device.player.speed();
        if (!pts || !speed) {
            return std::nullopt;
        }
        return PositionReading{qint64(*pts * 1e9), m_clock.nowNs(), *speed};
    }

    /// The offset of a device to the host in milliseconds, or a big number when a position is missing.
    double offsetMs(const Device &host, const Device &other) const
    {
        const auto reference = read(host);
        const auto reading = read(other);
        return reference && reading ? double(offsetBetween(*reference, *reading)) / 1e6 : 1e9;
    }

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C");
        qRegisterMetaType<Araeplay::CommandResult>();
        qRegisterMetaType<Araeplay::Notice>();
        qRegisterMetaType<Araeplay::GroupGuestTransport::Error>();
        QVERIFY(m_dir.isValid());
        for (const char *id : {"a", "b", "c", "d", "e"}) {
            QVERIFY(writeClickTrack(m_dir.filePath(QLatin1String(id) + QStringLiteral(".wav")), songSeconds));
        }
    }

    void threeDevicesPlayTheQueueInStepWithGaplessChanges()
    {
        auto host = device();
        auto one = device(&m_clockOne);
        auto two = device(&m_clockTwo);
        const QList<Device *> all{host.get(), one.get(), two.get()};
        formGroup(*host, {one.get(), two.get()}, GroupMode::Equal);
        QVERIFY(host->group->canControl());
        QVERIFY(one->group->canControl());
        QCOMPARE(one->group->groupName(), QStringLiteral("Party"));

        // A member adds a song in mode 1 too.
        fillQueue(*host, {QStringLiteral("a"), QStringLiteral("b")});
        one->group->add(makeSong(QStringLiteral("c")));
        waitForQueue(all, {QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")});
        QCOMPARE(one->group->queue()->rowCount(), 3);

        // The transport buttons act on the group: the play button of the controller of the host plays for everybody.
        host->controller->play();
        for (Device *d : all) {
            QTRY_VERIFY_WITH_TIMEOUT(d->playing(QStringLiteral("a")), waitMs);
        }
        // The next song is loaded ahead on every device.
        for (Device *d : all) {
            QTRY_VERIFY_WITH_TIMEOUT(d->player.hasNext(), waitMs);
        }
        QTest::qWait(3000);
        const double offsetOne = offsetMs(*host, *one);
        const double offsetTwo = offsetMs(*host, *two);
        qInfo().noquote() << QStringLiteral("offset to the host after 3 s: member 1 %1 ms, member 2 %2 ms").arg(offsetOne).arg(offsetTwo);
        QVERIFY(qAbs(offsetOne) < 50.0);
        QVERIFY(qAbs(offsetTwo) < 50.0);

        // A member presses next in mode 1: the host player changes the song.
        one->controller->next();
        for (Device *d : all) {
            QTRY_VERIFY_WITH_TIMEOUT(d->playing(QStringLiteral("b")), waitMs);
        }

        // The song ends on all devices: the next song starts without a stop in between.
        for (Device *d : all) {
            QTRY_VERIFY_WITH_TIMEOUT(d->player.hasNext(), waitMs);
        }
        host->group->seek((songSeconds - 3) * 1000);
        forgetRecordsAfterSeek(all, (songSeconds - 3) * 1000 + 300);
        for (Device *d : all) {
            QTRY_VERIFY_WITH_TIMEOUT(d->playing(QStringLiteral("c")), waitMs);
            QVERIFY2(d->began == QStringList{QStringLiteral("c")},
                     qPrintable(QStringLiteral("device %1: %2").arg(all.indexOf(d)).arg(d->began.join(QLatin1Char(',')))));
            QVERIFY2(!d->sawGap(), "a device stopped between two songs");
        }
        // The session names the same current item on all devices.
        QCOMPARE(one->group->state().currentItemId, host->group->state().currentItemId);
        QCOMPARE(two->group->state().currentItemId, host->group->state().currentItemId);
        QTest::qWait(2500);
        qInfo().noquote() << QStringLiteral("offset to the host after the change: member 1 %1 ms, member 2 %2 ms")
                                 .arg(offsetMs(*host, *one))
                                 .arg(offsetMs(*host, *two));
        QVERIFY(qAbs(offsetMs(*host, *one)) < 100.0);
        QVERIFY(qAbs(offsetMs(*host, *two)) < 100.0);

        // Pause and resume of a member reach everybody.
        two->controller->pause();
        for (Device *d : all) {
            QTRY_COMPARE_WITH_TIMEOUT(d->player.state(), PlaybackState::Paused, waitMs);
        }
        host->controller->play();
        for (Device *d : all) {
            QTRY_COMPARE_WITH_TIMEOUT(d->player.state(), PlaybackState::Playing, waitMs);
        }
    }

    void repeatOneAndShuffleChangeSongsWithoutAGap()
    {
        auto host = device();
        auto one = device();
        const QList<Device *> all{host.get(), one.get()};
        formGroup(*host, {one.get()}, GroupMode::Equal);
        fillQueue(*host, {QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c"), QStringLiteral("d")});
        waitForQueue(all, {QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c"), QStringLiteral("d")});
        host->group->setRepeat(RepeatMode::One);
        host->group->play();
        for (Device *d : all) {
            QTRY_VERIFY_WITH_TIMEOUT(d->playing(QStringLiteral("a")), waitMs);
            QTRY_VERIFY_WITH_TIMEOUT(d->player.hasNext(), waitMs);
        }
        QCOMPARE(one->group->repeat(), RepeatMode::One);
        QTest::qWait(1000);
        host->group->seek((songSeconds - 2) * 1000);
        forgetRecordsAfterSeek(all, (songSeconds - 2) * 1000 + 300);
        // The same item plays again on both devices, and each device counts a new play.
        for (Device *d : all) {
            QTRY_COMPARE_WITH_TIMEOUT(d->began, QStringList{QStringLiteral("a")}, waitMs);
            QVERIFY2(!d->sawGap(), "a device stopped at the repeat");
        }
        QTRY_VERIFY_WITH_TIMEOUT(qAbs(offsetMs(*host, *one)) < 100.0, waitMs);

        // Shuffle: the upcoming item is chosen early, and all devices go to the same song.
        host->group->setRepeat(RepeatMode::Off);
        host->group->setShuffle(true);
        QTRY_VERIFY_WITH_TIMEOUT(host->group->state().upcomingItemId != 0, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(one->group->state().upcomingItemId, host->group->state().upcomingItemId, waitMs);
        const quint64 upcoming = host->group->state().upcomingItemId;
        QString expected;
        for (const QueueItem &item : host->group->state().queue) {
            if (item.itemId == upcoming) {
                expected = item.song.songId;
            }
        }
        QVERIFY(!expected.isEmpty());
        QVERIFY(expected != QStringLiteral("a") || host->group->state().queue.size() == 1);
        host->group->seek((songSeconds - 2) * 1000);
        forgetRecordsAfterSeek(all, (songSeconds - 2) * 1000 + 300);
        for (Device *d : all) {
            QTRY_VERIFY_WITH_TIMEOUT(d->playing(expected), waitMs);
            QVERIFY(!d->sawGap());
        }
    }

    void aMemberCannotControlInMode2AndSuggests()
    {
        auto host = device();
        auto one = device();
        formGroup(*host, {one.get()}, GroupMode::HostControl);
        QVERIFY(host->group->canControl());
        QVERIFY(!one->group->canControl());
        QCOMPARE(one->group->mode(), GroupMode::HostControl);
        fillQueue(*host, {QStringLiteral("a")});
        waitForQueue({one.get()}, {QStringLiteral("a")});

        qRegisterMetaType<Araeplay::GroupMode>();
        QSignalSpy refused(one->group.get(), &GroupPlayback::commandRefused);
        // The buttons of the member (through the transport delegate) and the commands are refused on the member.
        one->controller->next();
        one->controller->play();
        one->group->add(makeSong(QStringLiteral("b")));
        QCOMPARE(refused.count(), 3);
        for (const QList<QVariant> &arguments : refused) {
            QCOMPARE(arguments.at(0).value<CommandResult>(), CommandResult::NotAllowed);
        }
        QVERIFY(!host->controller->isPlaying());
        QCOMPARE(host->queueIds(), QStringList{QStringLiteral("a")});

        // A suggestion reaches the host. The host accepts it and the queue grows on both devices.
        QSignalSpy suggested(host->group.get(), &GroupPlayback::suggestionAdded);
        one->group->suggest(makeSong(QStringLiteral("b")));
        QTRY_COMPARE_WITH_TIMEOUT(suggested.count(), 1, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(host->group->suggestions()->rowCount(), 1, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(one->group->suggestions()->rowCount(), 1, waitMs);
        QSignalSpy resolved(one->group.get(), &GroupPlayback::suggestionResolved);
        host->group->accept(host->group->state().suggestions.first().suggestionId, true);
        waitForQueue({host.get(), one.get()}, {QStringLiteral("a"), QStringLiteral("b")});
        QTRY_COMPARE_WITH_TIMEOUT(resolved.count(), 1, waitMs);

        // The host plays, and a member command is refused while the host controls.
        host->controller->play();
        QTRY_VERIFY_WITH_TIMEOUT(one->playing(QStringLiteral("a")), waitMs);

        // Mode 1 gives the control to the member.
        host->group->setMode(GroupMode::Equal);
        QTRY_VERIFY_WITH_TIMEOUT(one->group->canControl(), waitMs);
        one->controller->next();
        QTRY_VERIFY_WITH_TIMEOUT(host->playing(QStringLiteral("b")), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(one->playing(QStringLiteral("b")), waitMs);
    }

    void enqueueSuggestsInMode2AndKeepsTheOrderInMode1()
    {
        auto host = device();
        auto one = device();
        formGroup(*host, {one.get()}, GroupMode::HostControl);
        fillQueue(*host, {QStringLiteral("a")});
        waitForQueue({one.get()}, {QStringLiteral("a")});

        // A member in mode 2 suggests the songs. Nothing is refused, and the queue stays as it is.
        QSignalSpy refused(one->group.get(), &GroupPlayback::commandRefused);
        one->group->enqueue({makeSong(QStringLiteral("b")), makeSong(QStringLiteral("c"))}, Placement::End);
        QTRY_COMPARE_WITH_TIMEOUT(host->group->suggestions()->rowCount(), 2, waitMs);
        QCOMPARE(refused.count(), 0);
        QCOMPARE(host->queueIds(), QStringList{QStringLiteral("a")});

        // Mode 1: the open suggestions join the queue at its end (DESIGN.md section 6.13).
        host->group->setMode(GroupMode::Equal);
        QTRY_VERIFY_WITH_TIMEOUT(one->group->canControl(), waitMs);
        waitForQueue({host.get(), one.get()}, {QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")});
        host->controller->play();
        QTRY_VERIFY_WITH_TIMEOUT(host->playing(QStringLiteral("a")), waitMs);
        // The songs go after the current song, in the order of the list.
        one->group->enqueue({makeSong(QStringLiteral("d")), makeSong(QStringLiteral("e"))}, Placement::AfterCurrent);
        const QStringList expected{QStringLiteral("a"), QStringLiteral("d"), QStringLiteral("e"), QStringLiteral("b"), QStringLiteral("c")};
        waitForQueue({host.get(), one.get()}, expected);
    }

    void theHostNameIsNotTheGroupName()
    {
        FakePublisher publisher;
        auto host = std::make_unique<Device>(m_dir.path(), QStringList(), &m_clock, &publisher);
        auto one = device();
        QVERIFY(host->group->host(QStringLiteral("Kitchen"), QStringLiteral("Alex"), GroupMode::Equal));
        one->group->join(QStringLiteral("127.0.0.1"), host->group->port(), host->group->joinKey(), QStringLiteral("Sam"));
        QTRY_VERIFY_WITH_TIMEOUT(one->group->inGroup(), waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(int(host->group->state().members.size()), 2, waitMs);

        // The group name is only the label. The member list and the announcement keep the two names apart.
        QCOMPARE(host->group->groupName(), QStringLiteral("Kitchen"));
        QCOMPARE(publisher.txt.value(QStringLiteral("name")), QByteArray("Kitchen"));
        QCOMPARE(host->group->state().members.first().name, QStringLiteral("Alex"));

        // A song of the host says "Alex" on the host and on the member.
        fillQueue(*host, {QStringLiteral("a")});
        waitForQueue({host.get(), one.get()}, {QStringLiteral("a")});
        QCOMPARE(host->group->state().queue.first().addedBy, QStringLiteral("Alex"));
        QTRY_COMPARE_WITH_TIMEOUT(one->group->state().queue.first().addedBy, QStringLiteral("Alex"), waitMs);
        QCOMPARE(one->group->state().members.first().name, QStringLiteral("Alex"));
        QCOMPARE(one->group->groupName(), QStringLiteral("Kitchen"));
    }

    void anEmptyHostNameGetsTheDefaultName()
    {
        auto host = device();
        QVERIFY(host->group->host(QStringLiteral("Kitchen"), QString(), GroupMode::Equal));
        fillQueue(*host, {QStringLiteral("a")});
        QTRY_COMPARE_WITH_TIMEOUT(host->queueIds(), QStringList{QStringLiteral("a")}, waitMs);
        QCOMPARE(host->group->state().queue.first().addedBy, QStringLiteral("Host"));
    }

    void aLateJoinerSeeksToTheGroupPosition()
    {
        auto host = device();
        auto one = device(&m_clockOne);
        auto late = device(&m_clockTwo);
        formGroup(*host, {one.get()}, GroupMode::Equal);
        fillQueue(*host, {QStringLiteral("a"), QStringLiteral("b")});
        waitForQueue({one.get()}, {QStringLiteral("a"), QStringLiteral("b")});
        host->group->play();
        QTRY_VERIFY_WITH_TIMEOUT(one->playing(QStringLiteral("a")), waitMs);
        QTest::qWait(3000);

        late->group->join(QStringLiteral("127.0.0.1"), host->group->port(), host->group->joinKey(), QStringLiteral("Late"));
        QTRY_VERIFY_WITH_TIMEOUT(late->group->inGroup(), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(late->playing(QStringLiteral("a")), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(late->player.hasNext(), waitMs);
        QTest::qWait(1500);
        const auto pts = late->player.audioPts();
        QVERIFY(pts && *pts > 3.0);
        const double offset = offsetMs(*host, *late);
        qInfo().noquote() << QStringLiteral("late joiner offset 1.5 s after the start: %1 ms").arg(offset);
        QVERIFY(qAbs(offset) < 100.0);
    }

    void aMemberThatCannotPlayASongStaysSilentAndRecovers()
    {
        auto host = device();
        auto one = device();
        auto weak = device(nullptr, {QStringLiteral("b")});
        const QList<Device *> all{host.get(), one.get(), weak.get()};
        formGroup(*host, {one.get(), weak.get()}, GroupMode::Equal);
        fillQueue(*host, {QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")});
        waitForQueue(all, {QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")});
        QSignalSpy skipped(weak->group.get(), &GroupPlayback::songSkippedLocally);
        QSignalSpy skippedElsewhere(one->group.get(), &GroupPlayback::songSkippedLocally);
        host->group->play();
        for (Device *d : all) {
            QTRY_VERIFY_WITH_TIMEOUT(d->playing(QStringLiteral("a")), waitMs);
        }

        // The weak member cannot play b: it stays silent for b and in the group. The others play b.
        host->group->next();
        QTRY_VERIFY_WITH_TIMEOUT(host->playing(QStringLiteral("b")), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(one->playing(QStringLiteral("b")), waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(skipped.count(), 1, waitMs);
        QCOMPARE(skipped.first().at(0).toString(), QStringLiteral("b"));
        QCOMPARE(skippedElsewhere.count(), 0);
        QVERIFY(weak->group->inGroup());
        QTest::qWait(1500);
        QVERIFY(!weak->controller->isPlaying());
        QVERIFY(host->group->inGroup());

        // The next song plays on the weak member again, in step.
        host->group->next();
        for (Device *d : all) {
            QTRY_VERIFY_WITH_TIMEOUT(d->playing(QStringLiteral("c")), waitMs);
        }
        QTest::qWait(2500);
        qInfo().noquote() << QStringLiteral("offset of the member after the recovery: %1 ms").arg(offsetMs(*host, *weak));
        QVERIFY(qAbs(offsetMs(*host, *weak)) < 100.0);
    }

    void theOwnQueueWaitsAsideAndTheServerQueueIsNotWritten()
    {
        Testing::FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        QNetworkAccessManager manager;
        HttpTransport transport(&manager);
        SubsonicClient client(ServerProfile{server.url(), server.user}, server.password, &transport);

        auto host = device();
        auto one = device();
        PlayQueueSync sync(&client, &host->queue, PlayQueueSync::Timing{80, 250});
        sync.skipRestore();
        connect(host->group.get(), &GroupPlayback::inGroupChanged, &sync, [&] { sync.setSuspended(host->group->inGroup()); });

        // The own queue of the user is written to the server as usual.
        host->controller->restore({makeSong(QStringLiteral("d")), makeSong(QStringLiteral("e"))}, 1, 1500);
        host->queue.append({makeSong(QStringLiteral("a"))});
        QTRY_VERIFY_WITH_TIMEOUT(server.playQueueSaves >= 1, waitMs);
        QTest::qWait(500);
        const int savesBefore = server.playQueueSaves;
        host->controller->setMuted(false);

        // In the group the queue is the queue of the group. The server sees no write.
        formGroup(*host, {one.get()}, GroupMode::Equal);
        QCOMPARE(host->queueIds(), QStringList());
        host->group->setMute(true);
        fillQueue(*host, {QStringLiteral("b"), QStringLiteral("c")});
        host->group->play();
        QTRY_VERIFY_WITH_TIMEOUT(host->playing(QStringLiteral("b")), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(one->playing(QStringLiteral("b")), waitMs);
        host->group->next();
        QTRY_VERIFY_WITH_TIMEOUT(host->playing(QStringLiteral("c")), waitMs);
        QTest::qWait(1500);
        QCOMPARE(server.playQueueSaves, savesBefore);
        QCOMPARE(host->queueIds(), (QStringList{QStringLiteral("b"), QStringLiteral("c")}));

        // Leaving brings the own queue back, paused at the old position. The server sees no write for this either.
        host->group->leave();
        QVERIFY(!host->group->inGroup());
        QVERIFY(!host->group->isMuted());
        QCOMPARE(host->queueIds(), (QStringList{QStringLiteral("d"), QStringLiteral("e"), QStringLiteral("a")}));
        QCOMPARE(host->queue.currentIndex(), 1);
        QVERIFY(!host->controller->isPlaying());
        QCOMPARE(host->controller->positionMs(), qint64(1500));
        QTRY_COMPARE_WITH_TIMEOUT(host->player.state(), PlaybackState::Stopped, waitMs);
        QCOMPARE(host->controller->transportDelegate(), static_cast<TransportDelegate *>(nullptr));
        QTest::qWait(1500);
        QCOMPARE(server.playQueueSaves, savesBefore);

        // The buttons act on the own queue again, and the sync writes again after a change.
        host->controller->play();
        QTRY_VERIFY_WITH_TIMEOUT(host->playing(QStringLiteral("e")), waitMs);
        host->queue.append({makeSong(QStringLiteral("c"))});
        QTRY_VERIFY_WITH_TIMEOUT(server.playQueueSaves > savesBefore, waitMs);
        // The member left behind with the host: it gets the end of the session.
        QTRY_VERIFY_WITH_TIMEOUT(!one->group->inGroup(), waitMs);
    }

    void eachDeviceCountsItsOwnPlays()
    {
        auto host = device();
        auto one = device();
        const QList<Device *> all{host.get(), one.get()};
        // A tracker with a clock that runs 20 times faster, so that a play counts after a few seconds.
        const auto fastClock = PlayTracker::Clock{[] { return QDateTime::currentMSecsSinceEpoch() * 20; },
                                                  [] { return QDateTime::currentMSecsSinceEpoch(); }};
        std::vector<std::unique_ptr<PlayTracker>> trackers;
        std::vector<std::unique_ptr<QSignalSpy>> started;
        std::vector<std::unique_ptr<QSignalSpy>> counted;
        for (Device *d : all) {
            auto tracker = std::make_unique<PlayTracker>(fastClock);
            PlaybackController *controller = d->controller.get();
            connect(controller, &PlaybackController::playBegan, tracker.get(), &PlayTracker::begin);
            connect(controller, &PlaybackController::playEnded, tracker.get(), &PlayTracker::end);
            const auto update = [t = tracker.get(), controller] { t->setRunning(controller->isPlaying() && !controller->isLoading()); };
            connect(controller, &PlaybackController::playingChanged, tracker.get(), update);
            connect(controller, &PlaybackController::loadingChanged, tracker.get(), update);
            started.push_back(std::make_unique<QSignalSpy>(tracker.get(), &PlayTracker::playStarted));
            counted.push_back(std::make_unique<QSignalSpy>(tracker.get(), &PlayTracker::playCounted));
            trackers.push_back(std::move(tracker));
        }
        formGroup(*host, {one.get()}, GroupMode::Equal);
        fillQueue(*host, {QStringLiteral("a"), QStringLiteral("b")});
        waitForQueue(all, {QStringLiteral("a"), QStringLiteral("b")});
        host->group->play();
        // Song a plays to its end, and song b starts without a gap.
        for (Device *d : all) {
            QTRY_VERIFY_WITH_TIMEOUT(d->playing(QStringLiteral("a")), waitMs);
        }
        for (qsizetype i = 0; i < all.size(); ++i) {
            QTRY_COMPARE_WITH_TIMEOUT(counted[i]->count(), 1, waitMs);
            QCOMPARE(counted[i]->first().at(0).value<Song>().id, QStringLiteral("a"));
            QCOMPARE(started[i]->first().at(0).value<Song>().id, QStringLiteral("a"));
        }
        for (qsizetype i = 0; i < all.size(); ++i) {
            QTRY_COMPARE_WITH_TIMEOUT(counted[i]->count(), 2, waitMs);
            QCOMPARE(counted[i]->last().at(0).value<Song>().id, QStringLiteral("b"));
        }
    }

    void leavingAndTheEndOfTheSessionAreSeenOnTheOtherDevices()
    {
        auto host = device();
        auto one = device();
        auto two = device();
        // The member has an own queue and keeps it.
        one->controller->restore({makeSong(QStringLiteral("e"))}, 0, 0);
        formGroup(*host, {one.get(), two.get()}, GroupMode::Equal);
        QCOMPARE(one->queueIds(), QStringList());
        QSignalSpy left(host->group.get(), &GroupPlayback::memberLeft);
        two->group->leave();
        QVERIFY(!two->group->inGroup());
        QTRY_COMPARE_WITH_TIMEOUT(left.count(), 1, waitMs);
        QCOMPARE(left.first().at(0).toString(), QStringLiteral("Member2"));
        QTRY_COMPARE_WITH_TIMEOUT(host->group->members()->rowCount(), 2, waitMs);

        // The host ends the session: the members get the reason and their own queues.
        QSignalSpy ended(one->group.get(), &GroupPlayback::sessionEnded);
        host->group->leave();
        QTRY_COMPARE_WITH_TIMEOUT(ended.count(), 1, waitMs);
        QCOMPARE(ended.first().at(0).value<GroupGuestTransport::Error>(), GroupGuestTransport::Error::SessionEnded);
        QVERIFY(!one->group->inGroup());
        QCOMPARE(one->queueIds(), QStringList{QStringLiteral("e")});
        QVERIFY(!one->controller->isPlaying());
    }

    void theHostAnnouncesTheGroupAndTheBrowserListsIt()
    {
        FakePublisher publisher;
        FakeBrowserBackend hostBackend;
        FakeBrowserBackend memberBackend;
        auto host = std::make_unique<Device>(m_dir.path(), QStringList(), &m_clock, &publisher, &hostBackend);
        auto other = std::make_unique<Device>(m_dir.path(), QStringList(), &m_clock, nullptr, &memberBackend);
        QVERIFY(!publisher.active);

        QVERIFY(host->group->host(QStringLiteral("Kitchen"), QStringLiteral("Kitchen"), GroupMode::Equal));
        QVERIFY(publisher.active);
        QCOMPARE(publisher.port, host->group->port());
        QCOMPARE(publisher.txt.value(QStringLiteral("name")), QByteArray("Kitchen"));

        // A device that browses lists the announced group. The group of the host itself is not listed.
        QVERIFY(other->group->browser());
        QVERIFY(!memberBackend.running);
        QVERIFY(other->group->startBrowsing());
        QVERIFY(memberBackend.running);
        DiscoveredService service;
        service.key = publisher.instance;
        service.addresses = {QHostAddress(QStringLiteral("127.0.0.1"))};
        service.port = publisher.port;
        service.txt = publisher.txt;
        memberBackend.add(service);
        QCOMPARE(other->group->browser()->rowCount(), 1);
        hostBackend.add(service);
        QCOMPARE(host->group->browser()->rowCount(), 0);

        other->group->stopBrowsing();
        QVERIFY(!memberBackend.running);
        QCOMPARE(other->group->browser()->rowCount(), 0);

        host->group->leave();
        QVERIFY(!publisher.active);
    }

private:
    struct ProbeAnswer {
        int matched;
        int checked;
    };

    /// A member whose check function answers from a table. The answers come at once.
    std::unique_ptr<Device> memberWithChecks(const QHash<QString, GroupPlayback::SongCheck> &answers, QStringList *asked = nullptr)
    {
        return std::make_unique<Device>(m_dir.path(), QStringList(), &m_clock, nullptr, nullptr, [answers, asked](GroupPlayback::Config &config) {
            config.checkSong = [answers, asked](const QString &id, const QString &, const QString &, std::function<void(GroupPlayback::SongCheck)> done) {
                if (asked) {
                    asked->append(id);
                }
                done(answers.value(id, GroupPlayback::SongCheck::Unknown));
            };
        });
    }

    /// Run a join with the probe. The host queue has the songs. Return the answer of the probe: matched and checked.
    std::optional<ProbeAnswer> probe(Device &host, Device &member, const QStringList &songIds)
    {
        if (!host.group->host(QStringLiteral("Party"), QStringLiteral("Party"), GroupMode::Equal)) {
            return std::nullopt;
        }
        for (const QString &id : songIds) {
            host.group->add(makeSong(id));
        }
        if (!QTest::qWaitFor([&] { return int(host.group->state().queue.size()) == songIds.size(); }, waitMs)) {
            return std::nullopt;
        }
        QSignalSpy finished(member.group.get(), &GroupPlayback::serverProbeFinished);
        member.group->join(QStringLiteral("127.0.0.1"), host.group->port(), host.group->joinKey(), QStringLiteral("Sam"));
        if (!QTest::qWaitFor([&] { return member.group->inGroup(); }, waitMs)) {
            return std::nullopt;
        }
        if (!QTest::qWaitFor([&] { return finished.count() > 0; }, waitMs)) {
            return ProbeAnswer{-1, -1};
        }
        return ProbeAnswer{finished.first().at(0).toInt(), finished.first().at(1).toInt()};
    }

private Q_SLOTS:
    void theProbeCountsMatchesAndNoMatches()
    {
        using Check = GroupPlayback::SongCheck;
        auto host = device();
        QStringList asked;
        auto member = memberWithChecks({{QStringLiteral("a"), Check::Match}, {QStringLiteral("b"), Check::NoMatch}, {QStringLiteral("c"), Check::Match}}, &asked);
        const auto answer = probe(*host, *member, {QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")});
        QVERIFY(answer);
        QCOMPARE(answer->matched, 2);
        QCOMPARE(answer->checked, 3);
        QCOMPARE(asked, (QStringList{u"a"_s, u"b"_s, u"c"_s}));
        QVERIFY(!GroupPlayback::suggestsOtherServer(2, 3));
    }

    void anUnknownAnswerIsNotACheckedSong()
    {
        using Check = GroupPlayback::SongCheck;
        auto host = device();
        auto member = memberWithChecks({{QStringLiteral("a"), Check::NoMatch}, {QStringLiteral("b"), Check::Unknown}});
        const auto answer = probe(*host, *member, {QStringLiteral("a"), QStringLiteral("b")});
        QVERIFY(answer);
        QCOMPARE(answer->matched, 0);
        QCOMPARE(answer->checked, 1);
        QVERIFY(GroupPlayback::suggestsOtherServer(0, 1));
    }

    void theThresholdIsLessThanHalf()
    {
        QVERIFY(!GroupPlayback::suggestsOtherServer(0, 0));
        QVERIFY(GroupPlayback::suggestsOtherServer(0, 5));
        QVERIFY(GroupPlayback::suggestsOtherServer(2, 5));
        QVERIFY(!GroupPlayback::suggestsOtherServer(3, 5));
        QVERIFY(!GroupPlayback::suggestsOtherServer(1, 2));
        QVERIFY(GroupPlayback::suggestsOtherServer(1, 3));
        QVERIFY(!GroupPlayback::suggestsOtherServer(5, 5));
    }

    void theProbeEndsAtTheTimeoutAndLateAnswersAreDropped()
    {
        auto host = device();
        std::function<void(GroupPlayback::SongCheck)> late;
        auto member = std::make_unique<Device>(m_dir.path(), QStringList(), &m_clock, nullptr, nullptr, [&late](GroupPlayback::Config &config) {
            config.probeTimeoutMs = 200;
            config.checkSong = [&late](const QString &id, const QString &, const QString &, std::function<void(GroupPlayback::SongCheck)> done) {
                if (id == QLatin1String("a")) {
                    done(GroupPlayback::SongCheck::Match);
                } else {
                    late = std::move(done);
                }
            };
        });
        const auto answer = probe(*host, *member, {QStringLiteral("a"), QStringLiteral("b")});
        QVERIFY(answer);
        // The song "b" has no answer. It counts as unknown.
        QCOMPARE(answer->matched, 1);
        QCOMPARE(answer->checked, 1);
        QSignalSpy again(member->group.get(), &GroupPlayback::serverProbeFinished);
        QVERIFY(late);
        late(GroupPlayback::SongCheck::NoMatch);
        QCOMPARE(again.count(), 0);
    }

    void leavingStopsTheProbe()
    {
        auto host = device();
        std::function<void(GroupPlayback::SongCheck)> pending;
        auto member = std::make_unique<Device>(m_dir.path(), QStringList(), &m_clock, nullptr, nullptr, [&pending](GroupPlayback::Config &config) {
            config.checkSong = [&pending](const QString &, const QString &, const QString &, std::function<void(GroupPlayback::SongCheck)> done) {
                pending = std::move(done);
            };
        });
        QVERIFY(host->group->host(QStringLiteral("Party"), QStringLiteral("Party"), GroupMode::Equal));
        host->group->add(makeSong(QStringLiteral("a")));
        QTRY_COMPARE_WITH_TIMEOUT(int(host->group->state().queue.size()), 1, waitMs);
        QSignalSpy finished(member->group.get(), &GroupPlayback::serverProbeFinished);
        member->group->join(QStringLiteral("127.0.0.1"), host->group->port(), host->group->joinKey(), QStringLiteral("Sam"));
        QTRY_VERIFY_WITH_TIMEOUT(bool(pending), waitMs);
        member->group->leave();
        pending(GroupPlayback::SongCheck::Match);
        QTest::qWait(300);
        QCOMPARE(finished.count(), 0);
    }

    void aMemberWithoutACheckFunctionMakesNoProbe()
    {
        auto host = device();
        auto member = device();
        QVERIFY(host->group->host(QStringLiteral("Party"), QStringLiteral("Party"), GroupMode::Equal));
        host->group->add(makeSong(QStringLiteral("a")));
        QTRY_COMPARE_WITH_TIMEOUT(int(host->group->state().queue.size()), 1, waitMs);
        QSignalSpy finished(member->group.get(), &GroupPlayback::serverProbeFinished);
        member->group->join(QStringLiteral("127.0.0.1"), host->group->port(), host->group->joinKey(), QStringLiteral("Sam"));
        QTRY_VERIFY_WITH_TIMEOUT(member->group->inGroup(), waitMs);
        QTest::qWait(200);
        QCOMPARE(finished.count(), 0);
    }

    void theHostGivesLibrarySongsToTheProbeWhenTheQueueIsEmpty()
    {
        using Check = GroupPlayback::SongCheck;
        auto host = std::make_unique<Device>(m_dir.path(), QStringList(), &m_clock, nullptr, nullptr, [](GroupPlayback::Config &config) {
            config.sampleSongs = [](int count) {
                QList<SongInfo> songs;
                for (int i = 0; i < count; ++i) {
                    songs.append({QStringLiteral("lib%1").arg(i), QStringLiteral("T"), QStringLiteral("A"), {}});
                }
                return songs;
            };
        });
        QStringList asked;
        auto member = memberWithChecks({{QStringLiteral("lib0"), Check::Match}}, &asked);
        const auto answer = probe(*host, *member, {});
        QVERIFY(answer);
        QCOMPARE(asked.size(), SessionLimits::maxProbeSamples);
        QCOMPARE(answer->checked, 1);
    }

    void aWrongKeyFailsTheJoinAndTheKickEndsTheMembership()
    {
        auto host = device();
        auto one = device();
        auto two = device();
        one->controller->restore({makeSong(QStringLiteral("e"))}, 0, 0);
        QVERIFY(host->group->host(QStringLiteral("Party"), QStringLiteral("Party"), GroupMode::Equal));
        QSignalSpy failed(one->group.get(), &GroupPlayback::joinFailed);
        one->group->join(QStringLiteral("127.0.0.1"), host->group->port(), QStringLiteral("wrong1"), QStringLiteral("Sam"));
        QVERIFY(one->group->isJoining());
        QTRY_COMPARE_WITH_TIMEOUT(failed.count(), 1, waitMs);
        QCOMPARE(failed.first().at(0).value<GroupGuestTransport::Error>(), GroupGuestTransport::Error::WrongKey);
        QVERIFY(!one->group->inGroup());
        QVERIFY(!one->group->isJoining());
        QCOMPARE(one->queueIds(), QStringList{QStringLiteral("e")});
        QCOMPARE(one->controller->transportDelegate(), static_cast<TransportDelegate *>(nullptr));

        // The key stays the same after one failed attempt. A member joins and the host removes it.
        two->group->join(QStringLiteral("127.0.0.1"), host->group->port(), host->group->joinKey(), QStringLiteral("Kim"));
        QTRY_VERIFY_WITH_TIMEOUT(two->group->inGroup(), waitMs);
        QSignalSpy rotated(host->group.get(), &GroupPlayback::joinKeyRotated);
        QSignalSpy ended(two->group.get(), &GroupPlayback::sessionEnded);
        const QString oldKey = host->group->joinKey();
        host->group->kick(two->group->selfId());
        QTRY_COMPARE_WITH_TIMEOUT(ended.count(), 1, waitMs);
        QCOMPARE(ended.first().at(0).value<GroupGuestTransport::Error>(), GroupGuestTransport::Error::Kicked);
        QCOMPARE(rotated.count(), 1);
        QVERIFY(host->group->joinKey() != oldKey);
        QVERIFY(!two->group->inGroup());
    }

    void aMemberJoinsAgainAfterTheLinkWasCutAndKeepsItsPlaceInTheList()
    {
        auto host = quickDevice();
        auto member = quickDevice();
        QVERIFY(host->group->host(QStringLiteral("Party"), QStringLiteral("Alex"), GroupMode::Equal));
        host->group->add(makeSong(QStringLiteral("a")));
        QTRY_COMPARE_WITH_TIMEOUT(int(host->group->state().queue.size()), 1, waitMs);
        TestLink link(host->group->port());
        QVERIFY(link.isListening());
        member->group->join(QStringLiteral("127.0.0.1"), link.port(), host->group->joinKey(), QStringLiteral("Sam"));
        QTRY_VERIFY_WITH_TIMEOUT(member->group->inGroup(), waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(member->queueIds(), QStringList{QStringLiteral("a")}, waitMs);
        QSignalSpy reconnecting(member->group.get(), &GroupPlayback::reconnectingChanged);
        QSignalSpy reconnected(member->group.get(), &GroupPlayback::reconnected);
        QSignalSpy ended(member->group.get(), &GroupPlayback::sessionEnded);

        link.cut();
        QTRY_VERIFY_WITH_TIMEOUT(member->group->isReconnecting(), waitMs);
        // The group stays on the screen of the member: the name and the queue are those of the loss.
        QVERIFY(member->group->inGroup());
        QCOMPARE(member->group->groupName(), QStringLiteral("Party"));
        QCOMPARE(member->queueIds(), QStringList{QStringLiteral("a")});
        QVERIFY(!member->controller->isPlaying());
        QTRY_COMPARE_WITH_TIMEOUT(int(host->group->state().members.size()), 1, waitMs);

        link.restore();
        QTRY_VERIFY_WITH_TIMEOUT(!member->group->isReconnecting(), waitMs);
        QCOMPARE(reconnecting.count(), 2);
        QCOMPARE(reconnected.count(), 1);
        QCOMPARE(ended.count(), 0);
        QVERIFY(member->group->inGroup());
        QTRY_COMPARE_WITH_TIMEOUT(int(host->group->state().members.size()), 2, waitMs);
        QCOMPARE(host->group->state().members.last().name, QStringLiteral("Sam"));
        QCOMPARE(member->group->state().queue.size(), 1);
        // The new snapshot after the join again has the group name, and the host name is not the group name.
        QCOMPARE(member->group->groupName(), QStringLiteral("Party"));
        QCOMPARE(member->group->state().members.first().name, QStringLiteral("Alex"));
    }

    void aMemberThatGivesUpGetsItsOwnQueueBack()
    {
        auto host = quickDevice();
        auto member = quickDevice(300);
        member->controller->restore({makeSong(QStringLiteral("e"))}, 0, 0);
        QVERIFY(host->group->host(QStringLiteral("Party"), QStringLiteral("Party"), GroupMode::Equal));
        TestLink link(host->group->port());
        QVERIFY(link.isListening());
        member->group->join(QStringLiteral("127.0.0.1"), link.port(), host->group->joinKey(), QStringLiteral("Sam"));
        QTRY_VERIFY_WITH_TIMEOUT(member->group->inGroup(), waitMs);
        QSignalSpy ended(member->group.get(), &GroupPlayback::sessionEnded);

        link.cut();

        QTRY_COMPARE_WITH_TIMEOUT(ended.count(), 1, waitMs);
        QCOMPARE(ended.first().at(0).value<GroupGuestTransport::Error>(), GroupGuestTransport::Error::ConnectionLost);
        QVERIFY(!member->group->inGroup());
        QVERIFY(!member->group->isReconnecting());
        QCOMPARE(member->queueIds(), QStringList{QStringLiteral("e")});
    }

    void aMemberThatLeavesDuringTheNewTriesDoesNotComeBack()
    {
        auto host = quickDevice();
        auto member = quickDevice();
        QVERIFY(host->group->host(QStringLiteral("Party"), QStringLiteral("Party"), GroupMode::Equal));
        TestLink link(host->group->port());
        QVERIFY(link.isListening());
        member->group->join(QStringLiteral("127.0.0.1"), link.port(), host->group->joinKey(), QStringLiteral("Sam"));
        QTRY_VERIFY_WITH_TIMEOUT(member->group->inGroup(), waitMs);
        link.cut();
        QTRY_VERIFY_WITH_TIMEOUT(member->group->isReconnecting(), waitMs);

        member->group->leave();
        link.restore();

        QVERIFY(!member->group->inGroup());
        QVERIFY(!member->group->isReconnecting());
        // The host drops the silent connection. No new connection comes.
        QTRY_COMPARE_WITH_TIMEOUT(int(host->group->state().members.size()), 1, waitMs);
        QTest::qWait(300);
        QCOMPARE(int(host->group->state().members.size()), 1);
    }

    void aKickedMemberDoesNotTryAgain()
    {
        auto host = quickDevice();
        auto member = quickDevice();
        QVERIFY(host->group->host(QStringLiteral("Party"), QStringLiteral("Party"), GroupMode::Equal));
        member->group->join(QStringLiteral("127.0.0.1"), host->group->port(), host->group->joinKey(), QStringLiteral("Sam"));
        QTRY_VERIFY_WITH_TIMEOUT(member->group->inGroup(), waitMs);
        QSignalSpy reconnecting(member->group.get(), &GroupPlayback::reconnectingChanged);
        QSignalSpy ended(member->group.get(), &GroupPlayback::sessionEnded);

        host->group->kick(member->group->selfId());

        QTRY_COMPARE_WITH_TIMEOUT(ended.count(), 1, waitMs);
        QCOMPARE(ended.first().at(0).value<GroupGuestTransport::Error>(), GroupGuestTransport::Error::Kicked);
        QTest::qWait(300);
        QCOMPARE(reconnecting.count(), 0);
        QCOMPARE(int(host->group->state().members.size()), 1);
    }

    void aGroupThatEndedDoesNotGetANewTryEither()
    {
        auto host = quickDevice();
        auto member = quickDevice();
        QVERIFY(host->group->host(QStringLiteral("Party"), QStringLiteral("Party"), GroupMode::Equal));
        member->group->join(QStringLiteral("127.0.0.1"), host->group->port(), host->group->joinKey(), QStringLiteral("Sam"));
        QTRY_VERIFY_WITH_TIMEOUT(member->group->inGroup(), waitMs);
        QSignalSpy reconnecting(member->group.get(), &GroupPlayback::reconnectingChanged);
        QSignalSpy ended(member->group.get(), &GroupPlayback::sessionEnded);

        host->group->leave();

        QTRY_COMPARE_WITH_TIMEOUT(ended.count(), 1, waitMs);
        QCOMPARE(ended.first().at(0).value<GroupGuestTransport::Error>(), GroupGuestTransport::Error::SessionEnded);
        QCOMPARE(reconnecting.count(), 0);
    }

    void aMemberDoesNotTryAgainWithAKeyThatChanged()
    {
        auto host = quickDevice();
        auto member = quickDevice();
        auto other = quickDevice();
        QVERIFY(host->group->host(QStringLiteral("Party"), QStringLiteral("Party"), GroupMode::Equal));
        TestLink link(host->group->port());
        QVERIFY(link.isListening());
        other->group->join(QStringLiteral("127.0.0.1"), host->group->port(), host->group->joinKey(), QStringLiteral("Kim"));
        QTRY_VERIFY_WITH_TIMEOUT(other->group->inGroup(), waitMs);
        member->group->join(QStringLiteral("127.0.0.1"), link.port(), host->group->joinKey(), QStringLiteral("Sam"));
        QTRY_VERIFY_WITH_TIMEOUT(member->group->inGroup(), waitMs);
        QSignalSpy ended(member->group.get(), &GroupPlayback::sessionEnded);
        link.cut();
        QTRY_VERIFY_WITH_TIMEOUT(member->group->isReconnecting(), waitMs);

        // The kick of another member makes a new key.
        host->group->kick(other->group->selfId());
        link.restore();

        QTRY_COMPARE_WITH_TIMEOUT(ended.count(), 1, waitMs);
        QCOMPARE(ended.first().at(0).value<GroupGuestTransport::Error>(), GroupGuestTransport::Error::WrongKey);
        QVERIFY(!member->group->inGroup());
        QVERIFY(!member->group->isReconnecting());
    }

    void aHostThatIsSilentLosesNoOneButTheSilentMember()
    {
        auto host = quickDevice();
        auto kept = quickDevice();
        auto lost = quickDevice();
        QVERIFY(host->group->host(QStringLiteral("Party"), QStringLiteral("Party"), GroupMode::Equal));
        TestLink link(host->group->port());
        QVERIFY(link.isListening());
        kept->group->join(QStringLiteral("127.0.0.1"), host->group->port(), host->group->joinKey(), QStringLiteral("Kim"));
        QTRY_VERIFY_WITH_TIMEOUT(kept->group->inGroup(), waitMs);
        lost->group->join(QStringLiteral("127.0.0.1"), link.port(), host->group->joinKey(), QStringLiteral("Sam"));
        QTRY_VERIFY_WITH_TIMEOUT(lost->group->inGroup(), waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(int(host->group->state().members.size()), 3, waitMs);
        QSignalSpy left(host->group.get(), &GroupPlayback::memberLeft);

        link.cut();

        QTRY_COMPARE_WITH_TIMEOUT(left.count(), 1, waitMs);
        QCOMPARE(left.first().at(0).toString(), QStringLiteral("Sam"));
        QCOMPARE(int(host->group->state().members.size()), 2);
        QVERIFY(kept->group->inGroup());
        QVERIFY(!kept->group->isReconnecting());
    }
};

QTEST_MAIN(TestGroupPlayback)
#include "tst_groupplayback.moc"
