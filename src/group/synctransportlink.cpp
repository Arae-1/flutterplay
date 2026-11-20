// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/synctransportlink.h"

#include "group/groupguesttransport.h"
#include "group/groupwire.h"
#include "group/rustwire.h"
#include "group/syncguest.h"
#include "group/synchost.h"
#include "group/grouplog.h"
#include "group/synclog.h"

namespace Araeplay
{
namespace SyncWire
{
namespace Bridge = araeplay::group;

QByteArray encode(const PingMessage &ping)
{
    return RustBytes::toArray(Bridge::wire_encode_ping({ping.t1}));
}

QByteArray encode(const PongMessage &pong)
{
    return RustBytes::toArray(Bridge::wire_encode_pong({pong.t1, pong.t2, pong.t3}));
}

QByteArray encode(const StateMessage &state)
{
    return RustBytes::toArray(Bridge::wire_encode_sync_state(
        {state.seq, RustWire::toWire(state.trackId), state.positionNs, state.hostTimeNs, state.playing, state.speed}));
}

std::optional<PingMessage> decodePing(QByteArrayView payload)
{
    Bridge::WirePing wire;
    if (!Bridge::wire_decode_ping(RustBytes::view(payload), wire).empty()) {
        return std::nullopt;
    }
    return PingMessage{wire.t1};
}

std::optional<PongMessage> decodePong(QByteArrayView payload)
{
    Bridge::WirePong wire;
    if (!Bridge::wire_decode_pong(RustBytes::view(payload), wire).empty()) {
        return std::nullopt;
    }
    return PongMessage{wire.t1, wire.t2, wire.t3};
}

std::optional<StateMessage> decodeState(QByteArrayView payload)
{
    Bridge::WireSyncState wire;
    if (!Bridge::wire_decode_sync_state(RustBytes::view(payload), wire).empty()) {
        return std::nullopt;
    }
    StateMessage state;
    state.seq = wire.seq;
    state.trackId = RustWire::toQString(wire.track_id);
    state.positionNs = wire.position_ns;
    state.hostTimeNs = wire.host_time_ns;
    state.playing = wire.playing;
    state.speed = wire.speed;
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
