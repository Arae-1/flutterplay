// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/player/clicktrack.h"
#include "core/player/mpvplayer.h"
#include "group/clock.h"
#include "group/mpvsyncplayer.h"
#include "group/simulatedlink.h"
#include "group/syncguest.h"
#include "group/synchost.h"
#include "group/syncmath.h"

#include <QTemporaryDir>
#include <QTest>

#include <clocale>
#include <memory>

using namespace Araeplay;

namespace
{
constexpr qint64 ms = 1'000'000;
constexpr qint64 second = 1'000'000'000;
} // namespace

// A host and two members play in one process. Each device has its own mpv core (null audio output) and its own clock.
// The network is simulated with a delay and jitter. The test reads the audio position of each player.
class TestSyncSession : public QObject
{
    Q_OBJECT

private:
    struct Device {
        std::unique_ptr<SkewedClock> clock;
        std::unique_ptr<MpvPlayer> player;
        std::unique_ptr<MpvSyncPlayer> syncPlayer;
        std::unique_ptr<SyncGuest> guest;
        std::unique_ptr<SimulatedLink> link;
    };

    std::optional<PositionReading> read(const MpvPlayer &player) const
    {
        const auto pts = player.audioPts();
        const qint64 at = m_clock.nowNs();
        const auto speed = player.speed();
        if (!pts || !speed) {
            return std::nullopt;
        }
        return PositionReading{qint64(*pts * 1e9), at, *speed};
    }

