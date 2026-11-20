// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/cpace.h"
#include "groupcryptotesting.h"
#include "group/cpacesession.h"
#include "group/joinkey.h"

#include <QTest>

#include <sodium.h>

#include <type_traits>

using namespace Araeplay;
using Error = CpaceSession::Error;

namespace
{
QByteArray randomBytes(int size)
{
    QByteArray data(size, Qt::Uninitialized);
    randombytes_buf(data.data(), static_cast<size_t>(size));
    return data;
}

// The scalars of the draft, Appendix B.3.2 and B.3.3.
const QByteArray draftYa = QByteArray::fromHex("da3d23700a9e5699258aef94dc060dfda5ebb61f02a5ea77fad53f4ff0976d08");
const QByteArray draftYb = QByteArray::fromHex("d2316b454718c35362d83d69df6320f38578ed5984651435e2949762d900b80d");

struct Setup {
    QString joinKey = QStringLiteral("aZ09bY");
    QByteArray guestId = randomBytes(16);
    QByteArray hostId = randomBytes(16);
    QByteArray groupId = randomBytes(16);
    QByteArray sid = randomBytes(16);

    CpaceSession::Parameters parameters(GroupRole role) const
    {
        CpaceSession::Parameters result;
        result.role = role;
        result.joinKey = joinKey;
        result.guestId = guestId;
        result.hostId = hostId;
        result.groupId = groupId;
        result.sid = sid;
        return result;
    }
};

/// Run the whole handshake. The guest and the host get their own set up, so that a test can change one value.
template<class Session>
struct BasicHandshake {
    explicit BasicHandshake(const Setup &guestSetup, const Setup &hostSetup)
        : guest(guestSetup.parameters(GroupRole::Guest))
        , host(hostSetup.parameters(GroupRole::Host))
    {
        // The session of the test bridge uses the scalars of the draft.
        if constexpr (std::is_same_v<Session, Testing::CpaceSession>) {
            ya = guest.createMessageWithScalar(draftYa);
            yb = host.createMessageWithScalar(draftYb);
        } else {
            ya = guest.createMessage();
            yb = host.createMessage();
        }
    }

    /// Exchange the points. Return true when both sides derived their keys.
    bool exchange()
    {
        const bool hostOk = host.processPeerMessage(ya);
        const bool guestOk = guest.processPeerMessage(yb);
        return hostOk && guestOk;
    }

    /// Exchange the tags in the order of the design. Return true when both sides confirm.
    bool confirm()
    {
        const QByteArray hostTag = host.localConfirmation();
        const bool guestOk = guest.verifyPeerConfirmation(hostTag);
        const bool hostOk = guestOk && host.verifyPeerConfirmation(guest.localConfirmation());
        return guestOk && hostOk;
    }

    Session guest;
    Session host;
    QByteArray ya;
    QByteArray yb;
};

// The session of the product, and the session of the test bridge that can use a fixed scalar.
using Handshake = BasicHandshake<CpaceSession>;
using FixedHandshake = BasicHandshake<Testing::CpaceSession>;
} // namespace

