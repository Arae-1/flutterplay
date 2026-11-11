// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/apierror.h"
#include "core/api/httptransport.h"
#include "core/api/subsonicclient.h"

#include <QObject>
#include <QTimer>

namespace Araeplay
{
/// The offline mode of the application: it decides when the application uses the network.
///
/// States:
///  - Online: the requests go to the server.
///  - OfflineManual: the user chose offline mode. The state stays until the user changes it. The caller stores the choice (the signal
///    manualOfflineChanged()) and gives it back with setManualOffline() at the next start.
///  - OfflineAutomatic: the server cannot be reached. The state ends by itself: a probe (a "ping", one at a time, every
///    kProbeIntervalMs) goes back to Online when the server answers. goOnline() probes at once.
///
/// While the state is not Online, the transport is blocked (see HttpTransport): no request goes out except the probe, and each request
/// fails at once with the error kind Offline. That error is not a failure of the connection and never counts.
///
/// The automatic switch. The object counts the API requests of the transport that failed with a connection failure
/// (ApiError::isConnectionFailure()) one after the other. kFailuresBeforeOffline in a row switch to OfflineAutomatic. An answer of the
/// server of any kind (also an HTTP error status or an API error) resets the count. The reads of covers and streams are not API requests,
/// so a slow cover or a slow stream never counts. A request that is slow but works never counts. While the device is in a group
/// (setGroupActive()), nothing counts and the state never switches by itself: the group needs the server for the songs.
/// At the start (start()) one failed ping switches at once.
///
/// The probe of a user (goOnline()) that fails keeps the state and sends goOnlineFailed().
///
/// The object lives in the main thread.
class OfflineMode : public QObject
{
    Q_OBJECT
    Q_PROPERTY(State state READ state NOTIFY stateChanged)
    /// True in both offline states.
    Q_PROPERTY(bool offline READ isOffline NOTIFY stateChanged)
    /// True when the user chose offline mode.
    Q_PROPERTY(bool manualOffline READ isManualOffline NOTIFY stateChanged)
    /// False in offline mode: a group needs the server for the songs.
    Q_PROPERTY(bool groupAvailable READ groupAvailable NOTIFY stateChanged)
    /// True while a probe of the server runs.
    Q_PROPERTY(bool probing READ isProbing NOTIFY probingChanged)

public:
    enum State {
        Online,
        OfflineManual,
        OfflineAutomatic,
    };
    Q_ENUM(State)

    /// The number of failed API requests, one after the other, that switch to OfflineAutomatic.
    static constexpr int kFailuresBeforeOffline = 3;
    /// The time between two probes in OfflineAutomatic.
    static constexpr int kProbeIntervalMs = 30'000;
    /// The time-out of a probe, and of the first ping at the start.
    static constexpr int kProbeTimeoutMs = 8'000;

    /// The transport must outlive the object. The object blocks it and observes its API requests.
    explicit OfflineMode(HttpTransport *transport, QObject *parent = nullptr);
    ~OfflineMode() override;

    State state() const
    {
        return m_state;
    }
    bool isOffline() const
    {
        return m_state != Online;
    }
    bool isManualOffline() const
    {
        return m_state == OfflineManual;
    }
    bool groupAvailable() const
    {
        return !isOffline();
    }
    bool isProbing() const
    {
        return m_probeRunning;
    }

    /// The client that asks the server. Null when no server is set up: nothing is probed or counted then.
    /// A new client stops a probe that runs and resets the count. Call start() for the new client.
    void setClient(SubsonicClient *client);

    /// Set the time between two probes. For tests.
    void setProbeIntervalMs(int intervalMs);

    /// Tell that the device is in a group, or leaves it. In a group nothing counts and the state never switches by itself.
    void setGroupActive(bool active);

    /// Choose offline mode (true) or leave it (false). Offline mode is refused (false is returned) while the device is in a group.
    /// Leaving works like goOnline(). Call this with the stored choice before start(). It then sends no signal manualOfflineChanged().
    Q_INVOKABLE bool setManualOffline(bool manual);

    /// Leave an offline state: probe the server at once. The state changes to Online when the server answers. When it does not,
    /// the state stays and goOnlineFailed() comes. A manual choice ends at once (manualOfflineChanged(false)), and the state is
    /// OfflineAutomatic until the probe answers.
    Q_INVOKABLE void goOnline();

    /// Check the server at the start of a server: one ping. An answer (of any kind) gives Online, and wentOnline() comes. A connection
    /// failure gives OfflineAutomatic, and startedOffline() comes. In OfflineManual nothing is asked.
    void start();

Q_SIGNALS:
    void stateChanged();
    void probingChanged();
    /// The user chose offline mode, or left it. The caller stores the choice.
    void manualOfflineChanged(bool manual);
    /// The state is Online after the server answered (at the start, or after a probe). The caller syncs and sends what waited.
    void wentOnline();
    /// The state switched to OfflineAutomatic because of failed requests, or because the first ping at the start failed.
    void wentOffline();
    /// start() found no server. The library cache of the profile is all that the application has.
    void startedOffline();
    /// A probe that goOnline() started got no answer.
    void goOnlineFailed(const Araeplay::ApiError &error);

private:
    void setState(State state);
    void onApiResult(const ApiError &error);
    void probe(bool byUser, bool atStart);
    void switchToAutomatic();
    void becomeOnline();

    HttpTransport *m_transport;
    SubsonicClient *m_client = nullptr;
    State m_state = Online;
    int m_failures = 0;
    bool m_groupActive = false;
    bool m_probeRunning = false;
    int m_generation = 0; ///< Changes with the client. The answer of an older probe does nothing.
    QTimer m_probeTimer;
};
} // namespace Araeplay
