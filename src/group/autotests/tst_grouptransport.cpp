// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/aeadchannel.h"
#include "group/cpace.h"
#include "group/cpacesession.h"
#include "group/groupguesttransport.h"
#include "group/grouphosttransport.h"
#include "group/groupwire.h"
#include "grouplogcapture.h"
#include "group/joinkey.h"

#include <QSignalSpy>
#include <QTest>
#include <QUrl>
#include <QWebSocket>
#include <QWebSocketServer>
#include <QtWebSockets/qwebsocketprotocol.h>

#include <sodium.h>

#include <memory>
#include <vector>

using namespace Araeplay;
using Error = GroupGuestTransport::Error;
using MemberId = GroupHostTransport::MemberId;

Q_DECLARE_METATYPE(Araeplay::GroupGuestTransport::Error)

namespace
{
const QString localhost = QStringLiteral("127.0.0.1");
constexpr int waitMs = 5000;

QByteArray randomId()
{
    QByteArray id(Cpace::idSize, Qt::Uninitialized);
    randombytes_buf(id.data(), size_t(id.size()));
    return id;
}

GroupHostTransport::Config hostConfig()
{
    return {};
}

GroupGuestTransport::Config guestConfig()
{
    return {};
}

quint16 closeCodeValue(const QWebSocket &socket)
{
    return quint16(socket.closeCode());
}

// A WebSocket that does the handshake by hand, so that a test can send frames that the guest class never sends.
class RawGuest
{
public:
    RawGuest()
    {
        QObject::connect(&socket, &QWebSocket::binaryMessageReceived, &socket,
                         [this](const QByteArray &frame) { frames.append(frame); });
    }

    bool open(quint16 port)
    {
        socket.open(QUrl(QStringLiteral("ws://127.0.0.1:%1").arg(port)));
        return QTest::qWaitFor([this] { return socket.state() == QAbstractSocket::ConnectedState; }, waitMs);
    }

    bool waitClosed()
    {
        return QTest::qWaitFor([this] { return socket.state() == QAbstractSocket::UnconnectedState; }, waitMs);
    }

    std::optional<QByteArray> nextFrame()
    {
        if (!QTest::qWaitFor([this] { return !frames.isEmpty(); }, waitMs)) {
            return std::nullopt;
        }
        return frames.takeFirst();
    }

    void sendHandshake(GroupWire::HandshakeType type, const QByteArray &body)
    {
        socket.sendBinaryMessage(GroupWire::encodeHandshake(type, body));
    }

    bool handshake(const QString &joinKey)
    {
        const QByteArray guestId = randomId();
        sendHandshake(GroupWire::HandshakeType::Join,
                      GroupWire::encodeJoin({QByteArray(Cpace::protocolVersion), guestId}));
        const auto helloFrame = nextFrame();
        const auto hello = helloFrame ? GroupWire::decodeHandshake(*helloFrame) : std::nullopt;
        const auto helloBody = hello ? GroupWire::decodeHello(hello->body) : std::nullopt;
        if (!helloBody) {
            return false;
        }
        CpaceSession session({GroupRole::Guest, joinKey, guestId, helloBody->hostId, helloBody->groupId, helloBody->sid});
        sendHandshake(GroupWire::HandshakeType::Pake, session.createMessage());
        const auto pake = nextFrame();
        const auto confirm = nextFrame();
        if (!pake || !confirm) {
            return false;
        }
        const auto pakeBody = GroupWire::decodeHandshake(*pake);
        const auto confirmBody = GroupWire::decodeHandshake(*confirm);
        if (!pakeBody || !confirmBody || !session.processPeerMessage(pakeBody->body)
            || !session.verifyPeerConfirmation(confirmBody->body)) {
            return false;
        }
        sendHandshake(GroupWire::HandshakeType::Confirm, session.localConfirmation());
        auto keys = session.takeSessionKeys();
        if (!keys) {
            return false;
        }
        channel = std::make_unique<AeadChannel>(GroupRole::Guest, std::move(*keys));
        return true;
    }

    QByteArray seal(quint8 type, const QByteArray &payload)
    {
        const QByteArray plaintext = QByteArray(1, char(type)) + payload;
        return *channel->seal(plaintext);
    }

    QWebSocket socket;
    QList<QByteArray> frames;
    std::unique_ptr<AeadChannel> channel;
};
} // namespace

