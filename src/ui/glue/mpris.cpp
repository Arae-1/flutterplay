// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/mpris.h"

#include "core/library/coverartcache.h"
#include "ui/glue/playback.h"
#include "ui/glue/session.h"

#include <QDBusObjectPath>
#include <QFileInfo>
#include <QUrl>

#include <algorithm>

namespace Araeplay
{
namespace
{
// The size of the cover that MPRIS clients get. It is one of the sizes of CoverArtImageProvider, so the cache shares the file.
constexpr int kCoverSize = 512;
constexpr double kMaxRating = 5.0;

QVariantMap withTrackId(QVariantMap map, const QString &path)
{
    map.insert(QStringLiteral("mpris:trackid"), QVariant::fromValue(QDBusObjectPath(path)));
    return map;
}
} // namespace

Mpris::Mpris(Playback *playback, Session *session, QObject *parent)
    : QObject(parent)
    , m_controller(playback->controller())
    , m_queue(playback->queue())
    , m_session(session)
{
    m_noticeTimer.setSingleShot(true);
    m_noticeTimer.setInterval(0);
    connect(&m_noticeTimer, &QTimer::timeout, this, &Mpris::sendNotice);

    connect(m_controller, &PlaybackController::playingChanged, this, &Mpris::scheduleNotice);
    connect(m_controller, &PlaybackController::hasNextChanged, this, &Mpris::scheduleNotice);
    connect(m_controller, &PlaybackController::volumeChanged, this, &Mpris::scheduleNotice);
    connect(m_controller, &PlaybackController::speedChanged, this, &Mpris::scheduleNotice);
    connect(m_controller, &PlaybackController::speedLockedChanged, this, &Mpris::scheduleNotice);
    connect(m_controller, &PlaybackController::durationChanged, this, &Mpris::scheduleNotice);
    connect(m_controller, &PlaybackController::currentSongInfoChanged, this, [this]() {
        fetchCover();
        scheduleNotice();
    });
    // The controller counts the position all the time. While the audio does not run, the position tells "Paused" from "Stopped".
    connect(m_controller, &PlaybackController::positionChanged, this, [this]() {
        if (!m_controller->isPlaying()) {
            scheduleNotice();
        }
    });
    connect(m_controller, &PlaybackController::seeked, this, [this](qint64 positionMs) {
        Q_EMIT seeked(positionMs * 1000);
    });
    connect(m_queue, &PlayQueueModel::repeatChanged, this, &Mpris::scheduleNotice);
    connect(m_queue, &PlayQueueModel::shuffleChanged, this, &Mpris::scheduleNotice);
    connect(m_queue, &PlayQueueModel::currentSongChanged, this, &Mpris::scheduleNotice);

    fetchCover();
    m_sent = snapshot();
}

QString Mpris::noTrackPath()
{
    return QStringLiteral("/org/mpris/MediaPlayer2/TrackList/NoTrack");
}

QString Mpris::trackPath(quint64 entryId)
{
    return QStringLiteral("/local/arae/araeplay/track/%1").arg(entryId);
}

QString Mpris::playbackStatus() const
{
    if (!m_controller->hasSong()) {
        return QStringLiteral("Stopped");
    }
    if (m_controller->isPlaying()) {
        return QStringLiteral("Playing");
    }
    // The controller has no state "stopped". A stop goes to the start of the song, so the start tells a stop from a pause.
    return m_controller->positionMs() > 0 ? QStringLiteral("Paused") : QStringLiteral("Stopped");
}

QString Mpris::loopStatus() const
{
    switch (m_queue->repeat()) {
    case PlayQueueModel::RepeatOne:
        return QStringLiteral("Track");
    case PlayQueueModel::RepeatAll:
        return QStringLiteral("Playlist");
    case PlayQueueModel::RepeatOff:
        break;
    }
    return QStringLiteral("None");
}

bool Mpris::shuffle() const
{
    return m_queue->shuffle();
}

QString Mpris::coverUrl() const
{
    CoverArtCache *cache = m_session->coverArtCache();
    const QString id = m_queue->currentSong().coverArtKey();
    if (!cache || id.isEmpty()) {
        return {};
    }
    const QString file = cache->existingFile(id, kCoverSize);
    return file.isEmpty() ? QString() : QUrl::fromLocalFile(file).toString();
}

QVariantMap Mpris::metadata() const
{
    if (!m_controller->hasSong()) {
        return withTrackId({}, noTrackPath());
    }
    const Song song = m_queue->currentSong();
    QVariantMap map;
    const auto set = [&map](const char *key, const QVariant &value) {
        map.insert(QString::fromLatin1(key), value);
    };
    set("mpris:length", QVariant::fromValue<qint64>(m_controller->durationMs() * 1000));
    set("xesam:title", song.title);
    if (!song.albumName.isEmpty()) {
        set("xesam:album", song.albumName);
    }
    if (!song.artistName.isEmpty()) {
        set("xesam:artist", QStringList{song.artistName});
    }
    if (song.trackNumber > 0) {
        set("xesam:trackNumber", song.trackNumber);
    }
    if (song.discNumber > 0) {
        set("xesam:discNumber", song.discNumber);
    }
    if (!song.genre.isEmpty()) {
        set("xesam:genre", QStringList{song.genre});
    }
    if (song.rating > 0) {
        set("xesam:userRating", song.rating / kMaxRating);
    }
    const QString cover = coverUrl();
    if (!cover.isEmpty()) {
        set("mpris:artUrl", cover);
    }
    return withTrackId(map, trackPath(m_queue->currentEntryId()));
}

double Mpris::volume() const
{
    return m_controller->volume() / 100.0;
}

qint64 Mpris::position() const
{
    return m_controller->positionMs() * 1000;
}

bool Mpris::canGoNext() const
{
    return m_controller->hasNext();
}

bool Mpris::canGoPrevious() const
{
    // The previous command restarts a song that plays for a while, so it works for each song.
    return m_controller->hasSong();
}

bool Mpris::canPlay() const
{
    return m_controller->hasSong();
}

bool Mpris::canPause() const
{
    return m_controller->hasSong();
}

bool Mpris::canSeek() const
{
    return m_controller->hasSong();
}

void Mpris::setLoopStatus(const QString &status)
{
    if (status == QLatin1String("None")) {
        m_controller->setRepeat(PlayQueueModel::RepeatOff);
    } else if (status == QLatin1String("Track")) {
        m_controller->setRepeat(PlayQueueModel::RepeatOne);
    } else if (status == QLatin1String("Playlist")) {
        m_controller->setRepeat(PlayQueueModel::RepeatAll);
    }
}

void Mpris::setShuffle(bool shuffle)
{
    m_controller->setShuffle(shuffle);
}

double Mpris::rate() const
{
    return m_controller->speedLocked() ? 1.0 : m_controller->speed();
}

double Mpris::minimumRate() const
{
    return m_controller->speedLocked() ? 1.0 : PlaybackController::kMinSpeed;
}

double Mpris::maximumRate() const
{
    return m_controller->speedLocked() ? 1.0 : PlaybackController::kMaxSpeed;
}

void Mpris::setRate(double rate)
{
    m_controller->setSpeed(rate);
}

void Mpris::setVolume(double volume)
{
    m_controller->setVolume(qRound(std::clamp(volume, 0.0, 1.0) * 100));
}

void Mpris::next()
{
    m_controller->next();
}

void Mpris::previous()
{
    m_controller->previous();
}

void Mpris::pause()
{
    m_controller->pause();
}

void Mpris::playPause()
{
    m_controller->togglePlayPause();
}

void Mpris::stop()
{
    m_controller->stop();
}

void Mpris::play()
{
    m_controller->play();
}

void Mpris::seek(qint64 offsetUs)
{
    if (!canSeek()) {
        return;
    }
    const qint64 targetMs = m_controller->positionMs() + offsetUs / 1000;
    if (m_controller->durationMs() > 0 && targetMs > m_controller->durationMs()) {
        m_controller->next();
        return;
    }
    m_controller->seek(std::max<qint64>(targetMs, 0));
}

void Mpris::setPosition(const QString &trackPath, qint64 positionUs)
{
    if (!canSeek() || trackPath != Mpris::trackPath(m_queue->currentEntryId())) {
        return;
    }
    const qint64 lengthUs = m_controller->durationMs() * 1000;
    if (positionUs < 0 || positionUs > lengthUs) {
        return;
    }
    m_controller->seek(positionUs / 1000);
}

QVariantMap Mpris::snapshot() const
{
    return {
        {QStringLiteral("PlaybackStatus"), playbackStatus()},
        {QStringLiteral("LoopStatus"), loopStatus()},
        {QStringLiteral("Shuffle"), shuffle()},
        {QStringLiteral("Metadata"), metadata()},
        {QStringLiteral("Volume"), volume()},
        {QStringLiteral("Rate"), rate()},
        {QStringLiteral("MinimumRate"), minimumRate()},
        {QStringLiteral("MaximumRate"), maximumRate()},
        {QStringLiteral("CanGoNext"), canGoNext()},
        {QStringLiteral("CanGoPrevious"), canGoPrevious()},
        {QStringLiteral("CanPlay"), canPlay()},
        {QStringLiteral("CanPause"), canPause()},
        {QStringLiteral("CanSeek"), canSeek()},
    };
}

void Mpris::scheduleNotice()
{
    if (!m_noticeTimer.isActive()) {
        m_noticeTimer.start();
    }
}

void Mpris::sendNotice()
{
    const QVariantMap current = snapshot();
    QVariantMap changed;
    for (auto it = current.cbegin(); it != current.cend(); ++it) {
        if (m_sent.value(it.key()) != it.value()) {
            changed.insert(it.key(), it.value());
        }
    }
    m_sent = current;
    if (!changed.isEmpty()) {
        Q_EMIT propertiesChanged(changed);
    }
}

void Mpris::fetchCover()
{
    CoverArtCache *cache = m_session->coverArtCache();
    const QString id = m_queue->currentSong().coverArtKey();
    if (!cache || id.isEmpty() || id == m_coverRequestId || !coverUrl().isEmpty()) {
        return;
    }
    m_coverRequestId = id;
    cache->request(id, kCoverSize, this, [this, id](ApiResult<QByteArray> result) {
        if (!result.ok()) {
            m_coverRequestId.clear(); // The next change of the song asks again.
            return;
        }
        // The song may have changed while the cover came. The notice compares with the new metadata.
        if (m_queue->currentSong().coverArtKey() == id) {
            scheduleNotice();
        }
    });
}
} // namespace Araeplay
