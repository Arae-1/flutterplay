// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/synchost.h"

#include "group/syncplayer.h"
#include "group/synclog.h"

#include <algorithm>
#include <chrono>

namespace Araeplay
{
namespace
{
/// The lead of a resume before the track has started.
constexpr qint64 resumeLeadNs = 200'000'000;
/// A position below this limit, right after a gapless switch, belongs to the new track.
constexpr double adoptedPositionLimitS = 3.0;
constexpr int adoptMaxTries = 20;
} // namespace

SyncHost::SyncHost(const Clock &clock, SyncPlayer &player, const Config &config, QObject *parent)
    : QObject(parent)
    , m_clock(clock)
    , m_player(player)
{
    m_heartbeat.setInterval(config.heartbeatIntervalMs);
    m_startTimer.setSingleShot(true);
    m_startTimer.setTimerType(Qt::PreciseTimer);
    connect(&m_heartbeat, &QTimer::timeout, this, [this] { Q_EMIT stateChanged(currentState()); });
    connect(&m_startTimer, &QTimer::timeout, this, &SyncHost::startPlayback);
    m_adoptTimer.setInterval(50);
    connect(&m_adoptTimer, &QTimer::timeout, this, &SyncHost::tryPublishAdopted);
    connect(&m_player, &SyncPlayer::loaded, this, &SyncHost::onFileLoaded);
    connect(&m_player, &SyncPlayer::restarted, this, &SyncHost::onRestarted);
}

void SyncHost::startTrack(const QString &trackId, const QString &url, qint64 leadNs, bool playing)
{
    m_trackId = trackId;
    m_startTimeNs = m_clock.nowNs() + leadNs;
    m_loaded = false;
    m_started = false;
    m_playing = playing;
    m_adopting = false;
    m_publishOnRestart = false;
    m_adoptTimer.stop();
    m_startTimer.stop();
    freeze(0);
    m_player.load(url, true);
    m_heartbeat.start();
    publish();
}

void SyncHost::adoptTrack(const QString &trackId)
{
    m_trackId = trackId;
    m_loaded = true;
    m_started = true;
    m_playing = true;
    m_adopting = true;
    m_publishOnRestart = false;
    m_adoptTries = 0;
    m_startTimer.stop();
    m_heartbeat.start();
    m_adoptTimer.start();
}

void SyncHost::setPaused(bool paused)
{
    if (m_trackId.isEmpty() || m_playing == !paused) {
        return;
    }
    if (paused) {
        // A track that did not start has the position 0.
        const std::optional<double> pts = m_started && !m_adopting ? m_player.audioPts() : std::nullopt;
        freeze(pts ? qint64(*pts * 1e9) : 0);
        m_startTimer.stop();
        m_adoptTimer.stop();
        m_adopting = false;
        m_playing = false;
        m_player.setPaused(true);
    } else {
        m_playing = true;
        if (m_started) {
            m_player.setPaused(false);
        } else {
            m_startTimeNs = m_clock.nowNs() + resumeLeadNs;
            if (m_loaded) {
                onFileLoaded();
            }
        }
    }
    publish();
}

void SyncHost::seekTo(qint64 positionNs)
{
    if (m_trackId.isEmpty() || !m_loaded || m_adopting || (m_playing && !m_started)) {
        return;
    }
    m_player.seek(double(positionNs) / 1e9);
    if (m_playing) {
        m_publishOnRestart = true; // The audio position is known when the seek has finished.
    } else {
        freeze(positionNs);
        publish();
    }
}

void SyncHost::stopTrack()
{
    m_trackId.clear();
    m_loaded = false;
    m_started = false;
    m_playing = false;
    m_adopting = false;
    m_publishOnRestart = false;
    m_heartbeat.stop();
    m_startTimer.stop();
    m_adoptTimer.stop();
    publish();
}

void SyncHost::freeze(qint64 positionNs)
{
    m_frozenPositionNs = positionNs;
    m_frozenTimeNs = m_clock.nowNs();
}

void SyncHost::publish()
{
    ++m_seq;
    Q_EMIT stateChanged(currentState());
}

StateMessage SyncHost::currentState() const
{
    StateMessage state;
    state.seq = m_seq;
    state.trackId = m_trackId;
    state.playing = m_playing;
    state.speed = 1.0;
    if (!m_playing) {
        state.positionNs = m_frozenPositionNs;
        state.hostTimeNs = m_frozenTimeNs;
        return state;
    }
    // Read the position first and the clock second, so that the two values belong to the same moment.
    const std::optional<double> pts = m_started && !m_adopting ? m_player.audioPts() : std::nullopt;
    const qint64 now = m_clock.nowNs();
    if (pts) {
        state.positionNs = qint64(*pts * 1e9);
        state.hostTimeNs = now;
    } else if (m_adopting) {
        state.positionNs = 0;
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
    qCDebug(syncLog).noquote() << "ping-handled t1" << pong.t1 << "t2" << pong.t2 << "t3" << pong.t3;
    return pong;
}

void SyncHost::onFileLoaded()
{
    m_loaded = true;
    if (!m_playing) {
        return;
    }
    // Start at the planned time. When the file loads late, start at once.
    const qint64 waitNs = std::max<qint64>(0, m_startTimeNs - m_clock.nowNs());
    m_startTimer.start(std::chrono::milliseconds(waitNs / 1'000'000));
}

void SyncHost::startPlayback()
{
    m_started = true;
    m_player.setPaused(false);
}

void SyncHost::onRestarted()
{
    if (m_publishOnRestart) {
        m_publishOnRestart = false;
        publish();
    }
}

void SyncHost::tryPublishAdopted()
{
    // The audio position of the new track is small. The position of the old track is large, and mpv may report it for a moment.
    const std::optional<double> pts = m_player.audioPts();
    const bool known = pts && *pts >= 0.0 && *pts < adoptedPositionLimitS;
    if (!known && ++m_adoptTries < adoptMaxTries) {
        return;
    }
    m_adoptTimer.stop();
    // Without a known position the state has the position 0 at the present time.
    m_adopting = !known;
    publish();
    m_adopting = false;
}
} // namespace Araeplay
