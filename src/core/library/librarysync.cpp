// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/librarysync.h"

#include "core/api/nativeparser.h"

#include <QDateTime>
#include <QJsonObject>

namespace Araeplay
{
namespace
{
const QString kStateLastScan = QStringLiteral("last_scan");
const QString kStateComplete = QStringLiteral("content_complete");
const QString kStateSyncedAt = QStringLiteral("synced_at");
} // namespace

LibrarySync::LibrarySync(SubsonicClient *subsonic, NativeClient *native, LibraryService *library, QObject *parent)
    : QObject(parent)
    , m_subsonic(subsonic)
    , m_native(native)
    , m_library(library)
{
}

QDateTime LibrarySync::lastSyncTime(const LibraryStore &store)
{
    return QDateTime::fromString(store.syncState(kStateSyncedAt), Qt::ISODate);
}

void LibrarySync::setPhase(Phase phase)
{
    m_phase = phase;
    Q_EMIT phaseChanged(phase);
}

void LibrarySync::fail(const ApiError &error)
{
    ++m_run;
    m_phase = Phase::Idle;
    Q_EMIT phaseChanged(Phase::Idle);
    Q_EMIT failed(error);
}

void LibrarySync::cancel()
{
    if (isRunning()) {
        ++m_run;
        setPhase(Phase::Idle);
    }
}

template<typename T, typename Next>
SubsonicClient::Callback<T> LibrarySync::then(Next next)
{
    const int run = m_run;
    return [this, run, next = std::move(next)](ApiResult<T> result) mutable {
        if (run != m_run) {
            return;
        }
        if (!result.ok()) {
            fail(result.error());
            return;
        }
        next(std::move(result.value()));
    };
}

void LibrarySync::write(StoreJob job, std::function<void()> next)
{
    const int run = m_run;
    m_library->run<QString>(
        [job = std::move(job)](LibraryStore &store) {
            if (job(store)) {
                return QString();
            }
            return store.lastError().isEmpty() ? QStringLiteral("Unknown storage error") : store.lastError();
        },
        this,
        [this, run, next = std::move(next)](QString error) {
            if (run != m_run) {
                return;
            }
            if (!error.isEmpty()) {
                fail(ApiError{ApiError::Kind::Storage, error, 0});
                return;
            }
            next();
        });
}

void LibrarySync::start(bool force)
{
    if (isRunning()) {
        return;
    }
    ++m_run;
    m_force = force;
    m_usedNativeSongs = false;
    m_skippedContent = false;
    m_scanKnown = false;
    setPhase(Phase::Checking);
    readStoredState();
}

void LibrarySync::readStoredState()
{
    const int run = m_run;
    m_library->run<StoredState>(
        [](LibraryStore &store) {
            StoredState state;
            state.lastScan = store.syncState(kStateLastScan);
            state.complete = store.syncState(kStateComplete) == QLatin1String("1");
            state.generation = store.nextGeneration();
            return state;
        },
        this,
        [this, run](StoredState state) {
            if (run != m_run) {
                return;
            }
            if (state.generation == 0) {
                fail(ApiError{ApiError::Kind::Storage, QStringLiteral("The sync number cannot be stored."), 0});
                return;
            }
            m_generation = state.generation;
            checkScan(state);
        });
}

void LibrarySync::checkScan(const StoredState &state)
{
    const int run = m_run;
    m_subsonic->getScanStatus(this, [this, run, state](ApiResult<ScanStatus> result) {
        if (run != m_run) {
            return;
        }
        if (result.ok()) {
            m_scan = result.value();
            m_scanKnown = true;
        } else if (result.error().kind != ApiError::Kind::Server) {
            // A network, TLS, or login error. A Server error only means that the server has no scan state.
            fail(result.error());
            return;
        }

        const bool unchanged = m_scanKnown && !m_force && state.complete && !m_scan.lastScan.isEmpty() && m_scan.lastScan == state.lastScan;
        if (unchanged) {
            m_skippedContent = true;
            syncPlaylists();
            return;
        }
        write(
            [](LibraryStore &store) {
                return store.setSyncState(kStateComplete, QStringLiteral("0"));
            },
            [this]() {
                syncArtists();
            });
    });
}

void LibrarySync::syncArtists()
{
    setPhase(Phase::Artists);
    Q_EMIT progress(0, -1);
    m_subsonic->getArtists(this, then<QList<Artist>>([this](QList<Artist> artists) {
                               const int generation = m_generation;
                               const int count = artists.size();
                               write(
                                   [artists = std::move(artists), generation](LibraryStore &store) {
                                       return store.upsertArtists(artists, generation);
                                   },
                                   [this, count]() {
                                       m_library->notifyChanged();
                                       Q_EMIT progress(count, count);
                                       syncAlbums(0);
                                   });
                           }));
}

void LibrarySync::syncAlbums(int offset)
{
    setPhase(Phase::Albums);
    Q_EMIT progress(offset, -1);
    m_subsonic->getAlbumList(QStringLiteral("alphabeticalByName"), kAlbumPageSize, offset, this, then<QList<Album>>([this, offset](QList<Album> albums) {
                                 const int generation = m_generation;
                                 const int received = albums.size();
                                 write(
                                     [albums = std::move(albums), generation](LibraryStore &store) {
                                         return store.upsertAlbums(albums, generation);
                                     },
                                     [this, offset, received]() {
                                         if (received < kAlbumPageSize) {
                                             m_library->notifyChanged();
                                             Q_EMIT progress(offset + received, offset + received);
                                             syncSongs();
                                         } else {
                                             syncAlbums(offset + received);
                                         }
                                     });
                             }));
}

void LibrarySync::syncSongs()
{
    setPhase(Phase::Songs);
    Q_EMIT progress(0, -1);
    m_nativeTotal = -1;
    m_nativeReceived = 0;
    if (m_native) {
        syncSongsNative(0);
    } else {
        syncSongsPerAlbum();
    }
}

void LibrarySync::syncSongsNative(int start)
{
    const int run = m_run;
    NativeListRequest request;
    request.resource = QStringLiteral("song");
    request.start = start;
    request.end = start + kSongPageSize;
    request.sort = QStringLiteral("id");
    // Without this filter the server also lists the records of files that have gone from the disk.
    request.filters.append({QStringLiteral("missing"), QStringLiteral("false")});

    m_native->list(request, this, [this, run, start](ApiResult<NativePage> result) {
        if (run != m_run) {
            return;
        }
        if (!result.ok()) {
            // The native API is not a stable public API. Use the OpenSubsonic API instead.
            syncSongsPerAlbum();
            return;
        }
        const NativePage &page = result.value();
        if (start == 0) {
            m_nativeTotal = page.totalCount;
        }
        m_nativeReceived += page.items.size();

        QList<Song> songs;
        songs.reserve(page.items.size());
        for (const QJsonValue &value : page.items) {
            const QJsonObject object = value.toObject();
            // The filter should remove these rows. Skip them anyway.
            if (!object.value(QStringLiteral("missing")).toBool()) {
                songs.append(NativeParser::parseSong(object));
            }
        }
        const bool lastPage = page.items.size() < kSongPageSize || (m_nativeTotal >= 0 && m_nativeReceived >= m_nativeTotal);
        const int generation = m_generation;
        write(
            [songs = std::move(songs), generation](LibraryStore &store) {
                return store.upsertSongs(songs, generation);
            },
            [this, start, lastPage]() {
                Q_EMIT progress(m_nativeReceived, m_nativeTotal);
                if (!lastPage) {
                    syncSongsNative(start + kSongPageSize);
                    return;
                }
                if (m_nativeTotal >= 0 && m_nativeReceived != m_nativeTotal) {
                    // The pages do not match the total. Rows can be missing, so read the songs again the safe way.
                    syncSongsPerAlbum();
                    return;
                }
                m_usedNativeSongs = true;
                write(
                    [](LibraryStore &store) {
                        return store.fillSongCoverArtFromAlbums();
                    },
                    [this]() {
                        m_library->notifyChanged();
                        syncGenres();
                    });
            });
    });
}

void LibrarySync::syncSongsPerAlbum()
{
    m_usedNativeSongs = false;
    const int run = m_run;
    m_library->run<QStringList>(
        [](LibraryStore &store) {
            return store.albumIds();
        },
        this,
        [this, run](QStringList ids) {
            if (run != m_run) {
                return;
            }
            m_albumQueue = std::move(ids);
            m_albumsRequested = 0;
            m_albumsDone = 0;
            m_albumsInFlight = 0;
            Q_EMIT progress(0, m_albumQueue.size());
            if (m_albumQueue.isEmpty()) {
                syncGenres();
                return;
            }
            for (int i = 0; i < kParallelAlbumRequests; ++i) {
                requestNextAlbum();
            }
        });
}

void LibrarySync::requestNextAlbum()
{
    if (m_albumsRequested >= m_albumQueue.size()) {
        return;
    }
    const QString albumId = m_albumQueue.at(m_albumsRequested++);
    ++m_albumsInFlight;
    m_subsonic->getAlbum(albumId, this, then<AlbumDetail>([this, albumId](AlbumDetail detail) {
                             QList<Song> songs = std::move(detail.songs);
                             for (Song &song : songs) {
                                 if (song.albumId.isEmpty()) {
                                     song.albumId = albumId;
                                 }
                                 if (song.coverArtId.isEmpty()) {
                                     song.coverArtId = detail.album.coverArtId;
                                 }
                             }
                             const int generation = m_generation;
                             write(
                                 [songs = std::move(songs), generation](LibraryStore &store) {
                                     return store.upsertSongs(songs, generation);
                                 },
                                 [this]() {
                                     --m_albumsInFlight;
                                     ++m_albumsDone;
                                     Q_EMIT progress(m_albumsDone, m_albumQueue.size());
                                     if (m_albumsDone == m_albumQueue.size()) {
                                         m_library->notifyChanged();
                                         syncGenres();
                                     } else {
                                         requestNextAlbum();
                                     }
                                 });
                         }));
}

void LibrarySync::syncGenres()
{
    setPhase(Phase::Genres);
    m_subsonic->getGenres(this, then<QList<Genre>>([this](QList<Genre> genres) {
                              write(
                                  [genres = std::move(genres)](LibraryStore &store) {
                                      return store.replaceGenres(genres);
                                  },
                                  [this]() {
                                      finishContent();
                                  });
                          }));
}

void LibrarySync::finishContent()
{
    const int generation = m_generation;
    const QString lastScan = m_scanKnown ? m_scan.lastScan : QString();
    write(
        [generation, lastScan](LibraryStore &store) {
            return store.prune(generation) && store.setSyncState(kStateLastScan, lastScan) && store.setSyncState(kStateComplete, QStringLiteral("1"));
        },
        [this]() {
            m_library->notifyChanged();
            syncPlaylists();
        });
}

void LibrarySync::syncPlaylists()
{
    setPhase(Phase::Playlists);
    Q_EMIT progress(0, -1);
    m_subsonic->getPlaylists(this, then<QList<Playlist>>([this](QList<Playlist> playlists) {
                                 m_playlistQueue.clear();
                                 for (const Playlist &playlist : std::as_const(playlists)) {
                                     m_playlistQueue.append(playlist.id);
                                 }
                                 write(
                                     [playlists = std::move(playlists)](LibraryStore &store) {
                                         return store.replacePlaylists(playlists);
                                     },
                                     [this]() {
                                         syncPlaylistSongs();
                                     });
                             }));
}

void LibrarySync::syncPlaylistSongs()
{
    if (m_playlistQueue.isEmpty()) {
        m_library->notifyChanged();
        syncStarred();
        return;
    }
    const QString playlistId = m_playlistQueue.takeFirst();
    m_subsonic->getPlaylist(playlistId, this, then<PlaylistDetail>([this, playlistId](PlaylistDetail detail) {
                                QStringList songIds;
                                songIds.reserve(detail.songs.size());
                                for (const Song &song : std::as_const(detail.songs)) {
                                    songIds.append(song.id);
                                }
                                write(
                                    [playlistId, songIds = std::move(songIds)](LibraryStore &store) {
                                        return store.setPlaylistSongs(playlistId, songIds);
                                    },
                                    [this]() {
                                        syncPlaylistSongs();
                                    });
                            }));
}

void LibrarySync::syncStarred()
{
    setPhase(Phase::Starred);
    m_subsonic->getStarred(this, then<StarredItems>([this](StarredItems starred) {
                               write(
                                   [starred = std::move(starred)](LibraryStore &store) {
                                       return store.replaceStarred(starred) && store.setSyncState(kStateSyncedAt, QDateTime::currentDateTimeUtc().toString(Qt::ISODate));
                                   },
                                   [this]() {
                                       finish();
                                   });
                           }));
}

void LibrarySync::finish()
{
    m_library->notifyChanged();
    ++m_run;
    setPhase(Phase::Idle);
    Q_EMIT finished();
}
} // namespace Araeplay
