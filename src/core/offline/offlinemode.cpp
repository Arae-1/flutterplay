// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/offline/offlinemode.h"

namespace Araeplay
{
OfflineMode::OfflineMode(HttpTransport *transport, QObject *parent)
    : QObject(parent)
    , m_transport(transport)
{
    m_probeTimer.setInterval(kProbeIntervalMs);
    connect(&m_probeTimer, &QTimer::timeout, this, [this]() {
        probe(false, false);
    });
    m_transport->setApiObserver([this](const ApiError &error) {
        onApiResult(error);
    });
}

OfflineMode::~OfflineMode()
{
    m_transport->setApiObserver({});
    m_transport->setBlocked(false);
}

void OfflineMode::setState(State state)
{
    if (m_state == state) {
        return;
    }
    m_state = state;
    m_transport->setBlocked(isOffline());
    if (state == OfflineAutomatic) {
        m_probeTimer.start();
    } else {
        m_probeTimer.stop();
    }
    Q_EMIT stateChanged();
}

void OfflineMode::setClient(SubsonicClient *client)
{
    if (client == m_client) {
        return;
    }
    m_client = client;
    ++m_generation;
    m_failures = 0;
    if (m_probeRunning) {
        m_probeRunning = false;
        Q_EMIT probingChanged();
    }
    if (!client) {
        // Without a server there is nothing to probe. The form of the setup connects with a ping that the gate lets through.
        m_probeTimer.stop();
        if (m_state == OfflineAutomatic) {
            setState(Online);
        }
    }
}

void OfflineMode::setProbeIntervalMs(int intervalMs)
{
    m_probeTimer.setInterval(intervalMs);
}

void OfflineMode::setGroupActive(bool active)
{
    m_groupActive = active;
    m_failures = 0;
}

bool OfflineMode::setManualOffline(bool manual)
{
    if (!manual) {
        goOnline();
        return true;
    }
    if (m_groupActive) {
        return false;
    }
    if (m_state != OfflineManual) {
        m_failures = 0;
        setState(OfflineManual);
        Q_EMIT manualOfflineChanged(true);
    }
    return true;
}

void OfflineMode::goOnline()
{
    if (m_state == Online) {
        return;
    }
    if (m_state == OfflineManual) {
        setState(OfflineAutomatic);
        Q_EMIT manualOfflineChanged(false);
    }
    probe(true, false);
}

void OfflineMode::start()
{
    if (!m_client || m_state == OfflineManual) {
        return;
    }
    probe(false, true);
}

void OfflineMode::onApiResult(const ApiError &error)
{
    // The probe and the first ping decide the state themselves. A request that the gate stopped says nothing about the server.
    if (!m_client || m_state != Online || m_probeRunning || error.kind == ApiError::Kind::Offline) {
        return;
    }
    if (m_groupActive || !error.isConnectionFailure()) {
        m_failures = 0;
        return;
    }
    if (++m_failures >= kFailuresBeforeOffline) {
        switchToAutomatic();
        Q_EMIT wentOffline();
    }
}

void OfflineMode::switchToAutomatic()
{
    m_failures = 0;
    setState(OfflineAutomatic);
}

void OfflineMode::becomeOnline()
{
    m_failures = 0;
    setState(Online);
}

void OfflineMode::probe(bool byUser, bool atStart)
{
    if (!m_client || m_probeRunning) {
        return;
    }
    m_probeRunning = true;
    Q_EMIT probingChanged();
    const int generation = m_generation;
    m_client->ping(
        this,
        [this, generation, byUser, atStart](ApiResult<ServerInfo> result) {
            if (generation != m_generation) {
                return;
            }
            m_probeRunning = false;
            Q_EMIT probingChanged();
            // Any answer of the server shows that the server is there. A refused login is a matter for the sync.
            if (result.ok() || !result.error().isConnectionFailure()) {
                if (m_state != OfflineManual) {
                    becomeOnline();
                    Q_EMIT wentOnline();
                }
                return;
            }
            if (atStart) {
                switchToAutomatic();
                Q_EMIT wentOffline();
                Q_EMIT startedOffline();
            } else if (byUser) {
                Q_EMIT goOnlineFailed(result.error());
            }
        },
        kProbeTimeoutMs);
}
} // namespace Araeplay
