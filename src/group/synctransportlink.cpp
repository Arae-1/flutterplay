// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/synctransportlink.h"

#include "group/groupguesttransport.h"
#include "group/groupwire.h"
#include "group/syncguest.h"
#include "group/synchost.h"
#include "group/grouplog.h"
#include "group/synclog.h"

#include <QDataStream>
#include <QIODevice>

namespace Araeplay
{
namespace SyncWire
{
namespace
{
constexpr int streamVersion = QDataStream::Qt_6_0;

template<typename... Fields>
QByteArray write(const Fields &...fields)
{
    QByteArray out;
    QDataStream stream(&out, QIODevice::WriteOnly);
    stream.setVersion(streamVersion);
    (stream << ... << fields);
    return out;
}

// The reader accepts a payload only when it holds all fields and nothing more.
template<typename... Fields>
bool read(QByteArrayView payload, Fields &...fields)
{
    QDataStream in(payload.toByteArray());
    in.setVersion(streamVersion);
    (in >> ... >> fields);
    return in.status() == QDataStream::Ok && in.atEnd();
}
} // namespace

QByteArray encode(const PingMessage &ping)
{
    return write(ping.t1);
}

QByteArray encode(const PongMessage &pong)
{
    return write(pong.t1, pong.t2, pong.t3);
}

QByteArray encode(const StateMessage &state)
{
    return write(state.seq, state.trackId, state.positionNs, state.hostTimeNs, state.playing, state.speed);
}

std::optional<PingMessage> decodePing(QByteArrayView payload)
{
    PingMessage ping;
    if (!read(payload, ping.t1)) {
        return std::nullopt;
    }
    return ping;
}

std::optional<PongMessage> decodePong(QByteArrayView payload)
{
    PongMessage pong;
    if (!read(payload, pong.t1, pong.t2, pong.t3)) {
        return std::nullopt;
    }
    return pong;
}

std::optional<StateMessage> decodeState(QByteArrayView payload)
{
    StateMessage state;
    if (!read(payload, state.seq, state.trackId, state.positionNs, state.hostTimeNs, state.playing, state.speed)) {
        return std::nullopt;
    }
    return state;
}
} // namespace SyncWire

using GroupWire::MessageType;

SyncHostLink::SyncHostLink(SyncHost &host, GroupHostTransport &transport, QObject *parent)
    : QObject(parent)
    , m_host(host)
    , m_transport(transport)
{
    connect(&m_transport, &GroupHostTransport::messageReceived, this, &SyncHostLink::onMessage);
    connect(&m_transport, &GroupHostTransport::memberJoined, this, [this](GroupHostTransport::MemberId member) {
        m_transport.send(member, quint8(MessageType::State), SyncWire::encode(m_host.currentState()));
    });
    connect(&m_host, &SyncHost::stateChanged, this, [this](const StateMessage &state) {
        qCDebug(syncLog).noquote() << "state-send seq" << state.seq << "host-time" << state.hostTimeNs << "position" << state.positionNs;
        m_transport.sendToAll(quint8(MessageType::State), SyncWire::encode(state));
    });
}

void SyncHostLink::onMessage(GroupHostTransport::MemberId member, quint8 type, const QByteArray &payload)
{
    if (type != quint8(MessageType::Ping)) {
        return;
    }
    if (const auto ping = SyncWire::decodePing(payload)) {
        m_transport.send(member, quint8(MessageType::Pong), SyncWire::encode(m_host.handlePing(*ping)));
    } else {
        qCWarning(groupLog) << "A sync message of the kind ping cannot be read:" << payload.size() << "bytes";
    }
}

SyncGuestLink::SyncGuestLink(SyncGuest &guest, GroupGuestTransport &transport, QObject *parent)
    : SyncGuestLink(guest, transport, nullptr, parent)
{
}

SyncGuestLink::SyncGuestLink(SyncGuest &guest, GroupGuestTransport &transport, std::function<void(const StateMessage &)> stateHandler,
                             QObject *parent)
    : QObject(parent)
    , m_guest(guest)
    , m_transport(transport)
    , m_stateHandler(std::move(stateHandler))
{
    connect(&m_guest, &SyncGuest::pingReady, this, [this](const PingMessage &ping) {
        m_transport.send(quint8(MessageType::Ping), SyncWire::encode(ping));
    });
    connect(&m_transport, &GroupGuestTransport::messageReceived, this, &SyncGuestLink::onMessage);
}

void SyncGuestLink::onMessage(quint8 type, const QByteArray &payload)
{
    if (type == quint8(MessageType::Pong)) {
        if (const auto pong = SyncWire::decodePong(payload)) {
            m_guest.handlePong(*pong);
        } else {
            qCWarning(groupLog) << "A sync message of the kind pong cannot be read:" << payload.size() << "bytes";
        }
    } else if (type == quint8(MessageType::State)) {
        if (const auto state = SyncWire::decodeState(payload)) {
            if (m_stateHandler) {
                m_stateHandler(*state);
            } else {
                m_guest.handleState(*state);
            }
        } else {
            qCWarning(groupLog) << "A sync message of the kind state cannot be read:" << payload.size() << "bytes";
        }
    }
}
} // namespace Araeplay
