// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/controllersyncplayer.h"

#include "core/player/playbackcontroller.h"

#include <QtGlobal>

namespace Araeplay
{
ControllerSyncPlayer::ControllerSyncPlayer(PlaybackController &controller, QObject *parent)
    : SyncPlayer(parent)
    , m_controller(controller)
{
    connect(&m_controller, &PlaybackController::fileLoaded, this, &SyncPlayer::loaded);
    connect(&m_controller, &PlaybackController::playbackRestarted, this, &SyncPlayer::restarted);
}

void ControllerSyncPlayer::load(const QString &url, bool startPaused)
{
    Q_UNUSED(url)
    if (startPaused) {
        m_controller.localLoadPaused();
    } else {
        m_controller.localPlay();
    }
}

void ControllerSyncPlayer::seek(double seconds)
{
    m_controller.localSeek(qRound64(seconds * 1000.0));
}

void ControllerSyncPlayer::setPaused(bool paused)
{
    if (paused) {
        m_controller.localPause();
    } else {
        m_controller.localPlay();
    }
}

void ControllerSyncPlayer::setSpeed(double speed)
{
    m_controller.setSyncSpeed(speed);
}

std::optional<double> ControllerSyncPlayer::audioPts() const
{
    return m_controller.audioPts();
}

bool ControllerSyncPlayer::canSeekTo(double seconds) const
{
    return m_controller.canSeekTo(qRound64(seconds * 1000.0));
}

std::optional<double> ControllerSyncPlayer::reloadStart(double seconds) const
{
    const std::optional<qint64> startMs = m_controller.reloadStartMs(qRound64(seconds * 1000.0));
    return startMs ? std::optional<double>(double(*startMs) / 1000.0) : std::nullopt;
}
} // namespace Araeplay
