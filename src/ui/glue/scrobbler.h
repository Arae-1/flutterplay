// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/offline/writequeue.h"
#include "core/scrobble/playtracker.h"
#include "core/scrobble/scrobblestore.h"

#include <QObject>
#include <QPointer>

#include <memory>

namespace Araeplay
{
class Playback;
class Session;

/// Tells the server what the user plays (scrobbling).
///
/// The rule: when the audio of a song runs, the server gets "now playing". When the song has played for at least half of
/// its length or 4 minutes, whichever is first, and the song is longer than 30 seconds, the play counts. The play goes
/// goes to the server with the time at which it started (WriteQueue): at once when online, and later when the application is offline or
/// the connection fails. A song that repeats is a new play. The "now playing" call is never kept: it is sent only when online.
/// Only the time in which the audio runs counts: a seek or a pause adds nothing.
///
/// The user can turn the whole function off ("Scrobble plays") and can turn on the private mode. With one of them, the
/// object sends no "now playing" and stores no play. The settings apply at the moment of the event: a play that counts
/// while the private mode is on is not stored, also when the mode was off at the start of the song.
/// Plays that wait in the queue still go out when one of the settings changes: they were played before.
///
/// After the server took a play, the play count of the song in the library cache goes up by one, and the lists that show it
/// read the cache again. So the weighted shuffle sees the play.
///
/// The play history: a play that counts also goes into the local history of the profile (PlayHistoryStore, the page "History") at the same
/// place and under the same conditions as the call to the server. So the rule is one rule: the time rule of PlayTracker, "Scrobble plays" on,
/// and the private mode off. The history does not wait for the server and has no queue. It also holds the plays of a group (the object
/// follows the player, and a group has its own device as player). The song is the song that the player has: a song of a group has the names of the group.
///
/// The object follows the server of the session like Playback does. The plays wait in the queue of writes of the server profile (library
/// cache). Plays that an older version kept in app.sqlite move into that queue. The playback object must be initialized, and the session
/// and the playback object must outlive this object.
class Scrobbler : public QObject
{
    Q_OBJECT
    /// Scrobble plays. On by default.
    Q_PROPERTY(bool enabled READ isEnabled WRITE setEnabled NOTIFY enabledChanged)
    /// No scrobbles while this is on.
    Q_PROPERTY(bool privateMode READ isPrivateMode WRITE setPrivateMode NOTIFY privateModeChanged)
    /// True when plays are recorded now: the function is on and the private mode is off.
    Q_PROPERTY(bool recording READ isRecording NOTIFY recordingChanged)
    /// The plays that wait for the server.
    Q_PROPERTY(int pendingCount READ pendingCount NOTIFY pendingCountChanged)
    /// The reason that plays cannot be stored, as a translated text. Empty when there is none.
    Q_PROPERTY(QString errorMessage READ errorMessage NOTIFY errorChanged)

public:
    Scrobbler(Session *session, Playback *playback, QObject *parent = nullptr);
    /// With "clock" the time of the plays comes from a clock of the caller. This is for tests.
    Scrobbler(Session *session, Playback *playback, PlayTracker::Clock clock, QObject *parent = nullptr);
    ~Scrobbler() override;

    bool isEnabled() const
    {
        return m_enabled;
    }
    void setEnabled(bool enabled);
    bool isPrivateMode() const
    {
        return m_privateMode;
    }
    void setPrivateMode(bool privateMode);
    bool isRecording() const
    {
        return m_enabled && !m_privateMode;
    }
    int pendingCount() const
    {
        return m_writes ? m_writes->pendingScrobbleCount() : 0;
    }
    QString errorMessage() const
    {
        return m_errorMessage;
    }

    /// The longest time that shutdown() waits for the answer of the server.
    static constexpr int kShutdownWaitMs = 2000;
    /// For the end of the program: stop the sends of the queue and wait for the calls in flight, at most kShutdownWaitMs. A play whose
    /// answer has not come by then is not sent again at the next start (see WriteQueue, "Plays in flight").
    void shutdown();

    /// The queue of writes of the active server. Null when no server is set up. For tests.
    WriteQueue *queue() const
    {
        return m_writes;
    }

Q_SIGNALS:
    void enabledChanged();
    void privateModeChanged();
    void recordingChanged();
    void pendingCountChanged();
    void errorChanged();

private:
    void bindServer();
    /// Move the plays that an older version stored in app.sqlite into the queue of writes. A play is removed there when the queue has it.
    void importOldPlays();
    void sendNowPlaying(const Song &song, qint64 startedAtMs);
    void recordPlay(const Song &song, qint64 startedAtMs);
    /// Write a play to the history of the library cache.
    void recordHistory(const Song &song, qint64 startedAtMs);
    /// Count one more play of a song in the library cache.
    void countPlayInCache(const QString &songId);
    void updateRunning();
    void setError(const QString &message);

    Session *m_session;
    Playback *m_playback;
    PlayTracker m_tracker;
    ScrobbleStore m_store;
    bool m_storeOpen = false;
    QPointer<WriteQueue> m_writes;
    SubsonicClient *m_client = nullptr;
    QString m_errorMessage;
    bool m_enabled = true;
    bool m_privateMode = false;
};
} // namespace Araeplay
