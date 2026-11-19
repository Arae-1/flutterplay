// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/playback.h"

#include "core/library/libraryservice.h"
#include "core/library/playqueuecopystore.h"
#include "core/offline/offlinemanager.h"
#include "core/queue/shuffle.h"
#include "core/queue/starttrace.h"
#include "group/kdnssdbackend.h"
#include "ui/glue/session.h"

#include <KLocalizedString>

#include <QCoreApplication>
#include <QDateTime>
#include <QEventLoop>
#include <QFileInfo>
#include <QQuickItem>
#include <QQuickWindow>
#include <QRandomGenerator>
#include <QSet>
#include <QTimer>

#include <algorithm>
#include <optional>

namespace Araeplay
{
Playback::Playback(Session *session, QObject *parent)
    : QObject(parent)
    , m_session(session)
{
}

Playback::~Playback() = default;

void Playback::setGroupDiscovery(DiscoveryPublisher *publisher, DiscoveryBrowserBackend *browserBackend)
{
    m_publisher = publisher;
    m_browserBackend = browserBackend;
}

void Playback::setOfflineCache(OfflineManager *offline)
{
    m_offline = offline;
}

QString Playback::localFile(const Song &song)
{
    if (song.isRadio() || !m_offline) {
        return {};
    }
    const QString path = m_offline->localFiles()->songPath(song.id);
    if (path.isEmpty()) {
        return {};
    }
    const QFileInfo info(path);
    if (info.isFile() && info.isReadable()) {
        return path;
    }
    // The player streams the song. The cache makes the file again.
    m_offline->reportLostFile(song.id);
    return {};
}

bool Playback::isPlayable(const Song &song) const
{
    if (song.isRadio()) {
        return !m_session->offlineMode()->isOffline();
    }
    // The index of the files is in memory. The function never reads the database or the disk.
    return !m_session->offlineMode()->isOffline() || (m_offline && m_offline->localFiles()->hasSong(song.id));
}

void Playback::localFilesChanged(const QStringList &songIds)
{
    m_queue.refreshPlayable();
    if (!m_controller || !m_controller->isActive()) {
        return;
    }
    const QString nextId = m_queue.songAt(m_queue.nextIndex()).id;
    if (songIds.contains(nextId) || songIds.contains(m_queue.currentSong().id)) {
        m_controller->refreshNext();
    }
}

bool Playback::initialize(const MpvPlayer::Options &options, QString *error)
{
    if (!m_player.initialize(options, error)) {
        return false;
    }
    if (!m_secondaryPlayer.initialize(options, error)) {
        return false;
    }
    m_secondaryPlayer.setEqualizer(m_equalizer.settings());
    connect(&m_equalizer, &Equalizer::settingsChanged, this, [this]() {
        m_secondaryPlayer.setEqualizer(m_equalizer.settings());
    });
    m_controller = std::make_unique<PlaybackController>(&m_player, &m_queue);
    m_controller->setSecondaryPlayer(&m_secondaryPlayer);
    m_controller->setCrossfadeSeconds(m_crossfadeSeconds);
    connect(m_controller.get(), &PlaybackController::crossfadeSecondsChanged, this, [this]() {
        const int seconds = m_controller->crossfadeSeconds();
        if (m_crossfadeSeconds != seconds) {
            m_crossfadeSeconds = seconds;
            Q_EMIT crossfadeSecondsChanged();
        }
    });
    m_schedule = std::make_unique<QueueSchedule>(&m_queue, m_controller.get());
    m_details = std::make_unique<SongDetails>(m_session);
    m_filler = std::make_unique<QueueSongFiller>(&m_queue, m_details.get());
    m_links = std::make_unique<SongLinks>(m_details.get(), m_controller.get());
    // The options go to the controller now, and again at each change.
    m_controller->setReplayGain(m_replayGain.settings());
    connect(&m_replayGain, &ReplayGain::settingsChanged, this, [this]() {
        m_controller->setReplayGain(m_replayGain.settings());
    });
    m_controller->setLocalFileProvider([this](const Song &song) {
        return localFile(song);
    });
    if (m_offline) {
        // The change can come while the controller chooses a file, so the reaction waits for the event loop.
        connect(m_offline->localFiles(), &OfflineLocalFiles::changed, this, &Playback::localFilesChanged, Qt::QueuedConnection);
    }
    m_queue.setPlayableFilter([this](const Song &song) {
        return isPlayable(song);
    });
    connect(m_session->offlineMode(), &OfflineMode::stateChanged, &m_queue, &PlayQueueModel::refreshPlayable);
    connect(m_session->offlineMode(), &OfflineMode::wentOnline, this, [this]() {
        // The stored queue could not be read at the start. The queue that the user made in the meantime wins (see PlayQueueSync).
        if (m_sync && !m_sync->isEnabled() && m_restoreQueue) {
            m_sync->restore();
        }
    });
    connect(m_controller.get(), &PlaybackController::songsSkipped, this, [this](int count) {
        Q_EMIT offlineNotice(i18ncp("@info:status", "One song that is not available offline was skipped.", "%1 songs that are not available offline were skipped.", count));
    });
    connect(m_controller.get(), &PlaybackController::noSongCanPlay, this, [this]() {
        Q_EMIT offlineNotice(i18nc("@info:status", "None of the songs in the queue is available offline."));
    });
    m_controller->setStreamUrlProvider([this](const Song &song) {
        if (song.isRadio()) {
            if (m_session->offlineMode()->isOffline()) {
                return QString();
            }
            const QUrl url(song.streamUrl.trimmed());
            const QString scheme = url.scheme().toLower();
            if (url.isValid() && !url.host().isEmpty() && (scheme == QLatin1String("http") || scheme == QLatin1String("https"))) {
                return url.toString(QUrl::FullyEncoded);
            }
            return QString();
        }
        // The address holds the login token. It goes to the player and nowhere else. In offline mode the player opens no address.
        const SubsonicClient *client = m_session->subsonic();
        return client && !m_session->offlineMode()->isOffline() ? client->streamUrl(song.id, m_maxStreamBitRate).toString(QUrl::FullyEncoded) : QString();
    });
    m_controller->setSeekUrlProvider([this](const Song &song, int offsetSeconds) {
        if (song.isRadio()) {
            return QString();
        }
        // A stream that the server sends as it is can seek by bytes. The server transcodes a song when its bit rate is above the limit.
        // A song without a bit rate is treated like a song that the server sends as it is, because an offset on such a stream would
        // start the song at the wrong place. The songs of a group have no bit rate, so in a group the player decides: the controller
        // asks for the stream with an offset only when the player cannot seek, and the server sends a stream that it does not transcode
        // with the ability to seek.
        const SubsonicClient *client = m_session->subsonic();
        const bool unknownRateIsFine = song.bitRate <= 0 && m_group && m_group->inGroup();
        if (!client || m_session->offlineMode()->isOffline() || !client->capabilities().transcodeOffset || m_maxStreamBitRate <= 0
            || (song.bitRate <= m_maxStreamBitRate && !unknownRateIsFine)) {
            return QString();
        }
        return client->streamUrl(song.id, m_maxStreamBitRate, offsetSeconds).toString(QUrl::FullyEncoded);
    });
    m_controller->setStreamTraceProvider([this](const Song &song) {
        if (song.isRadio()) {
            return QStringLiteral("stream=radio");
        }
        // Only the kind of the stream and the limit. The text holds no address and no login data.
        const bool transcoded = m_maxStreamBitRate > 0 && song.bitRate > m_maxStreamBitRate;
        return QStringLiteral("stream=%1 max-kbps=%2").arg(transcoded ? QStringLiteral("transcoded") : QStringLiteral("direct")).arg(m_maxStreamBitRate);
    });
    connect(m_controller.get(), &PlaybackController::errorOccurred, this, [this](const QString &detail) {
        setError(i18nc("@info", "This song cannot be played: %1", detail));
    });
    connect(m_controller.get(), &PlaybackController::currentSongChanged, this, &Playback::dismissError);
    connect(m_controller.get(), &PlaybackController::moreSongsNeeded, this, &Playback::findMoreSongs);
    createGroup();
    m_sharing = std::make_unique<QueueSharing>(m_session, this);
    connect(m_session, &Session::libraryChanged, this, &Playback::bindServer);
    bindServer();
    return true;
}

void Playback::createGroup()
{
    if (!m_publisher) {
        m_systemPublisher = std::make_unique<KdnssdPublisher>();
        m_publisher = m_systemPublisher.get();
    }
    if (!m_browserBackend) {
        m_systemBrowserBackend = std::make_unique<KdnssdBrowserBackend>();
        m_browserBackend = m_systemBrowserBackend.get();
    }
    GroupPlayback::Config config;
    config.publisher = m_publisher;
    config.browserBackend = m_browserBackend;
    config.sampleSongs = [this](int count) {
        QList<SongInfo> samples = m_probeSamples;
        std::shuffle(samples.begin(), samples.end(), *QRandomGenerator::global());
        return samples.first(std::min<qsizetype>(count, samples.size()));
    };
    config.checkSong = [this](const QString &songId, const QString &title, const QString &artist, std::function<void(GroupPlayback::SongCheck)> done) {
        checkProbeSong(songId, title, artist, std::move(done));
    };
    m_group = std::make_unique<GroupPlayback>(*m_controller, config);
    // The queue of the player is the queue of the group, so the server must not store it.
    connect(m_group.get(), &GroupPlayback::inGroupChanged, this, [this]() {
        setQueueSyncSuspended(m_group->inGroup());
    });
    // A group needs the server, so it is not available in offline mode. The mode does not switch by itself while a group exists.
    OfflineMode *mode = m_session->offlineMode();
    const auto followGroup = [this, mode]() {
        mode->setGroupActive(m_group->inGroup() || m_group->isJoining());
    };
    connect(m_group.get(), &GroupPlayback::inGroupChanged, mode, followGroup);
    connect(m_group.get(), &GroupPlayback::joiningChanged, mode, followGroup);
    const auto followMode = [this, mode]() {
        m_group->setAvailable(mode->groupAvailable());
    };
    connect(mode, &OfflineMode::stateChanged, m_group.get(), followMode);
    followMode();
    connect(m_group.get(), &GroupPlayback::roleChanged, this, [this]() {
        if (m_group->role() == GroupPlayback::Role::Host) {
            refreshProbeSamples();
        }
    });
}

void Playback::refreshProbeSamples()
{
    LibraryService *library = m_session->library();
    if (!library) {
        m_probeSamples.clear();
        return;
    }
    LibraryQuery query;
    query.entity = LibraryEntity::Song;
    query.sort = SortSpec{SortField::Random, false};
    library->run<QList<SongInfo>>(
        [query](LibraryStore &store) {
            QList<SongInfo> samples;
            const QVariantList rows = store.fetch(query, 0, kProbeSamplePool);
            for (const QVariant &value : rows) {
                const Song song = value.value<Song>();
                samples.append({song.id, song.title, song.artistName, song.albumName});
            }
            return samples;
        },
        this,
        [this](QList<SongInfo> samples) {
            m_probeSamples = std::move(samples);
        });
}

void Playback::checkProbeSong(const QString &songId, const QString &title, const QString &artist, std::function<void(GroupPlayback::SongCheck)> done)
{
    using SongCheck = GroupPlayback::SongCheck;
    SubsonicClient *client = m_session->subsonic();
    if (!client) {
        done(SongCheck::Unknown);
        return;
    }
    client->getSong(songId, this, [title, artist, done = std::move(done)](ApiResult<Song> result) {
        if (result.ok()) {
            const Song &song = result.value();
            const auto same = [](const QString &first, const QString &second) {
                return first.trimmed().compare(second.trimmed(), Qt::CaseInsensitive) == 0;
            };
            done(same(song.title, title) && same(song.artistName, artist) ? SongCheck::Match : SongCheck::NoMatch);
            return;
        }
        // Only an answer of the server that the song is not there says that the group has another server.
        // A network error or a refused login says nothing about the songs.
        done(result.error().kind == ApiError::Kind::Server ? SongCheck::NoMatch : SongCheck::Unknown);
    });
}

QList<int> Playback::streamBitRates()
{
    return {0, 64, 96, 128, 192, 256, 320};
}

void Playback::setMaxStreamBitRate(int kbps)
{
    if (kbps == m_maxStreamBitRate || !streamBitRates().contains(kbps)) {
        return;
    }
    m_maxStreamBitRate = kbps;
    if (m_controller) {
        m_controller->refreshNext();
    }
    Q_EMIT maxStreamBitRateChanged();
}

void Playback::setRestoreQueue(bool restore)
{
    if (restore != m_restoreQueue) {
        m_restoreQueue = restore;
        Q_EMIT restoreQueueChanged();
    }
}

QList<int> Playback::queueWriteIntervals()
{
    return {5, 10, 15, 30, 60};
}

void Playback::setQueueWriteInterval(int seconds)
{
    if (seconds == m_queueWriteInterval || !queueWriteIntervals().contains(seconds)) {
        return;
    }
    m_queueWriteInterval = seconds;
    if (m_sync) {
        m_sync->setPositionIntervalMs(seconds * 1000);
    }
    Q_EMIT queueWriteIntervalChanged();
}

void Playback::setCrossfadeSeconds(int seconds)
{
    seconds = std::clamp(seconds, 0, PlaybackController::kMaxCrossfadeSeconds);
    if (seconds == m_crossfadeSeconds) {
        return;
    }
    m_crossfadeSeconds = seconds;
    if (m_controller) {
        m_controller->setCrossfadeSeconds(seconds);
    }
    Q_EMIT crossfadeSecondsChanged();
}

void Playback::setError(const QString &message)
{
    if (m_errorMessage != message) {
        m_errorMessage = message;
        Q_EMIT errorChanged();
    }
}

void Playback::traceBarUpdated(QQuickItem *bar)
{
    if (!StartTrace::enabled() || !StartTrace::step(StartTrace::Step::BarUpdated)) {
        return;
    }
    if (bar && bar->window()) {
        // The signal can come from the render thread. The context object makes the call run in this thread.
        connect(
            bar->window(),
            &QQuickWindow::frameSwapped,
            this,
            []() {
                StartTrace::step(StartTrace::Step::FirstFrame);
            },
            Qt::SingleShotConnection);
    }
}

void Playback::traceCoverShown()
{
    StartTrace::step(StartTrace::Step::CoverShown);
}

void Playback::dismissError()
{
    setError({});
}

void Playback::bindServer()
{
    SubsonicClient *client = m_session->subsonic();
    if (client == m_client) {
        return;
    }
    m_sync.reset();
    m_client = client;
    if (m_details) {
        m_details->reset();
    }
    if (m_links) {
        m_links->reset();
    }
    // The group belongs to one server: the stream addresses and the song ids are the ones of this server.
    if (m_group->inGroup() || m_group->isJoining()) {
        m_group->leave();
    }
    // The songs of the old server mean nothing to the new server.
    m_controller->stop();
    m_queue.clear();
    if (!client) {
        return;
    }

    PlayQueueSync::Timing timing;
    timing.positionIntervalMs = m_queueWriteInterval * 1000;
    m_sync = std::make_unique<PlayQueueSync>(client, &m_queue, timing);
    m_sync->setSuspended(m_queueSyncSuspended);
    // The queue of writes sends the queue at once when online, and keeps the last queue for the server in offline mode.
    m_sync->setSaveFunction([this](const QStringList &songIds, int currentIndex, qint64 positionMs, std::function<void(ApiResult<Nothing>)> done) {
        if (WriteQueue *writes = m_session->writeQueue()) {
            writes->savePlayQueue(songIds, currentIndex, positionMs, this, std::move(done));
        } else {
            done(ApiError{ApiError::Kind::Storage, QStringLiteral("There is no server."), 0});
        }
    });
    // The local copy of the queue goes to the library cache of the profile. The database work runs on the thread of the library.
    m_sync->setLocalSaveFunction([this](const QStringList &songIds, int currentIndex, qint64 positionMs) {
        if (LibraryService *library = m_session->library()) {
            const PlayQueueCopy copy{songIds, currentIndex, positionMs, QDateTime::currentMSecsSinceEpoch()};
            library->run<bool>(
                [copy](LibraryStore &store) {
                    return PlayQueueCopyStore(store).save(copy);
                },
                this,
                [](bool) {});
        }
    });
    connect(m_sync.get(), &PlayQueueSync::restored, this, [this](const ServerPlayQueue &stored) {
        m_controller->restore(stored.songs, stored.currentIndex, stored.positionMs);
    });
    // The server wins when it answers. When it cannot be read, the queue comes from the local copy.
    connect(m_sync.get(), &PlayQueueSync::restoreFailed, this, &Playback::restoreFromLocalCopy);
    connect(m_controller.get(), &PlaybackController::playingChanged, m_sync.get(), [this]() {
        m_sync->setPlaying(m_controller->isPlaying());
    });
    connect(m_controller.get(), &PlaybackController::positionChanged, m_sync.get(), [this]() {
        m_sync->setPositionMs(m_controller->positionMs());
    });
    if (m_restoreQueue) {
        m_sync->restore();
    } else {
        m_sync->skipRestore();
    }
}

void Playback::restoreFromLocalCopy()
{
    LibraryService *library = m_session->library();
    if (!m_sync || !library) {
        return;
    }
    PlayQueueSync *sync = m_sync.get();
    library->run<ServerPlayQueue>(
        [](LibraryStore &store) {
            const PlayQueueCopy copy = PlayQueueCopyStore(store).load();
            return PlayQueueCopyStore::toQueue(copy, store.songsByIds(copy.songIds));
        },
        sync,
        [sync](ServerPlayQueue copy) {
            sync->useLocalCopy(copy);
        });
}

void Playback::setQueueSyncSuspended(bool suspended)
{
    m_queueSyncSuspended = suspended;
    if (m_sync) {
        m_sync->setSuspended(suspended);
    }
}

void Playback::findMoreSongs(const Song &lastSong)
{
    SubsonicClient *client = m_client;
    // Offline mode has no source of more songs: they come from the server.
    if (lastSong.isRadio() || !client || m_session->offlineMode()->isOffline()) {
        m_controller->continueWith({});
        return;
    }
    // The songs that are not in the queue yet. The answer is for the server of the request only.
    const auto answer = [this, client](const QList<Song> &songs) {
        if (client != m_client) {
            return;
        }
        QSet<QString> queued;
        for (const Song &song : m_queue.songs()) {
            queued.insert(song.id);
        }
        QList<Song> fresh;
        for (const Song &song : songs) {
            if (!queued.contains(song.id)) {
                fresh.append(song);
            }
        }
        m_controller->continueWith(fresh);
    };
    const auto askForRandomSongs = [this, client, answer]() {
        client->getRandomSongs(kAutoContinueSongs, this, [answer](ApiResult<QList<Song>> result) {
            answer(result.ok() ? result.value() : QList<Song>());
        });
    };
    if (lastSong.artistId.isEmpty()) {
        askForRandomSongs();
        return;
    }
    client->getSimilarSongs(lastSong.artistId, kAutoContinueSongs, this, [answer, askForRandomSongs](ApiResult<QList<Song>> result) {
        // Navidrome has no similar songs without an external source. Then the random songs are the answer.
        if (result.ok() && !result.value().isEmpty()) {
            answer(result.value());
        } else {
            askForRandomSongs();
        }
    });
}

void Playback::useList(const QVariantMap &list, int row, Mode mode)
{
    LibraryService *library = m_session->library();
    if (!library) {
        return;
    }
    LibraryQuery query = songQueryFromList(list, m_session->offlineMode()->isOffline());
    if (mode == Mode::ShufflePlay) {
        // A list that is too long for the queue gives a random sample, and not its first songs.
        query.sort = SortSpec{SortField::Random, false};
    }
    library->run<Fetched>(
        [query, row](LibraryStore &store) {
            Fetched fetched;
            // A list that is too long for the queue gives the songs from the row on.
            const int total = store.count(query);
            const int first = total > kMaxListSongs ? std::max(row, 0) : 0;
            const QVariantList rows = store.fetch(query, first, kMaxListSongs);
            fetched.songs.reserve(rows.size());
            for (const QVariant &value : rows) {
                fetched.songs.append(value.value<Song>());
            }
            fetched.startRow = row - first;
            return fetched;
        },
        this,
        [this, mode](Fetched fetched) {
            applySongs(fetched.songs, fetched.startRow, mode);
        });
}

void Playback::applySongs(const QList<Song> &songs, int startRow, Mode mode)
{
    switch (mode) {
    case Mode::Play:
        m_controller->playSongs(songs, startRow);
        break;
    case Mode::ShufflePlay: {
        // The queue shuffles the play order in replace() when shuffle is on. Do not shuffle the list two times.
        if (m_queue.shuffle() && !m_group->inGroup()) {
            const QList<int> order = shuffledOrder(songs, m_queue.modes()->shuffleStyle(), *QRandomGenerator::global());
            m_controller->playSongs(songs, order.isEmpty() ? 0 : order.first());
            break;
        }
        QList<Song> shuffled;
        shuffled.reserve(songs.size());
        for (const int index : shuffledOrder(songs, m_queue.modes()->shuffleStyle(), *QRandomGenerator::global())) {
            shuffled.append(songs.at(index));
        }
        m_controller->playSongs(shuffled, 0);
        break;
    }
    case Mode::PlayNext:
        enqueue(songs, true);
        break;
    case Mode::Append:
        enqueue(songs, false);
        break;
    }
}

void Playback::enqueue(const QList<Song> &songs, bool afterCurrent)
{
    if (m_group->inGroup()) {
        m_group->enqueue(songs, afterCurrent ? Placement::AfterCurrent : Placement::End);
    } else if (afterCurrent) {
        m_queue.playNext(songs);
    } else {
        m_queue.append(songs);
    }
}

void Playback::play(const QVariantMap &list, int row)
{
    useList(list, row, Mode::Play);
}

void Playback::shufflePlay(const QVariantMap &list)
{
    useList(list, 0, Mode::ShufflePlay);
}

void Playback::playNext(const QVariantMap &list)
{
    useList(list, 0, Mode::PlayNext);
}

void Playback::addToQueue(const QVariantMap &list)
{
    useList(list, 0, Mode::Append);
}

void Playback::playSimilar(const QString &id, const QVariant &seed)
{
    SubsonicClient *client = m_client;
    if (id.isEmpty() || !client) {
        return;
    }
    if (m_session->offlineMode()->isOffline()) {
        Q_EMIT message(i18nc("@info:status", "Not available in offline mode"));
        return;
    }
    const std::optional<Song> first = seed.canConvert<Song>() ? std::optional<Song>(seed.value<Song>()) : std::nullopt;
    const int run = ++m_similarRun;
    client->getSimilarSongs(id, kSimilarSongs, this, [this, client, run, first](ApiResult<QList<Song>> result) {
        // The answer of an older call, and the answer for another server, are not for this click.
        if (run != m_similarRun || client != m_client) {
            return;
        }
        if (!result.ok()) {
            Q_EMIT message(i18nc("@info:status", "Similar songs could not be loaded: %1", m_session->describe(result.error())));
            return;
        }
        // The seed comes first. A song of the answer is in the queue once.
        QList<Song> songs;
        QSet<QString> ids;
        if (first) {
            songs.append(*first);
            ids.insert(first->id);
        }
        for (const Song &song : result.value()) {
            if (!ids.contains(song.id)) {
                songs.append(song);
                ids.insert(song.id);
            }
        }
        if (songs.size() <= (first ? 1 : 0)) {
            Q_EMIT message(i18nc("@info:status", "No similar songs found."));
            return;
        }
        m_controller->playSongs(songs, 0);
    });
}

void Playback::playSongList(const QVariantList &songs, int row)
{
    QList<Song> list;
    int startRow = 0;
    for (int i = 0; i < songs.size(); ++i) {
        if (!songs.at(i).canConvert<Song>()) {
            // A value that is not a song is not in the queue. The row counts the songs that are.
            continue;
        }
        if (i == row) {
            startRow = int(list.size());
        }
        list.append(songs.at(i).value<Song>());
    }
    // A list that is too long for the queue gives the songs from the row on.
    if (list.size() > kMaxListSongs) {
        list = list.mid(startRow, kMaxListSongs);
        startRow = 0;
    }
    if (!list.isEmpty()) {
        m_controller->playSongs(list, startRow);
    }
}

void Playback::playSong(const QVariant &song)
{
    if (song.canConvert<Song>()) {
        m_controller->playSongs({song.value<Song>()}, 0);
    }
}

void Playback::playSongNext(const QVariant &song)
{
    if (song.canConvert<Song>()) {
        enqueue({song.value<Song>()}, true);
    }
}

void Playback::addSongToQueue(const QVariant &song)
{
    if (song.canConvert<Song>()) {
        enqueue({song.value<Song>()}, false);
    }
}

bool Playback::quitNeedsConfirmation() const
{
    return m_group && m_group->role() == GroupPlayback::Role::Host;
}

void Playback::requestQuit()
{
    if (quitNeedsConfirmation()) {
        Q_EMIT quitConfirmationRequested();
        return;
    }
    QCoreApplication::quit();
}

void Playback::shutdown()
{
    if (!m_sync) {
        return;
    }
    m_sync->setPlaying(false);
    m_sync->flush();
    if (m_sync->isSaving()) {
        QEventLoop loop;
        QTimer::singleShot(2000, &loop, &QEventLoop::quit);
        connect(m_sync.get(), &PlayQueueSync::saveFinished, &loop, &QEventLoop::quit);
        loop.exec();
    }
}
} // namespace Araeplay
