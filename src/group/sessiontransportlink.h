// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "group/groupsessionhost.h"
#include "group/groupsessionmember.h"

#include <QObject>

namespace Araeplay
{
class GroupGuestTransport;
class GroupHostTransport;

/// The session logic of the host on the transport. The object owns the logic. It passes the control messages in both
/// directions and tells the logic when a member leaves.
class SessionHostLink : public QObject, private GroupSessionHost::Sender
{
    Q_OBJECT

public:
    /// The transport must stay valid as long as this object exists.
    SessionHostLink(GroupHostTransport &transport, const GroupSessionHost::Config &config, QObject *parent = nullptr);

    GroupSessionHost &session()
    {
        return m_session;
    }

private:
    void send(quint32 member, quint8 type, const QByteArray &payload) override;

    GroupHostTransport &m_transport;
    GroupSessionHost m_session;
};

/// The session logic of a member on the transport. The object owns the logic.
/// The logic sends its wish for a name when the transport is connected.
class SessionMemberLink : public QObject, private GroupSessionMember::Sender
{
    Q_OBJECT

public:
    /// The transport must stay valid as long as this object exists.
    SessionMemberLink(GroupGuestTransport &transport, const QString &wantedName, QObject *parent = nullptr);

    GroupSessionMember &session()
    {
        return m_session;
    }

private:
    bool send(quint8 type, const QByteArray &payload) override;

    GroupGuestTransport &m_transport;
    GroupSessionMember m_session;
};
} // namespace Araeplay