class TestGroupTransport : public QObject
{
    Q_OBJECT

private:
    // Connect a guest with a key and wait until the host has the new member. Return null on failure.
    std::unique_ptr<GroupGuestTransport> joinGuest(GroupHostTransport &host, const QString &key)
    {
        QSignalSpy joined(&host, &GroupHostTransport::memberJoined);
        auto guest = std::make_unique<GroupGuestTransport>(guestConfig());
        QSignalSpy connected(guest.get(), &GroupGuestTransport::connected);
        guest->connectToHost(localhost, host.port(), key);
        const bool ok = QTest::qWaitFor([&] { return connected.count() == 1 && joined.count() == 1; }, waitMs);
        return ok ? std::move(guest) : nullptr;
    }

    // Connect a guest that must fail. Return its error.
    Error failedJoin(GroupHostTransport &host, const QString &key)
    {
        GroupGuestTransport guest(guestConfig());
        QSignalSpy disconnected(&guest, &GroupGuestTransport::disconnected);
        guest.connectToHost(localhost, host.port(), key);
        if (!QTest::qWaitFor([&] { return disconnected.count() == 1; }, waitMs)) {
            return Error::None;
        }
        return disconnected.first().at(0).value<Error>();
    }

    static QString otherKey(const QString &key)
    {
        QString other = JoinKey::generate();
        while (other == key) {
            other = JoinKey::generate();
        }
        return other;
    }

private Q_SLOTS:
    void initTestCase()
    {
        qRegisterMetaType<Error>();
        QVERIFY(sodium_init() >= 0);
    }

    void joinAndExchangeMessages()
    {
        GroupHostTransport host(hostConfig());
        QVERIFY(host.listen(QHostAddress::LocalHost, 0));
        QVERIFY(host.port() != 0);
        QSignalSpy hostMessages(&host, &GroupHostTransport::messageReceived);

        auto guest = joinGuest(host, host.joinKey());
        QVERIFY(guest);
        QCOMPARE(guest->state(), GroupGuestTransport::State::Connected);
        QCOMPARE(host.memberCount(), 1);
        const MemberId id = host.members().first();
        QCOMPARE(host.failedAttempts(), 0);

        QSignalSpy guestMessages(guest.get(), &GroupGuestTransport::messageReceived);
        QVERIFY(guest->send(7, "from guest"));
        QTRY_COMPARE_WITH_TIMEOUT(hostMessages.count(), 1, waitMs);
        QCOMPARE(hostMessages.first().at(0).value<MemberId>(), id);
        QCOMPARE(hostMessages.first().at(1).value<quint8>(), quint8(7));
        QCOMPARE(hostMessages.first().at(2).toByteArray(), QByteArray("from guest"));

        QVERIFY(host.send(id, 9, "from host"));
        QTRY_COMPARE_WITH_TIMEOUT(guestMessages.count(), 1, waitMs);
        QCOMPARE(guestMessages.first().at(0).value<quint8>(), quint8(9));
        QCOMPARE(guestMessages.first().at(1).toByteArray(), QByteArray("from host"));

        host.sendToAll(10, QByteArray());
        QTRY_COMPARE_WITH_TIMEOUT(guestMessages.count(), 2, waitMs);
        QVERIFY(!host.send(id + 100, 1, "nobody"));
        QVERIFY(!guest->send(1, QByteArray(GroupWire::maxPayloadSize + 1, 'x')));
    }

    void guestLeavesTheGroup()
    {
        GroupHostTransport host(hostConfig());
        QVERIFY(host.listen(QHostAddress::LocalHost, 0));
        auto guest = joinGuest(host, host.joinKey());
        QVERIFY(guest);
        QSignalSpy left(&host, &GroupHostTransport::memberLeft);
        QSignalSpy disconnected(guest.get(), &GroupGuestTransport::disconnected);
        guest->disconnectFromHost();
        QCOMPARE(disconnected.count(), 1);
        QCOMPARE(disconnected.first().at(0).value<Error>(), Error::None);
        QTRY_COMPARE_WITH_TIMEOUT(left.count(), 1, waitMs);
        QCOMPARE(host.memberCount(), 0);
        QCOMPARE(host.failedAttempts(), 0);
    }