    SystemClock m_clock;

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C");
    }

    void membersStayWithin20MsOfTheHost()
    {
        QTemporaryDir dir;
        const QString track = dir.filePath(QStringLiteral("clicks.wav"));
        QVERIFY(writeClickTrack(track, 60));

        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        MpvPlayer hostPlayer;
        QVERIFY(hostPlayer.initialize(options));
        MpvSyncPlayer hostSyncPlayer(hostPlayer);
        SyncHost host(m_clock, hostSyncPlayer, SyncHost::Config{});

        std::vector<Device> devices(2);
        for (std::size_t i = 0; i < devices.size(); ++i) {
            Device &device = devices[i];
            // Different start times and rate errors of +100 ppm and -100 ppm.
            device.clock = std::make_unique<SkewedClock>(m_clock, qint64(i + 1) * 37 * second + 123'456'789,
                                                         i % 2 == 0 ? 100.0 : -100.0);
            device.player = std::make_unique<MpvPlayer>();
            QVERIFY(device.player->initialize(options));
            device.syncPlayer = std::make_unique<MpvSyncPlayer>(*device.player);
            device.guest = std::make_unique<SyncGuest>(*device.clock, *device.syncPlayer, SyncGuest::Config{});
            device.guest->setUrlResolver([&track](const QString &) { return track; });
            device.link = std::make_unique<SimulatedLink>(m_clock, host, *device.guest,
                                                          DelayModel::Config{15 * ms, 5 * ms, 1 + 2 * i},
                                                          DelayModel::Config{15 * ms, 5 * ms, 2 + 2 * i});
        }
        connect(&host, &SyncHost::stateChanged, this, [&devices](const StateMessage &state) {
            for (Device &device : devices) {
                device.link->sendState(state);
            }
        });

        for (Device &device : devices) {
            device.guest->start();
        }
        host.startTrack(QStringLiteral("track"), track, 1500 * ms);

        // Wait until both members play, then let the controller settle.
        QTRY_VERIFY_WITH_TIMEOUT(devices[0].guest->lastErrorNs() && devices[1].guest->lastErrorNs(), 15000);
        QTest::qWait(3000);

        qint64 worst = 0;
        for (int i = 0; i < 20; ++i) {
            const auto reference = read(hostPlayer);
            QVERIFY(reference);
            for (Device &device : devices) {
                const auto reading = read(*device.player);
                QVERIFY(reading);
                worst = qMax(worst, qAbs(offsetBetween(*reference, *reading)));
            }
            QTest::qWait(100);
        }
        QVERIFY2(worst < 20 * ms, qPrintable(QStringLiteral("worst offset %1 ms").arg(double(worst) / 1e6)));

        // The clock estimate of each member is close to the true offset between the clocks.
        for (Device &device : devices) {
            const qint64 trueOffset = m_clock.nowNs() - device.clock->nowNs();
            const qint64 error = qAbs(device.guest->clockSync().offsetNs() - trueOffset);
            QVERIFY2(error < 5 * ms, qPrintable(QStringLiteral("clock error %1 ms").arg(double(error) / 1e6)));
        }
    }

    void theLatencyOffsetChangesWhileTheMemberPlays()
    {
        QTemporaryDir dir;
        const QString track = dir.filePath(QStringLiteral("clicks.wav"));
        QVERIFY(writeClickTrack(track, 60));

        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        MpvPlayer hostPlayer;
        QVERIFY(hostPlayer.initialize(options));
        MpvSyncPlayer hostSyncPlayer(hostPlayer);
        SyncHost host(m_clock, hostSyncPlayer, SyncHost::Config{});
        MpvPlayer memberPlayer;
        QVERIFY(memberPlayer.initialize(options));
        MpvSyncPlayer memberSyncPlayer(memberPlayer);
        SyncGuest guest(m_clock, memberSyncPlayer, SyncGuest::Config{});
        guest.setUrlResolver([&track](const QString &) { return track; });
        SimulatedLink link(m_clock, host, guest, DelayModel::Config{5 * ms, 1 * ms, 1}, DelayModel::Config{5 * ms, 1 * ms, 2});
        connect(&host, &SyncHost::stateChanged, this, [&link](const StateMessage &state) { link.sendState(state); });
        guest.start();
        host.startTrack(QStringLiteral("track"), track, 1000 * ms);
        QTRY_VERIFY_WITH_TIMEOUT(guest.lastErrorNs(), 15000);
        QTest::qWait(1500);

        // A positive offset puts the member ahead of the host by this time. The member seeks, because the step is above 150 ms.
        constexpr qint64 offset = 400 * ms;
        guest.setLatencyOffsetNs(offset);
        QCOMPARE(guest.latencyOffsetNs(), offset);
        const auto ahead = [&]() -> qint64 {
            const auto reference = read(hostPlayer);
            const auto reading = read(memberPlayer);
            return reference && reading ? offsetBetween(*reference, *reading) : 0;
        };
        QTRY_VERIFY_WITH_TIMEOUT(qAbs(ahead() - offset) < 30 * ms, 10000);
        // Back to 0: the member is in step with the host again.
        guest.setLatencyOffsetNs(0);
        QTRY_VERIFY_WITH_TIMEOUT(qAbs(ahead()) < 30 * ms, 10000);
    }

    void membersFollowPauseResumeAndSeek()
    {
        QTemporaryDir dir;
        const QString track = dir.filePath(QStringLiteral("clicks.wav"));
        QVERIFY(writeClickTrack(track, 60));

        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        MpvPlayer hostPlayer;
        MpvPlayer guestPlayer;
        QVERIFY(hostPlayer.initialize(options));
        QVERIFY(guestPlayer.initialize(options));
        MpvSyncPlayer hostSyncPlayer(hostPlayer);
        MpvSyncPlayer guestSyncPlayer(guestPlayer);
        SyncHost host(m_clock, hostSyncPlayer, SyncHost::Config{});
        SyncGuest guest(m_clock, guestSyncPlayer, SyncGuest::Config{});
        guest.setUrlResolver([&track](const QString &) { return track; });
        SimulatedLink link(m_clock, host, guest, DelayModel::Config{5 * ms, 1 * ms, 1}, DelayModel::Config{5 * ms, 1 * ms, 2});
        connect(&host, &SyncHost::stateChanged, &link, &SimulatedLink::sendState);
        guest.start();
        host.startTrack(QStringLiteral("track"), track, 1000 * ms);
        QTRY_VERIFY_WITH_TIMEOUT(guest.lastErrorNs().has_value(), 15000);

        // Pause: both players stop, at the same position.
        host.setPaused(true);
        QTRY_COMPARE_WITH_TIMEOUT(guestPlayer.state(), PlaybackState::Paused, 5000);
        QCOMPARE(hostPlayer.state(), PlaybackState::Paused);
        QVERIFY(host.currentState().positionNs > 0);
        QVERIFY(!host.currentState().playing);
        QTest::qWait(300);
        QVERIFY(qAbs(*guestPlayer.audioPts() - *hostPlayer.audioPts()) < 0.2);

        // Seek while paused: the member moves to the position and stays paused.
        host.seekTo(30 * second);
        QTRY_VERIFY_WITH_TIMEOUT(qAbs(*guestPlayer.audioPts() - 30.0) < 0.5, 5000);
        QCOMPARE(guestPlayer.state(), PlaybackState::Paused);

        // Resume and seek while playing: the member follows.
        host.setPaused(false);
        QTRY_COMPARE_WITH_TIMEOUT(guestPlayer.state(), PlaybackState::Playing, 5000);
        host.seekTo(10 * second);
        QTRY_VERIFY_WITH_TIMEOUT(hostPlayer.audioPts() && qAbs(*hostPlayer.audioPts() - 10.5) < 1.0, 5000);
        QTest::qWait(2500);
        const auto reference = read(hostPlayer);
        const auto reading = read(guestPlayer);
        QVERIFY(reference && reading);
        QVERIFY2(qAbs(offsetBetween(*reference, *reading)) < 20 * ms, qPrintable(QString::number(double(offsetBetween(*reference, *reading)) / 1e6)));

        // No track: the member gets the empty track id.
        host.stopTrack();
        QVERIFY(host.currentState().trackId.isEmpty());
    }
};

QTEST_GUILESS_MAIN(TestSyncSession)
#include "tst_syncsession.moc"
