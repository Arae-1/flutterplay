// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/scrobble/playtracker.h"

#include "core/scrobble/scrobblerule.h"

#include <QDateTime>
#include <QElapsedTimer>

namespace Araeplay
{
namespace
{
constexpr int kCheckIntervalMs = 1000;
} // namespace

PlayTracker::Clock PlayTracker::Clock::system()
{
    // The timer starts at the first call. Only differences of readings matter.
    static const QElapsedTimer origin = []() {
        QElapsedTimer timer;
        timer.start();
        return timer;
    }();
    return {
        []() {
            return origin.elapsed();
        },
        []() {
            return QDateTime::currentMSecsSinceEpoch();
        },
    };
}

PlayTracker::PlayTracker(Clock clock, QObject *parent)
    : QObject(parent)
    , m_clock(std::move(clock))
{
    m_timer.setInterval(kCheckIntervalMs);
    connect(&m_timer, &QTimer::timeout, this, &PlayTracker::check);
}

qint64 PlayTracker::playedMs() const
{
    if (!m_play) {
        return 0;
    }
    const double current = m_running && m_play->started ? double(m_clock.monotonicMs() - m_play->runSinceMs) * m_speed : 0.0;
    return qRound64(m_play->ranMs + current);
}

void PlayTracker::startRun()
{
    m_play->runSinceMs = m_clock.monotonicMs();
    if (!m_play->started) {
        m_play->started = true;
        m_play->startedAtMs = m_clock.epochMs();
        Q_EMIT playStarted(m_play->song, m_play->startedAtMs);
    }
    if (!m_play->counted) {
        m_timer.start();
    }
}

void PlayTracker::closeRun()
{
    m_timer.stop();
    if (m_play && m_play->started && m_running) {
        m_play->ranMs += double(m_clock.monotonicMs() - m_play->runSinceMs) * m_speed;
        m_play->runSinceMs = m_clock.monotonicMs();
    }
}

void PlayTracker::begin(const Song &song)
{
    end();
    if (song.id.isEmpty() || song.isRadio()) {
        return;
    }
    m_play.emplace();
    m_play->song = song;
    if (m_running) {
        startRun();
    }
}

void PlayTracker::setRunning(bool running)
{
    if (m_running == running) {
        return;
    }
    if (m_play && !running) {
        closeRun();
    }
    m_running = running;
    if (m_play && running) {
        startRun();
    } else if (m_play) {
        check();
    }
}

void PlayTracker::setSpeed(double speed)
{
    if (speed == m_speed || speed <= 0.0) {
        return;
    }
    if (m_play && m_play->started && m_running) {
        m_play->ranMs += double(m_clock.monotonicMs() - m_play->runSinceMs) * m_speed;
        m_play->runSinceMs = m_clock.monotonicMs();
    }
    m_speed = speed;
    check();
}

void PlayTracker::check()
{
    if (!m_play || m_play->counted || !m_play->started) {
        return;
    }
    if (isScrobbleDue(playedMs(), m_play->song.durationMs)) {
        m_play->counted = true;
        m_timer.stop();
        Q_EMIT playCounted(m_play->song, m_play->startedAtMs);
    }
}

void PlayTracker::end()
{
    if (!m_play) {
        return;
    }
    closeRun();
    check();
    m_play.reset();
}
} // namespace Araeplay
