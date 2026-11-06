// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "group/grouphosttransport.h"
#include "group/syncmessages.h"

#include <QObject>

#include <functional>

namespace Araeplay
{
class GroupGuestTransport;
class SyncGuest;
class SyncHost;

/// The link between the clock sync of the host and the members over the encrypted transport.
/// It does the work that SimulatedLink does in the tests: it answers the pings of the members
/// and sends the states of the host. A member that joins gets the present state at once.
class SyncHostLink : public QObject
{
    Q_OBJECT

public:
    /// The objects must stay valid as long as this object exists.
    SyncHostLink(SyncHost &host, GroupHostTransport &transport, QObject *parent = nullptr);

private:
    void onMessage(GroupHostTransport::MemberId member, quint8 type, const QByteArray &payload);

    SyncHost &m_host;
    GroupHostTransport &m_transport;
};

/// The link of one member. It sends the pings to the host and passes the answers and the states to the member.
class SyncGuestLink : public QObject
{
    Q_OBJECT

public:
    /// With a state handler, the states go to the handler and not to the member. The handler can hold a state back.
    /// The objects must stay valid as long as this object exists.
    SyncGuestLink(SyncGuest &guest, GroupGuestTransport &transport, QObject *parent = nullptr);
    SyncGuestLink(SyncGuest &guest, GroupGuestTransport &transport, std::function<void(const StateMessage &)> stateHandler,
                  QObject *parent = nullptr);

private:
    void onMessage(quint8 type, const QByteArray &payload);

    SyncGuest &m_guest;
    GroupGuestTransport &m_transport;
    std::function<void(const StateMessage &)> m_stateHandler;
};

namespace SyncWire
{
QByteArray encode(const PingMessage &ping);
QByteArray encode(const PongMessage &pong);
QByteArray encode(const StateMessage &state);
std::optional<PingMessage> decodePing(QByteArrayView payload);
std::optional<PongMessage> decodePong(QByteArrayView payload);
std::optional<StateMessage> decodeState(QByteArrayView payload);
} // namespace SyncWire
} // namespace Araeplay
