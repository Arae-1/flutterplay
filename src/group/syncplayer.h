// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QObject>
#include <QString>

#include <optional>

namespace Araeplay
{
/// The player that SyncHost and SyncGuest drive. It has the few functions that the sync logic needs.
///
/// MpvSyncPlayer wraps an MpvPlayer. ControllerSyncPlayer wraps a PlaybackController.
class SyncPlayer : public QObject
{
    Q_OBJECT

public:
    using QObject::QObject;

    /// Replace the current file with the file at @p url. The file starts to play, or it is held paused.
    virtual void load(const QString &url, bool startPaused) = 0;
    /// Seek to an exact position in the current file.
    virtual void seek(double seconds) = 0;
    virtual void setPaused(bool paused) = 0;
    /// Set the playback speed. The pitch stays the same.
    virtual void setSpeed(double speed) = 0;
    /// The audio position in seconds, including the delay of the audio driver. No value when no audio plays.
    virtual std::optional<double> audioPts() const = 0;
    /// True when a seek to this position works now. A stream of a transcoder cannot seek to a position that the player has not read
    /// yet: the player drops such a seek and sends no event. SyncGuest does not seek then, and waits for the data.
    /// The default is true: a player that always seeks.
    virtual bool canSeekTo(double seconds) const
    {
        Q_UNUSED(seconds)
        return true;
    }

Q_SIGNALS:
    /// The file is ready to play. Seeking is possible.
    void loaded();
    /// A seek, or a start after a load, is finished and the audio plays again from the new position.
    void restarted();
};
} // namespace Araeplay