    void wrongKeyIsRefused()
    {
        GroupHostTransport host(hostConfig());
        QVERIFY(host.listen(QHostAddress::LocalHost, 0));
        QSignalSpy failed(&host, &GroupHostTransport::failedAttemptsChanged);
        QCOMPARE(failedJoin(host, otherKey(host.joinKey())), Error::WrongKey);
        QTRY_COMPARE_WITH_TIMEOUT(host.failedAttempts(), 1, waitMs);
        QCOMPARE(host.memberCount(), 0);
        // The right key still works.
        QVERIFY(joinGuest(host, host.joinKey()));
        QCOMPARE(host.failedAttempts(), 1);
    }

    void fiveFailuresRotateTheKey()
    {
        GroupHostTransport host(hostConfig());
        QVERIFY(host.listen(QHostAddress::LocalHost, 0));
        const QString oldKey = host.joinKey();
        QSignalSpy rotated(&host, &GroupHostTransport::joinKeyRotated);
        QSignalSpy failed(&host, &GroupHostTransport::failedAttemptsChanged);
        for (int i = 0; i < 5; ++i) {
            QCOMPARE(failedJoin(host, otherKey(oldKey)), Error::WrongKey);
            // Wait until the host counted the attempt. Then the next guest does not meet a busy host.
            QTRY_VERIFY_WITH_TIMEOUT(failed.count() > i, waitMs);
        }
        QCOMPARE(rotated.count(), 1);
        const QString newKey = rotated.first().at(0).toString();
        QCOMPARE(host.joinKey(), newKey);
        QVERIFY(newKey != oldKey);
        QCOMPARE(host.failedAttempts(), 0);

        QCOMPARE(failedJoin(host, oldKey), Error::WrongKey);
        QTRY_COMPARE_WITH_TIMEOUT(host.failedAttempts(), 1, waitMs);
        QVERIFY(joinGuest(host, newKey));
    }

    void ninthMemberIsRefused()
    {
        GroupHostTransport host(hostConfig());
        QVERIFY(host.listen(QHostAddress::LocalHost, 0));
        std::vector<std::unique_ptr<GroupGuestTransport>> guests;
        for (int i = 0; i < 8; ++i) {
            guests.push_back(joinGuest(host, host.joinKey()));
            QVERIFY(guests.back());
        }
        QCOMPARE(host.memberCount(), 8);
        QCOMPARE(failedJoin(host, host.joinKey()), Error::HostFull);
        QCOMPARE(host.memberCount(), 8);
        QCOMPARE(host.failedAttempts(), 0);
    }

    void closedJoinWindowRefusesGuests()
    {
        GroupHostTransport host(hostConfig());
        QVERIFY(host.listen(QHostAddress::LocalHost, 0));
        host.setJoinWindowOpen(false);
        QCOMPARE(failedJoin(host, host.joinKey()), Error::JoinClosed);
        host.setJoinWindowOpen(true);
        QVERIFY(joinGuest(host, host.joinKey()));
    }

    void kickRemovesTheMemberAndRotatesTheKey()
    {
        GroupHostTransport host(hostConfig());
        QVERIFY(host.listen(QHostAddress::LocalHost, 0));
        const QString oldKey = host.joinKey();
        auto kicked = joinGuest(host, oldKey);
        QVERIFY(kicked);
        auto stays = joinGuest(host, oldKey);
        QVERIFY(stays);
        QSignalSpy left(&host, &GroupHostTransport::memberLeft);
        QSignalSpy rotated(&host, &GroupHostTransport::joinKeyRotated);
        QSignalSpy kickedEnd(kicked.get(), &GroupGuestTransport::disconnected);
        QSignalSpy staysEnd(stays.get(), &GroupGuestTransport::disconnected);

        const MemberId id = host.members().first();
        host.kick(id);
        QCOMPARE(left.count(), 1);
        QCOMPARE(left.first().at(0).value<MemberId>(), id);
        QCOMPARE(rotated.count(), 1);
        QVERIFY(host.joinKey() != oldKey);
        QCOMPARE(host.memberCount(), 1);
        QTRY_COMPARE_WITH_TIMEOUT(kickedEnd.count(), 1, waitMs);
        QCOMPARE(kickedEnd.first().at(0).value<Error>(), Error::Kicked);
        QCOMPARE(staysEnd.count(), 0);

        // The kicked guest cannot come back with the old key.
        QCOMPARE(failedJoin(host, oldKey), Error::WrongKey);
        QTRY_COMPARE_WITH_TIMEOUT(host.failedAttempts(), 1, waitMs);
    }

