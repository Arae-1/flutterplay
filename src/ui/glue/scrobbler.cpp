// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/scrobbler.h"

#include "core/library/libraryservice.h"
#include "core/library/playhistorystore.h"
#include "ui/glue/playback.h"
#include "ui/glue/session.h"

#include <KLocalizedString>

#include <QEventLoop>
#include <QTimer>

namespace Araeplay
{
Scrobbler::Scrobbler(Session *session, Playback *playback, QObject *parent)
    : Scrobbler(session, playback, PlayTracker::Clock::system(), parent)
{
}

Scrobbler::Scrobbler(Session *session, Playback *playback, PlayTracker::Clock clock, QObject *parent)
    : QObject(parent)
    , m_session(session)
    , m_playback(playback)
    , m_tracker(std::move(clock))
{
    PlaybackController *controller = m_playback->controller();
    connect(controller, &PlaybackController::playBegan, &m_tracker, &PlayTracker::begin);
    connect(controller, &PlaybackController::playEnded, &m_tracker, &PlayTracker::end);
    connect(controller, &PlaybackController::playingChanged, this, &Scrobbler::updateRunning);
    connect(controller, &PlaybackController::loadingChanged, this, &Scrobbler::updateRunning);
    connect(controller, &PlaybackController::engineSpeedChanged, &m_tracker, &PlayTracker::setSpeed);
    m_tracker.setSpeed(controller->engineSpeed());
    connect(&m_tracker, &PlayTracker::playStarted, this, &Scrobbler::sendNowPlaying);
    connect(&m_tracker, &PlayTracker::playCounted, this, &Scrobbler::recordPlay);
    connect(m_session, &Session::libraryChanged, this, &Scrobbler::bindServer);
    updateRunning();
    bindServer();
}

Scrobbler::~Scrobbler() = default;

void Scrobbler::updateRunning()
{
    // The audio runs when the user wants it and the player has loaded the file.
    const PlaybackController *controller = m_playback->controller();
    m_tracker.setRunning(controller->isPlaying() && !controller->isLoading());
}

void Scrobbler::shutdown()
{
    if (!m_writes) {
        return;
    }
    m_writes->closeForQuit();
    if (m_writes->scrobblesInFlight() == 0) {
        return;
    }
    QEventLoop loop;
    QTimer::singleShot(kShutdownWaitMs, Qt::PreciseTimer, &loop, &QEventLoop::quit);
    connect(m_writes, &WriteQueue::scrobblesSettled, &loop, &QEventLoop::quit);
    loop.exec();
}

void Scrobbler::setEnabled(bool enabled)
{
    if (m_enabled != enabled) {
        const bool wasRecording = isRecording();
        m_enabled = enabled;
        Q_EMIT enabledChanged();
        if (wasRecording != isRecording()) {
            Q_EMIT recordingChanged();
        }
    }
}

void Scrobbler::setPrivateMode(bool privateMode)
{
    if (m_privateMode != privateMode) {
        const bool wasRecording = isRecording();
        m_privateMode = privateMode;
        Q_EMIT privateModeChanged();
        if (wasRecording != isRecording()) {
            Q_EMIT recordingChanged();
        }
    }
}

void Scrobbler::setError(const QString &message)
{
    if (m_errorMessage != message) {
        m_errorMessage = message;
        Q_EMIT errorChanged();
    }
}

void Scrobbler::bindServer()
{
    SubsonicClient *client = m_session->subsonic();
    if (client == m_client) {
        return;
    }
    if (m_writes) {
        m_writes->disconnect(this);
    }
    m_writes = nullptr;
    m_client = client;
    setError({});
    Q_EMIT pendingCountChanged();
    if (!client) {
        return;
    }
    m_writes = m_session->writeQueue();
    connect(m_writes, &WriteQueue::pendingChanged, this, &Scrobbler::pendingCountChanged);
    connect(m_writes, &WriteQueue::scrobbleSubmitted, this, [this](const QString &songId) {
        countPlayInCache(songId);
    });
    connect(m_writes, &WriteQueue::storageFailed, this, [this](const QString &message) {
        setError(i18nc("@info", "Plays cannot be saved for the server: %1", message));
    });
    Q_EMIT pendingCountChanged();
    importOldPlays();
}

void Scrobbler::importOldPlays()
{
    if (!m_storeOpen) {
        m_storeOpen = m_store.open(m_session->dataDirectory() + QLatin1String("/app.sqlite"));
    }
    if (!m_storeOpen) {
        setError(i18nc("@info", "Plays cannot be saved for the server: %1", m_store.lastError()));
        return;
    }
    // A play stays in the old store until the queue of writes has it. A stop between the two steps gives the play twice to the
    // queue at the next start, and the queue keeps one play for a song and a time.
    const QString profileId = m_session->profileId();
    const QList<PendingScrobble> old = m_store.pending(profileId, 100'000);
    if (old.isEmpty()) {
        return;
    }
    QList<WriteQueue::Play> plays;
    for (const PendingScrobble &play : old) {
        plays.append({play.songId, play.playedAtMs});
    }
    m_writes->adoptScrobbles(plays, this, [this, old, writes = m_writes](bool stored) {
        if (!stored || writes != m_writes) {
            return;
        }
        for (const PendingScrobble &play : old) {
            m_store.remove(play.id);
        }
    });
}

void Scrobbler::sendNowPlaying(const Song &song, qint64 startedAtMs)
{
    // The call is never kept for later. Offline, the next song replaces it anyway.
    if (song.isRadio() || !isRecording() || !m_client || m_session->offlineMode()->isOffline()) {
        return;
    }
    // The server shows the song as "now playing". A failed call is not worth a retry: the next song replaces it.
    m_client->scrobble(song.id, startedAtMs, false, this, [](ApiResult<Nothing>) {});
}

void Scrobbler::recordPlay(const Song &song, qint64 startedAtMs)
{
    if (song.isRadio() || !isRecording()) {
        return;
    }
    recordHistory(song, startedAtMs);
    if (m_writes) {
        m_writes->scrobble(song.id, startedAtMs, this, [](ApiResult<Nothing>) {});
    }
}

void Scrobbler::recordHistory(const Song &song, qint64 startedAtMs)
{
    LibraryService *library = m_session->library();
    if (!library) {
        return;
    }
    library->run<bool>(
        [song, startedAtMs](LibraryStore &store) {
            return PlayHistoryStore(store).add(song, startedAtMs);
        },
        this,
        [library](bool) {
            // The page of the history reads the cache again.
            library->notifyChanged();
        });
}

void Scrobbler::countPlayInCache(const QString &songId)
{
    LibraryService *library = m_session->library();
    if (!library) {
        return;
    }
    library->run<bool>(
        [songId](LibraryStore &store) {
            return store.addSongPlay(songId);
        },
        this,
        [library](bool) {
            library->notifyChanged();
        });
}
} // namespace Araeplay
