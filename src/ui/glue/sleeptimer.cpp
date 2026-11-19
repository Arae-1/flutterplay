// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/sleeptimer.h"

#include "core/player/mpvplayer.h"
#include "core/player/playbackcontroller.h"
#include "core/queue/playbackmodes.h"
#include "core/queue/playqueuemodel.h"
#include "group/groupplayback.h"
#include "ui/glue/playback.h"

#include <KLocalizedString>

#include <QScopedValueRollback>

#include <algorithm>

namespace Araeplay
{
namespace
{
/// The time between two steps of the fade.
constexpr std::chrono::milliseconds kFadeStep{50};
/// The most time between two steps while the timer waits.
constexpr std::chrono::milliseconds kSecond{1000};
} // namespace

SleepTimer::SleepTimer(Playback *playback, QObject *parent)
    : QObject(parent)
    , m_controller(playback->controller())
    , m_queue(playback->queue())
    , m_modes(playback->queue()->modes())
    , m_group(playback->group())
{
    m_tick.setSingleShot(true);
    connect(&m_tick, &QTimer::timeout, this, &SleepTimer::tick);
    m_restoreTimer.setSingleShot(true);
    m_restoreTimer.setInterval(kRestoreDelay);
    connect(&m_restoreTimer, &QTimer::timeout, this, &SleepTimer::restoreVolume);

    connect(m_controller, &PlaybackController::playingChanged, this, [this]() {
        if (m_controller->isPlaying()) {
            // A play of the user ends the wait after the pause.
            if (m_volumeLowered && !m_fading) {
                restoreVolume();
            }
        } else if (m_fading) {
            // The user stopped the audio in the fade. The timer has nothing more to do.
            finish(false);
        }
    });
    // A change of the queue can change the song that ends the scope of the end modes.
    for (auto signal : {&PlayQueueModel::currentSongChanged, &PlayQueueModel::contentChanged, &PlayQueueModel::shuffleChanged, &PlayQueueModel::repeatChanged,
                        &PlayQueueModel::playableChanged}) {
        connect(m_queue, signal, this, &SleepTimer::rearm);
    }
    connect(m_modes, &PlaybackModes::stopAfterCurrentChanged, this, &SleepTimer::handleStopFlagChanged);
    if (m_group) {
        connect(m_group, &GroupPlayback::inGroupChanged, this, &SleepTimer::handleGroupChanged);
        connect(m_group, &GroupPlayback::canControlChanged, this, &SleepTimer::handleGroupChanged);
    }
}

SleepTimer::~SleepTimer()
{
    // The volume of the player must not stay low.
    if (m_volumeLowered) {
        restoreVolume();
    }
}

QString SleepTimer::remainingText() const
{
    if (m_mode != Time) {
        return {};
    }
    const int hours = m_remainingSeconds / 3600;
    const int minutes = (m_remainingSeconds / 60) % 60;
    const int seconds = m_remainingSeconds % 60;
    if (hours > 0) {
        return QStringLiteral("%1:%2:%3").arg(hours).arg(minutes, 2, 10, QLatin1Char('0')).arg(seconds, 2, 10, QLatin1Char('0'));
    }
    return QStringLiteral("%1:%2").arg(minutes).arg(seconds, 2, 10, QLatin1Char('0'));
}

QString SleepTimer::badgeText() const
{
    if (m_mode != Time) {
        return {};
    }
    if (m_remainingSeconds >= 3600) {
        const int minutes = (m_remainingSeconds % 3600 + 59) / 60;
        const int hours = m_remainingSeconds / 3600 + minutes / 60;
        return i18nc("@label very short: hours and minutes that are left, for a small badge", "%1h%2", hours, QStringLiteral("%1").arg(minutes % 60, 2, 10, QLatin1Char('0')));
    }
    if (m_remainingSeconds >= 60) {
        return i18nc("@label very short: minutes that are left, for a small badge", "%1m", (m_remainingSeconds + 59) / 60);
    }
    return i18nc("@label very short: seconds that are left, for a small badge", "%1s", m_remainingSeconds);
}

QString SleepTimer::statusText() const
{
    switch (m_mode) {
    case Off:
        return {};
    case Time:
        return i18nc("@info:tooltip %1 is the time that is left", "Sleep timer: %1 left", remainingText());
    case EndOfSong:
        return i18nc("@info:tooltip", "Sleep timer: stops at the end of the song");
    case EndOfAlbum:
        return i18nc("@info:tooltip", "Sleep timer: stops at the end of the album");
    case EndOfQueue:
        return i18nc("@info:tooltip", "Sleep timer: stops at the end of the queue");
    }
    return {};
}

bool SleepTimer::timeAvailable() const
{
    return !m_group || !m_group->inGroup() || m_group->canControl();
}

bool SleepTimer::endAvailable() const
{
    return !m_group || !m_group->inGroup();
}

void SleepTimer::setVolumeSink(std::function<void(double)> sink)
{
    m_setOutputVolume = std::move(sink);
}

void SleepTimer::setFadeDuration(std::chrono::milliseconds fade)
{
    if (fade.count() >= 0 && fade <= kFade) {
        m_fadeLength = fade;
    }
}

void SleepTimer::startMinutes(int minutes)
{
    minutes = std::clamp(minutes, kMinMinutes, kMaxMinutes);
    if (!timeAvailable()) {
        return;
    }
    if (minutes != m_lastMinutes) {
        m_lastMinutes = minutes;
        Q_EMIT lastMinutesChanged();
    }
    start(std::chrono::minutes(minutes));
}

void SleepTimer::start(std::chrono::milliseconds length)
{
    if (length.count() <= 0 || !timeAvailable()) {
        return;
    }
    reset();
    m_length = length;
    m_clock.start();
    setMode(Time);
    tick();
}

void SleepTimer::startAtEnd(Mode mode)
{
    if ((mode != EndOfSong && mode != EndOfAlbum && mode != EndOfQueue) || !endAvailable()) {
        return;
    }
    reset();
    setMode(mode);
    rearm();
}

void SleepTimer::cancel()
{
    reset();
}

void SleepTimer::toggle()
{
    if (isActive()) {
        cancel();
    } else {
        startMinutes(m_lastMinutes);
    }
}

void SleepTimer::tick()
{
    if (m_mode != Time) {
        return;
    }
    const std::chrono::milliseconds remaining = m_length - std::chrono::milliseconds(m_clock.elapsed());
    if (remaining.count() <= 0) {
        finish(true);
        return;
    }
    setRemainingSeconds(static_cast<int>((remaining.count() + 999) / 1000));

    // The fade has no use while nothing plays. The timer still ends at its time.
    if (remaining <= m_fadeLength && m_controller->isPlaying()) {
        setFading(true);
        applyVolume(static_cast<double>(remaining.count()) / static_cast<double>(m_fadeLength.count()));
        m_tick.start(std::min(kFadeStep, remaining));
        return;
    }
    // Wake up at the next second of the display, and at the start of the fade.
    std::chrono::milliseconds next{(remaining.count() - 1) % 1000 + 1};
    if (remaining > m_fadeLength) {
        next = std::min(next, remaining - m_fadeLength);
    }
    m_tick.start(std::min(next, kSecond));
}

void SleepTimer::finish(bool pause)
{
    const bool wasTime = m_mode == Time;
    m_tick.stop();
    disarm();
    const bool lowered = m_volumeLowered;
    setFading(false);
    setRemainingSeconds(0);
    setMode(Off);
    if (pause && wasTime && m_controller->isPlaying()) {
        // The volume stays low until the audio has stopped.
        m_controller->pause();
        if (lowered) {
            m_restoreTimer.start();
        }
    } else if (lowered) {
        restoreVolume();
    }
    Q_EMIT finished();
}

void SleepTimer::reset()
{
    m_tick.stop();
    disarm();
    setFading(false);
    setRemainingSeconds(0);
    if (m_volumeLowered) {
        restoreVolume();
    }
    setMode(Off);
}

void SleepTimer::setMode(Mode mode)
{
    if (m_mode != mode) {
        m_mode = mode;
        Q_EMIT modeChanged();
        Q_EMIT remainingChanged();
    }
}

void SleepTimer::setFading(bool fading)
{
    if (m_fading != fading) {
        m_fading = fading;
        Q_EMIT fadingChanged();
    }
}

void SleepTimer::setRemainingSeconds(int seconds)
{
    if (m_remainingSeconds != seconds) {
        m_remainingSeconds = seconds;
        Q_EMIT remainingChanged();
    }
}

void SleepTimer::applyVolume(double factor)
{
    m_restoreTimer.stop();
    m_volumeLowered = true;
    const double clamped = std::clamp(factor, 0.0, 1.0);
    if (m_setOutputVolume) {
        m_setOutputVolume(m_controller->volume() * clamped);
    } else {
        m_controller->setVolumeScale(clamped);
    }
}

void SleepTimer::restoreVolume()
{
    m_restoreTimer.stop();
    m_volumeLowered = false;
    if (m_setOutputVolume) {
        m_setOutputVolume(m_controller->volume());
    } else {
        m_controller->setVolumeScale(1.0);
    }
}

bool SleepTimer::endsScope() const
{
    if (m_mode == EndOfSong) {
        return true;
    }
    // The next song that can play, in the order of the play.
    int next = -1;
    for (const int row : m_queue->upcomingRows()) {
        if (m_queue->isPlayable(row)) {
            next = row;
            break;
        }
    }
    if (next < 0) {
        return true;
    }
    if (m_mode == EndOfQueue) {
        return false;
    }
    // A song with no album id is its own scope.
    const QString album = m_queue->currentSong().albumId;
    return album.isEmpty() || m_queue->songAt(next).albumId != album;
}

void SleepTimer::rearm()
{
    if (m_mode != EndOfSong && m_mode != EndOfAlbum && m_mode != EndOfQueue) {
        return;
    }
    QScopedValueRollback arming(m_arming, true);
    if (m_queue->currentIndex() >= 0 && endsScope()) {
        m_armed = true;
        m_modes->setStopAfterCurrent(true);
    } else if (m_armed) {
        m_armed = false;
        m_modes->setStopAfterCurrent(false);
    }
}

void SleepTimer::disarm()
{
    if (m_armed) {
        QScopedValueRollback arming(m_arming, true);
        m_armed = false;
        m_modes->setStopAfterCurrent(false);
    }
}

void SleepTimer::handleStopFlagChanged()
{
    if (m_arming || !m_armed || m_modes->stopAfterCurrent()) {
        return;
    }
    // The controller has stopped at the end of the song, or the user cleared the mode. The timer has no more work in both cases.
    m_armed = false;
    finish(false);
}

void SleepTimer::handleGroupChanged()
{
    Q_EMIT availabilityChanged();
    if (m_mode != Off && ((m_mode == Time && !timeAvailable()) || (m_mode != Time && !endAvailable()))) {
        reset();
    }
}
} // namespace Araeplay
