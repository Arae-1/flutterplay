// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/scrobbler.h"

#include "core/library/libraryservice.h"
#include "ui/glue/playback.h"
#include "ui/glue/session.h"

#include <KLocalizedString>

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
    m_queue.reset();
    m_client = client;
    setError({});
    Q_EMIT pendingCountChanged();
    if (!client) {
        return;
    }
    if (!m_storeOpen) {
        m_storeOpen = m_store.open(m_session->dataDirectory() + QLatin1String("/app.sqlite"));
    }
    if (!m_storeOpen) {
        setError(i18nc("@info", "Plays cannot be saved for the server: %1", m_store.lastError()));
        return;
    }

    m_queue = std::make_unique<ScrobbleQueue>(&m_store, client, m_session->profileId());
    connect(m_queue.get(), &ScrobbleQueue::pendingChanged, this, &Scrobbler::pendingCountChanged);
    connect(m_queue.get(), &ScrobbleQueue::submitted, this, [this](const QString &songId) {
        countPlayInCache(songId);
    });
    connect(m_queue.get(), &ScrobbleQueue::storageFailed, this, [this](const QString &message) {
        setError(i18nc("@info", "Plays cannot be saved for the server: %1", message));
    });
    Q_EMIT pendingCountChanged();
    // The plays of an earlier run go out now.
    m_queue->flush();
}

void Scrobbler::sendNowPlaying(const Song &song, qint64 startedAtMs)
{
    if (!isRecording() || !m_client) {
        return;
    }
    // The server shows the song as "now playing". A failed call is not worth a retry: the next song replaces it.
    m_client->scrobble(song.id, startedAtMs, false, this, [](ApiResult<Nothing>) {});
}

void Scrobbler::recordPlay(const Song &song, qint64 startedAtMs)
{
    if (isRecording() && m_queue) {
        m_queue->enqueue(song.id, startedAtMs);
    }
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
