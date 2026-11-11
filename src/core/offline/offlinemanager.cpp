// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/offline/offlinemanager.h"

#include <QDir>
#include <QFileInfo>
#include <QPointer>
#include <QThread>

#include <algorithm>
#include <utility>

namespace Araeplay
{
namespace
{
/// The error code of the OpenSubsonic API for "the data was not found".
constexpr int kNotFoundCode = 70;

bool isNotFound(const ApiError &error)
{
    return error.kind == ApiError::Kind::Server && error.code == kNotFoundCode;
}

/// True when the file on the disk is not the file that the server has now.
/// The update time counts only when the record and the library cache both have one.
bool changedOnTheServer(const OfflineFile &file, const Song &song)
{
    if (file.server.size != song.size || file.server.suffix != song.suffix) {
        return true;
    }
    return !file.server.marker.isEmpty() && !song.updatedAt.isEmpty() && file.server.marker != song.updatedAt;
}
} // namespace

struct OfflineManager::SyncRun {
    QList<OfflinePin> queue;
    OfflineSyncReport report;
};

OfflineManager::OfflineManager(HttpTransport *transport, QObject *parent)
    : QObject(parent)
    , m_transport(transport)
    , m_downloader(transport)
{
    // The state of the songs changes with each file. The models of the user interface read the pins again.
    connect(&m_downloader, &OfflineDownloader::overviewChanged, this, &OfflineManager::pinsChanged);
    // The set of the playable files changes when a file is final and when the clean up removes files.
    connect(&m_downloader, &OfflineDownloader::playableFilesChanged, this, &OfflineManager::reloadLocalState);
    connect(&m_downloader, &OfflineDownloader::auxiliaryFilesChanged, this, &OfflineManager::reloadLocalState);
}

OfflineManager::~OfflineManager()
{
    if (m_lyricsService) {
        m_lyricsService->setLocalSource({});
    }
    // The thread of a move posts its results to this object. It ends before the object goes away.
    if (m_moveCancelled) {
        m_moveCancelled->store(true);
    }
    if (m_moveThread) {
        m_moveThread->wait();
    }
}

// Environment.

void OfflineManager::setServer(LibraryService *library, SubsonicClient *client, LyricsService *lyrics, const QString &profileId)
{
    ++m_serverGeneration;
    // The work for the old server ends. The old library is still valid in this call, so the downloads go back to its queue.
    m_downloader.setClient(client);
    m_downloader.setLyricsService(lyrics);
    m_downloader.setLibrary(library);
    if (m_lyricsService != lyrics) {
        if (m_lyricsService) {
            m_lyricsService->setLocalSource({});
        }
        m_lyricsService = lyrics;
        if (lyrics) {
            lyrics->setLocalSource([this](const QString &songId, QObject *context, std::function<void(std::optional<LyricsResult>)> answer) {
                lookUpLyrics(songId, context, std::move(answer));
            });
        }
    }
    m_songsWithLyrics.clear();
    m_library = library;
    m_client = client;
    m_profileId = profileId;
    m_pinning.clear();
    m_albumRowIds.clear();
    m_albumRowsBusy = false;
    m_reloadingFiles = false;
    m_reloadFilesAgain = false;
    if (m_run) {
        OfflineSyncReport report;
        report.outcome = OfflineSyncReport::Outcome::NoServer;
        m_run.reset();
        m_syncing = false;
        Q_EMIT syncFinished(report);
    }
    if (!m_moving) {
        applyStorage();
    }
    reloadLocalState();
}

void OfflineManager::applyStorage()
{
    const QString root = m_settings.storageChosen ? storageRoot() : QString();
    m_downloader.setStorage(root, m_profileId);
    m_files.setStorage(root, m_profileId);
}

void OfflineManager::reloadLocalState()
{
    if (!m_library) {
        m_files.setFiles({});
        m_songsWithLyrics.clear();
        return;
    }
    if (m_reloadingFiles) {
        m_reloadFilesAgain = true;
        return;
    }
    m_reloadingFiles = true;
    struct State {
        QHash<QString, QString> paths;
        QSet<QString> songsWithLyrics;
    };
    m_library->run<State>(
        [](LibraryStore &library) {
            const OfflineStore store(library);
            return State{store.playablePaths(), store.songsWithLyrics()};
        },
        this,
        [this, generation = m_serverGeneration](State state) {
            if (generation != m_serverGeneration) {
                return;
            }
            m_reloadingFiles = false;
            m_songsWithLyrics = std::move(state.songsWithLyrics);
            m_files.setFiles(state.paths);
            if (std::exchange(m_reloadFilesAgain, false)) {
                reloadLocalState();
            }
        });
}

void OfflineManager::lookUpLyrics(const QString &songId, QObject *context, std::function<void(std::optional<LyricsResult>)> answer)
{
    if (!m_library || !m_songsWithLyrics.contains(songId)) {
        QMetaObject::invokeMethod(
            context,
            [answer = std::move(answer)]() {
                answer(std::nullopt);
            },
            Qt::QueuedConnection);
        return;
    }
    m_library->run<std::optional<OfflineLyrics>>(
        [songId](LibraryStore &library) {
            return OfflineStore(library).lyrics(songId);
        },
        context,
        [answer = std::move(answer)](std::optional<OfflineLyrics> stored) {
            if (!stored) {
                answer(std::nullopt);
                return;
            }
            if (!stored->found) {
                answer(LyricsResult::notFound());
                return;
            }
            Lyrics lyrics;
            lyrics.synced = stored->lyrics.synced;
            lyrics.lines = stored->lyrics.lines;
            lyrics.source = stored->source == QLatin1String("lrclib") ? Lyrics::Source::Lrclib : Lyrics::Source::Server;
            answer(LyricsResult::found(std::move(lyrics)));
        });
}

void OfflineManager::reportLostFile(const QString &songId)
{
    m_files.remove(songId);
    // A folder of a drive that is not mounted looks like a folder with lost files. Then the records stay.
    const OfflineStorage storage(m_files.hasStorage() ? storageRoot() : QString(), m_profileId);
    if (!m_library || !storage.isValid() || !QFileInfo(storage.profileDirectory()).isDir()) {
        return;
    }
    m_library->run<bool>(
        [songId](LibraryStore &library) {
            return OfflineStore(library).markFileLost(songId);
        },
        this,
        [this, generation = m_serverGeneration](bool) {
            if (generation == m_serverGeneration) {
                m_downloader.kick();
                Q_EMIT pinsChanged();
            }
        });
}

QString OfflineManager::storageRoot() const
{
    return m_settings.effectiveDirectory(m_dataDirectory);
}

void OfflineManager::setSettings(const OfflineSettings &settings, const QString &dataDirectory)
{
    if (m_moving) {
        return;
    }
    m_settings = settings;
    m_dataDirectory = dataDirectory;
    m_downloader.setQuality(settings.quality);
    // Without the choice of the user there is no folder. The downloader does nothing then.
    applyStorage();
    m_downloader.kick();
}

void OfflineManager::start()
{
    m_downloader.start();
}

void OfflineManager::setAllowed(bool allowed)
{
    m_allowed = allowed;
    m_downloader.setAllowed(allowed);
    if (allowed) {
        pumpAlbumRows();
    }
}

bool OfflineManager::isLostConnection(const ApiError &error)
{
    switch (error.kind) {
    case ApiError::Kind::Network:
    case ApiError::Kind::Certificate:
    case ApiError::Kind::NotTls:
    case ApiError::Kind::TlsFailed:
    case ApiError::Kind::NeedsTls:
    case ApiError::Kind::Auth:
    case ApiError::Kind::Http:
    case ApiError::Kind::Offline:
        return true;
    default:
        return false;
    }
}

PinError OfflineManager::pinErrorOf(const ApiError &error)
{
    if (isLostConnection(error)) {
        return PinError::Unreachable;
    }
    if (isNotFound(error)) {
        return PinError::NotFound;
    }
    return error.kind == ApiError::Kind::Storage ? PinError::Database : PinError::ServerError;
}

QString OfflineManager::describe(const ApiError &error)
{
    switch (error.kind) {
    case ApiError::Kind::Network:
        return QStringLiteral("The server cannot be reached.");
    case ApiError::Kind::Auth:
        return QStringLiteral("The server refused the login.");
    case ApiError::Kind::Http:
        return QStringLiteral("The server answered with the HTTP status %1.").arg(error.code);
    case ApiError::Kind::Server:
        return QStringLiteral("The server answered with an error (code %1): %2").arg(error.code).arg(error.detail);
    case ApiError::Kind::Parse:
        return QStringLiteral("The answer of the server is not valid.");
    case ApiError::Kind::Storage:
        return QStringLiteral("The library cache failed: %1").arg(error.detail);
    default:
        return QStringLiteral("The secure connection to the server failed.");
    }
}

// Reading a container from the server.

void OfflineManager::fetchContainer(PinKind kind, const QString &itemId, std::function<void(ApiResult<Container>)> answer)
{
    // The answer of a server that the application has left does nothing.
    const auto done = [this, generation = m_serverGeneration, answer = std::move(answer)](ApiResult<Container> result) {
        if (generation == m_serverGeneration) {
            answer(std::move(result));
        }
    };
    switch (kind) {
    case PinKind::Album:
        m_client->getAlbum(itemId, this, [itemId, done = std::move(done)](ApiResult<AlbumDetail> result) {
            if (!result.ok()) {
                done(result.error());
                return;
            }
            Container container;
            container.kind = PinKind::Album;
            container.id = itemId;
            container.name = result.value().album.name;
            container.coverArtId = result.value().album.coverArtId;
            container.songs = result.value().songs;
            container.album = result.value().album;
            // The answer of an album may leave the id of the album out of its songs.
            for (Song &song : container.songs) {
                if (song.albumId.isEmpty()) {
                    song.albumId = itemId;
                }
            }
            done(std::move(container));
        });
        break;
    case PinKind::Playlist:
        m_client->getPlaylist(itemId, this, [itemId, done = std::move(done)](ApiResult<PlaylistDetail> result) {
            if (!result.ok()) {
                done(result.error());
                return;
            }
            Container container;
            container.kind = PinKind::Playlist;
            container.id = itemId;
            container.name = result.value().playlist.name;
            container.coverArtId = result.value().playlist.coverArtId;
            container.songs = result.value().songs;
            container.playlist = result.value().playlist;
            done(std::move(container));
        });
        break;
    case PinKind::Song:
        m_client->getSong(itemId, this, [itemId, done = std::move(done)](ApiResult<Song> result) {
            if (!result.ok()) {
                done(result.error());
                return;
            }
            Container container;
            container.kind = PinKind::Song;
            container.id = itemId;
            container.name = result.value().title;
            container.coverArtId = result.value().coverArtKey();
            container.songs = {result.value()};
            done(std::move(container));
        });
        break;
    }
}

// Storing a container.

void OfflineManager::applyContainer(const Container &container, bool create, const QStringList &keepMissing, std::function<void(ApplyResult)> done)
{
    m_library->run<ApplyResult>(
        [container, create, keepMissing](LibraryStore &library) {
            OfflineStore store(library);
            ApplyResult result;
            const auto fail = [&](const QString &error) {
                result.error = error.isEmpty() ? QStringLiteral("The library cache failed.") : error;
                return result;
            };

            // The rows of the library cache. The generation of the last sync keeps them out of the next prune of that sync.
            QStringList ids;
            for (const Song &song : container.songs) {
                ids.append(song.id);
            }
            QHash<QString, Song> existing;
            for (const Song &song : library.songsByIds(ids)) {
                existing.insert(song.id, song);
            }
            QList<Song> songs = container.songs;
            QList<Artist> artists;
            for (Song &song : songs) {
                // The cover of a song in the cache is the cover of its album. A row that exists keeps its value.
                const QString known = existing.value(song.id).coverArtId;
                if (!known.isEmpty()) {
                    song.coverArtId = known;
                } else if (container.album && !container.album->coverArtId.isEmpty()) {
                    song.coverArtId = container.album->coverArtId;
                }
                Artist artist;
                artist.id = song.artistId;
                artist.name = song.artistName;
                if (!artist.id.isEmpty()) {
                    artists.append(artist);
                }
            }
            const int generation = library.currentGeneration();
            if (!library.upsertSongs(songs, generation)) {
                return fail(library.lastError());
            }
            if (container.album) {
                Artist artist;
                artist.id = container.album->artistId;
                artist.name = container.album->artistName;
                if (!artist.id.isEmpty()) {
                    artists.append(artist);
                }
                if (!library.upsertAlbums({*container.album}, generation)) {
                    return fail(library.lastError());
                }
            }
            if (!library.insertMissingArtists(artists, generation)) {
                return fail(library.lastError());
            }
            if (container.playlist && (!library.upsertPlaylist(*container.playlist) || !library.setPlaylistSongs(container.id, ids))) {
                return fail(library.lastError());
            }

            // The members: the songs of the server, and the songs that the server has deleted but that the pin keeps.
            const QStringList oldMembers = store.memberSongIds(container.kind, container.id);
            QStringList members = ids;
            for (const QString &id : keepMissing) {
                if (!members.contains(id)) {
                    members.append(id);
                }
            }
            const bool stored = create ? store.pin(container.kind, container.id, container.name, container.coverArtId, members)
                                       : store.updatePinInfo(container.kind, container.id, container.name, container.coverArtId)
                    && store.setMembers(container.kind, container.id, members);
            if (!stored) {
                return fail(store.lastError());
            }
            for (const QString &id : members) {
                if (!oldMembers.contains(id)) {
                    ++result.added;
                }
            }
            for (const QString &id : oldMembers) {
                if (!members.contains(id)) {
                    ++result.removed;
                }
            }

            // The state of each song against the file on the disk.
            const QSet<QString> fromServer(ids.begin(), ids.end());
            const QList<Song> current = library.songsByIds(ids); // With the update time of the library cache.
            for (const Song &song : current) {
                const std::optional<OfflineFile> file = store.file(song.id);
                if (!file) {
                    continue;
                }
                OfflineFile state = *file;
                if (state.remote == RemoteState::Missing && store.markPresent(song.id)) {
                    state.remote = RemoteState::Current;
                }
                if (state.hasFile() && state.remote == RemoteState::Current && changedOnTheServer(state, song) && store.markChanged(song.id)) {
                    ++result.changed;
                }
            }
            for (const QString &id : keepMissing) {
                const std::optional<OfflineFile> file = store.file(id);
                if (!fromServer.contains(id) && file && file->remote != RemoteState::Missing && store.markMissing(id)) {
                    ++result.missing;
                }
            }
            result.ok = true;
            return result;
        },
        this,
        [this, done = std::move(done)](ApplyResult result) {
            m_library->notifyChanged();
            done(std::move(result));
        });
}

void OfflineManager::markAllMissing(PinKind kind, const QString &itemId, std::function<void(ApplyResult)> done)
{
    m_library->run<ApplyResult>(
        [kind, itemId](LibraryStore &library) {
            OfflineStore store(library);
            ApplyResult result;
            for (const QString &id : store.memberSongIds(kind, itemId)) {
                const std::optional<OfflineFile> file = store.file(id);
                if (file && file->remote != RemoteState::Missing && store.markMissing(id)) {
                    ++result.missing;
                }
            }
            result.ok = true;
            return result;
        },
        this,
        std::move(done));
}

// Album rows.

void OfflineManager::requestAlbumRows(const QList<Song> &songs)
{
    for (const Song &song : songs) {
        if (!song.albumId.isEmpty()) {
            m_albumRowIds.insert(song.albumId);
        }
    }
    pumpAlbumRows();
}

void OfflineManager::pumpAlbumRows()
{
    if (m_albumRowsBusy || m_albumRowIds.isEmpty() || !m_library || !m_client || !m_allowed) {
        return;
    }
    m_albumRowsBusy = true;
    const QStringList wanted(m_albumRowIds.begin(), m_albumRowIds.end());
    m_albumRowIds.clear();
    m_library->run<QStringList>(
        [wanted](LibraryStore &library) {
            return library.missingAlbumIds(wanted);
        },
        this,
        [this, generation = m_serverGeneration](QStringList missing) {
            if (generation == m_serverGeneration) {
                fetchAlbumRows(std::move(missing), {});
            }
        });
}

void OfflineManager::fetchAlbumRows(QStringList missing, QList<Album> found)
{
    const quint64 generation = m_serverGeneration;
    if (missing.isEmpty() || !m_client || !m_allowed) {
        const auto finish = [this, generation]() {
            if (generation == m_serverGeneration) {
                m_albumRowsBusy = false;
                pumpAlbumRows();
            }
        };
        if (found.isEmpty()) {
            finish();
            return;
        }
        m_library->run<bool>(
            [found](LibraryStore &library) {
                QList<Artist> artists;
                for (const Album &album : found) {
                    if (!album.artistId.isEmpty()) {
                        Artist artist;
                        artist.id = album.artistId;
                        artist.name = album.artistName;
                        artists.append(artist);
                    }
                }
                const int current = library.currentGeneration();
                return library.upsertAlbums(found, current) && library.insertMissingArtists(artists, current);
            },
            this,
            [this, generation, finish](bool) {
                if (generation == m_serverGeneration) {
                    m_library->notifyChanged();
                }
                finish();
            });
        return;
    }
    // One album at a time: the server has a limit, and the rows are not urgent.
    const QString id = missing.takeFirst();
    m_client->getAlbum(id, this, [this, generation, missing, found](ApiResult<AlbumDetail> result) mutable {
        if (generation != m_serverGeneration) {
            return;
        }
        if (result.ok()) {
            found.append(result.value().album);
        } else if (isLostConnection(result.error())) {
            missing.clear(); // The next sync asks again.
        }
        fetchAlbumRows(std::move(missing), std::move(found));
    });
}

// Pins.

void OfflineManager::pin(PinKind kind, const QString &itemId)
{
    const QString key = QString::number(static_cast<int>(kind)) + QLatin1Char('/') + itemId;
    const auto finish = [this, kind, itemId, key](PinError error) {
        m_pinning.remove(key);
        Q_EMIT pinFinished(kind, itemId, error);
        if (error == PinError::None) {
            Q_EMIT pinsChanged();
            m_downloader.kick();
            if (!m_settings.storageChosen) {
                Q_EMIT storageNotChosen();
            }
        }
    };
    if (!m_client || m_pinning.contains(key)) {
        QMetaObject::invokeMethod(
            this,
            [finish, busy = m_client != nullptr]() {
                finish(busy ? PinError::Busy : PinError::NoServer);
            },
            Qt::QueuedConnection);
        return;
    }
    m_pinning.insert(key);
    fetchContainer(kind, itemId, [this, finish](ApiResult<Container> result) {
        if (!result.ok()) {
            finish(pinErrorOf(result.error()));
            return;
        }
        const QList<Song> songs = result.value().songs;
        applyContainer(result.value(), true, {}, [this, finish, songs](ApplyResult applied) {
            finish(applied.ok ? PinError::None : PinError::Database);
            if (applied.ok) {
                requestAlbumRows(songs);
            }
        });
    });
}

void OfflineManager::unpin(PinKind kind, const QString &itemId)
{
    if (!m_library) {
        return;
    }
    m_library->run<bool>(
        [kind, itemId](LibraryStore &library) {
            return OfflineStore(library).unpin(kind, itemId);
        },
        this,
        [this, kind, itemId](bool) {
            m_downloader.collectGarbage();
            m_downloader.kick();
            Q_EMIT unpinFinished(kind, itemId);
            Q_EMIT pinsChanged();
        });
}

void OfflineManager::pins(QObject *context, std::function<void(QList<OfflinePin>)> done)
{
    if (!m_library) {
        done({});
        return;
    }
    m_library->run<QList<OfflinePin>>(
        [](LibraryStore &library) {
            return OfflineStore(library).pins();
        },
        context,
        std::move(done));
}

void OfflineManager::pinById(PinKind kind, const QString &itemId, QObject *context, std::function<void(std::optional<OfflinePin>)> done)
{
    if (!m_library) {
        done(std::nullopt);
        return;
    }
    m_library->run<std::optional<OfflinePin>>(
        [kind, itemId](LibraryStore &library) {
            return OfflineStore(library).pinById(kind, itemId);
        },
        context,
        std::move(done));
}

// Sync.

void OfflineManager::sync()
{
    if (m_syncing) {
        return;
    }
    if (!m_client) {
        OfflineSyncReport report;
        report.outcome = OfflineSyncReport::Outcome::NoServer;
        Q_EMIT syncFinished(report);
        return;
    }
    if (!m_allowed) {
        OfflineSyncReport report;
        report.outcome = OfflineSyncReport::Outcome::NotAllowed;
        Q_EMIT syncFinished(report);
        return;
    }
    m_syncing = true;
    m_run = std::make_unique<SyncRun>();
    Q_EMIT syncStarted();
    pins(this, [this](QList<OfflinePin> pins) {
        if (!m_run) {
            return;
        }
        m_run->queue = std::move(pins);
        syncNext();
    });
}

void OfflineManager::syncNext()
{
    if (!m_run) {
        return;
    }
    if (!m_allowed) {
        finishSync(OfflineSyncReport::Outcome::NotAllowed, QString());
        return;
    }
    if (m_run->queue.isEmpty()) {
        finishSync(OfflineSyncReport::Outcome::Done, m_run->report.error);
        return;
    }
    const OfflinePin pin = m_run->queue.takeFirst();
    syncPin(pin);
}

void OfflineManager::syncPin(const OfflinePin &pin)
{
    OfflineSyncReport &report = m_run->report;
    ++report.pinsChecked;
    const auto pinFailed = [this](const ApiError &error) {
        OfflineSyncReport &report = m_run->report;
        report.error = describe(error);
        if (isLostConnection(error)) {
            finishSync(OfflineSyncReport::Outcome::Unreachable, report.error);
            return;
        }
        ++report.pinsFailed;
        syncNext();
    };
    const PinKind kind = pin.kind;
    const QString itemId = pin.itemId;
    fetchContainer(kind, itemId, [this, kind, itemId, pinFailed](ApiResult<Container> result) {
        if (!m_run) {
            return;
        }
        if (!result.ok()) {
            if (!isNotFound(result.error())) {
                pinFailed(result.error());
                return;
            }
            // The server has no more the container. A playlist keeps its songs as they are. The songs of an album or of a song
            // pin are not on the server any more.
            if (kind == PinKind::Playlist) {
                syncNext();
                return;
            }
            markAllMissing(kind, itemId, [this](ApplyResult marked) {
                if (m_run) {
                    m_run->report.songsMissing += marked.missing;
                    syncNext();
                }
            });
            return;
        }
        const Container container = result.value();
        // A song that the container lost: ask the server whether the song is still there.
        m_library->run<QStringList>(
            [container](LibraryStore &library) {
                QStringList fresh;
                for (const Song &song : container.songs) {
                    fresh.append(song.id);
                }
                QStringList removed;
                for (const QString &id : OfflineStore(library).memberSongIds(container.kind, container.id)) {
                    if (!fresh.contains(id)) {
                        removed.append(id);
                    }
                }
                return removed;
            },
            this,
            [this, container](QStringList removed) {
                if (m_run) {
                    checkRemoved(container, removed, 0, {}, {});
                }
            });
    });
}

void OfflineManager::checkRemoved(const Container &container, const QStringList &removed, int index, QStringList keep, QStringList missing)
{
    if (!m_run) {
        return;
    }
    if (index >= removed.size()) {
        // The members that stay deleted on the server are kept. The others are marked by applyContainer.
        QStringList keepAll = keep;
        keepAll.append(missing);
        applyContainer(container, false, keepAll, [this, container](ApplyResult applied) {
            if (!m_run) {
                return;
            }
            OfflineSyncReport &report = m_run->report;
            if (!applied.ok) {
                ++report.pinsFailed;
                report.error = applied.error;
            } else {
                report.songsAdded += applied.added;
                report.songsRemoved += applied.removed;
                report.songsChanged += applied.changed;
                report.songsMissing += applied.missing;
                requestAlbumRows(container.songs);
            }
            syncNext();
        });
        return;
    }
    const QString id = removed.at(index);
    m_client->getSong(id, this, [this, generation = m_serverGeneration, container, removed, index, keep, missing, id](ApiResult<Song> result) mutable {
        if (!m_run || generation != m_serverGeneration) {
            return;
        }
        if (result.ok()) {
            // The song is on the server in another container. It leaves this pin.
        } else if (isNotFound(result.error())) {
            missing.append(id);
        } else if (isLostConnection(result.error())) {
            m_run->report.error = describe(result.error());
            finishSync(OfflineSyncReport::Outcome::Unreachable, m_run->report.error);
            return;
        } else {
            // The state is not known. The pin keeps the song, and the next sync looks again.
            keep.append(id);
        }
        checkRemoved(container, removed, index + 1, keep, missing);
    });
}

void OfflineManager::finishSync(OfflineSyncReport::Outcome outcome, const QString &error)
{
    if (!m_run) {
        return;
    }
    OfflineSyncReport report = m_run->report;
    report.outcome = outcome;
    report.error = error;
    m_run.reset();
    m_syncing = false;
    m_downloader.collectGarbage();
    m_downloader.kick();
    Q_EMIT pinsChanged();
    Q_EMIT syncFinished(report);
}

// Quality.

void OfflineManager::redownloadAll()
{
    if (!m_library) {
        return;
    }
    const QString key = m_settings.quality.key();
    m_library->run<int>(
        [key](LibraryStore &library) {
            return OfflineStore(library).requeueForQuality(key);
        },
        this,
        [this](int count) {
            m_downloader.kick();
            Q_EMIT redownloadQueued(count);
            Q_EMIT pinsChanged();
        });
}

// Folder.

void OfflineManager::cancelStorageMove()
{
    if (m_moveCancelled) {
        m_moveCancelled->store(true);
    }
}

void OfflineManager::finishMove(bool ok, bool cancelled, StorageMoveError error)
{
    m_moving = false;
    m_moveCancelled.reset();
    m_downloader.setMoving(false);
    m_downloader.kick();
    Q_EMIT storageMoveFinished(ok, cancelled, error);
}

void OfflineManager::changeStorageDirectory(const QString &newDirectory)
{
    if (m_moving) {
        return;
    }
    const QString target = OfflineSettings::cleanDirectory(newDirectory);
    const QString oldRoot = QDir::cleanPath(storageRoot());
    const auto refuse = [this](StorageMoveError error) {
        QMetaObject::invokeMethod(
            this,
            [this, error]() {
                Q_EMIT storageMoveFinished(false, false, error);
            },
            Qt::QueuedConnection);
    };
    if (target.isEmpty()) {
        refuse(StorageMoveError::NotAbsolute);
        return;
    }
    if (target == oldRoot) {
        refuse(StorageMoveError::SameFolder);
        return;
    }
    const auto contains = [](const QString &outer, const QString &inner) {
        return inner.startsWith(outer + QLatin1Char('/'));
    };
    if (contains(oldRoot, target) || contains(target, oldRoot)) {
        refuse(StorageMoveError::Nested);
        return;
    }
    // The folder is created now, so a path that cannot be used fails before anything stops.
    if (OfflineStorage::checkRoot(target, true) != OfflineStorage::RootProblem::None) {
        refuse(StorageMoveError::NotUsable);
        return;
    }

    m_moving = true;
    m_moveCancelled = std::make_shared<std::atomic<bool>>(false);
    // The downloads stop and keep no file open. The files that are final stay in the old folder.
    m_downloader.setMoving(true);

    const auto cancelled = m_moveCancelled;
    QPointer<OfflineManager> self(this);
    QThread *thread = QThread::create([self, oldRoot, target, cancelled]() {
        const auto deliver = [self](std::function<void(OfflineManager &)> call) {
            if (self) {
                QMetaObject::invokeMethod(
                    self.data(),
                    [self, call = std::move(call)]() {
                        if (self) {
                            call(*self);
                        }
                    },
                    Qt::QueuedConnection);
            }
        };
        // The copy needs the space of all files, and a margin.
        const qint64 used = [&]() {
            qint64 total = 0;
            const QDir root(oldRoot);
            for (const QString &profile : root.entryList(QDir::Dirs | QDir::NoDotAndDotDot)) {
                total += OfflineStorage(oldRoot, profile).usedBytes();
            }
            return total;
        }();
        const qint64 freeBytes = OfflineStorage::freeBytes(target);
        if (freeBytes >= 0 && freeBytes < used + OfflineDownloader::kFreeSpaceMargin) {
            deliver([](OfflineManager &manager) {
                manager.finishMove(false, false, StorageMoveError::CopyFailed);
            });
            return;
        }
        const OfflineStorage::MoveResult copied = OfflineStorage::copyRoot(
            oldRoot,
            target,
            [&deliver](const OfflineStorage::MoveProgress &progress) {
                deliver([progress](OfflineManager &manager) {
                    Q_EMIT manager.storageMoveProgress(progress);
                });
            },
            [cancelled]() {
                return cancelled->load();
            });
        if (!copied.ok) {
            deliver([copied](OfflineManager &manager) {
                manager.finishMove(false, copied.cancelled, copied.cancelled ? StorageMoveError::None : StorageMoveError::CopyFailed);
            });
            return;
        }
        // The new folder is complete. Switch to it, then remove the old files.
        deliver([oldRoot, target](OfflineManager &manager) {
            manager.m_settings.storageDirectory = target;
            manager.applyStorage();
            Q_EMIT manager.settingsChanged(manager.m_settings);
            QPointer<OfflineManager> guarded(&manager);
            QThread *remover = QThread::create([guarded, oldRoot]() {
                QString detail; // The English detail has no reader here. The code is enough.
                const bool removed = OfflineStorage::removeRoot(oldRoot, &detail);
                if (guarded) {
                    QMetaObject::invokeMethod(
                        guarded.data(),
                        [guarded, removed]() {
                            if (guarded) {
                                guarded->finishMove(true, false, removed ? StorageMoveError::None : StorageMoveError::OldNotRemoved);
                            }
                        },
                        Qt::QueuedConnection);
                }
            });
            QObject::connect(remover, &QThread::finished, remover, &QObject::deleteLater);
            manager.m_moveThread = remover;
            remover->start(QThread::LowPriority);
        });
    });
    QObject::connect(thread, &QThread::finished, thread, &QObject::deleteLater);
    m_moveThread = thread;
    thread->start(QThread::LowPriority);
}
} // namespace Araeplay
