// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "group/clock.h"
#include "group/clocksync.h"
#include "group/driftcontroller.h"
#include "group/syncmessages.h"

#include <QObject>
#include <QTimer>

#include <functional>
#include <optional>

namespace Araeplay
{
class SyncPlayer;

/// The playback side of a member. It measures the clock offset to the host and keeps its player in step with the host.
///
/// The class does not know how the messages travel. The owner connects pingReady() to the host,
/// and passes each answer to handlePong() and each state to handleState().
class SyncGuest : public QObject
{
    Q_OBJECT

public:
    struct Config {
        int burstCount = 16;
        int burstIntervalMs = 50;
        int pingIntervalMs = 2000;
        int controlIntervalMs = 250;
        /// Time between two tries to seek, while the player has not read the target position yet.
        int waitIntervalMs = 250;
        /// The longest time that a member waits for data before it plays from the position that the player has.
        qint64 waitLimitNs = 3'000'000'000;
        /// Manual offset for the audio device of this member. It is added to the target position.
        qint64 latencyOffsetNs = 0;
        /// A member that seeks to a position holds the player there and starts a little later.
        qint64 seekLeadNs = 100'000'000;
        /// A stream that the player must load again at the target (the output of a transcoder: see SyncPlayer::reloadStart()) needs time
        /// to start. The member holds such a stream a little ahead of the target. This is the start value. The member learns the value
        /// from the loads that it makes, between the minimum and the maximum.
        qint64 reloadLeadNs = 2'000'000'000;
        qint64 reloadLeadMinNs = 1'000'000'000;
        qint64 reloadLeadMaxNs = 6'000'000'000;
        /// The control loop loads the stream again only for an error above this value and not more often than the cooldown. A load again
        /// stops the audio, starts the transcoder, and reads the stream again: for a smaller error the speed change of 2 % is the
        /// better tool (1.5 s need 75 s, so a larger error is faster with a new load).
        qint64 reloadThresholdNs = 1'500'000'000;
        qint64 reloadCooldownNs = 10'000'000'000;
        ClockSyncEstimator::Config clockSync;
        DriftController::Config drift;
    };

    /// @param clock the clock of this member
    /// @param player the player of this member
    /// @param resolveUrl function that makes the stream address for a track id
    /// The objects must stay valid as long as this object exists.
    SyncGuest(const Clock &clock, SyncPlayer &player, const Config &config, QObject *parent = nullptr);

    /// Set the function that makes the address of a track. The default is the track id as it is.
    using UrlResolver = std::function<QString(const QString &trackId)>;
    void setUrlResolver(UrlResolver resolver) { m_resolveUrl = std::move(resolver); }

    /// Start the clock sync. The member applies the first state when the clock sync has settled.
    void start();

    /// The player of this member went on with the next track by itself, without a gap. The member waits for the state of the host
    /// that names this track, and it takes the playing track as that track without a load. The control of the position stops until then.
    void expectAdvance();
    /// There is no track any more. The owner stops the player.
    void stop();

    /// Change the manual offset of the audio device while the member runs. The control loop applies it with its next reading.
    void setLatencyOffsetNs(qint64 offsetNs) { m_config.latencyOffsetNs = offsetNs; }
    qint64 latencyOffsetNs() const { return m_config.latencyOffsetNs; }

    void handlePong(const PongMessage &pong);
    void handleState(const StateMessage &state);

    const ClockSyncEstimator &clockSync() const { return m_clockSync; }
    /// The last measured position error in nanoseconds, positive when the member is ahead of the host.
    std::optional<qint64> lastErrorNs() const { return m_lastErrorNs; }

    /// What the control of the position did since the object exists. A seek can break the audio, a change of the speed does not.
    struct Stats {
        int seeks = 0; ///< seeks of the control loop, for an error above the threshold
        int speedChanges = 0; ///< changes of the speed of the control loop
        int waits = 0; ///< times that a seek had to wait because the player could not seek to the position
        int reloads = 0; ///< new streams that start at a position, for a seek that a stream of a transcoder cannot do
    };
    const Stats &stats() const { return m_stats; }

Q_SIGNALS:
    void pingReady(const Araeplay::PingMessage &ping);

private:
    enum class Phase {
        Idle, ///< no state received yet, or waiting for the clock sync
        Loading, ///< waiting until the track is loaded and ready
        Waiting, ///< the player cannot seek to the position yet (a stream that the player has not read to there): wait for data
        Seeking, ///< the player is held paused and a seek is running
        Starting, ///< the player is held paused until the start time
        Following, ///< the player plays and the controller keeps it in step
        Paused, ///< the host pauses: the player is held paused at the position of the host
    };

    void sendPing();
    void applyState();
    /// Bring a loaded track to the state of the host: hold it paused, or seek and start.
    void begin();
    void beginSeek();
    /// Count a new stream that starts at a position: the time of the start counts for the next lead, and not too soon again.
    void noteReload(qint64 lead);
    /// Hold a loaded track paused at the position of the host.
    void holdPaused();
    /// The player cannot seek to the position. Try again after a short time.
    void waitForData();
    void retryAfterWait();
    void onPlaybackRestarted();
    void scheduleStart();
    void unpause();
    void runControl();
    qint64 targetAt(qint64 localTimeNs) const;

    const Clock &m_clock;
    SyncPlayer &m_player;
    Config m_config;
    UrlResolver m_resolveUrl;
    ClockSyncEstimator m_clockSync;
    DriftController m_drift;
    QTimer m_pingTimer;
    QTimer m_controlTimer;
    QTimer m_startTimer;
    QTimer m_waitTimer;
    Phase m_phase = Phase::Idle;
    int m_burstSent = 0;
    std::optional<StateMessage> m_state;
    QString m_loadedTrack;
    std::optional<quint64> m_appliedSeq; ///< The seq of the last state that was applied.
    bool m_adopt = false; ///< The player started the next track by itself. The next new track of the host is that track.
    qint64 m_heldPositionNs = 0;
    std::optional<qint64> m_reloadBeginNs; ///< The time when the last load of a stream at a position began, until the player is ready.
    std::optional<qint64> m_lastReloadNs; ///< The time of the last load at a position, for the cooldown.
    qint64 m_reloadLeadNs = 0;
    qint64 m_waitStartNs = 0;
    double m_appliedSpeed = 1.0;
    std::optional<qint64> m_lastErrorNs;
    Stats m_stats;
};
} // namespace Araeplay
