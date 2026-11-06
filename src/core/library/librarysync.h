// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/apierror.h"
#include "core/api/nativeclient.h"
#include "core/api/subsonicclient.h"
#include "core/library/libraryservice.h"

#include <QDateTime>
#include <QObject>
#include <QStringList>

#include <functional>

namespace Araeplay
{
/// Reads the library from the server and writes it to the cache.
///
/// Steps of a sync:
///  1. Read the scan state. When the server reports the same last scan time as the last complete sync,
///     the artists, albums, songs, and genres in the cache are current and the sync skips them.
///  2. Read the artists, then the albums page by page, then the songs, then the genres.
///     The songs come from the native API in pages when a native client is set and the count matches.
///     Otherwise the sync reads the songs album by album through the OpenSubsonic API.
///  3. Remove the items that the server no longer has.
///  4. Read the playlists and the starred items. This step always runs, because the scan time does not change
///     when the user edits a playlist or a star.
///
/// A sync that fails keeps the data that it has written. The next sync does the steps again.
class LibrarySync : public QObject
{
    Q_OBJECT

public:
    enum class Phase {
        Idle,
        Checking,
        Artists,
        Albums,
        Songs,
        Genres,
        Playlists,
        Starred,
    };
    Q_ENUM(Phase)

    /// The page size for the album list. The server accepts at most 500 albums in a page.
    static constexpr int kAlbumPageSize = 500;
    /// The page size for the song list of the native API. The server accepts at least 5000 songs in a page.
    static constexpr int kSongPageSize = 1000;
    /// The number of album requests at the same time when the sync reads the songs album by album.
    static constexpr int kParallelAlbumRequests = 4;

    /// The native client may be null. Then the sync uses only the OpenSubsonic API.
    LibrarySync(SubsonicClient *subsonic, NativeClient *native, LibraryService *library, QObject *parent = nullptr);

    bool isRunning() const
    {
        return m_phase != Phase::Idle;
    }

    Phase phase() const
    {
        return m_phase;
    }

    /// True when the last sync has read the songs through the native API.
    bool lastSyncUsedNativeSongs() const
    {
        return m_usedNativeSongs;
    }

    /// True when the last sync has skipped the content steps because the scan time did not change.
    bool lastSyncSkippedContent() const
    {
        return m_skippedContent;
    }

    /// The time at which the last sync ended without an error. The result is not valid when no sync has ended yet.
    static QDateTime lastSyncTime(const LibraryStore &store);

    /// Start a sync. With "force" the sync reads the content even when the scan time did not change.
    /// Nothing happens when a sync is running.
    void start(bool force = false);

    /// Stop a running sync. The signals finished and failed do not follow.
    void cancel();

Q_SIGNALS:
    void phaseChanged(Araeplay::LibrarySync::Phase phase);
    /// Progress in the current phase. "total" is -1 when it is not known.
    void progress(int done, int total);
    void finished();
    void failed(const Araeplay::ApiError &error);

private:
    struct StoredState {
        QString lastScan;
        bool complete = false;
        int generation = 0;
    };

    using StoreJob = std::function<bool(LibraryStore &)>;

    void setPhase(Phase phase);
    void fail(const ApiError &error);

    /// Run a write job on the worker thread and continue with "next". The sync fails when the job fails.
    void write(StoreJob job, std::function<void()> next);

    /// A callback for an API call. It ignores the answer of a stopped sync, fails the sync on an error,
    /// and otherwise gives the value to "next".
    template<typename T, typename Next>
    SubsonicClient::Callback<T> then(Next next);

    void readStoredState();
    void checkScan(const StoredState &state);
    void syncArtists();
    void syncAlbums(int offset);
    void syncSongs();
    void syncSongsNative(int start);
    void syncSongsPerAlbum();
    void requestNextAlbum();
    void syncGenres();
    void finishContent();
    void syncPlaylists();
    void syncPlaylistSongs();
    void syncStarred();
    void finish();

    SubsonicClient *m_subsonic;
    NativeClient *m_native;
    LibraryService *m_library;

    Phase m_phase = Phase::Idle;
    int m_run = 0; ///< Changes with every start and cancel. Callbacks of an older run do nothing.
    bool m_force = false;
    int m_generation = 0;
    ScanStatus m_scan;
    bool m_scanKnown = false;
    bool m_usedNativeSongs = false;
    bool m_skippedContent = false;

    int m_nativeTotal = -1;
    int m_nativeReceived = 0;

    QStringList m_albumQueue;
    int m_albumsRequested = 0;
    int m_albumsDone = 0;
    int m_albumsInFlight = 0;

    QStringList m_playlistQueue;
};
} // namespace Araeplay

Q_DECLARE_METATYPE(Araeplay::ApiError)
