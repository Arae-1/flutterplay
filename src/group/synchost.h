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

    /// Load a track. With @p playing the track starts @p leadNs after the call, so that the members can load it first.
    /// Without it, the track is held paused at the start.
    void startTrack(const QString &trackId, const QString &url, qint64 leadNs, bool playing = true);

    /// The player went on with the next track without a gap. The state goes out when the position of the new track is known.
    void adoptTrack(const QString &trackId);
    /// Pause or resume the track. The members follow.
    void setPaused(bool paused);
    /// Move to a position in the track. The state goes out when the player has finished the seek.
    void seekTo(qint64 positionNs);
    /// There is no track any more. The state has an empty track id.
    void stopTrack();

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
    void onRestarted();
    void tryPublishAdopted();
    void publish();
    /// Remember the position and the time of a pause or a seek, for the state while the track does not play.
    void freeze(qint64 positionNs);

    const Clock &m_clock;
    SyncPlayer &m_player;
    QTimer m_heartbeat;
    QTimer m_startTimer;
    QTimer m_adoptTimer;
    QString m_trackId;
    qint64 m_startTimeNs = 0;
    bool m_loaded = false; ///< The file of the track is ready.
    bool m_started = false; ///< The player was unpaused for this track.
    bool m_playing = false; ///< The wish: the track plays.
    bool m_adopting = false; ///< The track started by itself. The position is not known yet.
    bool m_publishOnRestart = false;
    int m_adoptTries = 0;
    qint64 m_frozenPositionNs = 0;
    qint64 m_frozenTimeNs = 0;
    quint64 m_seq = 0;
};
} // namespace Araeplay
