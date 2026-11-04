// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "group/delayedchannel.h"
#include "group/syncguest.h"
#include "group/synchost.h"

#include <QObject>

namespace Araeplay
{
/// A simulated network link between the host and one member, for the tests and the sync test tool.
/// The link passes the pings of the member to the host, the answers back, and the states of the host to the member.
class SimulatedLink : public QObject
{
    Q_OBJECT

public:
    /// @param clock the clock for the arrival times
    /// @param toHost the delay of the direction from the member to the host
    /// @param toGuest the delay of the direction from the host to the member
    /// The objects must stay valid as long as this object exists.
    SimulatedLink(const Clock &clock, SyncHost &host, SyncGuest &guest, const DelayModel::Config &toHost,
                  const DelayModel::Config &toGuest, QObject *parent = nullptr);

    /// Send a state from the host to the member.
    void sendState(const StateMessage &state);

private:
    SyncHost &m_host;
    SyncGuest &m_guest;
    DelayedChannel m_toHost;
    DelayedChannel m_toGuest;
};
} // namespace Araeplay