class TestCpaceSession : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initTestCase()
    {
        QVERIFY(sodium_init() >= 0);
    }

    void bothSidesGetTheSameKeys()
    {
        const Setup setup;
        Handshake handshake(setup, setup);
        QVERIFY(handshake.exchange());
        QVERIFY(handshake.confirm());
        QVERIFY(handshake.guest.isConfirmed());
        QVERIFY(handshake.host.isConfirmed());

        const auto guestKeys = handshake.guest.takeSessionKeys();
        const auto hostKeys = handshake.host.takeSessionKeys();
        QVERIFY(guestKeys && hostKeys);
        QVERIFY(guestKeys->guestToHost == hostKeys->guestToHost);
        QVERIFY(guestKeys->hostToGuest == hostKeys->hostToGuest);
        QVERIFY(guestKeys->guestToHost != guestKeys->hostToGuest);
    }

    void fixedScalarsGiveTheSameKeysAsTheSchedule()
    {
        // The vectors of the draft prove the functions of Cpace. This test checks the order of the session
        // against the same functions with the scalars of the draft.
        const Setup setup;
        FixedHandshake handshake(setup, setup);
        QVERIFY(!handshake.ya.isEmpty() && !handshake.yb.isEmpty());

        const QByteArray ci = Cpace::lvCat({setup.guestId, setup.hostId, setup.groupId, Cpace::protocolVersion});
        const QByteArray generator = Cpace::calculateGenerator("aZ09bY", ci, setup.sid);
        QCOMPARE(handshake.ya, Cpace::scalarMultVfy(draftYa, generator));
        QCOMPARE(handshake.yb, Cpace::scalarMultVfy(draftYb, generator));

        const QByteArray k = Cpace::scalarMultVfy(draftYa, handshake.yb);
        const QByteArray isk = Cpace::intermediateSessionKey(setup.sid, k, Cpace::transcriptIr(handshake.ya, {}, handshake.yb, {}));
        const QByteArray macKey = Cpace::macKey(setup.sid, isk);
        SessionKeys expected;
        QVERIFY(Cpace::deriveSessionKeys(setup.sid, isk, expected));

        QVERIFY(handshake.exchange());
        QCOMPARE(handshake.host.localConfirmation(), Cpace::confirmationTag(macKey, handshake.yb, {}));
        QVERIFY(handshake.confirm());
        QCOMPARE(handshake.guest.localConfirmation(), Cpace::confirmationTag(macKey, handshake.ya, {}));
        const auto keys = handshake.guest.takeSessionKeys();
        QVERIFY(keys);
        QVERIFY(keys->guestToHost == expected.guestToHost);
        QVERIFY(keys->hostToGuest == expected.hostToGuest);
    }

    void twoInstancesInOneProcessAgree()
    {
        const Setup setup;
        Handshake first(setup, setup);
        Handshake second(setup, setup);
        QVERIFY(first.exchange() && first.confirm());
        QVERIFY(second.exchange() && second.confirm());
        const auto keysFirst = first.guest.takeSessionKeys();
        const auto keysSecond = second.guest.takeSessionKeys();
        QVERIFY(keysFirst && keysSecond);
        // The scalars are random, so the messages differ, but each pair agrees.
        QVERIFY(first.ya != second.ya);
        QVERIFY(keysFirst->guestToHost != keysSecond->guestToHost);
    }

    void fixedScalarsGiveRepeatableKeys()
    {
        const Setup setup;
        FixedHandshake first(setup, setup);
        FixedHandshake second(setup, setup);
        QVERIFY(first.exchange() && first.confirm());
        QVERIFY(second.exchange() && second.confirm());
        QVERIFY(first.guest.takeSessionKeys()->guestToHost == second.host.takeSessionKeys()->guestToHost);
    }

    void differentSidGivesDifferentKeys()
    {
        Setup setup;
        Setup other = setup;
        other.sid = randomBytes(16);
        FixedHandshake first(setup, setup);
        FixedHandshake second(other, other);
        QVERIFY(first.exchange() && first.confirm());
        QVERIFY(second.exchange() && second.confirm());
        const auto keysFirst = first.guest.takeSessionKeys();
        const auto keysSecond = second.guest.takeSessionKeys();
        QVERIFY(keysFirst->guestToHost != keysSecond->guestToHost);
        QVERIFY(keysFirst->hostToGuest != keysSecond->hostToGuest);
        QVERIFY(first.ya != second.ya);
    }

    void mismatchFailsConfirmation_data()
    {
        QTest::addColumn<int>("changed");

        QTest::newRow("join key") << 0;
        QTest::newRow("sid") << 1;
        QTest::newRow("guest id") << 2;
        QTest::newRow("host id") << 3;
        QTest::newRow("group id") << 4;
    }

    void mismatchFailsConfirmation()
    {
        QFETCH(int, changed);
        const Setup guestSetup;
        Setup hostSetup = guestSetup;
        switch (changed) {
        case 0:
            hostSetup.joinKey = QStringLiteral("aZ09bX");
            break;
        case 1:
            hostSetup.sid = randomBytes(16);
            break;
        case 2:
            hostSetup.guestId = randomBytes(16);
            break;
        case 3:
            hostSetup.hostId = randomBytes(16);
            break;
        default:
            hostSetup.groupId = randomBytes(16);
            break;
        }

        // The points are valid. The mismatch shows only in the tags.
        Handshake guestFirst(guestSetup, hostSetup);
        QVERIFY(guestFirst.exchange());
        QVERIFY(!guestFirst.guest.verifyPeerConfirmation(guestFirst.host.localConfirmation()));
        QCOMPARE(guestFirst.guest.error(), Error::ConfirmationFailed);
        QVERIFY(guestFirst.guest.localConfirmation().isEmpty());
        QVERIFY(!guestFirst.guest.takeSessionKeys());

        // An attacker can send any tag. The API does not give a guest tag before the host tag is correct.
        Handshake hostCheck(guestSetup, hostSetup);
        QVERIFY(hostCheck.exchange());
        QVERIFY(!hostCheck.host.verifyPeerConfirmation(QByteArray(Cpace::tagSize, '\x01')));
        QCOMPARE(hostCheck.host.error(), Error::ConfirmationFailed);
        QVERIFY(!hostCheck.host.takeSessionKeys());
    }

    void wrongTagOfEitherSideFails()
    {
        const Setup setup;
        Handshake handshake(setup, setup);
        QVERIFY(handshake.exchange());
        QByteArray tag = handshake.host.localConfirmation();
        tag[10] = static_cast<char>(tag[10] ^ 1);
        QVERIFY(!handshake.guest.verifyPeerConfirmation(tag));
        QVERIFY(handshake.guest.hasFailed());
        QVERIFY(!handshake.guest.verifyPeerConfirmation(handshake.host.localConfirmation()));
        QCOMPARE(handshake.guest.error(), Error::ConfirmationFailed);

        Handshake other(setup, setup);
        QVERIFY(other.exchange());
        QVERIFY(!other.host.verifyPeerConfirmation(QByteArray()));
        Handshake shortTag(setup, setup);
        QVERIFY(shortTag.exchange());
        QVERIFY(!shortTag.host.verifyPeerConfirmation(QByteArray(32, '\0')));
    }

    void tagOfTheSameSideIsRejected()
    {
        const Setup setup;
        Handshake handshake(setup, setup);
        QVERIFY(handshake.exchange());
        // A host that gets its own tag back (a loop) must fail.
        QVERIFY(!handshake.host.verifyPeerConfirmation(handshake.host.localConfirmation()));
    }

    void invalidPointsAreRejected_data()
    {
        QTest::addColumn<QByteArray>("point");

        QTest::newRow("identity") << QByteArray(32, '\0');
        QTest::newRow("invalid encoding") << QByteArray::fromHex("2b3c6b8c4f3800e7aef6864025b4ed79bd599117e427c41bd47d93d654b4a51c");
        QTest::newRow("all ones") << QByteArray(32, '\xff');
        QTest::newRow("too short") << QByteArray(31, '\x01');
        QTest::newRow("too long") << QByteArray(33, '\x01');
        QTest::newRow("empty") << QByteArray();
    }

    void invalidPointsAreRejected()
    {
        QFETCH(QByteArray, point);
        const Setup setup;
        for (const GroupRole role : {GroupRole::Guest, GroupRole::Host}) {
            CpaceSession session(setup.parameters(role));
            QVERIFY(!session.createMessage().isEmpty());
            QVERIFY(!session.processPeerMessage(point));
            QCOMPARE(session.error(), Error::InvalidPoint);
            QVERIFY(session.hasFailed());
            QVERIFY(session.localConfirmation().isEmpty());
            QVERIFY(!session.takeSessionKeys());
        }
    }

    void callsInTheWrongOrderFail()
    {
        const Setup setup;
        {
            CpaceSession session(setup.parameters(GroupRole::Guest));
            QVERIFY(!session.processPeerMessage(QByteArray(32, '\x01')));
            QCOMPARE(session.error(), Error::WrongState);
        }
        {
            CpaceSession session(setup.parameters(GroupRole::Guest));
            QVERIFY(!session.verifyPeerConfirmation(QByteArray(64, '\0')));
            QCOMPARE(session.error(), Error::WrongState);
        }
        {
            CpaceSession session(setup.parameters(GroupRole::Host));
            QVERIFY(!session.createMessage().isEmpty());
            QVERIFY(session.createMessage().isEmpty());
            QCOMPARE(session.error(), Error::WrongState);
        }
    }

    void guestTagWaitsForTheHostTag()
    {
        const Setup setup;
        Handshake handshake(setup, setup);
        QVERIFY(handshake.exchange());
        QVERIFY(handshake.guest.localConfirmation().isEmpty());
        QVERIFY(!handshake.host.localConfirmation().isEmpty());
        QVERIFY(handshake.guest.verifyPeerConfirmation(handshake.host.localConfirmation()));
        QVERIFY(!handshake.guest.localConfirmation().isEmpty());
    }

    void keysAreNotAvailableBeforeConfirmationAndOnlyOnce()
    {
        const Setup setup;
        Handshake handshake(setup, setup);
        QVERIFY(!handshake.host.takeSessionKeys());
        QVERIFY(handshake.exchange());
        QVERIFY(!handshake.host.takeSessionKeys());
        QVERIFY(handshake.confirm());
        QVERIFY(handshake.host.takeSessionKeys());
        QVERIFY(!handshake.host.takeSessionKeys());
        QVERIFY(handshake.host.isConfirmed());
    }

    void invalidParameters_data()
    {
        QTest::addColumn<int>("field");

        QTest::newRow("join key") << 0;
        QTest::newRow("guest id") << 1;
        QTest::newRow("host id") << 2;
        QTest::newRow("group id") << 3;
        QTest::newRow("sid") << 4;
    }

    void invalidParameters()
    {
        QFETCH(int, field);
        CpaceSession::Parameters parameters = Setup().parameters(GroupRole::Guest);
        switch (field) {
        case 0:
            parameters.joinKey = QStringLiteral("short");
            break;
        case 1:
            parameters.guestId = QByteArray(15, 'a');
            break;
        case 2:
            parameters.hostId = QByteArray(17, 'a');
            break;
        case 3:
            parameters.groupId.clear();
            break;
        default:
            parameters.sid = QByteArray(8, 'a');
            break;
        }
        CpaceSession session(parameters);
        QVERIFY(session.hasFailed());
        QCOMPARE(session.error(), Error::InvalidParameters);
        QVERIFY(session.createMessage().isEmpty());
        QCOMPARE(session.error(), Error::InvalidParameters);
    }
};

QTEST_GUILESS_MAIN(TestCpaceSession)
#include "tst_cpacesession.moc"
