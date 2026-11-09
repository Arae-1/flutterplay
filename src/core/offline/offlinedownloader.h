// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/httptransport.h"
#include "core/api/subsonicclient.h"
#include "core/library/libraryservice.h"
#include "core/lyrics/lyricsservice.h"
#include "core/offline/offlineerror.h"
#include "core/offline/offlinesettings.h"
#include "core/offline/offlinestorage.h"
#include "core/offline/offlinestore.h"

#include <QHash>
#include <QNetworkReply>
#include <QList>
#include <QObject>
#include <QPointer>
#include <QSet>
#include <QStringList>
#include <QThread>
#include <QTimer>

#include <functional>
#include <memory>
#include <optional>

namespace Araeplay
{
class OfflineIoWorker;

/// Downloads the files of the offline cache: the audio files, the covers, and the lyrics of the needed songs.
///
/// Threads:
///  - The object lives in the main thread, with the network access manager. The network is asynchronous, so it does not block.
///  - The database work runs on the thread of the LibraryService (OfflineStore uses that one connection).
///  - The work on the files runs on one own thread with a low priority: it writes each chunk, makes the file final
///    (a flush to the disk and a rename), and removes files. So the main thread never waits for the disk.
///
/// A download writes to "<name>.part" and makes the file final only when the whole body is there. The bytes go to the file thread
/// in chunks and are never all in memory. The number of bytes that wait for the file thread has a limit. At the limit the object
/// stops to read from the network until the file thread has written.
///
/// What the object does for a file:
///  - Original: "stream" with "format=raw". A part file of a stop goes on with "Range" and "If-Range" (the "Last-Modified" value of the
///    first answer). Only an answer 206 with a matching "Content-Range" is added to the part file. Any other answer starts again from 0.
///    The size of the final file shall be the length that the server says. A shorter file is never final.
///  - Transcode: "stream" with "maxBitRate" and "format". The bytes of two runs of a transcoder can differ, so a transcode never goes on
///    with a part file: each try starts at 0. The server may give no length, so the file is final when the transfer ended without an
///    error, and the size is the number of bytes that arrived. A transfer that the server breaks is an error.
///    The length for the progress of a transcode is an estimate from the duration of the song and the bit rate.
///    The request does not use "estimateContentLength": when the estimate is wrong, a server breaks the transfer.
///  - A file is refused when the answer is not audio (a Subsonic error in a body with the status 200), or when it has less than
///    kMinimumFileBytes bytes.
///
/// Errors: a failed file waits for 5, 15, and 60 seconds and then gets a new try. After the fourth failure it has the state Failed
/// with the code of the error (OfflineError). A write error or a disk that is full stops all downloads (see StopReason).
/// The code never holds the address of a request. The user interface translates the code. The text of storageProblem() is English
/// text for the diagnosis.
class OfflineDownloader : public QObject
{
    Q_OBJECT

public:
    /// The number of parallel file downloads. The parallel transcodes and transfers are few, because the server has a limit
    /// and because the CPU and the disk of a weak computer have bursts otherwise.
    static constexpr int kDefaultParallelDownloads = 2;
    static constexpr int kMaxParallelDownloads = 3;
    /// The size in pixels at which the covers are downloaded. See the note in DESIGN.md.
    static constexpr int kCoverSize = 512;
    /// A file with less bytes is not an audio file.
    static constexpr qint64 kMinimumFileBytes = 1024;
    /// A file starts only when the free space is the size of the file and this much more.
    static constexpr qint64 kFreeSpaceMargin = 100LL * 1024 * 1024;
    /// The first try and three new tries.
    static constexpr int kMaxAttempts = 4;
    static constexpr qint64 kChunkBytes = 256 * 1024;
    static constexpr qint64 kMaxPendingBytes = 2 * 1024 * 1024;
    static constexpr qint64 kReadBufferBytes = 1024 * 1024;

    /// Why the downloader does not work. The first reason in this list is the one that is reported.
    enum class StopReason {
        None,
        NoServer, ///< No client is set.
        NoStorage, ///< No folder is set, or the folder is not usable. The first run has no folder until the user chooses one.
        Moving, ///< The manager moves the files to a new folder.
        NotAllowed, ///< The offline mode of the application is on. Nothing uses the network.
        UserPaused,
        DiskFull, ///< The disk has no more space for the next file, or a write failed for lack of space.
        WriteError, ///< A write or a rename failed for another reason.
    };
    Q_ENUM(StopReason)

    enum class TransferState {
        Starting, ///< The job reads the database and waits for the answer.
        Receiving,
        Finishing, ///< The file thread makes the file final.
        WaitingForRetry,
    };
    Q_ENUM(TransferState)

