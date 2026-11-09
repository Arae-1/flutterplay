// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/offline/offlinedownloader.h"

#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonDocument>
#include <QJsonObject>
#include <QNetworkReply>
#include <QRegularExpression>

#include <algorithm>

namespace Araeplay
{
/// The work on the files. It runs in the file thread. The members are only used in that thread.
/// The class has no signals: the downloader sends functions to it (see OfflineDownloader::fileThread).
class OfflineIoWorker : public QObject
{
public:
    struct Result {
        bool ok = true;
        bool diskFull = false;
        QString error;
    };

    /// Open the part file of a job. The first "keep" bytes stay, the rest goes. The next write goes to the end.
    Result open(int job, const QString &partFile, qint64 keep)
    {
        close(job);
        QDir().mkpath(QFileInfo(partFile).absolutePath());
        auto file = std::make_unique<QFile>(partFile);
        if (!file->open(QIODevice::ReadWrite)) {
            return failure(*file);
        }
        if (!file->resize(keep) || !file->seek(keep)) {
            return failure(*file);
        }
        m_files.emplace(job, std::move(file));
        return {};
    }

    Result write(int job, const QByteArray &data)
    {
        const auto found = m_files.find(job);
        if (found == m_files.end()) {
            return {false, false, QStringLiteral("The part file is not open.")};
        }
        QFile &file = *found->second;
        if (file.write(data) != data.size()) {
            return failure(file);
        }
        return {};
    }

    void close(int job)
    {
        m_files.erase(job);
    }

    /// The size of the part file. A part file that cannot go on is removed. The folder is created.
    qint64 preparePart(const QString &partFile, bool keep)
    {
        QDir().mkpath(QFileInfo(partFile).absolutePath());
        if (!keep) {
            QFile::remove(partFile);
            return 0;
        }
        const QFileInfo info(partFile);
        return info.isFile() ? info.size() : 0;
    }

    Result commit(int job, const OfflineStorage &storage, const QString &partFile, const QString &finalFile, qint64 size)
    {
        close(job);
        Result result;
        result.ok = storage.commit(partFile, finalFile, size, &result.error);
        return result;
    }

    bool removeFiles(const OfflineStorage &storage, const QStringList &files)
    {
        bool ok = true;
        for (const QString &file : files) {
            QString error;
            ok = storage.removeFile(file, &error) && ok;
        }
        return ok;
    }

    bool writeFile(const OfflineStorage &storage, const QString &file, const QByteArray &data)
    {
        QString error;
        return storage.writeFile(file, data, &error);
    }

    QStringList missingCovers(const OfflineStorage &storage, const QStringList &ids)
    {
        QStringList missing;
        for (const QString &id : ids) {
            if (!QFileInfo::exists(storage.absolutePath(OfflineStorage::relativeCoverPath(id)))) {
                missing.append(id);
            }
        }
        return missing;
    }

    /// Remove the files that no record names, and the part files that no queued song can use.
    void sweep(const OfflineStorage &storage, const QSet<QString> &known, const QSet<QString> &keepParts)
    {
        QString error;
        for (const QString &relative : storage.orphanFiles(known)) {
            storage.removeFile(storage.absolutePath(relative), &error);
        }
        for (const QString &part : storage.partFiles()) {
            if (!keepParts.contains(part)) {
                storage.removeFile(storage.absolutePath(part.chopped(QStringLiteral(".part").size())) + QStringLiteral(".part"), &error);
            }
        }
    }

private:
    static Result failure(const QFile &file)
    {
        // Qt gives ResourceError for a full disk (ENOSPC).
        return {false, file.error() == QFileDevice::ResourceError, file.errorString()};
    }

