// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/synchost.h"

#include "core/player/mpvplayer.h"

#include <algorithm>
#include <chrono>

namespace Araeplay
{
SyncHost::SyncHost(const Clock &clock, MpvPlayer &player, const Config &config, QObject *parent)
    : QObject(parent)
    , m_clock(clock)
    , m_player(player)
{
    m_heartbeat.setInterval(config.heartbeatIntervalMs);
    m_startTimer.setSingleShot(true);
    m_startTimer.setTimerType(Qt::PreciseTimer);
    connect(&m_heartbeat, &QTimer::timeout, this, [this] { Q_EMIT stateChanged(currentState()); });
    connect(&m_startTimer, &QTimer::timeout, this, &SyncHost::startPlayback);
    connect(&m_player, &MpvPlayer::fileLoaded, this, &SyncHost::onFileLoaded);
}

void SyncHost::startTrack(const QString &trackId, const QString &url, qint64 leadNs)
{
    m_trackId = trackId;
    m_startTimeNs = m_clock.nowNs() + leadNs;
    m_started = false;
    m_player.load(url, true);
    ++m_seq;
    m_heartbeat.start();
    Q_EMIT stateChanged(currentState());
}

StateMessage SyncHost::currentState() const
{
    StateMessage state;
    state.seq = m_seq;
    state.trackId = m_trackId;
    state.playing = true;
    state.speed = 1.0;
    // Read the position first and the clock second, so that the two values belong to the same moment.
    const std::optional<double> pts = m_started ? m_player.audioPts() : std::nullopt;
    const qint64 now = m_clock.nowNs();
    if (pts) {
        state.positionNs = qint64(*pts * 1e9);
        state.hostTimeNs = now;
    } else {
        state.positionNs = 0;
        state.hostTimeNs = m_startTimeNs;
    }
    return state;
}

PongMessage SyncHost::handlePing(const PingMessage &ping) const
{
    PongMessage pong;
    pong.t1 = ping.t1;
    pong.t2 = m_clock.nowNs();
    pong.t3 = m_clock.nowNs();
    return pong;
}

void SyncHost::onFileLoaded()
{
    // Start at the planned time. When the file loads late, start at once.
    const qint64 waitNs = std::max<qint64>(0, m_startTimeNs - m_clock.nowNs());
    m_startTimer.start(std::chrono::milliseconds(waitNs / 1'000'000));
}

void SyncHost::startPlayback()
{
    m_started = true;
    m_player.setPaused(false);
}
} // namespace Araeplay