    /// A file that the downloader works on now, or that waits for a new try.
    struct FileProgress {
        QString songId;
        TransferState state = TransferState::Starting;
        qint64 bytesDone = 0;
        qint64 bytesTotal = 0; ///< 0 when it is not known.
        bool totalIsEstimate = false; ///< True for a transcode. The final size can differ.
        int attempt = 1; ///< 1 for the first try.
        OfflineError error; ///< The reason of the last failed try. None when there was none.
        qint64 retryAt = 0; ///< In milliseconds since 1 January 1970, for the state WaitingForRetry.
    };

    /// The numbers for a progress menu. The counts are from the database and change after each event.
    struct Overview {
        int queued = 0;
        int downloading = 0;
        int ready = 0;
        int failed = 0;
        int waitingForRetry = 0; ///< A part of "queued".
        qint64 readyBytes = 0; ///< The size of the files on the disk.
        qint64 pendingBytes = 0; ///< The size of the original files that are not there. A transcode is smaller.
        qint64 activeBytesDone = 0; ///< The bytes that the running downloads have written.
    };

    OfflineDownloader(HttpTransport *transport, QObject *parent = nullptr);
    ~OfflineDownloader() override;

    // Environment. Set it before start(). The settings can change at any time.
    /// The library cache of the active server. Null stops the downloader (NoServer). A new library replaces the state of the old one:
    /// the running downloads stop and the queues are empty. The old library shall stay valid until this call returns.
    void setLibrary(LibraryService *library);
    /// The client of the active server. Null stops the downloader. The pointer shall stay valid until it is replaced.
    void setClient(SubsonicClient *client);
    /// The lyrics source of the application. Null: no lyrics are downloaded.
    void setLyricsService(LyricsService *lyrics);
    /// The folder of the files. An empty "root" or a profile id that is not allowed stops the downloader (NoStorage).
    /// Call it only when no download runs (the manager pauses the downloader first).
    void setStorage(const QString &root, const QString &profileId);
    const OfflineStorage &storage() const
    {
        return m_storage;
    }
    /// The quality of the next downloads. A download that runs keeps its quality.
    void setQuality(const OfflineQuality &quality);
    const OfflineQuality &quality() const
    {
        return m_quality;
    }
    /// At least 1, at most kMaxParallelDownloads.
    void setParallelDownloads(int count);
    int parallelDownloads() const
    {
        return m_parallel;
    }

    // Control.
    /// Make the state of an interrupted run clean and start. Call it once, after the environment is set.
    void start();
    /// The user stops the downloads. A running download stops and keeps its part file.
    void pause();
    void resume();
    bool isPaused() const
    {
        return m_userPaused;
    }
    /// The offline mode of the application sets this to false. Then the downloader does not use the network.
    void setAllowed(bool allowed);
    bool isAllowed() const
    {
        return m_allowed;
    }
    /// The manager sets this while it moves the files.
    void setMoving(bool moving);
    StopReason stopReason() const;
    bool isRunning() const
    {
        return m_started && stopReason() == StopReason::None;
    }
    /// A download of a file stops and the file gets the state Failed with the text "Cancelled". Return false for a file that has no download.
    bool cancel(const QString &songId);
    /// The files with the state Failed get a new try.
    void retryFailed();
    /// Look at the queue again. Call it after a pin, after a sync, and after a change of the settings.
    void kick();
    /// Remove the files and the records of the songs that no pin needs, then the files that no record names (also the covers).
    void collectGarbage();

    // Queries.
    QList<FileProgress> activeFiles() const;
    std::optional<FileProgress> progressOf(const QString &songId) const;
    Overview overview() const;
    /// True when the downloader is running and has nothing to do: no file, no cover, no lyrics, and no database work.
    bool isIdle() const;

    // For tests.
    /// The clock for the time of the new tries. The default is the system clock.
    void setClock(std::function<qint64()> now);
    /// The function that tells the free bytes of the folder. The default is OfflineStorage::freeBytes.
    void setFreeSpaceFunction(std::function<qint64(const QString &)> freeBytes);
    /// The waits before the new tries. The default is 5, 15, and 60 seconds.
    void setRetryDelays(const QList<int> &delaysMs);
    /// Look at the files that wait for a new try. A timer calls it each second.
    void processRetries();

Q_SIGNALS:
    /// The bytes of a running download changed. The signal comes at most 4 times each second for each file.
    void progressChanged(const QString &songId);
    /// A file started, was final, failed, waits for a new try, or was cancelled.
    void fileStateChanged(const QString &songId);
    /// The numbers of overview() changed.
    void overviewChanged();
    /// The set of the songs with a complete file changed, or the file of a song is another file: a file is final, or the clean up
    /// removed files.
    void playableFilesChanged();
    void stopReasonChanged();
    /// A write failed. All downloads stopped. The text is English. Call resume() when the user has solved the problem.
    void storageProblem(Araeplay::OfflineDownloader::StopReason reason, const QString &message);
    /// The downloader is running and has nothing more to do.
    void idle();
    /// The lyrics of a needed song are stored (also "none"), or a cover is new.
    void auxiliaryFilesChanged();

private:
    struct Job;
    struct Waiting {
        int attempt = 1;
        qint64 retryAt = 0;
        OfflineError error;
    };

