// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/grouphosttransport.h"

#include "group/aeadchannel.h"
#include "group/cpace.h"
#include "group/cpacesession.h"
#include "group/grouplog.h"
#include "group/groupwire.h"
#include "group/joinkey.h"

#include <QTcpSocket>
#include <QWebSocket>
#include <QtWebSockets/qwebsocketprotocol.h>

namespace Araeplay
{
namespace
{
using GroupWire::CloseCode;
using GroupWire::HandshakeType;

QWebSocketProtocol::CloseCode protocolCode(CloseCode code)
{
    return QWebSocketProtocol::CloseCode(quint16(code));
}

void closeSocket(QWebSocket *socket, CloseCode code, const QString &reason)
{
    socket->close(protocolCode(code), reason);
}

/// The address of the peer for the log. The address of a peer is not a secret of the group.
QString peerText(const QWebSocket *socket)
{
    return QStringLiteral("%1:%2").arg(socket->peerAddress().toString()).arg(socket->peerPort());
}

QString closeText(const QWebSocket *socket)
{
    return QStringLiteral("close code %1, reason \"%2\"; socket error: %3")
        .arg(int(socket->closeCode()))
        .arg(socket->closeReason(), socket->errorString());
}
} // namespace

void GroupHostTransport::LowDelayServer::incomingConnection(qintptr descriptor)
{
    // The sync messages are small. Without TCP_NODELAY the kernel holds a message until the peer has acknowledged the one before,
    // and the delay of an answer to a clock ping is then wrong in one direction only.
    auto *socket = new QTcpSocket(this);
    if (!socket->setSocketDescriptor(descriptor)) {
        delete socket;
        return;
    }
    socket->setSocketOption(QAbstractSocket::LowDelayOption, 1);
    socket->setSocketOption(QAbstractSocket::KeepAliveOption, 1);
    addPendingConnection(socket);
}

GroupHostTransport::Handshake::~Handshake() = default;
GroupHostTransport::Member::~Member()
{
    // The watchdog can be the sender of the signal that removes the member, so it ends later.
    if (watchdog) {
        watchdog->stop();
        watchdog.release()->deleteLater();
    }
}

GroupHostTransport::GroupHostTransport(const Config &config, QObject *parent)
    : QObject(parent)
    , m_config(config)
    , m_server(QStringLiteral("araeplay"), QWebSocketServer::NonSecureMode, this)
    , m_joinKey(JoinKey::generate())
{
    if (m_config.hostId.isEmpty()) {
        m_config.hostId = GroupWire::randomBytes(Cpace::idSize);
    }
    if (m_config.groupId.isEmpty()) {
        m_config.groupId = GroupWire::randomBytes(Cpace::idSize);
    }
    m_handshakeTimer.setSingleShot(true);
    m_handshakeTimer.setInterval(m_config.handshakeTimeoutMs);
    connect(&m_handshakeTimer, &QTimer::timeout, this, [this] {
        if (m_handshake) {
            failHandshake(quint16(CloseCode::HandshakeTimeout), QStringLiteral("handshake timeout"));
        }
    });
    connect(&m_tcpServer, &QTcpServer::newConnection, this, [this] {
        while (QTcpSocket *socket = m_tcpServer.nextPendingConnection()) {
            m_server.handleConnection(socket);
        }
    });
    connect(&m_server, &QWebSocketServer::newConnection, this, &GroupHostTransport::onNewConnection);
}

GroupHostTransport::~GroupHostTransport()
{
    close();
}

bool GroupHostTransport::listen(const QHostAddress &address, quint16 port)
{
    return m_tcpServer.listen(address, port);
}

bool GroupHostTransport::isListening() const
{
    return m_tcpServer.isListening();
}

quint16 GroupHostTransport::port() const
{
    return m_tcpServer.serverPort();
}

QString GroupHostTransport::errorString() const
{
    return m_tcpServer.errorString();
}

void GroupHostTransport::close()
{
    m_tcpServer.close();
    m_server.close();
    abortHandshake(quint16(CloseCode::SessionEnded), QStringLiteral("session ended"));
    // removeMember() changes the map, so take the IDs first.
    for (const MemberId id : members()) {
        closeSocket(m_members.at(id).socket, CloseCode::SessionEnded, QStringLiteral("session ended"));
        removeMember(id);
    }
}

QString GroupHostTransport::joinKey() const
{
    return m_joinKey;
}

int GroupHostTransport::failedAttempts() const
{
    return m_failedAttempts;
}

void GroupHostTransport::setJoinWindowOpen(bool open)
{
    m_joinWindowOpen = open;
}

bool GroupHostTransport::isJoinWindowOpen() const
{
    return m_joinWindowOpen;
}

void GroupHostTransport::rotateJoinKey()
{
    // The running handshake uses the old key. It ends here and does not count.
    abortHandshake(quint16(CloseCode::HandshakeFailed), QStringLiteral("join key changed"));
    m_joinKey = JoinKey::generate();
    if (m_failedAttempts != 0) {
        m_failedAttempts = 0;
        Q_EMIT failedAttemptsChanged(0);
    }
    Q_EMIT joinKeyRotated(m_joinKey);
}

int GroupHostTransport::memberCount() const
{
    return int(m_members.size());
}

QList<GroupHostTransport::MemberId> GroupHostTransport::members() const
{
    QList<MemberId> ids;
    for (const auto &[id, member] : m_members) {
        ids.append(id);
    }
    return ids;
}

bool GroupHostTransport::send(MemberId id, quint8 type, QByteArrayView payload)
{
    const auto it = m_members.find(id);
    if (it == m_members.end() || payload.size() > GroupWire::maxPayloadSize) {
        return false;
    }
    QByteArray plaintext;
    plaintext.reserve(1 + payload.size());
    plaintext.append(char(type));
    plaintext.append(payload);
    const std::optional<QByteArray> frame = it->second.channel->seal(plaintext);
    if (!frame) {
        // The counter limit is reached. The connection must end (DESIGN.md section 6.6).
        qCWarning(groupLog).noquote() << "Host: the message counter of the member" << id << "reached its limit - the connection ends";
        closeSocket(it->second.socket, CloseCode::SessionEnded, QStringLiteral("counter limit"));
        removeMember(id);
        return false;
    }
    it->second.socket->sendBinaryMessage(*frame);
    return true;
}

void GroupHostTransport::sendToAll(quint8 type, QByteArrayView payload)
{
    for (const MemberId id : members()) {
        send(id, type, payload);
    }
}

void GroupHostTransport::kick(MemberId id)
{
    const auto it = m_members.find(id);
    if (it == m_members.end()) {
        return;
    }
    closeSocket(it->second.socket, CloseCode::Kicked, QStringLiteral("kicked"));
    removeMember(id);
    rotateJoinKey();
}

void GroupHostTransport::onNewConnection()
{
    while (QWebSocket *socket = m_server.nextPendingConnection()) {
        // The host owns the socket. The socket is deleted when the connection is closed.
        socket->setParent(this);
        socket->setMaxAllowedIncomingFrameSize(GroupWire::maxHandshakeFrameSize);
        socket->setMaxAllowedIncomingMessageSize(GroupWire::maxHandshakeFrameSize);
        connect(socket, &QWebSocket::binaryMessageReceived, this,
                [this, socket](const QByteArray &frame) { onBinaryMessage(socket, frame); });
        connect(socket, &QWebSocket::textMessageReceived, this, [socket] {
            socket->close(QWebSocketProtocol::CloseCodeWrongDatatype, QStringLiteral("binary only"));
        });
        connect(socket, &QWebSocket::disconnected, this, [this, socket] { onSocketDisconnected(socket); });

        if (!m_joinWindowOpen) {
            qCWarning(groupLog).noquote() << "Host: refused a connection from" << peerText(socket) << "- the join window is closed";
            closeSocket(socket, CloseCode::JoinClosed, QStringLiteral("join window closed"));
        } else if (memberCount() >= m_config.maxMembers) {
            qCWarning(groupLog).noquote() << "Host: refused a connection from" << peerText(socket) << "- the group is full";
            closeSocket(socket, CloseCode::Full, QStringLiteral("group full"));
        } else if (m_handshake) {
            qCWarning(groupLog).noquote() << "Host: refused a connection from" << peerText(socket) << "- the handshake of another guest runs";
            closeSocket(socket, CloseCode::Busy, QStringLiteral("host busy"));
        } else {
            m_handshake = std::make_unique<Handshake>();
            m_handshake->socket = socket;
            m_handshakeTimer.start();
        }
    }
}

void GroupHostTransport::onBinaryMessage(QWebSocket *socket, const QByteArray &frame)
{
    if (m_handshake && m_handshake->socket == socket) {
        handleHandshakeFrame(frame);
    } else if (const MemberId id = memberOf(socket); id != 0) {
        handleMemberFrame(id, frame);
    }
}

void GroupHostTransport::onSocketDisconnected(QWebSocket *socket)
{
    if (m_handshake && m_handshake->socket == socket) {
        // The guest left before the end of the handshake.
        qCWarning(groupLog).noquote() << "Host: the guest" << peerText(socket) << "left at the stage" << stageName(m_handshake->step) << "-"
                                      << closeText(socket);
        m_handshake.reset();
        m_handshakeTimer.stop();
        registerFailedAttempt();
    } else if (const MemberId id = memberOf(socket); id != 0) {
        if (socket->closeCode() != QWebSocketProtocol::CloseCodeNormal) {
            qCWarning(groupLog).noquote() << "Host: the connection of the member" << id << "from" << peerText(socket) << "ended -" << closeText(socket);
        }
        removeMember(id);
    }
    socket->deleteLater();
}

void GroupHostTransport::handleHandshakeFrame(const QByteArray &frame)
{
    const auto parsed = GroupWire::decodeHandshake(frame);
    const auto expected = [this] {
        switch (m_handshake->step) {
        case Step::WaitJoin:
            return HandshakeType::Join;
        case Step::WaitPake:
            return HandshakeType::Pake;
        case Step::WaitConfirm:
            return HandshakeType::Confirm;
        }
        Q_UNREACHABLE();
    }();
    if (!parsed || parsed->type != expected) {
        failHandshake(quint16(CloseCode::HandshakeFailed), QStringLiteral("unexpected message"));
        return;
    }
    switch (m_handshake->step) {
    case Step::WaitJoin:
        handleJoin(parsed->body);
        break;
    case Step::WaitPake:
        handlePake(parsed->body);
        break;
    case Step::WaitConfirm:
        handleConfirm(parsed->body);
        break;
    }
}

void GroupHostTransport::handleJoin(const QByteArray &body)
{
    const auto join = GroupWire::decodeJoin(body);
    if (!join) {
        failHandshake(quint16(CloseCode::HandshakeFailed), QStringLiteral("bad join"));
        return;
    }
    if (join->version != Cpace::protocolVersion) {
        failHandshake(quint16(CloseCode::VersionMismatch), QStringLiteral("version mismatch"));
        return;
    }
    Handshake &handshake = *m_handshake;
    handshake.guestId = join->guestId;
    CpaceSession::Parameters parameters;
    parameters.role = GroupRole::Host;
    parameters.joinKey = m_joinKey;
    parameters.guestId = join->guestId;
    parameters.hostId = m_config.hostId;
    parameters.groupId = m_config.groupId;
    parameters.sid = GroupWire::randomBytes(Cpace::sidSize);
    handshake.session = std::make_unique<CpaceSession>(parameters);
    if (handshake.session->hasFailed()) {
        failHandshake(quint16(CloseCode::HandshakeFailed), QStringLiteral("bad join"));
        return;
    }
    GroupWire::Hello hello;
    hello.version = QByteArray(Cpace::protocolVersion);
    hello.hostId = m_config.hostId;
    hello.groupId = m_config.groupId;
    hello.sid = parameters.sid;
    handshake.step = Step::WaitPake;
    handshake.socket->sendBinaryMessage(GroupWire::encodeHandshake(HandshakeType::Hello, GroupWire::encodeHello(hello)));
}

void GroupHostTransport::handlePake(const QByteArray &body)
{
    Handshake &handshake = *m_handshake;
    const QByteArray message = handshake.session->createMessage();
    if (message.isEmpty() || !handshake.session->processPeerMessage(body)) {
        failHandshake(quint16(CloseCode::HandshakeFailed), QStringLiteral("bad key exchange"));
        return;
    }
    handshake.step = Step::WaitConfirm;
    handshake.socket->sendBinaryMessage(GroupWire::encodeHandshake(HandshakeType::Pake, message));
    handshake.socket->sendBinaryMessage(
        GroupWire::encodeHandshake(HandshakeType::Confirm, handshake.session->localConfirmation()));
}

void GroupHostTransport::handleConfirm(const QByteArray &body)
{
    Handshake &handshake = *m_handshake;
    if (!handshake.session->verifyPeerConfirmation(body)) {
        failHandshake(quint16(CloseCode::HandshakeFailed), QStringLiteral("wrong key"));
        return;
    }
    std::optional<SessionKeys> keys = handshake.session->takeSessionKeys();
    if (!keys) {
        failHandshake(quint16(CloseCode::HandshakeFailed), QStringLiteral("no keys"));
        return;
    }
    QWebSocket *socket = handshake.socket;
    const QByteArray guestId = handshake.guestId;
    m_handshake.reset();
    m_handshakeTimer.stop();

    socket->setMaxAllowedIncomingFrameSize(GroupWire::maxFrameSize);
    socket->setMaxAllowedIncomingMessageSize(GroupWire::maxFrameSize);
    if (const MemberId old = memberWithGuestId(guestId); old != 0) {
        qCWarning(groupLog).noquote() << "Host: the member" << old << "joined again from" << peerText(socket) << "- the old connection is closed";
        closeSocket(m_members.at(old).socket, CloseCode::Replaced, QStringLiteral("replaced"));
        removeMember(old);
    }
    const MemberId id = m_nextMemberId++;
    Member &member = m_members[id];
    member.socket = socket;
    member.guestId = guestId;
    member.channel = std::make_unique<AeadChannel>(GroupRole::Host, std::move(*keys));
    member.watchdog = std::make_unique<PeerWatchdog>(*socket, m_config.liveness);
    connect(member.watchdog.get(), &PeerWatchdog::timedOut, this, [this, id] { dropSilentMember(id); });
    member.watchdog->start();
    Q_EMIT memberJoined(id);
}

void GroupHostTransport::handleMemberFrame(MemberId id, const QByteArray &frame)
{
    Member &member = m_members.at(id);
    const std::optional<QByteArray> plaintext = member.channel->open(frame);
    if (!plaintext || plaintext->isEmpty()) {
        // A frame that does not decrypt is a changed, lost, or repeated frame. The connection ends.
        qCWarning(groupLog).noquote() << "Host: a frame of" << frame.size() << "bytes from the member" << id << "cannot be opened - the connection ends";
        member.socket->close(QWebSocketProtocol::CloseCodeProtocolError, QStringLiteral("bad frame"));
        removeMember(id);
        return;
    }
    Q_EMIT messageReceived(id, quint8(plaintext->at(0)), plaintext->mid(1));
}

QString GroupHostTransport::stageName(Step step)
{
    switch (step) {
    case Step::WaitJoin:
        return QStringLiteral("join");
    case Step::WaitPake:
        return QStringLiteral("key exchange");
    case Step::WaitConfirm:
        return QStringLiteral("key confirmation");
    }
    return {};
}

void GroupHostTransport::failHandshake(quint16 closeCode, const QString &reason)
{
    if (m_handshake) {
        qCWarning(groupLog).noquote() << "Host: the handshake with" << peerText(m_handshake->socket) << "failed at the stage"
                                      << stageName(m_handshake->step) << "-" << reason << "- close code" << closeCode;
    }
    abortHandshake(closeCode, reason);
    registerFailedAttempt();
}

void GroupHostTransport::abortHandshake(quint16 closeCode, const QString &reason)
{
    if (!m_handshake) {
        return;
    }
    QWebSocket *socket = m_handshake->socket;
    m_handshake.reset();
    m_handshakeTimer.stop();
    closeSocket(socket, CloseCode(closeCode), reason);
}

void GroupHostTransport::registerFailedAttempt()
{
    ++m_failedAttempts;
    Q_EMIT failedAttemptsChanged(m_failedAttempts);
    if (m_failedAttempts >= m_config.maxFailedAttempts) {
        rotateJoinKey();
    }
}

void GroupHostTransport::removeMember(MemberId id)
{
    // The socket stays alive until it is disconnected. Messages that arrive until then have no member and are dropped.
    if (m_members.erase(id) != 0) {
        Q_EMIT memberLeft(id);
    }
}

void GroupHostTransport::dropSilentMember(MemberId id)
{
    const auto it = m_members.find(id);
    if (it == m_members.end()) {
        return;
    }
    QWebSocket *socket = it->second.socket;
    qCWarning(groupLog).noquote() << "Host: the member" << id << "from" << peerText(socket) << "sent no frame for" << m_config.liveness.deadTimeoutMs
                                  << "ms - the connection ends";
    removeMember(id);
    socket->abort();
}

GroupHostTransport::MemberId GroupHostTransport::memberWithGuestId(const QByteArray &guestId) const
{
    for (const auto &[id, member] : m_members) {
        if (member.guestId == guestId) {
            return id;
        }
    }
    return 0;
}

GroupHostTransport::MemberId GroupHostTransport::memberOf(const QWebSocket *socket) const
{
    for (const auto &[id, member] : m_members) {
        if (member.socket == socket) {
            return id;
        }
    }
    return 0;
}
} // namespace Araeplay
