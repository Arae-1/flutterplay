// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "group/clock.h"
#include "group/syncmessages.h"

#include <QObject>
#include <QTimer>

namespace Araeplay
{
class SyncPlayer;

/// The playback side of the host. It plays a track, answers clock pings, and tells the members the state.
///
/// The class does not know how the messages travel. The owner connects stateChanged() to the members
/// and passes each ping to handlePing().
class SyncHost : public QObject
{
    Q_OBJECT

public:
    struct Config {
        int heartbeatIntervalMs = 2000;
    };

    /// @param clock the clock of the host. It is the time reference of the group.
    /// @param player the player of the host
    /// The objects must stay valid as long as this object exists.
    SyncHost(const Clock &clock, SyncPlayer &player, const Config &config, QObject *parent = nullptr);

    /// Play a track from the start. The track starts @p leadNs after the call, so that the members can load it first.
    void startTrack(const QString &trackId, const QString &url, qint64 leadNs);

    /// Return the present state. A member that joins later asks for it.
    StateMessage currentState() const;

    /// Answer a clock ping.
    PongMessage handlePing(const PingMessage &ping) const;

Q_SIGNALS:
    /// The state changed, or the heartbeat timer ran.
    void stateChanged(const Araeplay::StateMessage &state);

private:
    void onFileLoaded();
    void startPlayback();

    const Clock &m_clock;
    SyncPlayer &m_player;
    QTimer m_heartbeat;
    QTimer m_startTimer;
    QString m_trackId;
    qint64 m_startTimeNs = 0;
    bool m_started = false;
    quint64 m_seq = 0;
};
} // namespace Araeplay
