// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "group/syncplayer.h"

namespace Araeplay
{
class PlaybackController;

/// A SyncPlayer that drives a PlaybackController through its local functions. They bypass the transport delegate.
///
/// The controller picks the file itself: load() loads the current song of its queue, with the address of the stream address function
/// of the controller. The address argument is not used. The owner makes the song current before it calls load().
/// The position of the player is the position in the song, also for a stream that the server starts at an offset (see
/// PlaybackController::reloadStartMs()).
/// The position of a seek is rounded to a millisecond, because the controller seeks in milliseconds.
/// The PlaybackController must stay valid as long as this object exists.
class ControllerSyncPlayer : public SyncPlayer
{
    Q_OBJECT

public:
    explicit ControllerSyncPlayer(PlaybackController &controller, QObject *parent = nullptr);

    void load(const QString &url, bool startPaused) override;
    void seek(double seconds) override;
    void setPaused(bool paused) override;
    void setSpeed(double speed) override;
    std::optional<double> audioPts() const override;
    bool canSeekTo(double seconds) const override;
    std::optional<double> reloadStart(double seconds) const override;

private:
    PlaybackController &m_controller;
};
} // namespace Araeplay
