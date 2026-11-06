// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/sessiontransportlink.h"

#include "group/groupguesttransport.h"
#include "group/grouphosttransport.h"
#include "group/groupwire.h"

namespace Araeplay
{
namespace
{
// The control messages use the type bytes from `Snapshot` on. The clock sync uses the lower ones.
bool isControlType(quint8 type)
{
    return type >= quint8(GroupWire::MessageType::Snapshot);
}
} // namespace

SessionHostLink::SessionHostLink(GroupHostTransport &transport, const GroupSessionHost::Config &config, QObject *parent)
    : QObject(parent)
    , m_transport(transport)
    , m_session(*this, config)
{
    // The transport id is the only identity of a sender. No message names a sender.
    connect(&m_transport, &GroupHostTransport::messageReceived, this, [this](GroupHostTransport::MemberId member, quint8 type, const QByteArray &payload) {
        if (isControlType(type)) {
            m_session.handleMessage(member, type, payload);
        }
    });
    connect(&m_transport, &GroupHostTransport::memberLeft, this, [this](GroupHostTransport::MemberId member) {
        m_session.memberDisconnected(member);
    });
}

void SessionHostLink::send(quint32 member, quint8 type, const QByteArray &payload)
{
    m_transport.send(member, type, payload);
}

SessionMemberLink::SessionMemberLink(GroupGuestTransport &transport, const QString &wantedName, QObject *parent)
    : QObject(parent)
    , m_transport(transport)
    , m_session(*this, wantedName)
{
    connect(&m_transport, &GroupGuestTransport::connected, &m_session, &GroupSessionMember::start);
    connect(&m_transport, &GroupGuestTransport::messageReceived, this, [this](quint8 type, const QByteArray &payload) {
        if (isControlType(type)) {
            m_session.handleMessage(type, payload);
        }
    });
}

bool SessionMemberLink::send(quint8 type, const QByteArray &payload)
{
    return m_transport.send(type, payload);
}
} // namespace Araeplay
