// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/mpvsyncplayer.h"

#include "core/player/mpvplayer.h"

namespace Araeplay
{
MpvSyncPlayer::MpvSyncPlayer(MpvPlayer &player, QObject *parent)
    : SyncPlayer(parent)
    , m_player(player)
{
    connect(&m_player, &MpvPlayer::fileLoaded, this, &SyncPlayer::loaded);
    connect(&m_player, &MpvPlayer::playbackRestarted, this, &SyncPlayer::restarted);
}

void MpvSyncPlayer::load(const QString &url, bool startPaused)
{
    m_player.load(url, startPaused);
}

void MpvSyncPlayer::seek(double seconds)
{
    m_player.seek(seconds);
}

void MpvSyncPlayer::setPaused(bool paused)
{
    m_player.setPaused(paused);
}

void MpvSyncPlayer::setSpeed(double speed)
{
    m_player.setSpeed(speed);
}

std::optional<double> MpvSyncPlayer::audioPts() const
{
    return m_player.audioPts();
}

bool MpvSyncPlayer::canSeekTo(double seconds) const
{
    return m_player.canSeekTo(seconds);
}
} // namespace Araeplay
