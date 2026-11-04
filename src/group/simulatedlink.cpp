// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/simulatedlink.h"

namespace Araeplay
{
SimulatedLink::SimulatedLink(const Clock &clock, SyncHost &host, SyncGuest &guest, const DelayModel::Config &toHost,
                             const DelayModel::Config &toGuest, QObject *parent)
    : QObject(parent)
    , m_host(host)
    , m_guest(guest)
    , m_toHost(clock, toHost)
    , m_toGuest(clock, toGuest)
{
    connect(&m_guest, &SyncGuest::pingReady, this, [this](const PingMessage &ping) {
        m_toHost.post([this, ping] {
            const PongMessage pong = m_host.handlePing(ping);
            m_toGuest.post([this, pong] { m_guest.handlePong(pong); });
        });
    });
}

void SimulatedLink::sendState(const StateMessage &state)
{
    m_toGuest.post([this, state] { m_guest.handleState(state); });
}
} // namespace Araeplay
