// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/syncguest.h"

#include "group/syncplayer.h"
#include "group/syncmath.h"
#include "group/synclog.h"

#include <algorithm>
#include <chrono>
#include <utility>

namespace Araeplay
{
SyncGuest::SyncGuest(const Clock &clock, SyncPlayer &player, const Config &config, QObject *parent)
    : QObject(parent)
    , m_clock(clock)
    , m_player(player)
    , m_config(config)
    , m_resolveUrl([](const QString &trackId) { return trackId; })
    , m_clockSync(config.clockSync)
    , m_drift(config.drift)
    , m_reloadLeadNs(config.reloadLeadNs)
{
    m_pingTimer.setTimerType(Qt::PreciseTimer);
    m_controlTimer.setTimerType(Qt::PreciseTimer);
    m_controlTimer.setInterval(config.controlIntervalMs);
    m_startTimer.setSingleShot(true);
    m_startTimer.setTimerType(Qt::PreciseTimer);
    m_waitTimer.setSingleShot(true);
    m_waitTimer.setInterval(config.waitIntervalMs);
    connect(&m_waitTimer, &QTimer::timeout, this, &SyncGuest::retryAfterWait);
    connect(&m_pingTimer, &QTimer::timeout, this, &SyncGuest::sendPing);
    connect(&m_controlTimer, &QTimer::timeout, this, &SyncGuest::runControl);
    connect(&m_startTimer, &QTimer::timeout, this, &SyncGuest::unpause);
    connect(&m_player, &SyncPlayer::restarted, this, &SyncGuest::onPlaybackRestarted);
}

void SyncGuest::start()
{
    m_burstSent = 0;
    m_pingTimer.start(m_config.burstIntervalMs);
    sendPing();
}

void SyncGuest::sendPing()
{
    // Send a burst of pings first, then one ping at the normal interval.
    if (m_burstSent < m_config.burstCount) {
        ++m_burstSent;
        if (m_burstSent == m_config.burstCount) {
            m_pingTimer.setInterval(m_config.pingIntervalMs);
        }
    }
    const PingMessage ping{m_clock.nowNs()};
    qCDebug(syncLog).noquote() << "ping t1" << ping.t1;
    Q_EMIT pingReady(ping);
}

void SyncGuest::handlePong(const PongMessage &pong)
{
    const qint64 t4 = m_clock.nowNs();
    const bool wasSettled = m_clockSync.isSettled();
    const ClockSample sample{pong.t1, pong.t2, pong.t3, t4};
    m_clockSync.addSample(sample);
    qCDebug(syncLog).noquote() << "pong t1" << sample.t1 << "t2" << sample.t2 << "t3" << sample.t3 << "t4" << sample.t4
                               << "delay" << sample.delayNs() << "sample-offset" << sample.offsetNs() << "estimate"
                               << m_clockSync.offsetNs() << "settled" << m_clockSync.isSettled();
    if (!wasSettled && m_clockSync.isSettled() && m_state) {
        handleState(*m_state);
    }
}

void SyncGuest::handleState(const StateMessage &state)
{
    m_state = state;
    qCDebug(syncLog).noquote() << "state seq" << state.seq << "received" << m_clock.nowNs() << "host-time" << state.hostTimeNs << "position"
                               << state.positionNs << "playing" << state.playing << "estimate" << m_clockSync.offsetNs();
    if (!m_clockSync.isSettled()) {
        return;
    }
    if (state.trackId.isEmpty()) {
        stop();
        return;
    }
    if (m_adopt) {
        // The heartbeat of the old track changes nothing. The new track is the track that plays already.
        if (state.trackId != m_loadedTrack) {
            m_adopt = false;
            m_loadedTrack = state.trackId;
            m_appliedSeq = state.seq;
            if (state.playing) {
                unpause();
            } else {
                begin();
            }
        }
        return;
    }
    // A state with the same seq is a heartbeat. The controller uses it. A new seq is a new event: a track, a pause, or a seek.
    if (m_loadedTrack != state.trackId || m_appliedSeq != state.seq) {
        applyState();
    }
}

void SyncGuest::expectAdvance()
{
    m_adopt = true;
    m_controlTimer.stop();
    m_startTimer.stop();
    m_waitTimer.stop();
    m_phase = Phase::Idle;
}

void SyncGuest::stop()
{
    m_adopt = false;
    m_controlTimer.stop();
    m_startTimer.stop();
    m_waitTimer.stop();
    m_loadedTrack.clear();
    m_appliedSeq.reset();
    m_phase = Phase::Idle;
}

qint64 SyncGuest::targetAt(qint64 localTimeNs) const
{
    return targetPositionNs(*m_state, m_clockSync.localToHost(localTimeNs), m_config.latencyOffsetNs);
}

void SyncGuest::applyState()
{
    m_controlTimer.stop();
    m_startTimer.stop();
    m_waitTimer.stop();
    m_appliedSeq = m_state->seq;
    if (m_loadedTrack != m_state->trackId) {
        m_loadedTrack = m_state->trackId;
        m_phase = Phase::Loading;
        m_player.load(m_resolveUrl(m_loadedTrack), true);
        return;
    }
    begin();
}

void SyncGuest::noteReload(qint64 nowNs)
{
    ++m_stats.reloads;
    m_lastReloadNs = nowNs;
    m_reloadBeginNs = nowNs;
}

void SyncGuest::begin()
{
    m_player.setPaused(true);
    if (m_state->playing) {
        beginSeek();
        return;
    }
    holdPaused();
}

void SyncGuest::holdPaused()
{
    double position = double(m_state->positionNs) / 1e9;
    if (m_state->positionNs > m_config.reloadThresholdNs) {
        if (const std::optional<double> start = m_player.reloadStart(position)) {
            noteReload(m_clock.nowNs());
            position = *start; // A whole second. The next start of the playback seeks again.
            m_phase = Phase::Paused;
            m_player.seek(position);
            return;
        }
    }
    if (!m_player.canSeekTo(position)) {
        waitForData();
        return;
    }
    m_phase = Phase::Paused;
    m_player.seek(position);
}

void SyncGuest::beginSeek()
{
    // Hold the player paused at a position that is a little ahead of the target, and start when the target arrives.
    const qint64 now = m_clock.nowNs();
    const qint64 target = targetAt(now);
    if (target > m_config.reloadThresholdNs) {
        // The player has not read the position: the stream starts there. The start takes time, so the position is ahead by the lead.
        if (const std::optional<double> start = m_player.reloadStart(double(target + m_reloadLeadNs) / 1e9)) {
            m_heldPositionNs = qint64(*start * 1e9);
            noteReload(now);
            qCDebug(syncLog).noquote() << "seek by a new stream at" << *start << "target" << target;
            m_phase = Phase::Seeking;
            m_player.seek(*start);
            return;
        }
    }
    m_heldPositionNs = target <= 0 ? 0 : target + m_config.seekLeadNs;
    if (!m_player.canSeekTo(double(m_heldPositionNs) / 1e9)) {
        waitForData();
        return;
    }
    m_phase = Phase::Seeking;
    m_player.seek(double(m_heldPositionNs) / 1e9);
}

void SyncGuest::waitForData()
{
    // A seek to a position that the player has not read yet is dropped, and the player sends no event for it. The member would wait for the
    // event for ever. So it seeks only when the player can, and the target moves on with the clock while it waits.
    if (m_phase != Phase::Waiting) {
        ++m_stats.waits;
        m_waitStartNs = m_clock.nowNs();
        qCDebug(syncLog) << "seek position not available yet, wait for data";
    }
    m_phase = Phase::Waiting;
    m_waitTimer.start();
}

void SyncGuest::retryAfterWait()
{
    if (m_phase != Phase::Waiting || !m_state) {
        return;
    }
    if (m_state->playing && m_clock.nowNs() - m_waitStartNs > m_config.waitLimitNs) {
        // The stream does not come faster than the playback, so the target never gets into the part that the player has read. A member
        // that stays silent is worse than a member that plays a little behind. The control loop seeks when the position is there.
        qCDebug(syncLog) << "no data for the seek position, play from the position of the player";
        unpause();
        return;
    }
    if (m_state->playing) {
        beginSeek();
    } else {
        holdPaused();
    }
}

void SyncGuest::onPlaybackRestarted()
{
    // mpv reports a restart after the load of the file and after each seek.
    if (m_reloadBeginNs && m_phase == Phase::Seeking) {
        // The time of the start of a stream is the lead of the next one, with a margin.
        const qint64 tookNs = m_clock.nowNs() - *m_reloadBeginNs;
        m_reloadLeadNs = std::clamp(tookNs + 500'000'000, m_config.reloadLeadMinNs, m_config.reloadLeadMaxNs);
        m_reloadBeginNs.reset();
        qCDebug(syncLog).noquote() << "new stream ready after" << tookNs << "next lead" << m_reloadLeadNs;
    }
    if (m_phase == Phase::Loading) {
        begin();
    } else if (m_phase == Phase::Seeking) {
        m_phase = Phase::Starting;
        scheduleStart();
    }
}

void SyncGuest::scheduleStart()
{
    const qint64 aheadNs = m_heldPositionNs - targetAt(m_clock.nowNs());
    if (aheadNs <= 1'000'000) {
        unpause();
    } else {
        m_startTimer.start(std::chrono::milliseconds(qint64(double(aheadNs) / m_state->speed) / 1'000'000));
    }
}

void SyncGuest::unpause()
{
    m_phase = Phase::Following;
    m_appliedSpeed = m_state->speed;
    m_drift.reset();
    m_player.setSpeed(m_appliedSpeed);
    m_player.setPaused(false);
    m_controlTimer.start();
}

void SyncGuest::runControl()
{
    if (m_phase != Phase::Following) {
        return;
    }
    // Read the position first and the clock second, so that the two values belong to the same moment.
    const std::optional<double> pts = m_player.audioPts();
    if (!pts) {
        return;
    }
    const qint64 now = m_clock.nowNs();
    const qint64 target = targetAt(now);
    const qint64 error = qint64(*pts * 1e9) - target;
    m_lastErrorNs = error;

    // A seek that needs a new stream stops the audio and starts the transcoder. It is only for a large error, and not often. A smaller
    // error gets the speed. The stream then starts at a position ahead, and the member starts it when the target comes there.
    const bool reloads = m_player.reloadStart(double(target) / 1e9).has_value();
    if (reloads && std::abs(error) > m_config.reloadThresholdNs && (!m_lastReloadNs || now - *m_lastReloadNs >= m_config.reloadCooldownNs)) {
        qCDebug(syncLog).noquote() << "control reload error" << error << "target" << target;
        m_controlTimer.stop();
        begin();
        return;
    }
    // A player that cannot seek to the target gets the large error by speed, as far as the speed limit allows.
    const bool canSeek = !reloads && (std::abs(error) <= m_config.drift.seekThresholdNs || m_player.canSeekTo(double(target) / 1e9));
    const auto action = m_drift.update(now, error, canSeek);
    if (!action) {
        return;
    }
    if (action->kind == DriftController::Action::Kind::Seek) {
        ++m_stats.seeks;
        qCDebug(syncLog).noquote() << "control seek error" << error << "target" << target;
        m_player.seek(double(target) / 1e9);
    } else {
        ++m_stats.speedChanges;
        qCDebug(syncLog).noquote() << "control speed error" << error << "factor" << action->speedFactor;
    }
    m_appliedSpeed = m_state->speed * action->speedFactor;
    m_player.setSpeed(m_appliedSpeed);
}
} // namespace Araeplay
