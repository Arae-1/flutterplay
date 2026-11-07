// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/cpace.h"
#include "group/groupguesttransport.h"
#include "group/grouphosttransport.h"
#include "group/groupwire.h"
#include "testlink.h"

#include <QSignalSpy>
#include <QTest>

#include <sodium.h>

#include <memory>

using namespace Araeplay;
using namespace Araeplay::Testing;
using Error = GroupGuestTransport::Error;
using MemberId = GroupHostTransport::MemberId;

Q_DECLARE_METATYPE(Araeplay::GroupGuestTransport::Error)

namespace
{
const QString localhost = QStringLiteral("127.0.0.1");
constexpr int waitMs = 5000;
// The tests use short times. The ratio of the dead time to the interval is the ratio of the real values (5 s to 2 s) or larger.
constexpr PeerWatchdog::Config fastLiveness{50, 400};

GroupHostTransport::Config hostConfig()
{
    GroupHostTransport::Config config;
    config.liveness = fastLiveness;
    return config;
}

GroupGuestTransport::Config guestConfig(const QByteArray &guestId = {})
{
    GroupGuestTransport::Config config;
    config.liveness = fastLiveness;
    config.guestId = guestId;
    return config;
}
} // namespace

class TestPeerWatchdog : public QObject
{
    Q_OBJECT

private:
    // Join through a link and wait until both ends are connected.
    std::unique_ptr<GroupGuestTransport> join(GroupHostTransport &host, quint16 port, const QByteArray &guestId = {})
    {
        QSignalSpy joined(&host, &GroupHostTransport::memberJoined);
        auto guest = std::make_unique<GroupGuestTransport>(guestConfig(guestId));
        QSignalSpy connected(guest.get(), &GroupGuestTransport::connected);
        guest->connectToHost(localhost, port, host.joinKey());
        const bool ok = QTest::qWaitFor([&] { return connected.count() == 1 && joined.count() == 1; }, waitMs);
        return ok ? std::move(guest) : nullptr;
    }

private Q_SLOTS:
    void initTestCase()
    {
        qRegisterMetaType<Error>();
        QVERIFY(sodium_init() >= 0);
    }

    void hostRemovesAMemberThatIsSilent()
    {
        GroupHostTransport host(hostConfig());
        QVERIFY(host.listen(QHostAddress::LocalHost, 0));
        TestLink link(host.port());
        QVERIFY(link.isListening());
        auto guest = join(host, link.port());
        QVERIFY(guest);
        QSignalSpy left(&host, &GroupHostTransport::memberLeft);

        link.cut();

        QTRY_COMPARE_WITH_TIMEOUT(left.count(), 1, waitMs);
        QCOMPARE(host.memberCount(), 0);
    }

    void guestLosesAHostThatIsSilent()
    {
        GroupHostTransport host(hostConfig());
        QVERIFY(host.listen(QHostAddress::LocalHost, 0));
        TestLink link(host.port());
        QVERIFY(link.isListening());
        auto guest = join(host, link.port());
        QVERIFY(guest);
        QSignalSpy disconnected(guest.get(), &GroupGuestTransport::disconnected);

        link.cut();

        QTRY_COMPARE_WITH_TIMEOUT(disconnected.count(), 1, waitMs);
        QCOMPARE(disconnected.first().at(0).value<Error>(), Error::ConnectionLost);
        QCOMPARE(guest->state(), GroupGuestTransport::State::Closed);
        QVERIFY(!guest->send(1, "late"));
    }

    void aSlowLinkIsNotACut()
    {
        GroupHostTransport host(hostConfig());
        QVERIFY(host.listen(QHostAddress::LocalHost, 0));
        TestLink link(host.port());
        QVERIFY(link.isListening());
        auto guest = join(host, link.port());
        QVERIFY(guest);
        QSignalSpy left(&host, &GroupHostTransport::memberLeft);
        QSignalSpy disconnected(guest.get(), &GroupGuestTransport::disconnected);

        // A round trip of 200 ms is half of the dead time. Every ping and pong stays in time, so nobody leaves.
        link.setDelayMs(100);
        QTest::qWait(4 * fastLiveness.deadTimeoutMs);

        QCOMPARE(left.count(), 0);
        QCOMPARE(disconnected.count(), 0);
        QCOMPARE(host.memberCount(), 1);
    }

    void aGuestThatJoinsAgainReplacesItsOldConnection()
    {
        GroupHostTransport host(hostConfig());
        QVERIFY(host.listen(QHostAddress::LocalHost, 0));
        const QByteArray guestId = GroupWire::randomBytes(Cpace::idSize);
        auto first = join(host, host.port(), guestId);
        QVERIFY(first);
        const MemberId firstId = host.members().first();
        QSignalSpy firstEnd(first.get(), &GroupGuestTransport::disconnected);
        QSignalSpy left(&host, &GroupHostTransport::memberLeft);

        auto second = join(host, host.port(), guestId);

        QVERIFY(second);
        QCOMPARE(host.memberCount(), 1);
        QVERIFY(host.members().first() != firstId);
        QCOMPARE(left.count(), 1);
        QCOMPARE(left.first().at(0).value<MemberId>(), firstId);
        // The old guest can try to join again. It sees a lost connection, not an end of the group.
        QTRY_COMPARE_WITH_TIMEOUT(firstEnd.count(), 1, waitMs);
        QCOMPARE(firstEnd.first().at(0).value<Error>(), Error::ConnectionLost);
    }

    void aGuestWithAnotherIdIsAnotherMember()
    {
        GroupHostTransport host(hostConfig());
        QVERIFY(host.listen(QHostAddress::LocalHost, 0));
        auto first = join(host, host.port());
        auto second = join(host, host.port());
        QVERIFY(first);
        QVERIFY(second);
        QCOMPARE(host.memberCount(), 2);
    }
};

QTEST_GUILESS_MAIN(TestPeerWatchdog)
#include "tst_peerwatchdog.moc"
