// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/player/mpvplayer.h"
#include "group/clock.h"
#include "group/groupguesttransport.h"
#include "group/grouphosttransport.h"
#include "group/mpvsyncplayer.h"
#include "group/syncguest.h"
#include "group/synchost.h"
#include "group/synctransportlink.h"

#include <QSignalSpy>
#include <QTest>

#include <clocale>
#include <cstdlib>

using namespace Araeplay;

namespace
{
constexpr qint64 ms = 1'000'000;
constexpr qint64 second = 1'000'000'000;
} // namespace

class TestSyncTransportLink : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C");
    }

    void messagesSurviveTheEncoding()
    {
        const PongMessage pong = *SyncWire::decodePong(SyncWire::encode(PongMessage{1, 2, 3}));
        QCOMPARE(pong.t1, qint64(1));
        QCOMPARE(pong.t2, qint64(2));
        QCOMPARE(pong.t3, qint64(3));

        StateMessage state;
        state.seq = 7;
        state.trackId = QStringLiteral("song-1");
        state.positionNs = 5 * second;
        state.hostTimeNs = 9 * second;
        state.playing = true;
        state.speed = 0.99;
        const StateMessage decoded = *SyncWire::decodeState(SyncWire::encode(state));
        QCOMPARE(decoded.seq, state.seq);
        QCOMPARE(decoded.trackId, state.trackId);
        QCOMPARE(decoded.positionNs, state.positionNs);
        QCOMPARE(decoded.hostTimeNs, state.hostTimeNs);
        QCOMPARE(decoded.playing, state.playing);
        QCOMPARE(decoded.speed, state.speed);

        QVERIFY(!SyncWire::decodePing(QByteArray("short")));
        QVERIFY(!SyncWire::decodePong(SyncWire::encode(PingMessage{1})));
    }

    // The member has a clock with a known start offset. The clock sync runs over the real WebSocket on localhost.
    void clockSyncRunsOverLocalhost()
    {
        const qint64 trueOffsetNs = 37 * second + 123'456'789;
        SystemClock hostClock;
        SkewedClock guestClock(hostClock, trueOffsetNs, 0.0);

        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        MpvPlayer hostPlayer;
        MpvPlayer guestPlayer;
        QVERIFY(hostPlayer.initialize(options));
        QVERIFY(guestPlayer.initialize(options));
        MpvSyncPlayer hostSyncPlayer(hostPlayer);
        MpvSyncPlayer guestSyncPlayer(guestPlayer);
        SyncHost host(hostClock, hostSyncPlayer, SyncHost::Config{});
        SyncGuest guest(guestClock, guestSyncPlayer, SyncGuest::Config{});

        GroupHostTransport hostTransport{GroupHostTransport::Config{}};
        QVERIFY(hostTransport.listen(QHostAddress::LocalHost, 0));
        SyncHostLink hostLink(host, hostTransport);
        GroupGuestTransport guestTransport{GroupGuestTransport::Config{}};
        SyncGuestLink guestLink(guest, guestTransport);
        connect(&guestTransport, &GroupGuestTransport::connected, &guest, &SyncGuest::start);

        guestTransport.connectToHost(QStringLiteral("127.0.0.1"), hostTransport.port(), hostTransport.joinKey());
        QTRY_VERIFY_WITH_TIMEOUT(guest.clockSync().isSettled(), 10000);

        // The host time minus the member time is the negative start offset of the member clock.
        QVERIFY2(std::abs(guest.clockSync().offsetNs() + trueOffsetNs) < 5 * ms,
                 qPrintable(QString::number(guest.clockSync().offsetNs() + trueOffsetNs)));
    }
};

QTEST_GUILESS_MAIN(TestSyncTransportLink)
#include "tst_synctransportlink.moc"
