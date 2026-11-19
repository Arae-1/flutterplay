// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/discord/presenceobserver.h"

#include "core/player/playbackcontroller.h"
#include "core/queue/playqueuemodel.h"

#include <QDateTime>

#include <cmath>

namespace Araeplay
{
namespace
{
double quantized(double speed)
{
    return std::round(speed * 100.0) / 100.0;
}
} // namespace

PresenceObserver::PresenceObserver(PlaybackController *controller, QObject *parent)
    : QObject(parent)
    , m_controller(controller)
    , m_client(this)
    , m_clock([]() {
        return QDateTime::currentMSecsSinceEpoch();
    })
{
    m_timer.setSingleShot(true);
    m_timer.setInterval(500);
    connect(&m_timer, &QTimer::timeout, this, &PresenceObserver::update);

    connect(controller, &PlaybackController::playBegan, this, [this]() {
        m_played = true;
        schedule();
    });
    connect(controller, &PlaybackController::playEnded, this, [this]() {
        m_played = false;
        schedule();
    });
    connect(controller, &PlaybackController::playingChanged, this, &PresenceObserver::schedule);
    connect(controller, &PlaybackController::seeked, this, &PresenceObserver::schedule);
    connect(controller, &PlaybackController::currentSongChanged, this, &PresenceObserver::schedule);
    connect(controller, &PlaybackController::durationChanged, this, &PresenceObserver::schedule);
    // The speed of a group moves a little all the time. Only a change of two decimals counts.
    connect(controller, &PlaybackController::engineSpeedChanged, this, [this](double speed) {
        if (quantized(speed) != m_speed) {
            schedule();
        }
    });
}

void PresenceObserver::setDebounceMs(int ms)
{
    m_timer.setInterval(ms);
}

void PresenceObserver::setClock(std::function<qint64()> clock)
{
    m_clock = std::move(clock);
}

void PresenceObserver::setSettings(const PresenceSettings &settings)
{
    m_settings = settings;
    if (!settings.enabled || !settings.canEnable()) {
        m_timer.stop();
        m_client.stop();
        return;
    }
    m_client.start(settings.applicationId);
    schedule();
}

void PresenceObserver::shutdown()
{
    m_timer.stop();
    m_client.stop();
}

TrackInfo PresenceObserver::trackFromSong(const Song &song)
{
    TrackInfo track;
    track.title = song.title;
    track.artist = song.artistName;
    track.album = song.albumName;
    track.genre = song.genre;
    track.year = song.year;
    track.trackNumber = song.trackNumber;
    track.durationMs = song.durationMs;
    return track;
}

std::optional<TrackInfo> PresenceObserver::loadedTrack() const
{
    if (!m_controller->hasSong()) {
        return std::nullopt;
    }
    TrackInfo track = trackFromSong(m_controller->queue()->currentSong());
    if (m_controller->durationMs() > 0) {
        track.durationMs = m_controller->durationMs();
    }
    return track;
}

double PresenceObserver::currentSpeed() const
{
    return quantized(m_controller->engineSpeed());
}

PresenceState PresenceObserver::currentState() const
{
    PresenceState state;
    const std::optional<TrackInfo> track = loadedTrack();
    if (!m_played || !track) {
        return state;
    }
    state.kind = m_controller->isPlaying() ? PresenceState::Kind::Playing : PresenceState::Kind::Paused;
    state.track = *track;
    state.positionMs = m_controller->positionMs();
    state.speed = currentSpeed();
    return state;
}

void PresenceObserver::schedule()
{
    if (m_client.state() != DiscordClient::State::Stopped) {
        m_timer.start();
    }
}

void PresenceObserver::update()
{
    const PresenceState state = currentState();
    m_speed = state.speed;
    m_client.setActivity(buildActivity(m_settings, state, m_clock()));
}
} // namespace Araeplay
