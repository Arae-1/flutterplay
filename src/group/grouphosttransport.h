// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QByteArray>
#include "group/peerwatchdog.h"

#include <QByteArrayView>
#include <QHostAddress>
#include <QObject>
#include <QString>
#include <QTcpServer>
#include <QTimer>
#include <QWebSocketServer>

#include <map>
#include <memory>

class QWebSocket;

namespace Araeplay
{
class AeadChannel;
class CpaceSession;

/// The host side of the group transport (DESIGN.md sections 6.4 to 6.7).
///
/// The host listens for WebSocket connections. A guest that knows the join key becomes a member after the
/// CPace handshake. After that the host and the member exchange encrypted messages. A message has a type byte and a payload.
/// The WebSocket layer is not encrypted (mode NonSecureMode) because the AEAD channel of the class encrypts all messages.
///
/// The host runs one handshake at a time. A handshake that does not end with success counts as a failed attempt.
/// After `maxFailedAttempts` failed attempts the host makes a new join key and emits joinKeyRotated().
/// A member that is silent for `liveness.deadTimeoutMs` leaves the group (memberLeft()). A guest that joins again with the ID of a member
/// replaces that member: the host closes the old connection with the code Replaced, and the member list has no second entry.
/// All calls must come from the thread of the object.
class GroupHostTransport : public QObject
{
    Q_OBJECT

public:
    using MemberId = quint32;

    struct Config {
        /// Random 16-byte IDs. An empty value gives a new random ID.
        QByteArray hostId;
        QByteArray groupId;
        int handshakeTimeoutMs = 5000;
        int maxMembers = 8;
        int maxFailedAttempts = 5;
        /// The check for members that have vanished. It runs for each member.
        PeerWatchdog::Config liveness;
    };

    explicit GroupHostTransport(const Config &config, QObject *parent = nullptr);
    ~GroupHostTransport() override;

    /// Start to listen. The port 0 selects a free port. Return false when the server cannot listen.
    bool listen(const QHostAddress &address = QHostAddress::Any, quint16 port = 0);
    bool isListening() const;
    quint16 port() const;
    QString errorString() const;

    /// End the session: close all members with the reason "session ended" and stop to listen.
    void close();

    /// The join key that is valid now.
    QString joinKey() const;
    /// The number of failed attempts since the last new join key.
    int failedAttempts() const;
    /// A guest that connects while the join window is closed is refused. The window is open at the start.
    void setJoinWindowOpen(bool open);
    bool isJoinWindowOpen() const;
    /// Make a new join key and set the number of failed attempts to 0. Members stay in the group.
    /// A handshake that runs at this moment ends without a count.
    void rotateJoinKey();

    int memberCount() const;
    QList<MemberId> members() const;

    /// Send one message to a member. Return false when the member does not exist or the payload is too large.
    bool send(MemberId member, quint8 type, QByteArrayView payload);
    /// Send one message to all members.
    void sendToAll(quint8 type, QByteArrayView payload);

    /// Remove a member with the reason "kicked" and make a new join key.
    void kick(MemberId member);

Q_SIGNALS:
    /// The handshake with a guest ended with success.
    void memberJoined(Araeplay::GroupHostTransport::MemberId member);
    void messageReceived(Araeplay::GroupHostTransport::MemberId member, quint8 type, const QByteArray &payload);
    /// A member is not in the group any more. The reason can be a close by the member, a kick, or an error.
    void memberLeft(Araeplay::GroupHostTransport::MemberId member);
    void joinKeyRotated(const QString &newKey);
    void failedAttemptsChanged(int count);

private:
    enum class Step {
        WaitJoin,
        WaitPake,
        WaitConfirm,
    };

    struct Handshake {
        QWebSocket *socket = nullptr;
        Step step = Step::WaitJoin;
        QByteArray guestId;
        std::unique_ptr<CpaceSession> session;
        ~Handshake();
    };

    struct Member {
        QWebSocket *socket = nullptr;
        std::unique_ptr<AeadChannel> channel;
        /// The ID of the install of the member. A new member with the same ID replaces this member.
        QByteArray guestId;
        std::unique_ptr<PeerWatchdog> watchdog;
        ~Member();
    };

    static QString stageName(Step step);
    void onNewConnection();
    void onBinaryMessage(QWebSocket *socket, const QByteArray &frame);
    void onSocketDisconnected(QWebSocket *socket);
    void handleHandshakeFrame(const QByteArray &frame);
    void handleJoin(const QByteArray &body);
    void handlePake(const QByteArray &body);
    void handleConfirm(const QByteArray &body);
    void handleMemberFrame(MemberId id, const QByteArray &frame);
    void failHandshake(quint16 closeCode, const QString &reason);
    void abortHandshake(quint16 closeCode, const QString &reason);
    void registerFailedAttempt();
    void removeMember(MemberId id);
    /// The member is silent: end the connection without a close handshake, because the peer does not answer.
    void dropSilentMember(MemberId id);
    MemberId memberOf(const QWebSocket *socket) const;
    MemberId memberWithGuestId(const QByteArray &guestId) const;

    /// Accepts the TCP connections with TCP_NODELAY set. QWebSocketServer sets this option only for the sockets that it opens as a client.
    class LowDelayServer : public QTcpServer
    {
    protected:
        void incomingConnection(qintptr descriptor) override;
    };

    Config m_config;
    LowDelayServer m_tcpServer;
    QWebSocketServer m_server; ///< Does the WebSocket handshake of the connections that @c m_tcpServer accepts.
    QTimer m_handshakeTimer;
    QString m_joinKey;
    int m_failedAttempts = 0;
    bool m_joinWindowOpen = true;
    MemberId m_nextMemberId = 1;
    std::unique_ptr<Handshake> m_handshake;
    std::map<MemberId, Member> m_members;
};
} // namespace Araeplay
