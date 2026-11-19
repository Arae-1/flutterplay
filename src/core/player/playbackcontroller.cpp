// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/player/playbackcontroller.h"

#include <QScopedValueRollback>
#include <QtGlobal>

#include <algorithm>
#include <cmath>
#include <numbers>
#include <utility>

namespace Araeplay
{
namespace
{
/// The position changes that are smaller than this do not reach the user interface.
constexpr qint64 kPositionStepMs = 250;
/// The interval between two volume steps of a crossfade.
constexpr int kCrossfadeStepMs = 40;
} // namespace

PlaybackController::PlaybackController(MpvPlayer *player, PlayQueueModel *queue, QObject *parent)
    : QObject(parent)
    , m_primary(player)
    , m_activePlayer(player)
    , m_queue(queue)
{
    connectPlayer(m_primary);

    m_crossfadeTimer.setInterval(kCrossfadeStepMs);
    m_crossfadeTimer.setTimerType(Qt::PreciseTimer);
    connect(&m_crossfadeTimer, &QTimer::timeout, this, &PlaybackController::onCrossfadeTick);

    connect(m_queue, &PlayQueueModel::currentSongChanged, this, &PlaybackController::handleQueueSongChanged);
    connect(m_queue, &PlayQueueModel::currentSongDataChanged, this, &PlaybackController::currentSongInfoChanged);
    // New data of a song (for example the ReplayGain values of a song of a group) can change the gain of the song that plays and of the
    // next song. A gain changes the volume only, never the timing. updatePrefetch() does nothing when the values are the same.
    connect(m_queue, &QAbstractItemModel::dataChanged, this, &PlaybackController::updatePrefetch);
    connect(m_queue, &PlayQueueModel::repeatChanged, this, [this]() {
        m_repeatsDone = 0;
    });
    for (auto signal : {&PlayQueueModel::contentChanged, &PlayQueueModel::repeatChanged, &PlayQueueModel::shuffleChanged, &PlayQueueModel::currentIndexChanged,
                        &PlayQueueModel::playableChanged}) {
        connect(m_queue, signal, this, &PlaybackController::updateHasNext);
        connect(m_queue, signal, this, &PlaybackController::updatePrefetch);
    }
    // These modes change the song that follows. The queue connects to the style before this, so its order is new first.
    PlaybackModes *modes = m_queue->modes();
    for (auto signal : {&PlaybackModes::stopAfterCurrentChanged, &PlaybackModes::repeatCountChanged, &PlaybackModes::shuffleStyleChanged}) {
        connect(modes, signal, this, &PlaybackController::updatePrefetch);
    }

    m_durationMs = m_queue->currentSong().durationMs;
    m_primary->setVolume(m_volume);
    updateHasNext();
}

QList<QMetaObject::Connection> PlaybackController::connectPlayer(MpvPlayer *player)
{
    return {
        connect(player, &MpvPlayer::fileLoaded, this, [this, player]() {
            if (player == m_activePlayer) {
                handleFileLoaded();
                Q_EMIT fileLoaded();
            }
        }),
        connect(player, &MpvPlayer::fileEnded, this, [this, player](MpvPlayer::EndReason reason, bool continues, const QString &nextId) {
            handleSongEnded(player, reason, continues, nextId);
        }),
        connect(player, &MpvPlayer::playbackRestarted, this, [this, player]() {
            if (player == m_activePlayer) {
                Q_EMIT playbackRestarted();
            }
        }),
        connect(player, &MpvPlayer::errorOccurred, this, [this, player](const QString &message) {
            if (player == m_activePlayer) {
                m_lastPlayerError = message;
                Q_EMIT errorOccurred(message);
            }
        }),
        connect(player, &MpvPlayer::stateChanged, this, [this, player]() {
            if (player == m_activePlayer) {
                updateLoading();
            }
        }),
        connect(player, &MpvPlayer::positionChanged, this, [this, player](double seconds) {
            if (player == m_activePlayer) {
                handlePlayerPosition(seconds);
            }
        }),
        connect(player, &MpvPlayer::durationChanged, this, [this, player](std::optional<double> seconds) {
            if (player == m_activePlayer) {
                handlePlayerDuration(seconds);
            }
        }),
        connect(player, &MpvPlayer::streamInfoChanged, this, [this, player]() {
            if (player == m_activePlayer) {
                Q_EMIT streamInfoChanged();
            }
        }),
    };
}

void PlaybackController::updateLoading()
{
    const bool loading = isLoading();
    if (loading != m_wasLoading) {
        m_wasLoading = loading;
        Q_EMIT loadingChanged();
    }
}

void PlaybackController::setSecondaryPlayer(MpvPlayer *secondary)
{
    if (secondary == m_secondary || secondary == m_primary) {
        return;
    }
    if (m_crossfading) {
        endCrossfade();
    }
    if (m_secondary && m_activePlayer == m_secondary) {
        halt();
        m_activePlayer = m_primary;
        Q_EMIT activePlayerChanged(m_activePlayer);
        Q_EMIT streamInfoChanged();
    }
    for (const QMetaObject::Connection &connection : std::as_const(m_secondaryConnections)) {
        disconnect(connection);
    }
    m_secondaryConnections.clear();
    m_secondary = secondary;
    if (m_secondary) {
        m_secondaryConnections = connectPlayer(m_secondary);
        m_secondary->setVolume(0.0);
        m_secondary->setMuted(m_muted);
        m_secondary->setSpeed(m_engineSpeed);
        m_secondary->setPitchCorrection(m_enginePitchCorrection);
    }
    updatePrefetch();
}

void PlaybackController::setCrossfadeSeconds(int seconds)
{
    seconds = std::clamp(seconds, 0, kMaxCrossfadeSeconds);
    if (seconds == m_crossfadeSeconds) {
        return;
    }
    m_crossfadeSeconds = seconds;
    Q_EMIT crossfadeSecondsChanged();
    if (m_crossfadeSeconds == 0 && m_crossfading) {
        endCrossfade();
    }
    updatePrefetch();
    if (m_crossfadeSeconds > 0 && m_active && m_wantPlaying && !m_crossfading && m_pendingSeekMs == 0) {
        const std::optional<double> pos = m_activePlayer->timePos();
        const qint64 positionMs = pos ? m_offsetMs + static_cast<qint64>(*pos * 1000.0) : m_positionMs;
        maybeStartCrossfade(positionMs);
    }
}

void PlaybackController::setVolumeScale(double factor)
{
    factor = std::clamp(factor, 0.0, 1.0);
    if (factor == m_volumeScale) {
        return;
    }
    m_volumeScale = factor;
    applyVolumes();
}

void PlaybackController::applyVolumes()
{
    const double baseVolume = static_cast<double>(m_volume) * m_volumeScale;
    if (m_crossfading) {
        const double progress = std::clamp(static_cast<double>(m_crossfadeElapsedMs) / static_cast<double>(m_crossfadeDurationMs), 0.0, 1.0);
        // Equal-power curve keeps total acoustic power steady across the swap.
        const double outgoingFactor = std::cos(progress * std::numbers::pi * 0.5);
        const double incomingFactor = std::sin(progress * std::numbers::pi * 0.5);
        if (m_outgoingPlayer) {
            m_outgoingPlayer->setVolume(baseVolume * outgoingFactor);
        }
        m_activePlayer->setVolume(baseVolume * incomingFactor);
        return;
    }
    m_activePlayer->setVolume(baseVolume);
    if (m_secondary) {
        MpvPlayer *standby = (m_activePlayer == m_primary) ? m_secondary : m_primary;
        standby->setVolume(0.0);
    }
}

void PlaybackController::setStreamUrlProvider(StreamUrlProvider provider)
{
    m_streamUrl = std::move(provider);
}

void PlaybackController::setLocalFileProvider(LocalFileProvider provider)
{
    m_localFile = std::move(provider);
}

QString PlaybackController::localFileFor(const Song &song) const
{
    return m_localFile && !m_externalSequencing && !song.id.isEmpty() ? m_localFile(song) : QString();
}

void PlaybackController::setSeekUrlProvider(SeekUrlProvider provider)
{
    m_seekUrl = std::move(provider);
}

void PlaybackController::setStreamTraceProvider(StreamTraceProvider provider)
{
    m_streamTrace = std::move(provider);
}

void PlaybackController::traceRequest(StartTrace::Reason reason, int row, bool playerLoads) const
{
    if (StartTrace::enabled()) {
        StartTrace::begin(m_externalSequencing ? StartTrace::Reason::Group : reason, m_queue->songAt(row).id, playerLoads);
    }
}

void PlaybackController::refreshNext()
{
    forgetPrefetch();
    updatePrefetch();
}

void PlaybackController::setReplayGain(const ReplayGainSettings &settings)
{
    const ReplayGainSettings clamped = settings.clamped();
    if (clamped != m_replayGain) {
        m_replayGain = clamped;
        updatePrefetch();
    }
}

bool PlaybackController::playsAlbumInOrder(int row) const
{
    const QString albumId = m_queue->songAt(row).albumId;
    if (m_queue->shuffle() || albumId.isEmpty()) {
        return false;
    }
    return m_queue->songAt(row - 1).albumId == albumId || m_queue->songAt(row + 1).albumId == albumId;
}

double PlaybackController::gainFor(int row) const
{
    return gainFor(m_queue->songAt(row), playsAlbumInOrder(row));
}

double PlaybackController::gainFor(const Song &song, bool albumInOrder) const
{
    return m_replayGain.gainDb(song, albumInOrder);
}

void PlaybackController::setExternalSequencing(bool enabled)
{
    if (enabled == m_externalSequencing) {
        return;
    }
    if (enabled && m_crossfading) {
        endCrossfade();
    }
    m_externalSequencing = enabled;
    m_syncSpeed = 1.0;
    applyEngineSpeed();
    Q_EMIT speedLockedChanged();
    m_upcoming.reset();
    m_followedSongId.clear();
    // The next file of the player came from the other source. Remove it, then set the right one.
    if (m_active && m_activePlayer->hasNext()) {
        m_activePlayer->setNext(QString());
    }
    forgetPrefetch();
    updatePrefetch();
}

void PlaybackController::setUpcoming(const std::optional<Song> &song)
{
    if (!m_externalSequencing) {
        return;
    }
    m_upcoming = song;
    updatePrefetch();
}

void PlaybackController::setSpeed(double speed)
{
    if (m_externalSequencing) {
        return;
    }
    // Two decimals remove the noise of a slider. A value outside the limits goes to the nearest limit.
    speed = std::round(std::clamp(speed, kMinSpeed, kMaxSpeed) * 100.0) / 100.0;
    if (speed == m_speed) {
        return;
    }
    m_speed = speed;
    applyEngineSpeed();
    Q_EMIT speedChanged();
}

void PlaybackController::stepSpeed(int steps)
{
    setSpeed(m_speed + steps * kSpeedStep);
}

void PlaybackController::setPitchCorrection(bool enabled)
{
    if (m_externalSequencing || enabled == m_pitchCorrection) {
        return;
    }
    m_pitchCorrection = enabled;
    applyEngineSpeed();
    Q_EMIT pitchCorrectionChanged();
}

void PlaybackController::setSyncSpeed(double speed)
{
    if (!m_externalSequencing) {
        return;
    }
    m_syncSpeed = speed;
    applyEngineSpeed();
}

void PlaybackController::applyEngineSpeed()
{
    const double speed = m_externalSequencing ? m_syncSpeed : m_speed;
    const bool pitchCorrection = m_externalSequencing || m_pitchCorrection;
    if (pitchCorrection != m_enginePitchCorrection) {
        m_enginePitchCorrection = pitchCorrection;
        m_primary->setPitchCorrection(pitchCorrection);
        if (m_secondary) {
            m_secondary->setPitchCorrection(pitchCorrection);
        }
    }
    if (speed != m_engineSpeed) {
        m_engineSpeed = speed;
        m_primary->setSpeed(speed);
        if (m_secondary) {
            m_secondary->setSpeed(speed);
        }
        Q_EMIT engineSpeedChanged(speed);
    }
}

std::optional<double> PlaybackController::audioPts() const
{
    const std::optional<double> pts = m_activePlayer->audioPts();
    // A stream with an offset starts at its own 0. The position in the song is the start of the stream plus the position of the player.
    return pts ? std::optional<double>(*pts + static_cast<double>(m_offsetMs) / 1000.0) : std::nullopt;
}

bool PlaybackController::canSeekTo(qint64 positionMs) const
{
    return m_activePlayer->canSeekTo(static_cast<double>(positionMs - m_offsetMs) / 1000.0);
}

QVariant PlaybackController::currentSongVariant() const
{
    return QVariant::fromValue(m_queue->currentSong());
}

void PlaybackController::setVolume(int percent)
{
    percent = std::clamp(percent, 0, 100);
    if (percent != m_volume) {
        m_volume = percent;
        applyVolumes();
        Q_EMIT volumeChanged();
    }
}

void PlaybackController::setMuted(bool muted)
{
    m_muted = muted;
    m_primary->setMuted(muted);
    if (m_secondary) {
        m_secondary->setMuted(muted);
    }
}

void PlaybackController::stepVolume(int steps)
{
    setVolume(m_volume + steps * kVolumeStep);
}

void PlaybackController::setPosition(qint64 positionMs)
{
    if (m_positionMs != positionMs) {
        m_positionMs = positionMs;
        Q_EMIT positionChanged();
    }
}

void PlaybackController::setActive(bool active)
{
    if (m_active != active) {
        const bool wasPlaying = isPlaying();
        m_active = active;
        if (wasPlaying != isPlaying()) {
            Q_EMIT playingChanged();
        }
    }
}

void PlaybackController::setWantPlaying(bool wantPlaying)
{
    if (m_wantPlaying != wantPlaying) {
        const bool wasPlaying = isPlaying();
        m_wantPlaying = wantPlaying;
        if (wasPlaying != isPlaying()) {
            Q_EMIT playingChanged();
        }
    }
}

void PlaybackController::updateHasNext()
{
    const bool hasNext = m_queue->nextIndex() >= 0;
    if (hasNext != m_hasNext) {
        m_hasNext = hasNext;
        Q_EMIT hasNextChanged();
    }
}

PlaybackController::StreamStart PlaybackController::streamStartAt(const Song &song, qint64 startMs) const
{
    if (song.id.isEmpty()) {
        return {};
    }
    if (const QString file = localFileFor(song); !file.isEmpty()) {
        return {file, 0, true};
    }
    if (!m_streamUrl) {
        return {};
    }
    const int seconds = static_cast<int>(startMs / 1000);
    if (seconds > 0 && m_seekUrl) {
        const QString url = m_seekUrl(song, seconds);
        if (!url.isEmpty()) {
            return {url, static_cast<qint64>(seconds) * 1000};
        }
    }
    return {m_streamUrl(song), 0};
}

void PlaybackController::loadStream(const StreamStart &start)
{
    m_offsetMs = start.offsetMs;
    m_loadedLocal = start.local;
    forgetPrefetch(); // A load replaces the playlist of the player.
    m_activePlayer->load(start.url, !m_wantPlaying, gainFor(m_queue->currentIndex()));
    applyVolumes();
    if (StartTrace::awaitsLoad()) {
        // The text holds no address and no path.
        const QString trace = start.local ? QStringLiteral("stream=cached") : m_streamTrace ? m_streamTrace(m_queue->currentSong()) : QString();
        StartTrace::step(StartTrace::Step::Loadfile, trace);
    }
    updatePrefetch();
}

void PlaybackController::skipCurrentSong()
{
    int skipped = 0;
    const int row = m_queue->nextIndex(&skipped);
    if (row < 0) {
        halt();
        Q_EMIT noSongCanPlay();
        return;
    }
    // One message for the whole run: the current song and the songs that the step passes.
    Q_EMIT songsSkipped(skipped + 1);
    setActive(true);
    QScopedValueRollback lock(m_prefetchLocked, true);
    m_queue->goToNext();
}

void PlaybackController::loadCurrent()
{
    if (!m_externalSequencing && m_queue->currentIndex() >= 0 && !m_queue->isPlayable(m_queue->currentIndex())) {
        skipCurrentSong();
        return;
    }
    const Song song = m_queue->currentSong();
    const StreamStart start = streamStartAt(song, m_pendingSeekMs);
    if (start.url.isEmpty()) {
        halt();
        const QString reason = QStringLiteral("There is no song that can play.");
        Q_EMIT errorOccurred(reason);
        if (m_externalSequencing && m_queue->currentIndex() >= 0) {
            // The owner sequences the songs. A song without a stream address fails like a song that the player cannot play.
            Q_EMIT songFailed(song, reason, false);
        }
        return;
    }
    setActive(true);
    if (StartTrace::enabled() && !StartTrace::awaitsLoad()) {
        // No call of the user began the request: the group, or a play command that loads the song.
        StartTrace::begin(m_externalSequencing ? StartTrace::Reason::Group : StartTrace::Reason::Click, song.id);
    }
    m_followedSongId.clear();
    m_durationMs = song.durationMs;
    Q_EMIT durationChanged();
    setPosition(m_pendingSeekMs);
    if (start.offsetMs > 0) {
        m_pendingSeekMs = 0; // The stream starts at the position.
    }
    loadStream(start);
    Q_EMIT playBegan(song);
}

void PlaybackController::applyPendingSeek()
{
    const qint64 positionMs = std::exchange(m_pendingSeekMs, 0);
    const StreamStart start = streamStartAt(m_queue->currentSong(), positionMs);
    // The local player loads a stream that can have an offset again at each seek. The group player seeks in the stream when the player
    // can (its cache holds the position): its corrections are small and often. Else the stream loads again at the position.
    // A song that gets a local file while it plays, or loses it, changes the file at the seek.
    const bool streamChanges = start.offsetMs > 0 || m_offsetMs > 0 || start.local != m_loadedLocal;
    if (streamChanges && (!m_externalSequencing || !canSeekTo(positionMs))) {
        // The stream changes. A new stream of the whole song gets a normal seek when it has loaded.
        if (start.url.isEmpty()) {
            return;
        }
        m_pendingSeekMs = start.offsetMs > 0 ? 0 : positionMs;
        loadStream(start);
        return;
    }
    m_activePlayer->seek(static_cast<double>(positionMs - m_offsetMs) / 1000.0);
}

std::optional<qint64> PlaybackController::reloadStartMs(qint64 positionMs) const
{
    if (positionMs <= 0 || !m_streamUrl || !m_seekUrl || !hasSong() || canSeekTo(positionMs)) {
        return std::nullopt;
    }
    // The server takes the offset in whole seconds. The stream starts at or after the position, so that the owner can hold it and
    // start it when the position comes.
    const qint64 startMs = (positionMs + 999) / 1000 * 1000;
    if (m_seekUrl(m_queue->currentSong(), static_cast<int>(startMs / 1000)).isEmpty()) {
        return std::nullopt;
    }
    return startMs;
}

PlaybackController::Continuation PlaybackController::continuation() const
{
    using Kind = Continuation::Kind;
    PlaybackModes *modes = m_queue->modes();
    if (m_queue->repeat() == PlayQueueModel::RepeatOne && m_repeatsDone < modes->repeatCount()) {
        return {Kind::Again, m_queue->currentIndex()};
    }
    if (modes->stopAfterCurrent()) {
        return {Kind::Stop, -1};
    }
    const int row = m_queue->nextIndex();
    if (row < 0) {
        return {Kind::Stop, -1};
    }
    // A queue with one song and repeat all: the next row is the current row.
    return {row == m_queue->currentIndex() ? Kind::Again : Kind::Next, row};
}

void PlaybackController::forgetPrefetch()
{
    m_prefetchedSongId.clear();
    m_prefetchedGainDb = 0.0;
    m_prefetchedLocal = false;
}

void PlaybackController::updatePrefetch()
{
    if (m_prefetchLocked || !m_active || (!m_streamUrl && !m_localFile)) {
        return;
    }
    // The gain of the playing song depends on the queue and on the options. The player does nothing when the gain is the same.
    m_activePlayer->setGain(gainFor(m_queue->currentIndex()));

    if (canCrossfade()) {
        if (!m_prefetchedSongId.isEmpty() || m_activePlayer->hasNext()) {
            forgetPrefetch();
            m_activePlayer->setNext(QString());
        }
        return;
    }

    const PrefetchTarget target = prefetchTarget();
    const QString file = target.valid ? localFileFor(target.song) : QString();
    const QString url = !file.isEmpty() ? file : target.valid && m_streamUrl ? m_streamUrl(target.song) : QString();
    const QString songId = url.isEmpty() ? QString() : target.song.id;
    const double gainDb = url.isEmpty() ? 0.0 : target.gainDb;
    if (songId != m_prefetchedSongId || gainDb != m_prefetchedGainDb) {
        m_prefetchedSongId = songId;
        m_prefetchedGainDb = gainDb;
        m_prefetchedLocal = !file.isEmpty();
        m_activePlayer->setNext(url, songId, gainDb);
    }
}

PlaybackController::PrefetchTarget PlaybackController::prefetchTarget() const
{
    if (m_externalSequencing) {
        if (!m_upcoming || m_upcoming->id.isEmpty()) {
            return {};
        }
        // The queue does not tell the order of the upcoming song, so it never counts as "album in order".
        return {*m_upcoming, gainFor(*m_upcoming, false), true};
    }
    const Continuation next = continuation();
    if (next.kind == Continuation::Kind::Stop) {
        return {};
    }
    const Song song = m_queue->songAt(next.row);
    if (song.id.isEmpty()) {
        return {};
    }
    return {song, gainFor(next.row), true};
}

void PlaybackController::halt()
{
    const bool wasPlaying = isPlaying();
    m_crossfadeTimer.stop();
    m_crossfading = false;
    MpvPlayer *outgoing = std::exchange(m_outgoingPlayer, nullptr);
    if (outgoing) {
        outgoing->setVolume(0.0);
        outgoing->stop();
    }
    m_active = false;
    m_wantPlaying = false;
    m_waitingForSongs = false;
    m_pendingSeekMs = 0;
    m_followedSongId.clear();
    forgetPrefetch();
    m_activePlayer->stop();
    applyVolumes();
    setPosition(0);
    if (wasPlaying) {
        Q_EMIT playingChanged();
    }
    if (m_wasLoading) {
        m_wasLoading = false;
        Q_EMIT loadingChanged();
    }
    Q_EMIT playEnded();
}

void PlaybackController::haltAtNext()
{
    halt();
    // The queue sees a change of the current song. The controller is not active, so it loads nothing.
    m_queue->goToNext();
}

void PlaybackController::play()
{
    if (m_delegate) {
        m_delegate->play();
    } else {
        localPlay();
    }
}

void PlaybackController::pause()
{
    if (m_delegate) {
        m_delegate->pause();
    } else {
        localPause();
    }
}

void PlaybackController::stop()
{
    if (m_delegate) {
        m_delegate->stop();
    } else {
        localStop();
    }
}

void PlaybackController::next()
{
    if (m_delegate) {
        m_delegate->next();
    } else {
        localNext();
    }
}

void PlaybackController::previous()
{
    if (m_delegate) {
        m_delegate->previous();
    } else {
        localPrevious();
    }
}

void PlaybackController::seek(qint64 positionMs)
{
    if (m_delegate) {
        m_delegate->seek(positionMs);
    } else {
        localSeek(positionMs);
    }
}

void PlaybackController::playIndex(int row)
{
    if (m_delegate) {
        m_delegate->playIndex(row);
    } else {
        localPlayIndex(row);
    }
}

void PlaybackController::playSongs(const QList<Song> &songs, int startRow)
{
    if (m_delegate) {
        m_delegate->playSongs(songs, startRow);
    } else {
        localPlaySongs(songs, startRow);
    }
}

void PlaybackController::setShuffle(bool shuffle)
{
    if (m_delegate) {
        m_delegate->setShuffle(shuffle);
    } else {
        m_queue->setShuffle(shuffle);
    }
}

void PlaybackController::setRepeat(PlayQueueModel::RepeatMode repeat)
{
    if (m_delegate) {
        m_delegate->setRepeat(repeat);
    } else {
        m_queue->setRepeat(repeat);
    }
}

void PlaybackController::togglePlayPause()
{
    if (isPlaying()) {
        pause();
    } else {
        play();
    }
}

void PlaybackController::localPlay()
{
    if (m_active) {
        setWantPlaying(true);
        m_activePlayer->setPaused(false);
        if (m_crossfading) {
            if (m_outgoingPlayer) {
                m_outgoingPlayer->setPaused(false);
            }
            m_crossfadeStepClock.restart();
            m_crossfadeTimer.start();
        }
        return;
    }
    if (!hasSong()) {
        return;
    }
    setWantPlaying(true);
    loadCurrent();
}

void PlaybackController::localPause()
{
    if (m_active) {
        setWantPlaying(false);
        m_activePlayer->setPaused(true);
        if (m_crossfading) {
            m_crossfadeElapsedMs += m_crossfadeStepClock.elapsed();
            m_crossfadeTimer.stop();
            if (m_outgoingPlayer) {
                m_outgoingPlayer->setPaused(true);
            }
        }
    }
}

void PlaybackController::localStop()
{
    halt();
}

void PlaybackController::step(bool forward, bool automatic)
{
    int skipped = 0;
    const int row = forward ? m_queue->nextIndex(&skipped) : m_queue->previousIndex(&skipped);
    if (row < 0) {
        return;
    }
    if (m_crossfading) {
        endCrossfade();
    }
    if (skipped > 0) {
        Q_EMIT songsSkipped(skipped);
    }
    if (m_active) {
        // A step without a song that loads is no start.
        traceRequest(automatic ? StartTrace::Reason::Auto : forward ? StartTrace::Reason::Next : StartTrace::Reason::Previous, row);
    }
    m_pendingSeekMs = 0;
    if (row == m_queue->currentIndex()) {
        // A queue with one song and repeat all: the queue sees no change, so the song loads again here.
        setPosition(0);
        if (m_active) {
            loadCurrent();
        }
        Q_EMIT seeked(0);
        return;
    }
    if (forward) {
        QScopedValueRollback lock(m_prefetchLocked, true);
        m_queue->goToNext();
    } else {
        QScopedValueRollback lock(m_prefetchLocked, true);
        m_queue->goToPrevious();
    }
    if (!m_active) {
        updatePrefetch();
    }
}

void PlaybackController::localNext()
{
    step(true);
}

void PlaybackController::localPrevious()
{
    if (!hasSong()) {
        return;
    }
    if (m_positionMs > kRestartThresholdMs || m_queue->previousIndex() < 0) {
        localSeek(0);
        return;
    }
    step(false);
}

void PlaybackController::localSeek(qint64 positionMs)
{
    if (!hasSong()) {
        return;
    }
    if (m_crossfading) {
        endCrossfade();
    }
    positionMs = std::clamp<qint64>(positionMs, 0, m_durationMs > 0 ? m_durationMs : positionMs);
    const PlaybackState state = m_activePlayer->state();
    // When the song is not ready, or it does not play, the seek happens when the song has loaded.
    m_pendingSeekMs = positionMs;
    if (m_active && (state == PlaybackState::Playing || state == PlaybackState::Paused)) {
        applyPendingSeek();
    }
    setPosition(positionMs);
    Q_EMIT seeked(positionMs);
}

void PlaybackController::localPlayIndex(int row)
{
    if (row < 0 || row >= m_queue->count()) {
        return;
    }
    if (m_crossfading) {
        endCrossfade();
    }
    m_pendingSeekMs = 0;
    m_repeatsDone = 0;
    traceRequest(StartTrace::Reason::Jump, row);
    setWantPlaying(true);
    if (row == m_queue->currentIndex()) {
        loadCurrent();
        return;
    }
    // The load happens in handleQueueSongChanged(). It needs the active state.
    setActive(true);
    QScopedValueRollback lock(m_prefetchLocked, true);
    m_queue->setCurrentIndex(row);
}

void PlaybackController::localPlaySongs(const QList<Song> &songs, int startRow)
{
    if (songs.isEmpty()) {
        return;
    }
    if (m_crossfading) {
        endCrossfade();
    }
    m_pendingSeekMs = 0;
    if (StartTrace::enabled()) {
        StartTrace::begin(m_externalSequencing ? StartTrace::Reason::Group : StartTrace::Reason::Click, songs.value(startRow >= 0 && startRow < songs.size() ? startRow : 0).id);
    }
    setWantPlaying(true);
    // The new queue has other entries, so the queue always reports a new current song.
    setActive(true);
    QScopedValueRollback lock(m_prefetchLocked, true);
    m_queue->replace(songs, startRow);
}

void PlaybackController::localLoadPaused()
{
    if (!hasSong()) {
        return;
    }
    setWantPlaying(false);
    loadCurrent();
}

void PlaybackController::restore(const QList<Song> &songs, int currentRow, qint64 positionMs)
{
    halt();
    m_queue->replace(songs, currentRow);
    m_pendingSeekMs = hasSong() ? std::max<qint64>(positionMs, 0) : 0;
    setPosition(m_pendingSeekMs);
}

void PlaybackController::handleQueueSongChanged()
{
    m_repeatsDone = 0;
    m_waitingForSongs = false;
    updateHasNext();
    StartTrace::step(StartTrace::Step::CurrentSongChanged);
    Q_EMIT currentSongChanged();
    Q_EMIT currentSongInfoChanged();
    if (!hasSong()) {
        halt();
        m_durationMs = 0;
        Q_EMIT durationChanged();
        return;
    }
    const bool followed = !m_followedSongId.isEmpty() && m_followedSongId == m_queue->currentSong().id;
    m_followedSongId.clear();
    if (m_active && !m_followingPlayer && !followed) {
        if (m_crossfading) {
            endCrossfade();
        }
        QScopedValueRollback unlock(m_prefetchLocked, false);
        loadCurrent();
        return;
    }
    // Not active, or the player plays this song already.
    m_pendingSeekMs = 0;
    setPosition(0);
    m_durationMs = m_queue->currentSong().durationMs;
    Q_EMIT durationChanged();
}

void PlaybackController::handleFileLoaded()
{
    m_consecutiveErrors = 0;
    if (m_pendingSeekMs > 0) {
        applyPendingSeek();
    }
}

void PlaybackController::handleSongEnded(MpvPlayer *player, MpvPlayer::EndReason reason, bool continues, const QString &nextId)
{
    if (player == m_outgoingPlayer && m_crossfading) {
        if (reason != MpvPlayer::EndReason::Stopped) {
            m_outgoingPlayer = nullptr;
        }
        return;
    }
    if (player != m_activePlayer || !m_active || reason == MpvPlayer::EndReason::Stopped) {
        // The player reports this reason when the controller replaces or stops the song itself.
        return;
    }
    if (m_crossfading) {
        endCrossfade();
    }
    {
        // The steps of the end change the queue. The next file of the player is set once, when they are done.
        QScopedValueRollback lock(m_prefetchLocked, true);
        if (m_externalSequencing) {
            processExternalEnd(reason, continues, nextId);
        } else {
            processSongEnd(reason, continues, nextId);
        }
    }
    updatePrefetch();
}

void PlaybackController::processSongEnd(MpvPlayer::EndReason reason, bool continues, const QString &nextId)
{
    using Kind = Continuation::Kind;
    PlaybackModes *modes = m_queue->modes();
    const bool failed = reason == MpvPlayer::EndReason::Error;
    if (failed) {
        // A song that cannot play is skipped. Stop when every song of the queue failed in a row.
        ++m_consecutiveErrors;
        if (m_consecutiveErrors >= m_queue->count() || m_queue->nextIndex() < 0) {
            halt();
            return;
        }
    } else if (m_queue->repeat() == PlayQueueModel::RepeatOne && m_repeatsDone >= modes->repeatCount()) {
        // The repeats are done. The mode is for one song only.
        m_queue->setRepeat(PlayQueueModel::RepeatOff);
    }

    // A failed song always goes to the next row. The other ends follow the modes.
    Continuation next = continuation();
    if (failed) {
        next = {Kind::Next, m_queue->nextIndex()};
    }
    // The player went on by itself. Its file is right only when it is the file of the song that follows now.
    const bool playerFollows = continues && next.kind != Kind::Stop && m_queue->songAt(next.row).id == nextId;
    if (playerFollows) {
        m_loadedLocal = m_prefetchedLocal;
    }
    forgetPrefetch();
    m_offsetMs = 0; // The next file, or the same song again, is a stream of the whole song.
    if (continues && !playerFollows) {
        m_activePlayer->stop();
    }

    switch (next.kind) {
    case Kind::Again:
        if (m_queue->repeat() == PlayQueueModel::RepeatOne) {
            ++m_repeatsDone;
        }
        m_pendingSeekMs = 0;
        setPosition(0);
        traceRequest(StartTrace::Reason::Auto, next.row, playerFollows);
        if (playerFollows) {
            Q_EMIT playBegan(m_queue->currentSong());
        } else {
            loadCurrent();
        }
        return;
    case Kind::Next:
        if (playerFollows) {
            // The step of a song that loads tells its skipped songs itself (see step()). The player went on by itself here.
            int skipped = 0;
            m_queue->nextIndex(&skipped);
            if (skipped > 0) {
                Q_EMIT songsSkipped(skipped);
            }
            traceRequest(StartTrace::Reason::Auto, next.row, true);
            followPlayer();
            Q_EMIT playBegan(m_queue->currentSong());
        } else {
            step(true, true);
        }
        return;
    case Kind::Stop:
        break;
    }
    if (modes->stopAfterCurrent()) {
        modes->setStopAfterCurrent(false);
        haltAtNext();
    } else if (modes->autoContinue()) {
        m_waitingForSongs = true;
        Q_EMIT playEnded();
        Q_EMIT moreSongsNeeded(m_queue->currentSong());
    } else {
        halt();
    }
}

void PlaybackController::processExternalEnd(MpvPlayer::EndReason reason, bool continues, const QString &nextId)
{
    const Song finished = m_queue->currentSong();
    const QString error = std::exchange(m_lastPlayerError, QString());
    const std::optional<Song> upcoming = std::exchange(m_upcoming, std::nullopt);
    const bool playerFollows = continues && upcoming && upcoming->id == nextId;
    forgetPrefetch();
    m_offsetMs = 0;
    m_pendingSeekMs = 0;
    if (playerFollows) {
        // The owner moves the queue to this song. A change of the queue to it loads nothing.
        if (StartTrace::enabled()) {
            StartTrace::begin(StartTrace::Reason::Group, nextId, true);
        }
        m_followedSongId = nextId;
        setPosition(0);
        m_durationMs = upcoming->durationMs;
        Q_EMIT durationChanged();
        Q_EMIT playBegan(*upcoming);
    } else {
        if (continues) {
            m_activePlayer->stop();
        }
        halt();
    }
    // The signal comes last: the owner can start the next song in its slot.
    if (reason == MpvPlayer::EndReason::Error) {
        Q_EMIT songFailed(finished, error.isEmpty() ? QStringLiteral("The song cannot play.") : error, playerFollows);
    } else {
        Q_EMIT songFinished(finished, playerFollows);
    }
}

void PlaybackController::followPlayer()
{
    QScopedValueRollback following(m_followingPlayer, true);
    m_queue->goToNext();
}

void PlaybackController::continueWith(const QList<Song> &songs)
{
    if (!m_waitingForSongs) {
        return;
    }
    m_waitingForSongs = false;
    if (songs.isEmpty()) {
        halt();
        return;
    }
    m_queue->append(songs);
    step(true, true);
}

void PlaybackController::handlePlayerPosition(double seconds)
{
    if (!m_active) {
        return;
    }
    const qint64 positionMs = m_offsetMs + static_cast<qint64>(seconds * 1000.0);
    if (positionMs < m_positionMs || positionMs - m_positionMs >= kPositionStepMs) {
        setPosition(positionMs);
    }
    maybeStartCrossfade(positionMs);
}

void PlaybackController::handlePlayerDuration(std::optional<double> seconds)
{
    if (!m_active) {
        return;
    }
    // A transcoded stream can give a wrong length, so the length of the server comes first.
    const qint64 serverMs = m_queue->currentSong().durationMs;
    const qint64 durationMs = serverMs > 0 || !seconds ? serverMs : m_offsetMs + static_cast<qint64>(*seconds * 1000.0);
    if (durationMs != m_durationMs) {
        m_durationMs = durationMs;
        Q_EMIT durationChanged();
        updatePrefetch();
    }
}

bool PlaybackController::canCrossfade() const
{
    if (m_crossfadeSeconds <= 0 || !m_secondary || m_externalSequencing || !m_active) {
        return false;
    }
    if (!m_streamUrl && !m_localFile) {
        return false;
    }
    if (m_queue->modes()->stopAfterCurrent() || m_queue->repeat() == PlayQueueModel::RepeatOne) {
        return false;
    }
    if (continuation().kind == Continuation::Kind::Stop) {
        return false;
    }
    const qint64 crossfadeMs = static_cast<qint64>(m_crossfadeSeconds) * 1000;
    return m_durationMs > crossfadeMs * 2;
}

void PlaybackController::maybeStartCrossfade(qint64 positionMs)
{
    if (m_crossfading || !m_wantPlaying || m_pendingSeekMs > 0 || !canCrossfade()) {
        return;
    }
    if (m_activePlayer->state() != PlaybackState::Playing) {
        return;
    }
    const qint64 remainingMs = m_durationMs - positionMs;
    if (remainingMs <= 0) {
        return;
    }
    const qint64 wallRemainingMs = static_cast<qint64>(static_cast<double>(remainingMs) / m_engineSpeed);
    const qint64 crossfadeMs = static_cast<qint64>(m_crossfadeSeconds) * 1000;
    if (wallRemainingMs <= crossfadeMs) {
        startCrossfade(std::min(crossfadeMs, wallRemainingMs));
    }
}

bool PlaybackController::startCrossfade(qint64 fadeMs)
{
    const Continuation next = continuation();
    if (next.kind == Continuation::Kind::Stop) {
        return false;
    }
    const Song nextSong = m_queue->songAt(next.row);
    const StreamStart nextStart = streamStartAt(nextSong, 0);
    if (nextStart.url.isEmpty()) {
        return false;
    }

    int skipped = 0;
    m_queue->nextIndex(&skipped);
    if (skipped > 0) {
        Q_EMIT songsSkipped(skipped);
    }

    MpvPlayer *outgoing = m_activePlayer;
    MpvPlayer *incoming = (m_activePlayer == m_primary) ? m_secondary : m_primary;
    if (outgoing->hasNext()) {
        outgoing->setNext(QString());
    }
    forgetPrefetch();

    incoming->setVolume(0.0);
    incoming->setMuted(m_muted);
    incoming->setSpeed(m_engineSpeed);
    incoming->setPitchCorrection(m_enginePitchCorrection);
    traceRequest(StartTrace::Reason::Auto, next.row, false);
    incoming->load(nextStart.url, false, gainFor(next.row));
    if (StartTrace::awaitsLoad()) {
        const QString trace = nextStart.local ? QStringLiteral("stream=cached") : m_streamTrace ? m_streamTrace(nextSong) : QString();
        StartTrace::step(StartTrace::Step::Loadfile, trace);
    }

    m_outgoingPlayer = outgoing;
    m_activePlayer = incoming;
    m_crossfading = true;
    m_crossfadeDurationMs = std::max<qint64>(1, fadeMs);
    m_crossfadeElapsedMs = 0;
    m_offsetMs = nextStart.offsetMs;
    m_loadedLocal = nextStart.local;
    m_crossfadeStepClock.restart();
    m_crossfadeTimer.start();
    applyVolumes();

    Q_EMIT playEnded();
    {
        QScopedValueRollback lock(m_prefetchLocked, true);
        if (next.kind == Continuation::Kind::Next) {
            followPlayer();
        } else {
            m_pendingSeekMs = 0;
            setPosition(0);
            m_durationMs = nextSong.durationMs;
            Q_EMIT durationChanged();
        }
    }

    Q_EMIT activePlayerChanged(m_activePlayer);
    updateLoading();
    Q_EMIT streamInfoChanged();
    Q_EMIT playBegan(nextSong);
    updatePrefetch();
    return true;
}

void PlaybackController::onCrossfadeTick()
{
    if (!m_crossfading) {
        m_crossfadeTimer.stop();
        return;
    }
    if (!isPlaying()) {
        return;
    }
    m_crossfadeElapsedMs += m_crossfadeStepClock.restart();
    if (m_crossfadeElapsedMs >= m_crossfadeDurationMs) {
        endCrossfade();
        updatePrefetch();
        return;
    }
    applyVolumes();
}

void PlaybackController::endCrossfade()
{
    m_crossfadeTimer.stop();
    if (!m_crossfading) {
        return;
    }
    m_crossfading = false;
    MpvPlayer *outgoing = std::exchange(m_outgoingPlayer, nullptr);
    if (outgoing) {
        outgoing->setVolume(0.0);
        outgoing->stop();
    }
    applyVolumes();
}
} // namespace Araeplay
