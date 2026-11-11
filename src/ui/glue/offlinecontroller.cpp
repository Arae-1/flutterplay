// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/offlinecontroller.h"

#include "ui/glue/appsettings.h"
#include "ui/glue/offlineerrortext.h"
#include "ui/glue/offlinepinsmodel.h"
#include "ui/glue/session.h"

#include <KFormat>
#include <KLocalizedString>

#include <QDir>
#include <QMetaObject>

#include <algorithm>
#include <utility>

namespace Araeplay
{
static_assert(static_cast<int>(PinKind::Song) == OfflineController::Song);
static_assert(static_cast<int>(PinKind::Album) == OfflineController::Album);
static_assert(static_cast<int>(PinKind::Playlist) == OfflineController::Playlist);

namespace
{
QString folderProblemText(OfflineStorage::RootProblem problem)
{
    switch (problem) {
    case OfflineStorage::RootProblem::None:
        return {};
    case OfflineStorage::RootProblem::NotAbsolute:
        return i18nc("@info", "The folder is not valid.");
    case OfflineStorage::RootProblem::NotADirectory:
        return i18nc("@info", "This path is not a folder.");
    case OfflineStorage::RootProblem::CannotCreate:
        return i18nc("@info", "The folder cannot be created.");
    case OfflineStorage::RootProblem::NotWritable:
        return i18nc("@info", "The application cannot write to this folder.");
    }
    return {};
}
} // namespace

OfflineController::OfflineController(Session *session, OfflineManager *manager, AppSettings *settings, QObject *parent)
    : QObject(parent)
    , m_session(session)
    , m_manager(manager)
    , m_settings(settings)
    , m_pinsModel(new OfflinePinsModel(this))
    , m_defaultDirectory(OfflineSettings::defaultDirectory(session->dataDirectory()))
    , m_shown(settings->offlineSettings())
    , m_formats(QStringList{QStringLiteral("original")} + OfflineQuality::allowedFormats())
    , m_bitRates(OfflineQuality::allowedBitRates())
{
    for (QTimer *timer : {&m_reloadTimer, &m_tickTimer, &m_notifyTimer}) {
        timer->setSingleShot(true);
    }
    m_reloadTimer.setInterval(kReloadDelayMs);
    m_tickTimer.setInterval(kTickMs);
    m_notifyTimer.setInterval(kLibraryNotifyDelayMs);
    connect(&m_reloadTimer, &QTimer::timeout, this, &OfflineController::reloadNow);
    connect(&m_tickTimer, &QTimer::timeout, this, &OfflineController::onTick);
    connect(&m_notifyTimer, &QTimer::timeout, this, [this]() {
        if (std::exchange(m_notifyPending, false) && m_session->offlineMode()->isOffline()) {
            sendLibraryNotify();
        }
    });

    connect(m_session, &Session::libraryChanged, this, &OfflineController::onServerChanged);
    connect(m_settings, &AppSettings::offlineSettingsChanged, this, &OfflineController::updateSettings);

    // A change of the pins or of the sync reads the pins at once. The calls in a row give one read.
    const auto reloadSoon = [this]() {
        if (std::exchange(m_reloadQueued, true)) {
            return;
        }
        QMetaObject::invokeMethod(
            this,
            [this]() {
                m_reloadQueued = false;
                reloadNow();
            },
            Qt::QueuedConnection);
    };
    connect(m_manager, &OfflineManager::pinsChanged, this, reloadSoon);
    connect(m_manager, &OfflineManager::syncFinished, this, reloadSoon);
    connect(m_manager, &OfflineManager::unpinFinished, this, reloadSoon);
    connect(m_manager, &OfflineManager::pinFinished, this, &OfflineController::onPinFinished);
    connect(m_manager, &OfflineManager::storageNotChosen, this, [this]() {
        // A pin that this object holds has the dialog already.
        if (!m_request) {
            Q_EMIT folderChoiceNeeded();
        }
    });
    connect(m_manager, &OfflineManager::storageMoveProgress, this, &OfflineController::updateMove);
    connect(m_manager, &OfflineManager::storageMoveFinished, this, &OfflineController::onStorageMoveFinished);
    connect(m_manager, &OfflineManager::redownloadQueued, this, &OfflineController::onRedownloadQueued);

    // A pin, a removed pin, a lost file, and a new quality change the set of the playable songs. The lists of the offline mode must read again.
    connect(m_manager, &OfflineManager::pinsChanged, this, &OfflineController::requestLibraryNotify);
    connect(m_manager, &OfflineManager::redownloadQueued, this, &OfflineController::requestLibraryNotify);

    OfflineDownloader *downloader = m_manager->downloader();
    connect(downloader, &OfflineDownloader::overviewChanged, this, &OfflineController::updateOverview);
    connect(downloader, &OfflineDownloader::stopReasonChanged, this, &OfflineController::updateStatus);
    connect(downloader, &OfflineDownloader::progressChanged, this, [this]() {
        m_progressDirty = true;
        if (!m_tickTimer.isActive()) {
            m_tickTimer.start();
        }
    });
    connect(downloader, &OfflineDownloader::fileStateChanged, this, [this]() {
        m_revisionDirty = true;
        if (!m_tickTimer.isActive()) {
            m_tickTimer.start();
        }
        if (!m_reloadTimer.isActive()) {
            m_reloadTimer.start();
        }
    });
    connect(downloader, &OfflineDownloader::playableFilesChanged, this, [this]() {
        if (!m_reloadTimer.isActive()) {
            m_reloadTimer.start();
        }
        requestLibraryNotify();
    });

    updateOverview();
    reloadNow();
}

OfflineController::~OfflineController() = default;

// Settings.

bool OfflineController::storageChosen() const
{
    return m_shown.storageChosen;
}

QString OfflineController::storageDirectory() const
{
    return m_shown.effectiveDirectory(m_session->dataDirectory());
}

QString OfflineController::format() const
{
    return m_shown.quality.isOriginal() ? QStringLiteral("original") : m_shown.quality.format();
}

int OfflineController::bitRate() const
{
    return m_shown.quality.bitRateKbps();
}

void OfflineController::updateSettings()
{
    const OfflineSettings before = m_shown;
    const QString beforeDirectory = storageDirectory();
    m_shown = m_settings->offlineSettings();
    if (m_shown.storageChosen != before.storageChosen || storageDirectory() != beforeDirectory) {
        Q_EMIT storageChanged();
    }
    if (!(m_shown.quality == before.quality)) {
        Q_EMIT qualityChanged();
    }
    updateStatus();
}

QString OfflineController::formatBytes(qint64 bytes)
{
    return KFormat().formatByteSize(static_cast<double>(bytes));
}

QString OfflineController::usedText() const
{
    return formatBytes(m_overview.readyBytes);
}

// The state in memory.

LibraryService *OfflineController::library() const
{
    return m_session->library();
}

QString OfflineController::keyOf(PinKind kind, const QString &itemId)
{
    return QString::number(static_cast<int>(kind)) + QLatin1Char('/') + itemId;
}

void OfflineController::bumpRevision()
{
    ++m_revision;
    Q_EMIT revisionChanged();
}

void OfflineController::onServerChanged()
{
    ++m_generation;
    m_reloading = false;
    m_reloadAgain = false;
    m_reloadTimer.stop();
    const bool hadPins = hasPins();
    m_pins.clear();
    m_pinIndex.clear();
    m_songs.clear();
    m_pendingPins.clear();
    m_pendingUnpins.clear();
    m_request.reset();
    m_pinsModel->setPins({});
    m_batchTotal = 0;
    m_batchDone = 0;
    m_lastPending = 0;
    if (hadPins) {
        Q_EMIT hasPinsChanged();
    }
    bumpRevision();
    updateOverview();
    reloadNow();
}

void OfflineController::reloadNow()
{
    LibraryService *service = library();
    if (!service) {
        return;
    }
    if (m_reloading) {
        m_reloadAgain = true;
        return;
    }
    m_reloading = true;
    service->run<Snapshot>(
        [](LibraryStore &library) {
            const OfflineStore store(library);
            return Snapshot{store.pins(), store.neededSongs()};
        },
        this,
        [this, generation = m_generation](Snapshot snapshot) {
            if (generation != m_generation) {
                return;
            }
            m_reloading = false;
            applySnapshot(std::move(snapshot));
            if (std::exchange(m_reloadAgain, false)) {
                reloadNow();
            }
        });
}

void OfflineController::applySnapshot(Snapshot snapshot)
{
    const bool hadPins = hasPins();
    m_pins = std::move(snapshot.pins);
    m_songs = std::move(snapshot.songs);
    m_pinIndex.clear();
    for (int i = 0; i < m_pins.size(); ++i) {
        m_pinIndex.insert(keyOf(m_pins.at(i).kind, m_pins.at(i).itemId), i);
    }
    // A request is settled when the pin list shows its result.
    for (auto it = m_pendingPins.begin(); it != m_pendingPins.end();) {
        it = m_pinIndex.contains(it.key()) ? m_pendingPins.erase(it) : std::next(it);
    }
    for (auto it = m_pendingUnpins.begin(); it != m_pendingUnpins.end();) {
        it = m_pinIndex.contains(*it) ? std::next(it) : m_pendingUnpins.erase(it);
    }
    m_pinsModel->setPins(m_pins);
    if (hadPins != hasPins()) {
        Q_EMIT hasPinsChanged();
    }
    bumpRevision();
    updateStatus();
}

OfflineController::ItemState OfflineController::songState(const QString &songId) const
{
    const auto song = m_songs.constFind(songId);
    if (song == m_songs.constEnd()) {
        return NotPinned;
    }
    if (const auto progress = m_manager->downloader()->progressOf(songId)) {
        using State = OfflineDownloader::TransferState;
        if (progress->state == State::Starting || progress->state == State::Receiving || progress->state == State::Finishing) {
            return Downloading;
        }
    }
    // A song with a file is ready, also while a new quality waits or a new try failed: the icon answers "can this song play offline".
    if (m_manager->localFiles()->hasSong(songId)) {
        return Ready;
    }
    return song->state == FileState::Failed ? Failed : Waiting;
}

OfflineController::ItemState OfflineController::stateOfPin(const OfflinePin &pin) const
{
    if (pin.kind == PinKind::Song) {
        return songState(pin.itemId);
    }
    if (pin.failedCount > 0 && pin.pendingCount == 0) {
        return Failed;
    }
    if (pin.playableCount == pin.songCount) {
        return Ready;
    }
    return m_downloading ? Downloading : Waiting;
}

OfflineController::ItemState OfflineController::containerState(PinKind kind, const QString &itemId) const
{
    const QString key = keyOf(kind, itemId);
    const auto found = m_pinIndex.constFind(key);
    if (found == m_pinIndex.constEnd()) {
        return m_pendingPins.contains(key) ? Waiting : NotPinned;
    }
    return stateOfPin(m_pins.at(*found));
}

OfflineController::ItemState OfflineController::albumState(const QString &albumId) const
{
    return containerState(PinKind::Album, albumId);
}

OfflineController::ItemState OfflineController::playlistState(const QString &playlistId) const
{
    return containerState(PinKind::Playlist, playlistId);
}

bool OfflineController::isPinned(Kind kind, const QString &itemId) const
{
    const QString key = keyOf(static_cast<PinKind>(kind), itemId);
    if (m_pendingPins.contains(key) || (m_request && keyOf(m_request->kind, m_request->itemId) == key)) {
        return true;
    }
    return m_pinIndex.contains(key) && !m_pendingUnpins.contains(key);
}

QString OfflineController::stateText(ItemState state, const QString &songId) const
{
    switch (state) {
    case NotPinned:
        return {};
    case Waiting:
        return i18nc("@info:tooltip", "Waits for the download");
    case Downloading:
        return i18nc("@info:tooltip", "Downloading");
    case Ready:
        return i18nc("@info:tooltip", "Available offline");
    case Failed:
        break;
    }
    const auto song = m_songs.constFind(songId);
    const QString reason = song == m_songs.constEnd() ? QString() : offlineErrorText(song->error);
    return reason.isEmpty() ? i18nc("@info:tooltip", "The download failed") : i18nc("@info:tooltip", "The download failed: %1", reason);
}

// Pins.

void OfflineController::setPinned(Kind kind, const QString &itemId, const QString &name, bool pinned)
{
    const PinKind pinKind = static_cast<PinKind>(kind);
    const QString key = keyOf(pinKind, itemId);
    if (!pinned) {
        // The manager needs a library to remove a pin. It sends no answer without one.
        if (!library()) {
            return;
        }
        m_pendingUnpins.insert(key);
        m_pendingPins.remove(key);
        if (m_request && keyOf(m_request->kind, m_request->itemId) == key) {
            m_request.reset();
        }
        bumpRevision();
        m_manager->unpin(pinKind, itemId);
        return;
    }
    if (m_session->offlineMode()->isOffline()) {
        Q_EMIT message(i18nc("@info:status", "This is not possible in offline mode."));
        return;
    }
    const Request request{pinKind, itemId, name};
    if (!m_shown.storageChosen) {
        // Only the last request is kept. The dialog of the folder opens.
        m_request = request;
        bumpRevision();
        Q_EMIT folderChoiceNeeded();
        return;
    }
    startPin(request);
}

void OfflineController::startPin(const Request &request)
{
    const QString key = keyOf(request.kind, request.itemId);
    m_pendingPins.insert(key, request.name);
    m_pendingUnpins.remove(key);
    bumpRevision();
    m_manager->pin(request.kind, request.itemId);
}

void OfflineController::onPinFinished(PinKind kind, const QString &itemId, PinError error)
{
    const QString key = keyOf(kind, itemId);
    // A stored pin stays in the list of requests until the pin list shows it, so the check mark does not flicker.
    // A repeat (Busy) has the answer of the first request later.
    if (error == PinError::None || error == PinError::Busy || !m_pendingPins.contains(key)) {
        return;
    }
    const QString name = m_pendingPins.take(key);
    bumpRevision();
    Q_EMIT message(i18nc("@info:status", "“%1” cannot be made available offline: %2", name, offlinePinErrorText(error)));
}

// The folder.

QString OfflineController::folderProblem(const QString &directory) const
{
    const QString clean = OfflineSettings::cleanDirectory(directory);
    if (clean.isEmpty()) {
        return folderProblemText(OfflineStorage::RootProblem::NotAbsolute);
    }
    return folderProblemText(OfflineStorage::checkRoot(clean, false));
}

QString OfflineController::pathFromUrl(const QUrl &url) const
{
    return url.isLocalFile() ? url.toLocalFile() : QString();
}

void OfflineController::confirmFolder(const QString &directory)
{
    if (!m_shown.storageChosen) {
        const QString clean = OfflineSettings::cleanDirectory(directory);
        const OfflineStorage::RootProblem problem = clean.isEmpty() ? OfflineStorage::RootProblem::NotAbsolute : OfflineStorage::checkRoot(clean, true);
        if (problem != OfflineStorage::RootProblem::None) {
            Q_EMIT message(folderProblemText(problem));
            return;
        }
        OfflineSettings chosen = m_settings->offlineSettings();
        chosen.storageDirectory = clean == QDir::cleanPath(m_defaultDirectory) ? QString() : clean;
        chosen.storageChosen = true;
        // The binding of the offline cache gives the settings to the manager in this call.
        m_settings->setOfflineSettings(chosen);
        if (!m_session->offlineMode()->isOffline()) {
            m_manager->sync();
        }
        refreshFreeSpace();
    }
    if (m_request) {
        const Request request = *std::exchange(m_request, std::nullopt);
        startPin(request);
    }
}

void OfflineController::cancelFolderChoice()
{
    if (m_request) {
        m_request.reset();
        bumpRevision();
    }
}

void OfflineController::changeFolder(const QString &directory)
{
    if (!m_shown.storageChosen) {
        confirmFolder(directory);
        return;
    }
    if (m_moving) {
        return;
    }
    m_moveFilesDone = 0;
    m_moveFilesTotal = 0;
    m_moveProgress = 0;
    m_manager->changeStorageDirectory(directory);
    // A folder that the manager refuses starts no move. The answer comes by storageMoveFinished().
    if (m_manager->isMovingStorage()) {
        m_moving = true;
        Q_EMIT moveChanged();
        updateStatus();
    }
}

void OfflineController::cancelMove()
{
    m_manager->cancelStorageMove();
}

void OfflineController::updateMove(const OfflineStorage::MoveProgress &progress)
{
    const double fraction = progress.bytesTotal > 0 ? static_cast<double>(progress.bytesDone) / static_cast<double>(progress.bytesTotal)
                                                    : (progress.filesTotal > 0 ? static_cast<double>(progress.filesDone) / progress.filesTotal : 0.0);
    if (fraction == m_moveProgress && progress.filesDone == m_moveFilesDone && progress.filesTotal == m_moveFilesTotal) {
        return;
    }
    m_moveProgress = fraction;
    m_moveFilesDone = progress.filesDone;
    m_moveFilesTotal = progress.filesTotal;
    Q_EMIT moveChanged();
}

void OfflineController::onStorageMoveFinished(bool ok, bool cancelled, StorageMoveError error)
{
    const bool wasMoving = m_moving || m_moveProgress != 0 || m_moveFilesTotal != 0;
    m_moving = false;
    m_moveProgress = 0;
    m_moveFilesDone = 0;
    m_moveFilesTotal = 0;
    if (wasMoving) {
        Q_EMIT moveChanged();
    }
    updateStatus();
    if (ok) {
        refreshFreeSpace();
    }
    Q_EMIT moveFinished(ok, cancelled, offlineMoveErrorText(error));
}

void OfflineController::refreshFreeSpace()
{
    const qint64 freeBytes = OfflineStorage::freeBytes(storageDirectory());
    const QString text = freeBytes < 0 ? QString() : formatBytes(freeBytes);
    if (text != m_freeText) {
        m_freeText = text;
        Q_EMIT freeTextChanged();
    }
}

// Quality.

void OfflineController::setQuality(const QString &format, int bitRate)
{
    OfflineQuality quality;
    if (format != QLatin1String("original")) {
        const std::optional<OfflineQuality> transcoded = OfflineQuality::transcoded(bitRate, format);
        if (!transcoded) {
            return;
        }
        quality = *transcoded;
    }
    OfflineSettings settings = m_settings->offlineSettings();
    settings.quality = quality;
    m_settings->setOfflineSettings(settings);
}

void OfflineController::redownloadAll()
{
    // The manager sends no answer without a library.
    if (library()) {
        m_manager->redownloadAll();
    }
}

void OfflineController::onRedownloadQueued(int count)
{
    if (count > 0) {
        Q_EMIT message(i18ncp("@info:status", "%1 song is queued for a new download.", "%1 songs are queued for a new download.", count));
    } else if (count == 0) {
        Q_EMIT message(i18nc("@info:status", "All songs have this quality already."));
    } else {
        Q_EMIT message(i18nc("@info:status", "The library cache failed."));
    }
}

// The downloader.

void OfflineController::retryFailed()
{
    m_manager->downloader()->retryFailed();
}

void OfflineController::pause()
{
    m_manager->downloader()->pause();
}

void OfflineController::resume()
{
    m_manager->downloader()->resume();
}

void OfflineController::updateOverview()
{
    const OfflineDownloader::Overview overview = m_manager->downloader()->overview();
    const bool changed = overview.queued != m_overview.queued || overview.downloading != m_overview.downloading || overview.ready != m_overview.ready
        || overview.failed != m_overview.failed || overview.readyBytes != m_overview.readyBytes;
    m_overview = overview;
    if (changed) {
        Q_EMIT overviewChanged();
    }
    updateBatch();
    updateStatus();
}

void OfflineController::updateBatch()
{
    const int pending = waitingCount();
    int total = m_batchTotal;
    int done = 0;
    double progress = -1;
    if (pending == 0) {
        total = 0;
        m_lastPending = 0;
    } else {
        if (pending > m_lastPending) {
            total += pending - m_lastPending;
        }
        m_lastPending = pending;
        done = std::max(0, total - pending);
        double active = 0;
        const QList<OfflineDownloader::FileProgress> files = m_manager->downloader()->activeFiles();
        for (const OfflineDownloader::FileProgress &file : files) {
            if (file.bytesTotal > 0) {
                active += std::min(1.0, static_cast<double>(file.bytesDone) / static_cast<double>(file.bytesTotal));
            }
        }
        progress = std::clamp((done + active) / total, 0.0, 1.0);
    }
    if (total == m_batchTotal && done == m_batchDone && progress == m_progress) {
        return;
    }
    m_batchTotal = total;
    m_batchDone = done;
    m_progress = progress;
    Q_EMIT batchChanged();
}

void OfflineController::updateStatus()
{
    using Reason = OfflineDownloader::StopReason;
    OfflineDownloader *downloader = m_manager->downloader();
    const Reason reason = downloader->stopReason();

    Problem problem = NoProblem;
    if (reason == Reason::NoStorage && m_shown.storageChosen) {
        problem = FolderMissing;
    } else if (reason == Reason::DiskFull) {
        problem = DiskFull;
    } else if (reason == Reason::WriteError) {
        problem = WriteError;
    }
    const QString problemText = problem == NoProblem ? QString() : offlineStopReasonText(reason);
    if (problem != m_problem || problemText != m_problemText) {
        m_problem = problem;
        m_problemText = problemText;
        Q_EMIT problemChanged();
    }

    const bool downloading = downloader->isRunning() && waitingCount() > 0;
    if (downloading != m_downloading) {
        m_downloading = downloading;
        Q_EMIT downloadingChanged();
    }
    const bool paused = downloader->isPaused();
    if (paused != m_paused) {
        m_paused = paused;
        Q_EMIT pausedChanged();
    }

    const bool visible = hasPins() || waitingCount() > 0 || failedCount() > 0 || m_problem != NoProblem || m_moving;
    if (visible != m_buttonVisible) {
        m_buttonVisible = visible;
        Q_EMIT buttonVisibleChanged();
    }
    // The state of a container depends on the flag "downloading".
    m_pinsModel->refreshStates();
}

void OfflineController::onTick()
{
    if (std::exchange(m_revisionDirty, false)) {
        m_pinsModel->refreshStates();
        bumpRevision();
    }
    if (std::exchange(m_progressDirty, false)) {
        updateBatch();
    }
}

// The lists of the library.

void OfflineController::requestLibraryNotify()
{
    if (!m_session->offlineMode()->isOffline()) {
        return;
    }
    if (m_notifyTimer.isActive()) {
        m_notifyPending = true;
        return;
    }
    sendLibraryNotify();
}

void OfflineController::sendLibraryNotify()
{
    if (LibraryService *service = library()) {
        service->notifyChanged();
    }
    m_notifyTimer.start();
}
} // namespace Araeplay
