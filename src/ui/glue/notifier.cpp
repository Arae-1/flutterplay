// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/notifier.h"

#include "core/library/coverartcache.h"
#include "core/player/playbackcontroller.h"
#include "core/queue/starttrace.h"
#include "ui/glue/annotations.h"
#include "ui/glue/appsettings.h"
#include "ui/glue/imagedecodejob.h"
#include "ui/glue/playback.h"
#include "ui/glue/session.h"
#include "ui/glue/windowstate.h"

#include <KLocalizedString>

#include <chrono>

namespace Araeplay
{
namespace
{
/// The size of the cover that is requested. It is the size that MPRIS uses, so the cache shares the file.
constexpr int kCoverRequestSize = 512;
/// The size of the cover in the notification, in pixels.
constexpr int kCoverShownSize = 128;

qint64 steadyMilliseconds()
{
    using namespace std::chrono;
    return duration_cast<milliseconds>(steady_clock::now().time_since_epoch()).count();
}

/// "Artist - Album", or the one part that the song has.
QString detailsOf(const Song &song)
{
    QStringList parts;
    for (const QString &part : {song.artistName, song.albumName}) {
        if (!part.isEmpty()) {
            parts.append(part);
        }
    }
    return parts.join(QStringLiteral(" - "));
}
} // namespace

Notifier::Notifier(Playback *playback,
                   Session *session,
                   Annotations *annotations,
                   const AppSettings *settings,
                   const WindowState *window,
                   std::unique_ptr<NotificationSender> sender,
                   QObject *parent)
    : QObject(parent)
    , m_session(session)
    , m_controller(playback->controller())
    , m_settings(settings)
    , m_window(window)
    , m_sender(std::move(sender))
    , m_clock(steadyMilliseconds)
{
    m_coverTimer.setSingleShot(true);
    m_coverTimer.setInterval(kCoverWaitMs);
    connect(&m_coverTimer, &QTimer::timeout, this, [this]() {
        ++m_songRequest; // A cover that comes later is dropped.
        sendSong(m_pendingSong, QImage());
    });

    m_lastSongId = m_controller->currentSongVariant().value<Song>().id;
    connect(m_controller, &PlaybackController::playBegan, this, &Notifier::handlePlayBegan);
    // A song that becomes current without audio (the restore of the queue, a step while paused) is known. Its later play is no news.
    connect(m_controller, &PlaybackController::currentSongChanged, this, [this]() {
        if (!m_controller->isPlaying()) {
            m_lastSongId = m_controller->currentSongVariant().value<Song>().id;
        }
    });

    connect(playback, &Playback::errorChanged, this, [this, playback]() {
        if (!playback->errorMessage().isEmpty()) {
            reportError(i18nc("@title:notification", "Playback failed"), playback->errorMessage());
        }
    });
    connect(annotations, &Annotations::errorChanged, this, [this, annotations]() {
        if (!annotations->errorMessage().isEmpty()) {
            reportError(i18nc("@title:notification", "The change was not saved"), annotations->errorMessage());
        }
    });
    connect(session, &Session::syncErrorChanged, this, [this]() {
        if (!m_session->syncError().isEmpty()) {
            reportError(i18nc("@title:notification", "The server did not answer"), m_session->syncError());
        }
    });
}

Notifier::~Notifier() = default;

void Notifier::setClock(Clock clock)
{
    m_clock = std::move(clock);
}

void Notifier::handlePlayBegan(const Song &song)
{
    if (song.id == m_lastSongId) {
        return;
    }
    m_lastSongId = song.id;
    if (!m_settings->notifyOnSongChange() || m_window->isActive()) {
        return;
    }

    const quint64 request = ++m_songRequest;
    CoverArtCache *cache = m_session->coverArtCache();
    if (!cache || song.coverArtKey().isEmpty()) {
        m_coverTimer.stop();
        sendSong(song, QImage());
        return;
    }
    m_pendingSong = song;
    m_coverTimer.start();
    cache->request(song.coverArtKey(), kCoverRequestSize, this, [this, request](ApiResult<QByteArray> result) {
        if (request != m_songRequest) {
            return;
        }
        if (!result.ok()) {
            m_coverTimer.stop();
            sendSong(m_pendingSong, QImage());
            return;
        }
        // The decoding and the scaling take long on a slow machine. They run on a thread of the pool. The timer of the wait for the
        // cover keeps running, so a slow job does not hold the notification.
        auto *job = new ImageDecodeJob(result.value(), kCoverShownSize);
        connect(
            job,
            &ImageDecodeJob::decoded,
            this,
            [this, request](const QImage &cover) {
                if (request != m_songRequest) {
                    return;
                }
                m_coverTimer.stop();
                sendSong(m_pendingSong, cover);
            },
            Qt::QueuedConnection);
        job->start();
    });
}

void Notifier::sendSong(const Song &song, const QImage &cover)
{
    m_sender->send(NotificationSender::Kind::Song, song.title, detailsOf(song), cover);
    StartTrace::step(StartTrace::Step::NotificationSent);
}

void Notifier::reportError(const QString &title, const QString &message)
{
    const qint64 now = m_clock();
    // The list holds only the errors of the last interval.
    for (auto it = m_errorTimes.begin(); it != m_errorTimes.end();) {
        it = now - it.value() >= kErrorIntervalMs ? m_errorTimes.erase(it) : std::next(it);
    }
    const QString key = title + QLatin1Char('\n') + message;
    if (m_errorTimes.contains(key)) {
        return;
    }
    m_errorTimes.insert(key, now);
    m_sender->send(NotificationSender::Kind::Error, title, message, QImage());
}
} // namespace Araeplay