    /// Run work on the database thread. The result of a job for an earlier library is dropped. Without a library nothing runs.
    template<typename R>
    void database(std::function<R(OfflineStore &, LibraryStore &)> work, std::function<void(R)> done)
    {
        if (!m_library) {
            return;
        }
        m_library->run<R>(
            [work = std::move(work)](LibraryStore &library) {
                OfflineStore store(library);
                return work(store, library);
            },
            this,
            [this, generation = m_libraryGeneration, done = std::move(done)](R result) {
                if (generation == m_libraryGeneration) {
                    done(std::move(result));
                }
            });
    }
    /// Run the work on the file thread. "done" runs in the thread of this object.
    template<typename R>
    void fileThread(std::function<R(OfflineIoWorker &)> work, std::function<void(R)> done);

    /// The jobs for the start: a download that was running becomes queued, and the files that no pin needs go.
    void runStartup();
    /// Forget the state that belongs to a library: the queues, the counts, and the flags of the jobs that wait for the database.
    void resetLibraryState();
    void schedulePump();
    void pump();
    void loadQueue();
    void startJob(const OfflineFile &file);
    void onPrepared(int jobId, bool ok, const OfflineError &error, const Song &song);
    void onFilePrepared(int jobId, qint64 partBytes);
    void beginRequest(const std::shared_ptr<Job> &job);
    void onHeaders(int jobId);
    void onReadyRead(int jobId);
    void onFinished(int jobId);
    void drain(const std::shared_ptr<Job> &job);
    void sendChunk(const std::shared_ptr<Job> &job, const QByteArray &chunk);
    void onWritten(int jobId, qint64 bytes, bool ok, bool diskFull, const QString &error);
    void maybeFinalize(const std::shared_ptr<Job> &job);
    void finalize(const std::shared_ptr<Job> &job);
    void fail(const std::shared_ptr<Job> &job, const OfflineError &error, bool removePart);
    void restartFromZero(const std::shared_ptr<Job> &job);
    void storageFailure(StopReason reason, const QString &message);
    void abortJob(const std::shared_ptr<Job> &job, bool removePart);
    void abortAll();
    bool hasRoom(qint64 bytes, qint64 alreadyOnDisk) const;
    void updateRunning();
    void scheduleOverview();
    void touchProgress(const std::shared_ptr<Job> &job, bool force);
    std::shared_ptr<Job> jobFor(int jobId) const;
    void jobEnded(const std::shared_ptr<Job> &job);

    // Covers and lyrics.
    void pumpCovers();
    void downloadCover(const QString &coverArtId);
    void pumpLyrics();
    void fetchLyricsOf(const Song &song);
    void sweep();
    void checkIdle();

    LibraryService *m_library = nullptr;
    quint64 m_libraryGeneration = 0; ///< Changes with each new library. The results of the jobs of an older library do nothing.
    HttpTransport *m_transport;
    SubsonicClient *m_client = nullptr;
    LyricsService *m_lyrics = nullptr;
    OfflineStorage m_storage{QString(), QString()};
    OfflineQuality m_quality;
    int m_parallel = kDefaultParallelDownloads;
    std::function<qint64()> m_now;
    std::function<qint64(const QString &)> m_freeBytes;
    QList<int> m_retryDelays;

    QThread m_fileThread;
    OfflineIoWorker *m_io = nullptr;

    bool m_started = false;
    bool m_userPaused = false;
    bool m_allowed = true;
    bool m_moving = false;
    StopReason m_problem = StopReason::None; ///< DiskFull or WriteError, set by a failed write.
    StopReason m_lastReported = StopReason::None;

    int m_nextJob = 0;
    QHash<int, std::shared_ptr<Job>> m_jobs;
    QHash<QString, int> m_jobBySong;
    QHash<QString, Waiting> m_waiting;
    QHash<QString, int> m_attempts;
    QSet<QString> m_cancelling; ///< The files of a cancel that the database has not stored yet. No job starts for them.
    QTimer m_retryTimer;

    bool m_pumpQueued = false;
    bool m_loading = false;
    bool m_queueEmpty = false; ///< The last look at the database found no file to start.
    bool m_sweepWanted = false;
    bool m_sweeping = false;
    bool m_overviewQueued = false;
    bool m_overviewDirty = false;
    bool m_garbageBusy = false;
    bool m_idleReported = false;
    OfflineFileCounts m_counts;

    // Covers: one at a time.
    bool m_coversChecked = false;
    bool m_coverBusy = false;
    QStringList m_coverQueue;
    QPointer<QNetworkReply> m_coverReply;

    // Lyrics: one at a time.
    bool m_lyricsChecked = false;
    bool m_lyricsBusy = false;
    QList<Song> m_lyricsQueue;
    QSet<QString> m_lyricsSkipped; ///< The lookups that failed in this run. They get a new try after kick().
};
} // namespace Araeplay
