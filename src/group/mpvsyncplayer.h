// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "group/syncplayer.h"

namespace Araeplay
{
class MpvPlayer;

/// A SyncPlayer that drives an MpvPlayer directly. The MpvPlayer must stay valid as long as this object exists.
class MpvSyncPlayer : public SyncPlayer
{
    Q_OBJECT

public:
    explicit MpvSyncPlayer(MpvPlayer &player, QObject *parent = nullptr);

    void load(const QString &url, bool startPaused) override;
    void seek(double seconds) override;
    void setPaused(bool paused) override;
    void setSpeed(double speed) override;
    std::optional<double> audioPts() const override;
    bool canSeekTo(double seconds) const override;

private:
    MpvPlayer &m_player;
};
} // namespace Araeplay
