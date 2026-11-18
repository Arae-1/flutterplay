// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/groupguesttransport.h"

#include "group/aeadchannel.h"
#include "group/cpace.h"
#include "group/cpacesession.h"
#include "group/grouplog.h"
#include "group/groupwire.h"

#include <QMetaEnum>
#include <QUrl>
#include <QtWebSockets/qwebsocketprotocol.h>

namespace Araeplay
{
namespace
{
using GroupWire::CloseCode;
using GroupWire::HandshakeType;

quint16 code(CloseCode value)
{
    return quint16(value);
}

GroupGuestTransport::Error errorForCloseCode(quint16 closeCode)
{
    using Error = GroupGuestTransport::Error;
    switch (CloseCode(closeCode)) {
    case CloseCode::HandshakeFailed:
        return Error::HandshakeFailed;
    case CloseCode::VersionMismatch:
        return Error::VersionMismatch;
    case CloseCode::Full:
        return Error::HostFull;
    case CloseCode::Kicked:
        return Error::Kicked;
    case CloseCode::SessionEnded:
        return Error::SessionEnded;
    case CloseCode::Busy:
        return Error::HostBusy;
    case CloseCode::HandshakeTimeout:
        return Error::HandshakeTimeout;
    case CloseCode::JoinClosed:
        return Error::JoinClosed;
    case CloseCode::Replaced:
        // The host has a newer connection of this guest. This connection is lost for the guest.
        return Error::ConnectionLost;
    }
    return Error::ConnectionLost;
}
} // namespace

GroupGuestTransport::GroupGuestTransport(const Config &config, QObject *parent)
    : QObject(parent)
    , m_config(config)
    , m_watchdog(m_socket, config.liveness)
{
    if (m_config.guestId.isEmpty()) {
        m_config.guestId = GroupWire::randomBytes(Cpace::idSize);
    }
    m_handshakeTimer.setSingleShot(true);
    m_handshakeTimer.setInterval(m_config.handshakeTimeoutMs);
    connect(&m_handshakeTimer, &QTimer::timeout, this,
            [this] { finish(Error::HandshakeTimeout, code(CloseCode::HandshakeTimeout), QStringLiteral("no answer in %1 ms").arg(m_config.handshakeTimeoutMs)); });
    connect(&m_watchdog, &PeerWatchdog::timedOut, this, [this] {
        finish(Error::ConnectionLost, QWebSocketProtocol::CloseCodeNormal,
               QStringLiteral("the host sent no frame for %1 ms").arg(m_config.liveness.deadTimeoutMs));
        // The host does not answer, so the close handshake would wait for it.
        m_socket.abort();
    });
    connect(&m_socket, &QWebSocket::connected, this, [this] {
        m_state = State::Handshaking;
        const GroupWire::Join join{QByteArray(Cpace::protocolVersion), m_config.guestId};
        m_socket.sendBinaryMessage(GroupWire::encodeHandshake(HandshakeType::Join, GroupWire::encodeJoin(join)));
    });
    connect(&m_socket, &QWebSocket::errorOccurred, this, [this] {
        // A failed connection does not always give the signal disconnected().
        if (m_state == State::Connecting) {
            finish(Error::HostUnreachable, QWebSocketProtocol::CloseCodeNormal, socketErrorText());
        }
    });
    connect(&m_socket, &QWebSocket::binaryMessageReceived, this, &GroupGuestTransport::onBinaryMessage);
    connect(&m_socket, &QWebSocket::textMessageReceived, this,
            [this] { finish(Error::HandshakeFailed, QWebSocketProtocol::CloseCodeWrongDatatype, QStringLiteral("the host sent a text message")); });
    connect(&m_socket, &QWebSocket::disconnected, this, &GroupGuestTransport::onSocketDisconnected);
}

GroupGuestTransport::~GroupGuestTransport()
{
    // The destructor of the socket closes it. No signal is useful at this point.
    disconnect(&m_socket, nullptr, this, nullptr);
}

void GroupGuestTransport::connectToHost(const QString &host, quint16 port, const QString &joinKey)
{
    if (m_state != State::Idle && m_state != State::Closed) {
        return;
    }
    m_state = State::Connecting;
    m_error = Error::None;
    m_step = Step::WaitHello;
    m_joinKey = joinKey;
    m_hostName = host;
    m_hostPort = port;
    m_received = false;
    m_session.reset();
    m_channel.reset();
    m_socket.setMaxAllowedIncomingFrameSize(GroupWire::maxHandshakeFrameSize);
    m_socket.setMaxAllowedIncomingMessageSize(GroupWire::maxHandshakeFrameSize);
    QUrl url;
    url.setScheme(QStringLiteral("ws"));
    url.setHost(host);
    url.setPort(port);
    m_handshakeTimer.start();
    m_socket.open(url);
}

void GroupGuestTransport::disconnectFromHost()
{
    finish(Error::None, QWebSocketProtocol::CloseCodeNormal);
}

bool GroupGuestTransport::send(quint8 type, QByteArrayView payload)
{
    if (m_state != State::Connected || payload.size() > GroupWire::maxPayloadSize) {
        return false;
    }
    QByteArray plaintext;
    plaintext.reserve(1 + payload.size());
    plaintext.append(char(type));
    plaintext.append(payload);
    const std::optional<QByteArray> frame = m_channel->seal(plaintext);
    if (!frame) {
        // The counter limit is reached. The connection must end (DESIGN.md section 6.6).
        finish(Error::ConnectionLost, QWebSocketProtocol::CloseCodeNormal, QStringLiteral("the message counter reached its limit"));
        return false;
    }
    m_socket.sendBinaryMessage(*frame);
    return true;
}

GroupGuestTransport::State GroupGuestTransport::state() const
{
    return m_state;
}

GroupGuestTransport::Error GroupGuestTransport::error() const
{
    return m_error;
}

void GroupGuestTransport::onBinaryMessage(const QByteArray &frame)
{
    if (m_state == State::Handshaking) {
        handleHandshakeFrame(frame);
    } else if (m_state == State::Connected) {
        handleConnectedFrame(frame);
    }
}

void GroupGuestTransport::onSocketDisconnected()
{
    // The host closed the connection, or the connection broke. The close code tells the reason.
    if (m_state == State::Connecting) {
        // The socket closed before the WebSocket connection was open: the connection could not be made.
        finish(Error::HostUnreachable, QWebSocketProtocol::CloseCodeNormal, socketErrorText());
        return;
    }
    const QString detail = QStringLiteral("close code %1, reason \"%2\"; %3").arg(int(m_socket.closeCode())).arg(m_socket.closeReason(), socketErrorText());
    finish(errorForCloseCode(quint16(m_socket.closeCode())), QWebSocketProtocol::CloseCodeNormal, detail);
}

void GroupGuestTransport::handleHandshakeFrame(const QByteArray &frame)
{
    const auto parsed = GroupWire::decodeHandshake(frame);
    const HandshakeType expected = m_step == Step::WaitHello  ? HandshakeType::Hello
        : m_step == Step::WaitPake                            ? HandshakeType::Pake
                                                              : HandshakeType::Confirm;
    if (!parsed || parsed->type != expected) {
        const QString detail = parsed ? QStringLiteral("message type %1 while the guest waits for type %2").arg(int(parsed->type)).arg(int(expected))
                                      : QStringLiteral("a frame of %1 bytes cannot be read as a handshake message").arg(frame.size());
        finish(Error::HandshakeFailed, code(CloseCode::HandshakeFailed), detail);
        return;
    }
    switch (m_step) {
    case Step::WaitHello:
        handleHello(parsed->body);
        break;
    case Step::WaitPake:
        handlePake(parsed->body);
        break;
    case Step::WaitConfirm:
        handleConfirm(parsed->body);
        break;
    }
}

void GroupGuestTransport::handleHello(const QByteArray &body)
{
    const auto hello = GroupWire::decodeHello(body);
    if (!hello) {
        finish(Error::HandshakeFailed, code(CloseCode::HandshakeFailed), QStringLiteral("the hello message cannot be read"));
        return;
    }
    if (hello->version != Cpace::protocolVersion) {
        finish(Error::VersionMismatch, code(CloseCode::VersionMismatch),
               QStringLiteral("the host uses \"%1\", this app uses \"%2\"")
                   .arg(QString::fromLatin1(hello->version).left(64), QString::fromLatin1(Cpace::protocolVersion)));
        return;
    }
    CpaceSession::Parameters parameters;
    parameters.role = GroupRole::Guest;
    parameters.joinKey = m_joinKey;
    parameters.guestId = m_config.guestId;
    parameters.hostId = hello->hostId;
    parameters.groupId = hello->groupId;
    parameters.sid = hello->sid;
    m_session = std::make_unique<CpaceSession>(parameters);
    const QByteArray message = m_session->createMessage();
    if (message.isEmpty()) {
        // The host sent IDs that are not valid, or the join key has no valid form.
        finish(Error::HandshakeFailed, code(CloseCode::HandshakeFailed), QStringLiteral("the IDs of the host or the join key are not valid"));
        return;
    }
    m_step = Step::WaitPake;
    m_socket.sendBinaryMessage(GroupWire::encodeHandshake(HandshakeType::Pake, message));
}

void GroupGuestTransport::handlePake(const QByteArray &body)
{
    if (!m_session->processPeerMessage(body)) {
        finish(Error::HandshakeFailed, code(CloseCode::HandshakeFailed), QStringLiteral("the key exchange message of the host is not valid"));
        return;
    }
    m_step = Step::WaitConfirm;
}

void GroupGuestTransport::handleConfirm(const QByteArray &body)
{
    // The tag of the host is wrong when the join key is not the key of the host.
    if (!m_session->verifyPeerConfirmation(body)) {
        finish(Error::WrongKey, code(CloseCode::HandshakeFailed), QStringLiteral("the confirmation of the host does not fit to the join key"));
        return;
    }
    m_socket.sendBinaryMessage(GroupWire::encodeHandshake(HandshakeType::Confirm, m_session->localConfirmation()));
    std::optional<SessionKeys> keys = m_session->takeSessionKeys();
    if (!keys) {
        finish(Error::HandshakeFailed, code(CloseCode::HandshakeFailed), QStringLiteral("the session keys cannot be made"));
        return;
    }
    m_session.reset();
    m_channel = std::make_unique<AeadChannel>(GroupRole::Guest, std::move(*keys));
    m_handshakeTimer.stop();
    m_socket.setMaxAllowedIncomingFrameSize(GroupWire::maxFrameSize);
    m_socket.setMaxAllowedIncomingMessageSize(GroupWire::maxFrameSize);
    m_state = State::Connected;
    m_watchdog.start();
    Q_EMIT connected();
}

void GroupGuestTransport::handleConnectedFrame(const QByteArray &frame)
{
    const std::optional<QByteArray> plaintext = m_channel->open(frame);
    if (!plaintext || plaintext->isEmpty()) {
        finish(Error::ConnectionLost, QWebSocketProtocol::CloseCodeProtocolError,
               QStringLiteral("a frame of %1 bytes cannot be opened (changed, lost, or repeated frame)").arg(frame.size()));
        return;
    }
    m_received = true;
    Q_EMIT messageReceived(quint8(plaintext->at(0)), plaintext->mid(1));
}

QString GroupGuestTransport::socketErrorText() const
{
    if (m_socket.error() == QAbstractSocket::UnknownSocketError) {
        return QStringLiteral("no socket error");
    }
    return QStringLiteral("socket error %1: %2")
        .arg(QString::fromLatin1(QMetaEnum::fromType<QAbstractSocket::SocketError>().valueToKey(m_socket.error())), m_socket.errorString());
}

QString GroupGuestTransport::stage() const
{
    switch (m_state) {
    case State::Connecting:
        return QStringLiteral("connect");
    case State::Handshaking:
        return m_step == Step::WaitHello ? QStringLiteral("hello") : m_step == Step::WaitPake ? QStringLiteral("key exchange") : QStringLiteral("key confirmation");
    case State::Connected:
        return m_received ? QStringLiteral("session") : QStringLiteral("first message");
    case State::Idle:
    case State::Closed:
        break;
    }
    return QStringLiteral("none");
}

void GroupGuestTransport::finish(Error reason, quint16 closeCode, const QString &detail)
{
    if (m_state == State::Idle || m_state == State::Closed) {
        return;
    }
    // The end by the owner and the end by the host with a plain "session ended" are no failures.
    if (reason != Error::None && reason != Error::SessionEnded) {
        qCWarning(groupLog).noquote() << "Guest: the connection to" << QStringLiteral("%1:%2").arg(m_hostName).arg(m_hostPort) << "ended at the stage"
                                      << stage() << "-" << QMetaEnum::fromType<Error>().valueToKey(int(reason)) << "-" << detail;
    }
    m_state = State::Closed;
    m_error = reason;
    m_handshakeTimer.stop();
    m_watchdog.stop();
    m_session.reset();
    m_channel.reset();
    if (m_socket.state() != QAbstractSocket::UnconnectedState) {
        m_socket.close(QWebSocketProtocol::CloseCode(closeCode));
    }
    Q_EMIT disconnected(reason);
}
} // namespace Araeplay
