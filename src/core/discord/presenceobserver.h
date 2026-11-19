// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/discord/discordclient.h"
#include "core/discord/presenceactivity.h"

#include <QObject>
#include <QTimer>

#include <functional>

namespace Araeplay
{
class PlaybackController;
struct Song;

/// Keeps the activity of Discord equal to the playback of a controller.
///
/// The object builds the activity from the state of the controller (the song, playing or paused, the position, and the speed) and gives it to its
/// DiscordClient. The state is read some time after the last event (the delay, see setDebounceMs()): a burst of events, such as a seek with a slider, gives one
/// update. The timestamps are absolute times, so a delay does not make them wrong.
///
/// The activity shows from the start of a play until the play ends (stop, end of the queue). A song that the application only loads paused, for
/// example at the start with a restored queue, shows nothing.
///
/// While the settings are off, or hold no valid application ID, the client is stopped: no connection is made. The group playback needs no
/// special case: its songs play on the same controller.
class PresenceObserver : public QObject
{
    Q_OBJECT

public:
    /// The controller must outlive the object.
    explicit PresenceObserver(PlaybackController *controller, QObject *parent = nullptr);

    const PresenceSettings &settings() const
    {
        return m_settings;
    }
    /// Use the settings. A change of "enabled" or of the application ID starts or stops the client.
    void setSettings(const PresenceSettings &settings);

    DiscordClient *client()
    {
        return &m_client;
    }
    const DiscordClient *client() const
    {
        return &m_client;
    }

    /// Remove the activity and close the connection, at once. Call this before the application quits.
    void shutdown();

    /// The state of the playback as the activity sees it now.
    PresenceState currentState() const;

    /// The song that the controller holds now (it plays, it is paused, or the application restored it), with the real duration.
    /// Empty when the controller holds no song. The settings page uses this for its previews.
    std::optional<TrackInfo> loadedTrack() const;
    /// The speed of the playback with two decimals.
    double currentSpeed() const;
    /// The values of the placeholders for a song.
    static TrackInfo trackFromSong(const Song &song);

    /// The time between the last event and the update. The default is 500 ms.
    void setDebounceMs(int ms);
    /// The Unix time in milliseconds. The default is the system clock. A test sets its own.
    void setClock(std::function<qint64()> clock);

private:
    void schedule();
    void update();

    PlaybackController *m_controller;
    PresenceSettings m_settings;
    DiscordClient m_client;
    QTimer m_timer;
    std::function<qint64()> m_clock;
    /// True from the start of a play until it ends.
    bool m_played = false;
    /// The speed that the last update used, with two decimals.
    double m_speed = 1.0;
};
} // namespace Araeplay