    void hostCloseEndsTheSession()
    {
        GroupHostTransport host(hostConfig());
        QVERIFY(host.listen(QHostAddress::LocalHost, 0));
        auto first = joinGuest(host, host.joinKey());
        auto second = joinGuest(host, host.joinKey());
        QVERIFY(first && second);
        QSignalSpy firstEnd(first.get(), &GroupGuestTransport::disconnected);
        QSignalSpy secondEnd(second.get(), &GroupGuestTransport::disconnected);
        QSignalSpy left(&host, &GroupHostTransport::memberLeft);

        host.close();
        QVERIFY(!host.isListening());
        QCOMPARE(left.count(), 2);
        QTRY_COMPARE_WITH_TIMEOUT(firstEnd.count(), 1, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(secondEnd.count(), 1, waitMs);
        QCOMPARE(firstEnd.first().at(0).value<Error>(), Error::SessionEnded);
        QCOMPARE(secondEnd.first().at(0).value<Error>(), Error::SessionEnded);
    }

    void silentClientRunsIntoTheTimeout()
    {
        GroupHostTransport::Config config = hostConfig();
        config.handshakeTimeoutMs = 300;
        GroupHostTransport host(config);
        QVERIFY(host.listen(QHostAddress::LocalHost, 0));
        RawGuest raw;
        QVERIFY(raw.open(host.port()));
        QVERIFY(raw.waitClosed());
        QCOMPARE(closeCodeValue(raw.socket), quint16(GroupWire::CloseCode::HandshakeTimeout));
        QCOMPARE(host.failedAttempts(), 1);
    }

    void guestTimeoutWhenTheHostIsSilent()
    {
        // A server that accepts the connection and never answers.
        QWebSocketServer silent(QStringLiteral("silent"), QWebSocketServer::NonSecureMode);
        QVERIFY(silent.listen(QHostAddress::LocalHost, 0));
        QList<QWebSocket *> sockets;
        connect(&silent, &QWebSocketServer::newConnection, this, [&] { sockets.append(silent.nextPendingConnection()); });
        GroupGuestTransport::Config config = guestConfig();
        config.handshakeTimeoutMs = 300;
        GroupGuestTransport guest(config);
        QSignalSpy disconnected(&guest, &GroupGuestTransport::disconnected);
        guest.connectToHost(localhost, silent.serverPort(), JoinKey::generate());
        QTRY_COMPARE_WITH_TIMEOUT(disconnected.count(), 1, waitMs);
        QCOMPARE(disconnected.first().at(0).value<Error>(), Error::HandshakeTimeout);
        qDeleteAll(sockets);
    }

    void aRefusedConnectionGivesHostUnreachable()
    {
        quint16 port = 0;
        {
            QWebSocketServer probe(QStringLiteral("probe"), QWebSocketServer::NonSecureMode);
            QVERIFY(probe.listen(QHostAddress::LocalHost, 0));
            port = probe.serverPort();
        }
        GroupGuestTransport guest(guestConfig());
        QSignalSpy disconnected(&guest, &GroupGuestTransport::disconnected);
        guest.connectToHost(localhost, port, JoinKey::generate());
        QTRY_COMPARE_WITH_TIMEOUT(disconnected.count(), 1, waitMs);
        QCOMPARE(disconnected.first().at(0).value<Error>(), Error::HostUnreachable);
    }

    void aRefusedConnectionIsLoggedAtTheStageConnect()
    {
        quint16 port = 0;
        {
            QWebSocketServer probe(QStringLiteral("probe"), QWebSocketServer::NonSecureMode);
            QVERIFY(probe.listen(QHostAddress::LocalHost, 0));
            port = probe.serverPort();
        }
        GroupLogCapture log;
        GroupGuestTransport guest(guestConfig());
        QSignalSpy disconnected(&guest, &GroupGuestTransport::disconnected);
        guest.connectToHost(localhost, port, JoinKey::generate());
        QTRY_COMPARE_WITH_TIMEOUT(disconnected.count(), 1, waitMs);
        QVERIFY2(log.text().contains(QStringLiteral("ended at the stage connect - HostUnreachable - socket error ConnectionRefusedError")), qPrintable(log.text()));
        QVERIFY2(log.text().contains(QStringLiteral("%1:%2").arg(localhost).arg(port)), qPrintable(log.text()));
    }

    void aWrongKeyIsLoggedOnBothSidesWithoutTheKeys()
    {
        GroupHostTransport host(hostConfig());
        QVERIFY(host.listen(QHostAddress::LocalHost, 0));
        const QString wrong = otherKey(host.joinKey());
        GroupLogCapture log;
        QCOMPARE(failedJoin(host, wrong), Error::WrongKey);
        QTRY_COMPARE_WITH_TIMEOUT(host.failedAttempts(), 1, waitMs);
        const QString text = log.text();
        QVERIFY2(text.contains(QStringLiteral("Guest: ")) && text.contains(QStringLiteral("ended at the stage key confirmation - WrongKey")), qPrintable(text));
        QVERIFY2(text.contains(QStringLiteral("Host: the guest 127.0.0.1:")) && text.contains(QStringLiteral("left at the stage key confirmation - close code 4000")),
                 qPrintable(text));
        QVERIFY2(!text.contains(host.joinKey()) && !text.contains(wrong), qPrintable(text));
    }

    void oversizedMessageClosesTheConnection()
    {
        GroupHostTransport host(hostConfig());
        QVERIFY(host.listen(QHostAddress::LocalHost, 0));
        RawGuest raw;
        QVERIFY(raw.open(host.port()));
        QVERIFY(raw.handshake(host.joinKey()));
        QTRY_COMPARE_WITH_TIMEOUT(host.memberCount(), 1, waitMs);
        QSignalSpy received(&host, &GroupHostTransport::messageReceived);
        QSignalSpy left(&host, &GroupHostTransport::memberLeft);

        raw.socket.sendBinaryMessage(QByteArray(GroupWire::maxFrameSize + 1024, 'x'));
        QVERIFY(raw.waitClosed());
        QCOMPARE(closeCodeValue(raw.socket), quint16(QWebSocketProtocol::CloseCodeTooMuchData));
        QTRY_COMPARE_WITH_TIMEOUT(left.count(), 1, waitMs);
        QCOMPARE(received.count(), 0);
    }

    void largestMessageIsAccepted()
    {
        GroupHostTransport host(hostConfig());
        QVERIFY(host.listen(QHostAddress::LocalHost, 0));
        auto guest = joinGuest(host, host.joinKey());
        QVERIFY(guest);
        QSignalSpy received(&host, &GroupHostTransport::messageReceived);
        QVERIFY(guest->send(1, QByteArray(GroupWire::maxPayloadSize, 'x')));
        QTRY_COMPARE_WITH_TIMEOUT(received.count(), 1, waitMs);
        QCOMPARE(received.first().at(2).toByteArray().size(), GroupWire::maxPayloadSize);
    }

    void changedFrameClosesTheConnection()
    {
        GroupHostTransport host(hostConfig());
        QVERIFY(host.listen(QHostAddress::LocalHost, 0));
        RawGuest raw;
        QVERIFY(raw.open(host.port()));
        QVERIFY(raw.handshake(host.joinKey()));
        QTRY_COMPARE_WITH_TIMEOUT(host.memberCount(), 1, waitMs);
        QSignalSpy received(&host, &GroupHostTransport::messageReceived);
        QSignalSpy left(&host, &GroupHostTransport::memberLeft);

        QByteArray frame = raw.seal(1, "payload");
        frame[2] = char(frame.at(2) ^ 0x01);
        raw.socket.sendBinaryMessage(frame);
        QVERIFY(raw.waitClosed());
        QCOMPARE(closeCodeValue(raw.socket), quint16(QWebSocketProtocol::CloseCodeProtocolError));
        QTRY_COMPARE_WITH_TIMEOUT(left.count(), 1, waitMs);
        QCOMPARE(received.count(), 0);
    }

    void repeatedFrameClosesTheConnection()
    {
        GroupHostTransport host(hostConfig());
        QVERIFY(host.listen(QHostAddress::LocalHost, 0));
        RawGuest raw;
        QVERIFY(raw.open(host.port()));
        QVERIFY(raw.handshake(host.joinKey()));
        QTRY_COMPARE_WITH_TIMEOUT(host.memberCount(), 1, waitMs);
        QSignalSpy received(&host, &GroupHostTransport::messageReceived);
        QSignalSpy left(&host, &GroupHostTransport::memberLeft);

        const QByteArray frame = raw.seal(1, "payload");
        raw.socket.sendBinaryMessage(frame);
        QTRY_COMPARE_WITH_TIMEOUT(received.count(), 1, waitMs);
        raw.socket.sendBinaryMessage(frame);
        QVERIFY(raw.waitClosed());
        QCOMPARE(closeCodeValue(raw.socket), quint16(QWebSocketProtocol::CloseCodeProtocolError));
        QTRY_COMPARE_WITH_TIMEOUT(left.count(), 1, waitMs);
        QCOMPARE(received.count(), 1);
    }

    void textFrameClosesTheConnection()
    {
        GroupHostTransport host(hostConfig());
        QVERIFY(host.listen(QHostAddress::LocalHost, 0));
        RawGuest raw;
        QVERIFY(raw.open(host.port()));
        raw.socket.sendTextMessage(QStringLiteral("join"));
        QVERIFY(raw.waitClosed());
        QCOMPARE(closeCodeValue(raw.socket), quint16(QWebSocketProtocol::CloseCodeWrongDatatype));
    }

    void hostRefusesAWrongProtocolVersion()
    {
        GroupHostTransport host(hostConfig());
        QVERIFY(host.listen(QHostAddress::LocalHost, 0));
        RawGuest raw;
        QVERIFY(raw.open(host.port()));
        raw.sendHandshake(GroupWire::HandshakeType::Join, GroupWire::encodeJoin({QByteArrayLiteral("araeplay/0"), randomId()}));
        QVERIFY(raw.waitClosed());
        QCOMPARE(closeCodeValue(raw.socket), quint16(GroupWire::CloseCode::VersionMismatch));
        QCOMPARE(host.failedAttempts(), 1);
        QCOMPARE(host.memberCount(), 0);
    }

    void hostRefusesAGuestWithTheProtocolVersionOfTheLastRelease()
    {
        GroupHostTransport host(hostConfig());
        QVERIFY(host.listen(QHostAddress::LocalHost, 0));
        RawGuest raw;
        QVERIFY(raw.open(host.port()));
        raw.sendHandshake(GroupWire::HandshakeType::Join,
                          GroupWire::encodeJoin({QByteArrayLiteral("araeplay/3 cpace-ristretto255-sha512 draft-irtf-cfrg-cpace-21"), randomId()}));
        QVERIFY(raw.waitClosed());
        QCOMPARE(closeCodeValue(raw.socket), quint16(GroupWire::CloseCode::VersionMismatch));
        QCOMPARE(host.memberCount(), 0);
        QVERIFY(Cpace::protocolVersion.startsWith("araeplay/4 "));
    }

    void guestRefusesAHostWithAWrongProtocolVersion()
    {
        // A host that answers with another version.
        QWebSocketServer fake(QStringLiteral("fake"), QWebSocketServer::NonSecureMode);
        QVERIFY(fake.listen(QHostAddress::LocalHost, 0));
        QList<QWebSocket *> sockets;
        connect(&fake, &QWebSocketServer::newConnection, this, [&] {
            QWebSocket *socket = fake.nextPendingConnection();
            sockets.append(socket);
            connect(socket, &QWebSocket::binaryMessageReceived, socket, [socket](const QByteArray &) {
                GroupWire::Hello hello{QByteArrayLiteral("araeplay/0"), randomId(), randomId(), randomId()};
                socket->sendBinaryMessage(
                    GroupWire::encodeHandshake(GroupWire::HandshakeType::Hello, GroupWire::encodeHello(hello)));
            });
        });
        GroupGuestTransport guest(guestConfig());
        QSignalSpy disconnected(&guest, &GroupGuestTransport::disconnected);
        guest.connectToHost(localhost, fake.serverPort(), JoinKey::generate());
        QTRY_COMPARE_WITH_TIMEOUT(disconnected.count(), 1, waitMs);
        QCOMPARE(disconnected.first().at(0).value<Error>(), Error::VersionMismatch);
        qDeleteAll(sockets);
    }

    void rotatingTheKeyEndsARunningHandshakeWithoutCount()
    {
        GroupHostTransport host(hostConfig());
        QVERIFY(host.listen(QHostAddress::LocalHost, 0));
        RawGuest raw;
        QVERIFY(raw.open(host.port()));
        raw.sendHandshake(GroupWire::HandshakeType::Join,
                          GroupWire::encodeJoin({QByteArray(Cpace::protocolVersion), randomId()}));
        QVERIFY(raw.nextFrame());
        host.rotateJoinKey();
        QVERIFY(raw.waitClosed());
        QCOMPARE(host.failedAttempts(), 0);
    }
};

QTEST_GUILESS_MAIN(TestGroupTransport)
#include "tst_grouptransport.moc"
