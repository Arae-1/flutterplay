// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/aeadchannel.h"

#include <QTest>

#include <sodium.h>

#include <memory>

namespace Araeplay
{
struct AeadChannelTestAccess {
    static void setSendCounter(AeadChannel &channel, quint64 value)
    {
        channel.setSendCounterForTest(value);
    }
    static void setReceiveCounter(AeadChannel &channel, quint64 value)
    {
        channel.setReceiveCounterForTest(value);
    }
};
} // namespace Araeplay

using namespace Araeplay;

namespace
{
SessionKeys randomKeys()
{
    SessionKeys keys;
    randombytes_buf(keys.guestToHost.data(), keys.guestToHost.size());
    randombytes_buf(keys.hostToGuest.data(), keys.hostToGuest.size());
    return keys;
}

SessionKeys copyOf(const SessionKeys &keys)
{
    SessionKeys copy;
    copy.guestToHost = keys.guestToHost;
    copy.hostToGuest = keys.hostToGuest;
    return copy;
}

struct Pair {
    Pair()
        : Pair(randomKeys())
    {
    }
    explicit Pair(const SessionKeys &keys)
        : guest(GroupRole::Guest, copyOf(keys))
        , host(GroupRole::Host, copyOf(keys))
    {
    }
    AeadChannel guest;
    AeadChannel host;
};
} // namespace

class TestAeadChannel : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initTestCase()
    {
        QVERIFY(sodium_init() >= 0);
    }

    void roundTripInBothDirections()
    {
        Pair pair;
        for (int i = 0; i < 5; ++i) {
            const QByteArray message = "to host " + QByteArray::number(i);
            const auto frame = pair.guest.seal(message);
            QVERIFY(frame);
            QCOMPARE(frame->size(), message.size() + AeadChannel::tagSize);
            QCOMPARE(pair.host.open(*frame), message);

            const QByteArray answer = "to guest " + QByteArray::number(i);
            const auto answerFrame = pair.host.seal(answer);
            QVERIFY(answerFrame);
            QCOMPARE(pair.guest.open(*answerFrame), answer);
        }
    }

    void emptyMessage()
    {
        Pair pair;
        const auto frame = pair.guest.seal(QByteArray());
        QVERIFY(frame);
        QCOMPARE(frame->size(), AeadChannel::tagSize);
        QCOMPARE(pair.host.open(*frame), QByteArray());
    }

    void sameMessageGivesDifferentFrames()
    {
        Pair pair;
        QVERIFY(pair.guest.seal("same") != pair.guest.seal("same"));
    }

    void firstFrameUsesCounterZero()
    {
        // The nonce is the 64-bit little endian counter and 16 zero bytes. A receiver at counter 1 cannot open frame 0.
        Pair pair;
        const auto first = pair.guest.seal("a");
        AeadChannelTestAccess::setReceiveCounter(pair.host, 1);
        QVERIFY(!pair.host.open(*first));
    }

    void replayFails()
    {
        Pair pair;
        const auto frame = pair.guest.seal("once");
        QVERIFY(pair.host.open(*frame));
        QVERIFY(!pair.host.open(*frame));
        QVERIFY(pair.host.hasFailed());
    }

    void reorderFails()
    {
        Pair pair;
        const auto first = pair.guest.seal("first");
        const auto second = pair.guest.seal("second");
        QVERIFY(!pair.host.open(*second));
        QVERIFY(pair.host.hasFailed());
        // After the failure even the right frame is refused.
        QVERIFY(!pair.host.open(*first));
    }

    void dropFails()
    {
        Pair pair;
        pair.guest.seal("lost");
        const auto second = pair.guest.seal("second");
        QVERIFY(!pair.host.open(*second));
    }

    void wrongKeyFails()
    {
        Pair pair;
        AeadChannel other(GroupRole::Host, randomKeys());
        const auto frame = pair.guest.seal("secret");
        QVERIFY(!other.open(*frame));
    }

    void tamperedFramesFail()
    {
        const QByteArray message = "secret message";
        for (const int position : {0, 5, static_cast<int>(message.size()), static_cast<int>(message.size()) + AeadChannel::tagSize - 1}) {
            Pair pair;
            QByteArray bad = *pair.guest.seal(message);
            bad[position] = static_cast<char>(bad[position] ^ 1);
            QVERIFY2(!pair.host.open(bad), qPrintable(QString::number(position)));
        }
    }

    void shortFrameFails()
    {
        Pair pair;
        QVERIFY(!pair.host.open(QByteArray(AeadChannel::tagSize - 1, '\0')));
        QVERIFY(pair.host.hasFailed());
    }

    void directionsAreSeparated()
    {
        // A frame of the guest must not open at the guest, as a reflection of its own frame.
        Pair pair;
        const auto frame = pair.guest.seal("reflect");
        QVERIFY(!pair.guest.open(*frame));
    }

    void directionKeysMustMatchTheRole()
    {
        // Same two keys, but swapped between the roles: the host cannot open the frame of the guest.
        const SessionKeys keys = randomKeys();
        SessionKeys swapped;
        swapped.guestToHost = keys.hostToGuest;
        swapped.hostToGuest = keys.guestToHost;
        AeadChannel guest(GroupRole::Guest, copyOf(keys));
        AeadChannel host(GroupRole::Host, std::move(swapped));
        QVERIFY(!host.open(*guest.seal("x")));
    }

    void failedChannelRefusesAllCalls()
    {
        Pair pair;
        QVERIFY(!pair.host.open(QByteArray(40, 'x')));
        QVERIFY(!pair.host.seal("after failure"));
        QVERIFY(!pair.host.open(*pair.guest.seal("ok")));
    }

    void senderStopsAtCounterLimit()
    {
        Pair pair;
        AeadChannelTestAccess::setSendCounter(pair.guest, AeadChannel::counterLimit - 1);
        AeadChannelTestAccess::setReceiveCounter(pair.host, AeadChannel::counterLimit - 1);
        const auto last = pair.guest.seal("last");
        QVERIFY(last);
        QCOMPARE(pair.host.open(*last), QByteArray("last"));
        QVERIFY(!pair.guest.seal("too many"));
        QVERIFY(pair.guest.hasFailed());
    }

    void receiverStopsAtCounterLimit()
    {
        Pair pair;
        AeadChannelTestAccess::setReceiveCounter(pair.host, AeadChannel::counterLimit);
        QVERIFY(!pair.host.open(*pair.guest.seal("x")));
    }

    void largeMessage()
    {
        Pair pair;
        const QByteArray message(1 << 20, 'z');
        QCOMPARE(pair.host.open(*pair.guest.seal(message)), message);
    }
};

QTEST_GUILESS_MAIN(TestAeadChannel)
#include "tst_aeadchannel.moc"
