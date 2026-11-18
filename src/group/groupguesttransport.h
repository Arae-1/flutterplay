// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "group/peerwatchdog.h"

#include <QByteArray>
#include <QByteArrayView>
#include <QObject>
#include <QString>
#include <QTimer>
#include <QWebSocket>

#include <memory>

namespace Araeplay
{
class AeadChannel;
class CpaceSession;

/// The guest side of the group transport (DESIGN.md sections 6.4 and 6.5).
///
/// The guest connects to a host with the join key and runs the CPace handshake as the initiator.
/// After that it exchanges encrypted messages with the host. A message has a type byte and a payload.
/// A host that is silent for `liveness.deadTimeoutMs` counts as lost (Error::ConnectionLost).
/// A connection that cannot be made gives Error::HostUnreachable. Each end with a failure writes a line with the stage and the reason
/// to the log category araeplay.group (a warning).
/// The class does not connect again after a loss. The owner decides what to do after disconnected().
class GroupGuestTransport : public QObject
{
    Q_OBJECT

public:
    enum class State {
        Idle,
        Connecting,
        Handshaking,
        Connected,
        Closed,
    };
    Q_ENUM(State)

    /// The reason why the connection ended.
    enum class Error {
        None, ///< the owner closed the connection
        WrongKey,
        HostFull,
        Kicked,
        SessionEnded,
        ConnectionLost,
        HandshakeTimeout,
        VersionMismatch,
        /// The host runs the handshake of another guest.
        HostBusy,
        /// The host does not accept new members.
        JoinClosed,
        /// The host or the guest sent a message that does not fit to the handshake.
        HandshakeFailed,
        /// The guest cannot make a connection to the address: nobody listens there, the address is wrong, or a firewall blocks it.
        HostUnreachable,
    };
    Q_ENUM(Error)

    struct Config {
        /// Random 16-byte ID of this install. An empty value gives a new random ID.
        QByteArray guestId;
        /// The time for the connection and the handshake together.
        int handshakeTimeoutMs = 5000;
        /// The check for a host that has vanished. It runs after the handshake.
        PeerWatchdog::Config liveness;
    };

    explicit GroupGuestTransport(const Config &config, QObject *parent = nullptr);
    ~GroupGuestTransport() override;

    /// Connect to a host. The signal connected() or disconnected() follows.
    void connectToHost(const QString &host, quint16 port, const QString &joinKey);
    /// Close the connection. The signal disconnected() with Error::None follows.
    void disconnectFromHost();

    /// Send one message to the host. Return false when the guest is not connected or the payload is too large.
    bool send(quint8 type, QByteArrayView payload);

    State state() const;
    /// The reason of the last end of the connection.
    Error error() const;

Q_SIGNALS:
    /// The handshake ended with success. The guest can send messages.
    void connected();
    void messageReceived(quint8 type, const QByteArray &payload);
    /// The connection ended. This signal comes once for each call of connectToHost().
    void disconnected(Araeplay::GroupGuestTransport::Error error);

private:
    enum class Step {
        WaitHello,
        WaitPake,
        WaitConfirm,
    };

    void onBinaryMessage(const QByteArray &frame);
    void onSocketDisconnected();
    void handleHandshakeFrame(const QByteArray &frame);
    void handleHello(const QByteArray &body);
    void handlePake(const QByteArray &body);
    void handleConfirm(const QByteArray &body);
    void handleConnectedFrame(const QByteArray &frame);
    /// End the connection. The detail goes to the log (category araeplay.group) with the stage of the handshake.
    void finish(Error reason, quint16 closeCode, const QString &detail = {});
    QString stage() const;
    QString socketErrorText() const;

    Config m_config;
    QWebSocket m_socket;
    QTimer m_handshakeTimer;
    PeerWatchdog m_watchdog;
    State m_state = State::Idle;
    Error m_error = Error::None;
    Step m_step = Step::WaitHello;
    QString m_joinKey;
    QString m_hostName; ///< the address that the user gave, for the log only
    quint16 m_hostPort = 0;
    bool m_received = false; ///< a message arrived after the handshake
    std::unique_ptr<CpaceSession> m_session;
    std::unique_ptr<AeadChannel> m_channel;
};
} // namespace Araeplay