    std::map<int, std::unique_ptr<QFile>> m_files;
};

namespace
{
using IoResult = OfflineIoWorker::Result;

constexpr qint64 kMaxBadBodyBytes = 64 * 1024;
constexpr qint64 kMaxCoverBytes = 16 * 1024 * 1024;
constexpr qint64 kProgressSignalMs = 250;
constexpr qint64 kProgressSaveMs = 2000;
constexpr int kLyricsBatch = 20;

bool looksLikeText(const QString &contentType)
{
    const QString lower = contentType.toLower();
    return lower.startsWith(QLatin1String("text/")) || lower.contains(QLatin1String("json")) || lower.contains(QLatin1String("xml")) || lower.contains(QLatin1String("html"));
}

/// The message of the error document that a Subsonic server sends with the status 200.
QString errorMessageOf(const QByteArray &body)
{
    const QJsonObject response = QJsonDocument::fromJson(body).object().value(QStringLiteral("subsonic-response")).toObject();
    QString message = response.value(QStringLiteral("error")).toObject().value(QStringLiteral("message")).toString();
    if (message.isEmpty()) {
        static const QRegularExpression pattern(QStringLiteral("message=\"([^\"]*)\""));
        message = pattern.match(QString::fromUtf8(body)).captured(1);
    }
    return message.left(200);
}

/// The code of a failed transfer. The text of Qt is never used: it can hold the address of the request, which has the login token.
OfflineError describe(QNetworkReply *reply)
{
    const int status = reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
    if (status >= 400) {
        return OfflineError(OfflineError::Code::HttpError, status);
    }
    return OfflineError(OfflineError::Code::Network);
}

qint64 estimatedBytes(const Song &song, const OfflineQuality &quality)
{
    if (quality.isOriginal()) {
        return song.size;
    }
    return static_cast<qint64>(song.durationMs / 1000.0 * quality.bitRateKbps() * 125.0);
}
} // namespace

struct OfflineDownloader::Job {
    int id = 0;
    QString songId;
    Song song;
    OfflineQuality quality;
    int attempt = 1;
    QString validator; ///< The validator that the record has for the part file.
    QString finalFile; ///< The absolute path.
    QString finalRelative;
    QString partFile;
    QPointer<QNetworkReply> reply;
    TransferState state = TransferState::Starting;
    bool resuming = false;
    qint64 resumeFrom = 0; ///< The bytes of the part file at the start of the request.
    qint64 received = 0; ///< The bytes in the part file, with the bytes that wait for the file thread.
    qint64 pending = 0; ///< The bytes that the file thread has not written.
    qint64 expected = -1; ///< The size of the final file when the server tells it.
    qint64 total = 0;
    bool totalIsEstimate = false;
    bool headersDone = false;
    bool badBody = false;
    QByteArray badBuffer;
    QString contentType;
    bool replyFinished = false;
    bool restartFromZero = false;
    bool ioFailed = false;
    bool finalizing = false;
    qint64 lastSignal = 0;
    qint64 lastSaved = 0;
    OfflineError lastError;
};

OfflineDownloader::OfflineDownloader(HttpTransport *transport, QObject *parent)
    : QObject(parent)
    , m_transport(transport)
    , m_now([]() {
        return QDateTime::currentMSecsSinceEpoch();
    })
    , m_freeBytes([](const QString &root) {
        return OfflineStorage::freeBytes(root);
    })
    , m_retryDelays{5000, 15000, 60000}
{
    m_io = new OfflineIoWorker;
    m_io->moveToThread(&m_fileThread);
    connect(&m_fileThread, &QThread::finished, m_io, &QObject::deleteLater);
    m_fileThread.setObjectName(QStringLiteral("araeplay-offline-files"));
    // The file thread has a low priority, so that the writes do not take the CPU from the user interface and the player.
    m_fileThread.start(QThread::LowPriority);

    connect(&m_retryTimer, &QTimer::timeout, this, &OfflineDownloader::processRetries);
}

OfflineDownloader::~OfflineDownloader()
{
    // The file thread may post results to this object. It ends before the object goes away.
    m_fileThread.quit();
    m_fileThread.wait();
}

template<typename R>
void OfflineDownloader::fileThread(std::function<R(OfflineIoWorker &)> work, std::function<void(R)> done)
{
    QMetaObject::invokeMethod(
        m_io,
        [this, work = std::move(work), done = std::move(done)]() {
            R result = work(*m_io);
            QMetaObject::invokeMethod(
                this,
                [done, result = std::move(result)]() mutable {
                    done(std::move(result));
                },
                Qt::QueuedConnection);
        },
        Qt::QueuedConnection);
}

// Environment.

void OfflineDownloader::setLibrary(LibraryService *library)
{
    if (library == m_library) {
        return;
    }
    // The running downloads go back to the queue of the old library, which is still valid.
    abortAll();
    m_library = library;
    ++m_libraryGeneration;
    resetLibraryState();
    if (m_started && m_library) {
        runStartup();
    }
    updateRunning();
}

void OfflineDownloader::resetLibraryState()
{
    m_waiting.clear();
    m_attempts.clear();
    m_cancelling.clear();
    m_retryTimer.stop();
    m_counts = OfflineFileCounts();
    m_loading = false;
    m_queueEmpty = false;
    m_sweepWanted = false;
    m_sweeping = false;
    m_overviewQueued = false;
    m_overviewDirty = false;
    m_garbageBusy = false;
    m_idleReported = false;
    m_coversChecked = false;
    m_coverBusy = !m_coverReply.isNull();
    m_coverQueue.clear();
    m_lyricsChecked = false;
    m_lyricsBusy = false;
    m_lyricsQueue.clear();
    m_lyricsSkipped.clear();
}

void OfflineDownloader::setClient(SubsonicClient *client)
{
    m_client = client;
    m_coversChecked = false;
    updateRunning();
}

void OfflineDownloader::setLyricsService(LyricsService *lyrics)
{
    m_lyrics = lyrics;
    m_lyricsChecked = false;
    schedulePump();
}

void OfflineDownloader::setStorage(const QString &root, const QString &profileId)
{
    m_storage = OfflineStorage(root, profileId);
    m_coversChecked = false;
    updateRunning();
}

void OfflineDownloader::setQuality(const OfflineQuality &quality)
{
    m_quality = quality;
}

void OfflineDownloader::setParallelDownloads(int count)
{
    m_parallel = std::clamp(count, 1, static_cast<int>(kMaxParallelDownloads));
    schedulePump();
}

void OfflineDownloader::setClock(std::function<qint64()> now)
{
    m_now = std::move(now);
}

void OfflineDownloader::setFreeSpaceFunction(std::function<qint64(const QString &)> freeBytes)
{
    m_freeBytes = std::move(freeBytes);
}

void OfflineDownloader::setRetryDelays(const QList<int> &delaysMs)
{
    m_retryDelays = delaysMs;
}

// Control.

void OfflineDownloader::start()
{
    if (m_started) {
        return;
    }
    m_started = true;
    runStartup();
}

void OfflineDownloader::runStartup()
{
    database<bool>(
        [](OfflineStore &store, LibraryStore &) {
            return store.resetInterrupted();
        },
        [this](bool) {
            collectGarbage();
            updateRunning();
        });
}

OfflineDownloader::StopReason OfflineDownloader::stopReason() const
{
    if (!m_client || !m_library) {
        return StopReason::NoServer;
    }
    if (!m_storage.isValid() || m_storage.root().isEmpty()) {
        return StopReason::NoStorage;
    }
    if (m_moving) {
        return StopReason::Moving;
    }
    if (!m_allowed) {
        return StopReason::NotAllowed;
    }
    if (m_userPaused) {
        return StopReason::UserPaused;
    }
    return m_problem;
}

void OfflineDownloader::updateRunning()
{
    const StopReason reason = stopReason();
    if (reason != m_lastReported) {
        m_lastReported = reason;
        Q_EMIT stopReasonChanged();
    }
    if (reason != StopReason::None) {
        abortAll();
        return;
    }
    schedulePump();
}

void OfflineDownloader::pause()
{
    m_userPaused = true;
    updateRunning();
}

void OfflineDownloader::resume()
{
    m_userPaused = false;
    m_problem = StopReason::None;
    m_queueEmpty = false;
    updateRunning();
}

void OfflineDownloader::setAllowed(bool allowed)
{
    m_allowed = allowed;
    updateRunning();
}

void OfflineDownloader::setMoving(bool moving)
{
    m_moving = moving;
    updateRunning();
}

bool OfflineDownloader::cancel(const QString &songId)
{
    const auto job = m_jobBySong.contains(songId) ? jobFor(m_jobBySong.value(songId)) : nullptr;
    const bool waiting = m_waiting.remove(songId) > 0;
    if (!job && !waiting) {
        return false;
    }
    if (job) {
        abortJob(job, true);
    }
    m_attempts.remove(songId);
    m_cancelling.insert(songId);
    database<bool>(
        [songId](OfflineStore &store, LibraryStore &) {
            return store.markFailed(songId, OfflineError(OfflineError::Code::Cancelled));
        },
        [this, songId](bool) {
            m_cancelling.remove(songId);
            Q_EMIT fileStateChanged(songId);
            scheduleOverview();
            schedulePump();
        });
    return true;
}

void OfflineDownloader::retryFailed()
{
    database<bool>(
        [](OfflineStore &store, LibraryStore &) {
            return store.retryFailed();
        },
        [this](bool) {
            m_attempts.clear();
            kick();
        });
}

void OfflineDownloader::kick()
{
    m_queueEmpty = false;
    m_coversChecked = false;
    m_lyricsChecked = false;
    m_lyricsSkipped.clear();
    scheduleOverview();
    schedulePump();
}

// Queries.

QList<OfflineDownloader::FileProgress> OfflineDownloader::activeFiles() const
{
    QList<FileProgress> list;
    for (const auto &job : m_jobs) {
        list.append(*progressOf(job->songId));
    }
    for (auto it = m_waiting.cbegin(); it != m_waiting.cend(); ++it) {
        list.append(*progressOf(it.key()));
    }
    std::sort(list.begin(), list.end(), [](const FileProgress &a, const FileProgress &b) {
        return a.songId < b.songId;
    });
    return list;
}

std::optional<OfflineDownloader::FileProgress> OfflineDownloader::progressOf(const QString &songId) const
{
    FileProgress progress;
    progress.songId = songId;
    if (const auto job = m_jobBySong.contains(songId) ? jobFor(m_jobBySong.value(songId)) : nullptr) {
        progress.state = job->state;
        progress.bytesDone = job->received;
        progress.bytesTotal = job->total;
        progress.totalIsEstimate = job->totalIsEstimate;
        progress.attempt = job->attempt;
        progress.error = job->lastError;
        return progress;
    }
    const auto waiting = m_waiting.constFind(songId);
    if (waiting != m_waiting.cend()) {
        progress.state = TransferState::WaitingForRetry;
        progress.attempt = waiting->attempt + 1;
        progress.error = waiting->error;
        progress.retryAt = waiting->retryAt;
        return progress;
    }
    return std::nullopt;
}

OfflineDownloader::Overview OfflineDownloader::overview() const
{
    Overview overview;
    overview.queued = m_counts.queued;
    overview.downloading = m_counts.downloading;
    overview.ready = m_counts.ready;
    overview.failed = m_counts.failed;
    overview.waitingForRetry = static_cast<int>(m_waiting.size());
    overview.readyBytes = m_counts.readyBytes;
    overview.pendingBytes = m_counts.pendingBytes;
    for (const auto &job : m_jobs) {
        overview.activeBytesDone += job->received;
    }
    return overview;
}

bool OfflineDownloader::isIdle() const
{
    return isRunning() && m_jobs.isEmpty() && m_waiting.isEmpty() && !m_loading && m_queueEmpty && !m_sweeping && !m_sweepWanted && !m_garbageBusy
        && !m_overviewQueued && !m_pumpQueued && !m_coverBusy && m_coverQueue.isEmpty() && (m_coversChecked || !m_client) && !m_lyricsBusy && m_lyricsQueue.isEmpty()
        && (m_lyricsChecked || !m_lyrics);
}

// Scheduling.

void OfflineDownloader::schedulePump()
{
    if (m_pumpQueued) {
        return;
    }
    m_pumpQueued = true;
    QMetaObject::invokeMethod(
        this,
        [this]() {
            m_pumpQueued = false;
            pump();
        },
        Qt::QueuedConnection);
}

void OfflineDownloader::pump()
{
    if (!m_started) {
        return;
    }
    // The clean up of the files runs when no download writes a file, and no download starts while it runs.
    if (m_sweepWanted && m_storage.isValid() && !m_storage.root().isEmpty() && !m_moving) {
        sweep();
    }
    if (isRunning() && !m_sweeping) {
        if (!m_queueEmpty && !m_loading && static_cast<int>(m_jobs.size()) < m_parallel) {
            loadQueue();
        }
        pumpCovers();
        pumpLyrics();
    }
    checkIdle();
}

void OfflineDownloader::checkIdle()
{
    if (!isIdle()) {
        m_idleReported = false;
        return;
    }
    if (!m_idleReported) {
        m_idleReported = true;
        Q_EMIT idle();
    }
}

void OfflineDownloader::loadQueue()
{
    m_loading = true;
    const int room = m_parallel - static_cast<int>(m_jobs.size());
    const int limit = static_cast<int>(m_jobs.size() + m_waiting.size()) + room;
    database<QList<OfflineFile>>(
        [limit](OfflineStore &store, LibraryStore &) {
            return store.filesToDownload(limit);
        },
        [this](QList<OfflineFile> files) {
            m_loading = false;
            if (!isRunning() || m_sweeping) {
                return;
            }
            int started = 0;
            for (const OfflineFile &file : files) {
                if (static_cast<int>(m_jobs.size()) >= m_parallel) {
                    break;
                }
                if (m_jobBySong.contains(file.songId) || m_waiting.contains(file.songId) || m_cancelling.contains(file.songId)) {
                    continue;
                }
                startJob(file);
                ++started;
            }
            if (started == 0) {
                // Nothing to start, or all slots are used. A slot that is free later looks again.
                m_queueEmpty = static_cast<int>(m_jobs.size()) < m_parallel;
            }
            schedulePump();
        });
}

std::shared_ptr<OfflineDownloader::Job> OfflineDownloader::jobFor(int jobId) const
{
    return m_jobs.value(jobId);
}

void OfflineDownloader::startJob(const OfflineFile &file)
{
    auto job = std::make_shared<Job>();
    job->id = ++m_nextJob;
    job->songId = file.songId;
    job->quality = m_quality;
    job->attempt = m_attempts.value(file.songId, 0) + 1;
    job->validator = file.partValidator;
    m_jobs.insert(job->id, job);
    m_jobBySong.insert(job->songId, job->id);
    Q_EMIT fileStateChanged(job->songId);

    struct Prepared {
        bool ok = false;
        OfflineError error;
        Song song;
    };
    const QString songId = file.songId;
    const int jobId = job->id;
    database<Prepared>(
        [songId](OfflineStore &store, LibraryStore &library) {
            Prepared prepared;
            const QList<Song> songs = library.songsByIds({songId});
            if (songs.isEmpty()) {
                prepared.error = OfflineError(OfflineError::Code::NotInLibrary);
                store.markFailed(songId, prepared.error);
                return prepared;
            }
            prepared.song = songs.first();
            prepared.ok = store.markDownloading(songId);
            if (!prepared.ok) {
                prepared.error = OfflineError(OfflineError::Code::Database);
            }
            return prepared;
        },
        [this, jobId](Prepared prepared) {
            onPrepared(jobId, prepared.ok, prepared.error, prepared.song);
        });
}

void OfflineDownloader::onPrepared(int jobId, bool ok, const OfflineError &error, const Song &song)
{
    const auto job = jobFor(jobId);
    if (!job) {
        return; // The job was stopped. abortJob has put the file back in the queue.
    }
    if (!ok) {
        job->lastError = error;
        jobEnded(job);
        Q_EMIT fileStateChanged(job->songId);
        scheduleOverview();
        return;
    }
    job->song = song;
    const QString suffix = job->quality.isOriginal() ? song.suffix : job->quality.format();
    job->finalRelative = OfflineStorage::relativeSongPath(job->songId, suffix);
    job->finalFile = m_storage.absolutePath(job->finalRelative);
    job->partFile = OfflineStorage::partPath(job->finalFile);
    job->total = estimatedBytes(song, job->quality);
    job->totalIsEstimate = !job->quality.isOriginal();

    // Only an original file goes on with a part file, and only when the record has the validator of that part.
    const bool keep = job->quality.isOriginal() && !job->validator.isEmpty();
    const QString part = job->partFile;
    fileThread<qint64>(
        [part, keep](OfflineIoWorker &worker) {
            return worker.preparePart(part, keep);
        },
        [this, jobId](qint64 partBytes) {
            onFilePrepared(jobId, partBytes);
        });
}

void OfflineDownloader::onFilePrepared(int jobId, qint64 partBytes)
{
    const auto job = jobFor(jobId);
    if (!job) {
        return;
    }
    job->resumeFrom = partBytes;
    job->resuming = partBytes > 0;
    if (!hasRoom(estimatedBytes(job->song, job->quality), partBytes)) {
        storageFailure(StopReason::DiskFull, QStringLiteral("The disk has not enough free space for the next file."));
        return;
    }
    beginRequest(job);
}

bool OfflineDownloader::hasRoom(qint64 bytes, qint64 alreadyOnDisk) const
{
    const qint64 needed = std::max<qint64>(0, bytes - alreadyOnDisk);
    const qint64 free = m_freeBytes(m_storage.root());
    return free < 0 || free >= needed + kFreeSpaceMargin;
}

void OfflineDownloader::beginRequest(const std::shared_ptr<Job> &job)
{
    // The address holds the login token. It is not stored and not logged.
    QNetworkRequest request = HttpTransport::makeRequest(m_client->streamUrl(job->songId, job->quality.bitRateKbps(), 0, job->quality.format()));
    if (job->resuming) {
        request.setRawHeader("Range", "bytes=" + QByteArray::number(job->resumeFrom) + '-');
        request.setRawHeader("If-Range", job->validator.toLatin1());
    }
    QNetworkReply *reply = m_transport->get(request);
    reply->setReadBufferSize(kReadBufferBytes);
    job->reply = reply;
    const int jobId = job->id;
    connect(reply, &QNetworkReply::metaDataChanged, this, [this, jobId]() {
        onHeaders(jobId);
    });
    connect(reply, &QNetworkReply::readyRead, this, [this, jobId]() {
        onReadyRead(jobId);
    });
    connect(reply, &QNetworkReply::finished, this, [this, jobId]() {
        onFinished(jobId);
    });
}

void OfflineDownloader::onHeaders(int jobId)
{
    const auto job = jobFor(jobId);
    if (!job || job->headersDone || !job->reply) {
        return;
    }
    QNetworkReply *reply = job->reply;
    const int status = reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
    if (status == 0) {
        return;
    }
    job->headersDone = true;
    job->contentType = reply->header(QNetworkRequest::ContentTypeHeader).toString();
    if (status != 200 && status != 206) {
        return; // onFinished reports the status.
    }
    if (looksLikeText(job->contentType)) {
        job->badBody = true;
        return;
    }
    const QVariant lengthHeader = reply->header(QNetworkRequest::ContentLengthHeader);
    const qint64 length = lengthHeader.isValid() ? lengthHeader.toLongLong() : -1;

    qint64 keep = 0;
    if (status == 206) {
        // "Content-Range: bytes <first>-<last>/<total>". The part file goes on only when the answer starts where the part file ends.
        static const QRegularExpression pattern(QStringLiteral("^bytes (\\d+)-(\\d+)/(\\d+)$"));
        const QRegularExpressionMatch match = pattern.match(QString::fromLatin1(reply->rawHeader("Content-Range")).trimmed());
        const qint64 first = match.hasMatch() ? match.captured(1).toLongLong() : -1;
        const qint64 total = match.hasMatch() ? match.captured(3).toLongLong() : -1;
        if (!job->resuming || first != job->resumeFrom || total <= first) {
            job->restartFromZero = true;
            reply->abort();
            return;
        }
        keep = job->resumeFrom;
        job->expected = total;
    } else {
        // The server sends the whole file: it did not know the range, or the file has changed.
        job->expected = job->quality.isOriginal() ? length : -1;
        job->resuming = false;
        job->resumeFrom = 0;
    }
    if (length >= 0 && status == 200) {
        job->total = length;
        job->totalIsEstimate = !job->quality.isOriginal();
    } else if (job->expected >= 0) {
        job->total = job->expected;
        job->totalIsEstimate = false;
    }
    if (job->expected >= 0 && !hasRoom(job->expected, keep)) {
        storageFailure(StopReason::DiskFull, QStringLiteral("The disk has not enough free space for the next file."));
        return;
    }
    if (job->quality.isOriginal()) {
        const QString validator = QString::fromLatin1(reply->rawHeader("Last-Modified"));
        job->validator = validator;
        const QString songId = job->songId;
        database<bool>(
            [songId, validator](OfflineStore &store, LibraryStore &) {
                return store.setPartValidator(songId, validator);
            },
            [](bool) {});
    }
    job->received = keep;
    job->state = TransferState::Receiving;
    const QString part = job->partFile;
    fileThread<IoResult>(
        [jobId, part, keep](OfflineIoWorker &worker) {
            return worker.open(jobId, part, keep);
        },
        [this, jobId](IoResult result) {
            if (!result.ok && jobFor(jobId)) {
                storageFailure(result.diskFull ? StopReason::DiskFull : StopReason::WriteError, result.error);
            }
        });
    Q_EMIT fileStateChanged(job->songId);
}

void OfflineDownloader::onReadyRead(int jobId)
{
    if (const auto job = jobFor(jobId)) {
        drain(job);
    }
}

void OfflineDownloader::drain(const std::shared_ptr<Job> &job)
{
    if (!job->reply) {
        return;
    }
    if (!job->headersDone) {
        onHeaders(job->id);
        if (!jobFor(job->id) || !job->headersDone) {
            return;
        }
    }
    QNetworkReply *reply = job->reply;
    if (job->badBody) {
        // The body is a document with the error. Read a little of it for the text.
        job->badBuffer += reply->read(kMaxBadBodyBytes - job->badBuffer.size());
        if (job->badBuffer.size() >= kMaxBadBodyBytes) {
            reply->abort();
        }
        return;
    }
    const int status = reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
    if ((status != 200 && status != 206) || job->ioFailed || job->restartFromZero || job->state != TransferState::Receiving) {
        return;
    }
    // At the limit the data stays in the buffer of the reply. The reply then stops to read from the connection.
    while (reply->bytesAvailable() > 0 && (job->pending < kMaxPendingBytes || job->replyFinished)) {
        const QByteArray chunk = reply->read(kChunkBytes);
        if (chunk.isEmpty()) {
            break;
        }
        sendChunk(job, chunk);
    }
    touchProgress(job, false);
}

void OfflineDownloader::sendChunk(const std::shared_ptr<Job> &job, const QByteArray &chunk)
{
    job->received += chunk.size();
    job->pending += chunk.size();
    const int jobId = job->id;
    fileThread<IoResult>(
        [jobId, chunk](OfflineIoWorker &worker) {
            return worker.write(jobId, chunk);
        },
        [this, jobId, size = static_cast<qint64>(chunk.size())](IoResult result) {
            onWritten(jobId, size, result.ok, result.diskFull, result.error);
        });
}

void OfflineDownloader::onWritten(int jobId, qint64 bytes, bool ok, bool diskFull, const QString &error)
{
    const auto job = jobFor(jobId);
    if (!job) {
        return;
    }
    job->pending -= bytes;
    if (!ok) {
        job->ioFailed = true;
        storageFailure(diskFull ? StopReason::DiskFull : StopReason::WriteError, error);
        return;
    }
    if (job->replyFinished) {
        maybeFinalize(job);
    } else {
        drain(job);
    }
}

void OfflineDownloader::touchProgress(const std::shared_ptr<Job> &job, bool force)
{
    const qint64 now = m_now();
    if (force || now - job->lastSignal >= kProgressSignalMs) {
        job->lastSignal = now;
        Q_EMIT progressChanged(job->songId);
    }
    if (now - job->lastSaved >= kProgressSaveMs) {
        job->lastSaved = now;
        const QString songId = job->songId;
        const qint64 done = job->received;
        database<bool>(
            [songId, done](OfflineStore &store, LibraryStore &) {
                return store.setProgress(songId, done);
            },
            [](bool) {});
    }
}

void OfflineDownloader::onFinished(int jobId)
{
    const auto job = jobFor(jobId);
    if (!job || !job->reply) {
        return;
    }
    job->replyFinished = true;
    QNetworkReply *reply = job->reply;
    if (!job->headersDone) {
        onHeaders(jobId);
        if (!jobFor(jobId)) {
            return;
        }
    }
    const int status = reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
    if (job->restartFromZero || (job->resuming && status == 416)) {
        restartFromZero(job);
        return;
    }
    if (job->badBody) {
        job->badBuffer += reply->read(kMaxBadBodyBytes - job->badBuffer.size());
        const QString message = errorMessageOf(job->badBuffer);
        fail(job, OfflineError(message.isEmpty() ? OfflineError::Code::RefusedBody : OfflineError::Code::ServerError), true);
        return;
    }
    if (reply->error() != QNetworkReply::NoError || (status != 200 && status != 206)) {
        // An original file keeps its part file when the server gave a validator: the next try can go on.
        // The bytes that arrived before the error are part of it.
        const bool resumable = job->quality.isOriginal() && !job->validator.isEmpty() && status < 400;
        if (resumable && job->state == TransferState::Receiving) {
            drain(job);
        }
        fail(job, describe(reply), !resumable);
        return;
    }
    drain(job);
    if (jobFor(jobId)) {
        maybeFinalize(job);
    }
}

void OfflineDownloader::maybeFinalize(const std::shared_ptr<Job> &job)
{
    if (job->finalizing || !job->replyFinished || job->pending > 0 || job->ioFailed || (job->reply && job->reply->bytesAvailable() > 0)) {
        return;
    }
    if (job->received < kMinimumFileBytes) {
        fail(job, OfflineError(OfflineError::Code::TooSmall), true);
        return;
    }
    if (job->expected >= 0 && job->received != job->expected) {
        fail(job, OfflineError(OfflineError::Code::Truncated), true);
        return;
    }
    finalize(job);
}

void OfflineDownloader::finalize(const std::shared_ptr<Job> &job)
{
    job->finalizing = true;
    job->state = TransferState::Finishing;
    job->total = job->received;
    job->totalIsEstimate = false;
    touchProgress(job, true);
    Q_EMIT fileStateChanged(job->songId);

    const int jobId = job->id;
    const OfflineStorage storage = m_storage;
    const QString part = job->partFile;
    const QString finalFile = job->finalFile;
    const qint64 size = job->received;
    fileThread<IoResult>(
        [jobId, storage, part, finalFile, size](OfflineIoWorker &worker) {
            return worker.commit(jobId, storage, part, finalFile, size);
        },
        [this, jobId](IoResult committed) {
            const auto job = jobFor(jobId);
            if (!job) {
                return;
            }
            if (!committed.ok) {
                storageFailure(committed.diskFull ? StopReason::DiskFull : StopReason::WriteError, committed.error);
                return;
            }
            FinishedFile finished;
            finished.songId = job->songId;
            finished.path = job->finalRelative;
            finished.size = job->received;
            finished.suffix = job->quality.isOriginal() ? job->song.suffix : job->quality.format();
            finished.contentType = job->contentType;
            finished.quality = job->quality.key();
            finished.server = {job->song.size, job->song.suffix, job->song.updatedAt};

            struct Recorded {
                bool ok = false;
                bool needed = true;
                QString replaced;
            };
            database<Recorded>(
                [finished](OfflineStore &store, LibraryStore &) {
                    Recorded recorded;
                    recorded.ok = store.recordFinished(finished, &recorded.replaced);
                    recorded.needed = store.isNeeded(finished.songId);
                    return recorded;
                },
                [this, jobId](Recorded recorded) {
                    const auto job = jobFor(jobId);
                    if (!job) {
                        return;
                    }
                    if (!recorded.ok) {
                        fail(job, OfflineError(OfflineError::Code::Database), true);
                        return;
                    }
                    if (!recorded.replaced.isEmpty()) {
                        const OfflineStorage storage = m_storage;
                        const QString replaced = storage.absolutePath(recorded.replaced);
                        fileThread<bool>(
                            [storage, replaced](OfflineIoWorker &worker) {
                                return worker.removeFiles(storage, {replaced});
                            },
                            [](bool) {});
                    }
                    const QString songId = job->songId;
                    m_attempts.remove(songId);
                    jobEnded(job);
                    Q_EMIT fileStateChanged(songId);
                    Q_EMIT playableFilesChanged();
                    scheduleOverview();
                    if (!recorded.needed) {
                        collectGarbage();
                    }
                });
        });
}

void OfflineDownloader::fail(const std::shared_ptr<Job> &job, const OfflineError &error, bool removePart)
{
    const QString songId = job->songId;
    const int attempt = job->attempt;
    jobEnded(job);
    if (removePart && !job->partFile.isEmpty()) {
        const OfflineStorage storage = m_storage;
        const QString part = job->partFile;
        fileThread<bool>(
            [storage, part](OfflineIoWorker &worker) {
                return worker.removeFiles(storage, {part});
            },
            [](bool) {});
    }
    if (attempt < kMaxAttempts) {
        const qint64 delay = m_retryDelays.value(attempt - 1, m_retryDelays.isEmpty() ? 0 : m_retryDelays.last());
        m_attempts.insert(songId, attempt);
        m_waiting.insert(songId, Waiting{attempt, m_now() + delay, error});
        if (!m_retryTimer.isActive()) {
            // The timer looks at the waiting files at most each second, and sooner for a short wait.
            m_retryTimer.start(static_cast<int>(std::clamp<qint64>(delay, 50, 1000)));
        }
        database<bool>(
            [songId](OfflineStore &store, LibraryStore &) {
                return store.requeue(songId);
            },
            [this, songId](bool) {
                Q_EMIT fileStateChanged(songId);
                scheduleOverview();
            });
        return;
    }
    m_attempts.remove(songId);
    database<bool>(
        [songId, error](OfflineStore &store, LibraryStore &) {
            return store.markFailed(songId, error);
        },
        [this, songId](bool) {
            Q_EMIT fileStateChanged(songId);
            scheduleOverview();
        });
}

void OfflineDownloader::restartFromZero(const std::shared_ptr<Job> &job)
{
    OfflineFile file;
    file.songId = job->songId;
    jobEnded(job);
    // An empty validator makes the next job remove the part file.
    startJob(file);
}

void OfflineDownloader::jobEnded(const std::shared_ptr<Job> &job)
{
    m_jobs.remove(job->id);
    if (m_jobBySong.value(job->songId) == job->id) {
        m_jobBySong.remove(job->songId);
    }
    const int jobId = job->id;
    fileThread<bool>(
        [jobId](OfflineIoWorker &worker) {
            worker.close(jobId);
            return true;
        },
        [](bool) {});
    m_queueEmpty = false;
    schedulePump();
}

void OfflineDownloader::abortJob(const std::shared_ptr<Job> &job, bool removePart)
{
    QPointer<QNetworkReply> reply = job->reply;
    jobEnded(job);
    // The job is not in the table any more. The handler of "finished" finds nothing.
    if (reply) {
        reply->abort();
    }
    if (removePart && !job->partFile.isEmpty()) {
        const OfflineStorage storage = m_storage;
        const QString part = job->partFile;
        fileThread<bool>(
            [storage, part](OfflineIoWorker &worker) {
                return worker.removeFiles(storage, {part});
            },
            [](bool) {});
    }
}

void OfflineDownloader::abortAll()
{
    const auto jobs = m_jobs.values();
    for (const auto &job : jobs) {
        const QString songId = job->songId;
        abortJob(job, false);
        // The file goes back to the queue. The part file and its validator stay.
        database<bool>(
            [songId](OfflineStore &store, LibraryStore &) {
                return store.requeue(songId);
            },
            [this, songId](bool) {
                Q_EMIT fileStateChanged(songId);
            });
    }
    if (m_coverReply) {
        m_coverReply->abort();
    }
    if (!jobs.isEmpty()) {
        scheduleOverview();
    }
}

void OfflineDownloader::storageFailure(StopReason reason, const QString &message)
{
    const bool isNew = m_problem == StopReason::None;
    if (isNew || reason == StopReason::DiskFull) {
        m_problem = reason;
    }
    updateRunning();
    if (isNew) {
        Q_EMIT storageProblem(reason, message);
    }
}

void OfflineDownloader::processRetries()
{
    const qint64 now = m_now();
    bool due = false;
    for (auto it = m_waiting.begin(); it != m_waiting.end();) {
        if (it->retryAt <= now) {
            const QString songId = it.key();
            it = m_waiting.erase(it);
            due = true;
            Q_EMIT fileStateChanged(songId);
        } else {
            ++it;
        }
    }
    if (m_waiting.isEmpty()) {
        m_retryTimer.stop();
    }
    if (due) {
        m_queueEmpty = false;
        schedulePump();
    }
}

void OfflineDownloader::scheduleOverview()
{
    if (m_overviewQueued) {
        m_overviewDirty = true;
        return;
    }
    m_overviewQueued = true;
    m_overviewDirty = false;
    database<OfflineFileCounts>(
        [](OfflineStore &store, LibraryStore &) {
            return store.fileCounts();
        },
        [this](OfflineFileCounts counts) {
            m_overviewQueued = false;
            m_counts = counts;
            Q_EMIT overviewChanged();
            if (m_overviewDirty) {
                scheduleOverview();
            } else {
                schedulePump();
            }
        });
}

// Garbage.

void OfflineDownloader::collectGarbage()
{
    if (m_garbageBusy) {
        m_sweepWanted = true;
        return;
    }
    m_garbageBusy = true;
    // The record goes first. A stop after that leaves a file that no record names, and the sweep removes it.
    // The other order could remove the file of a song that a new pin needs again.
    database<QList<OfflineFile>>(
        [](OfflineStore &store, LibraryStore &) {
            QList<OfflineFile> removed;
            for (const OfflineFile &file : store.filesToRemove()) {
                if (store.removeFile(file.songId)) {
                    removed.append(file);
                }
            }
            return removed;
        },
        [this](QList<OfflineFile> removed) {
            const OfflineStorage storage = m_storage;
            QStringList paths;
            for (const OfflineFile &file : removed) {
                if (m_jobBySong.contains(file.songId)) {
                    abortJob(jobFor(m_jobBySong.value(file.songId)), true);
                }
                m_waiting.remove(file.songId);
                m_attempts.remove(file.songId);
                if (!file.path.isEmpty() && storage.isValid() && !storage.root().isEmpty()) {
                    paths.append(storage.absolutePath(file.path));
                }
            }
            fileThread<bool>(
                [storage, paths](OfflineIoWorker &worker) {
                    return worker.removeFiles(storage, paths);
                },
                [this, removedAny = !removed.isEmpty()](bool) {
                    m_garbageBusy = false;
                    m_sweepWanted = true;
                    if (removedAny) {
                        Q_EMIT playableFilesChanged();
                    }
                    scheduleOverview();
                    schedulePump();
                });
        });
}

void OfflineDownloader::sweep()
{
    if (m_sweeping || m_garbageBusy || !m_jobs.isEmpty() || m_coverBusy) {
        return;
    }
    m_sweepWanted = false;
    m_sweeping = true;
    const OfflineStorage storage = m_storage;
    const OfflineQuality quality = m_quality;

    struct Plan {
        QSet<QString> known;
        QSet<QString> keepParts;
    };
    database<Plan>(
        [quality](OfflineStore &store, LibraryStore &library) {
            Plan plan;
            plan.known = store.knownPaths();
            for (const QString &id : store.neededCoverArtIds()) {
                plan.known.insert(OfflineStorage::relativeCoverPath(id));
            }
            // A queued song can go on with the part file of an original file or start a transcode.
            const QList<OfflineFile> queued = store.filesToDownload(1'000'000);
            QStringList ids;
            for (const OfflineFile &file : queued) {
                ids.append(file.songId);
            }
            for (const Song &song : library.songsByIds(ids)) {
                plan.keepParts.insert(OfflineStorage::partPath(OfflineStorage::relativeSongPath(song.id, song.suffix)));
                if (!quality.isOriginal()) {
                    plan.keepParts.insert(OfflineStorage::partPath(OfflineStorage::relativeSongPath(song.id, quality.format())));
                }
            }
            return plan;
        },
        [this, storage](Plan plan) {
            fileThread<bool>(
                [storage, plan](OfflineIoWorker &worker) {
                    worker.sweep(storage, plan.known, plan.keepParts);
                    return true;
                },
                [this](bool) {
                    m_sweeping = false;
                    schedulePump();
                });
        });
}

// Covers.

void OfflineDownloader::pumpCovers()
{
    if (m_coverBusy || !m_client) {
        return;
    }
    if (!m_coversChecked) {
        m_coverBusy = true;
        const OfflineStorage storage = m_storage;
        database<QStringList>(
            [](OfflineStore &store, LibraryStore &) {
                return store.neededCoverArtIds();
            },
            [this, storage](QStringList ids) {
                fileThread<QStringList>(
                    [storage, ids](OfflineIoWorker &worker) {
                        return worker.missingCovers(storage, ids);
                    },
                    [this](QStringList missing) {
                        m_coverQueue = missing;
                        m_coversChecked = true;
                        m_coverBusy = false;
                        schedulePump();
                    });
            });
        return;
    }
    if (!m_coverQueue.isEmpty()) {
        downloadCover(m_coverQueue.takeFirst());
    }
}

void OfflineDownloader::downloadCover(const QString &coverArtId)
{
    m_coverBusy = true;
    QNetworkReply *reply = m_transport->get(HttpTransport::makeRequest(m_client->coverArtUrl(coverArtId, kCoverSize)));
    m_coverReply = reply;
    const OfflineStorage storage = m_storage;
    connect(reply, &QNetworkReply::finished, this, [this, reply, coverArtId, storage]() {
        const int status = reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
        const QString contentType = reply->header(QNetworkRequest::ContentTypeHeader).toString();
        const bool ok = reply->error() == QNetworkReply::NoError && status == 200 && contentType.startsWith(QLatin1String("image/"));
        // The server answers an error for a cover with a document and the status 200. That is not an image.
        const QByteArray data = ok && reply->size() <= kMaxCoverBytes ? reply->readAll() : QByteArray();
        m_coverReply.clear();
        if (data.isEmpty() || !storage.isValid() || storage.root() != m_storage.root()) {
            m_coverBusy = false;
            schedulePump();
            return;
        }
        const QString file = storage.absolutePath(OfflineStorage::relativeCoverPath(coverArtId));
        fileThread<bool>(
            [storage, file, data](OfflineIoWorker &worker) {
                return worker.writeFile(storage, file, data);
            },
            [this](bool written) {
                m_coverBusy = false;
                if (written) {
                    Q_EMIT auxiliaryFilesChanged();
                }
                schedulePump();
            });
    });
}

// Lyrics.

void OfflineDownloader::pumpLyrics()
{
    if (m_lyricsBusy || !m_lyrics) {
        return;
    }
    if (!m_lyricsQueue.isEmpty()) {
        fetchLyricsOf(m_lyricsQueue.takeFirst());
        return;
    }
    if (m_lyricsChecked) {
        return;
    }
    m_lyricsBusy = true;
    const QSet<QString> skipped = m_lyricsSkipped;
    database<QList<Song>>(
        [skipped](OfflineStore &store, LibraryStore &library) {
            QStringList ids;
            for (const QString &id : store.songsWithoutLyrics()) {
                if (!skipped.contains(id)) {
                    ids.append(id);
                }
            }
            ids = ids.mid(0, kLyricsBatch);
            return library.songsByIds(ids);
        },
        [this](QList<Song> songs) {
            m_lyricsQueue = songs;
            m_lyricsBusy = false;
            // A full batch may have more songs behind it. The next look comes when the batch is done.
            m_lyricsChecked = songs.size() < kLyricsBatch;
            schedulePump();
        });
}

void OfflineDownloader::fetchLyricsOf(const Song &song)
{
    m_lyricsBusy = true;
    LyricsRequest request;
    request.songId = song.id;
    request.artist = song.artistName;
    request.title = song.title;
    request.album = song.albumName;
    request.durationMs = song.durationMs;
    m_lyrics->fetch(request, this, [this, song](std::optional<Lyrics> lyrics) {
        // An empty answer is "no lyrics" or a failure. The cache of the service has an entry only for "no lyrics".
        std::optional<Lyrics> cached;
        const bool known = lyrics.has_value() || m_lyrics->cache().lookup(song.id, &cached);
        if (!known) {
            m_lyricsSkipped.insert(song.id);
            m_lyricsBusy = false;
            schedulePump();
            return;
        }
        std::optional<StructuredLyrics> stored;
        QString source;
        if (lyrics) {
            StructuredLyrics structured;
            structured.synced = lyrics->synced;
            structured.lines = lyrics->lines;
            stored = structured;
            source = lyrics->source == Lyrics::Source::Lrclib ? QStringLiteral("lrclib") : QStringLiteral("server");
        }
        const QString songId = song.id;
        database<bool>(
            [songId, stored, source](OfflineStore &store, LibraryStore &) {
                return store.setLyrics(songId, stored, source);
            },
            [this, found = stored.has_value()](bool) {
                m_lyricsBusy = false;
                if (found) {
                    Q_EMIT auxiliaryFilesChanged();
                }
                schedulePump();
            });
    });
}
} // namespace Araeplay
