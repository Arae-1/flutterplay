// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/library/libraryservice.h"
#include "core/offline/offlinemanager.h"
#include "ui/glue/offlinepinsmodel.h"

#include <QHash>
#include <QList>
#include <QObject>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QTimer>
#include <QUrl>

#include <optional>

namespace Araeplay
{
class AppSettings;
class Session;

/// The offline cache for the user interface (the QML object "Offline").
///
/// The object is the only thing that QML uses for the cache. It holds the state of the pins and of the needed songs in memory, so
/// a row of a list can ask for its state without a database read. It turns codes into translated texts, and it runs the flow of
/// the first choice of the folder. The offline mode (online or offline) is a different concern: QML reads it from the session.
///
/// Thread: the object lives in the main thread. The session, the manager, and the settings must outlive it. The database work goes
/// through the LibraryService only.
///
/// The "revision" changes when the answer of isPinned(), songState(), albumState(), or playlistState() can have changed. A QML binding
/// reads it first, so the binding runs again.
class OfflineController : public QObject
{
    Q_OBJECT
    Q_PROPERTY(int revision READ revision NOTIFY revisionChanged)
    Q_PROPERTY(bool hasPins READ hasPins NOTIFY hasPinsChanged)
    Q_PROPERTY(Araeplay::OfflinePinsModel *pins READ pins CONSTANT)
    Q_PROPERTY(bool storageChosen READ storageChosen NOTIFY storageChanged)
    Q_PROPERTY(QString storageDirectory READ storageDirectory NOTIFY storageChanged)
    Q_PROPERTY(QString defaultDirectory READ defaultDirectory CONSTANT)
    Q_PROPERTY(QStringList formats READ formats CONSTANT)
    Q_PROPERTY(QList<int> bitRates READ bitRates CONSTANT)
    Q_PROPERTY(QString format READ format NOTIFY qualityChanged)
    Q_PROPERTY(int bitRate READ bitRate NOTIFY qualityChanged)
    Q_PROPERTY(int waitingCount READ waitingCount NOTIFY overviewChanged)
    Q_PROPERTY(int failedCount READ failedCount NOTIFY overviewChanged)
    Q_PROPERTY(int readyCount READ readyCount NOTIFY overviewChanged)
    Q_PROPERTY(double usedBytes READ usedBytes NOTIFY overviewChanged)
    Q_PROPERTY(QString usedText READ usedText NOTIFY overviewChanged)
    Q_PROPERTY(QString freeText READ freeText NOTIFY freeTextChanged)
    Q_PROPERTY(bool downloading READ isDownloading NOTIFY downloadingChanged)
    Q_PROPERTY(bool paused READ isPaused NOTIFY pausedChanged)
    Q_PROPERTY(int batchDone READ batchDone NOTIFY batchChanged)
    Q_PROPERTY(int batchTotal READ batchTotal NOTIFY batchChanged)
    Q_PROPERTY(double progress READ progress NOTIFY batchChanged)
    Q_PROPERTY(Problem problem READ problem NOTIFY problemChanged)
    Q_PROPERTY(QString problemText READ problemText NOTIFY problemChanged)
    Q_PROPERTY(bool moving READ isMoving NOTIFY moveChanged)
    Q_PROPERTY(double moveProgress READ moveProgress NOTIFY moveChanged)
    Q_PROPERTY(int moveFilesDone READ moveFilesDone NOTIFY moveChanged)
    Q_PROPERTY(int moveFilesTotal READ moveFilesTotal NOTIFY moveChanged)
    Q_PROPERTY(bool buttonVisible READ buttonVisible NOTIFY buttonVisibleChanged)

public:
    /// The values are the values of PinKind.
    enum Kind {
        Song = 0,
        Album = 1,
        Playlist = 2,
    };
    Q_ENUM(Kind)

    enum ItemState {
        NotPinned,
        Waiting,
        Downloading,
        Ready,
        Failed,
    };
    Q_ENUM(ItemState)

    /// A problem that stops all downloads and needs the user.
    enum Problem {
        NoProblem,
        FolderMissing,
        DiskFull,
        WriteError,
    };
    Q_ENUM(Problem)

    /// The time between two reads of the pins during downloads.
    static constexpr int kReloadDelayMs = 1000;
    /// The time between two changes of "revision" and of "progress" during downloads.
    static constexpr int kTickMs = 250;
    /// The time between two signals "libraryChanged" that the offline cache causes.
    static constexpr int kLibraryNotifyDelayMs = 1000;

    OfflineController(Session *session, OfflineManager *manager, AppSettings *settings, QObject *parent = nullptr);
    ~OfflineController() override;

    int revision() const
    {
        return m_revision;
    }
    bool hasPins() const
    {
        return !m_pins.isEmpty();
    }
    OfflinePinsModel *pins() const
    {
        return m_pinsModel;
    }
    bool storageChosen() const;
    QString storageDirectory() const;
    QString defaultDirectory() const
    {
        return m_defaultDirectory;
    }
    QStringList formats() const
    {
        return m_formats;
    }
    QList<int> bitRates() const
    {
        return m_bitRates;
    }
    QString format() const;
    int bitRate() const;
    int waitingCount() const
    {
        return m_overview.queued + m_overview.downloading;
    }
    int failedCount() const
    {
        return m_overview.failed;
    }
    int readyCount() const
    {
        return m_overview.ready;
    }
    double usedBytes() const
    {
        return static_cast<double>(m_overview.readyBytes);
    }
    QString usedText() const;
    QString freeText() const
    {
        return m_freeText;
    }
    bool isDownloading() const
    {
        return m_downloading;
    }
    bool isPaused() const
    {
        return m_paused;
    }
    int batchDone() const
    {
        return m_batchDone;
    }
    int batchTotal() const
    {
        return m_batchTotal;
    }
    double progress() const
    {
        return m_progress;
    }
    Problem problem() const
    {
        return m_problem;
    }
    QString problemText() const
    {
        return m_problemText;
    }
    bool isMoving() const
    {
        return m_moving;
    }
    double moveProgress() const
    {
        return m_moveProgress;
    }
    int moveFilesDone() const
    {
        return m_moveFilesDone;
    }
    int moveFilesTotal() const
    {
        return m_moveFilesTotal;
    }
    bool buttonVisible() const
    {
        return m_buttonVisible;
    }

    // The state of the items. The answers come from memory.
    Q_INVOKABLE bool isPinned(Kind kind, const QString &itemId) const;
    Q_INVOKABLE ItemState songState(const QString &songId) const;
    Q_INVOKABLE ItemState albumState(const QString &albumId) const;
    Q_INVOKABLE ItemState playlistState(const QString &playlistId) const;
    /// The translated text of a state, for a tooltip. For Failed with a song id: the reason of the failure.
    Q_INVOKABLE QString stateText(ItemState state, const QString &songId = {}) const;

    /// Pin or unpin. "name" is for the messages.
    Q_INVOKABLE void setPinned(Kind kind, const QString &itemId, const QString &name, bool pinned);

    /// The first choice of the folder. A pin that waits for the choice is made after the folder is set.
    Q_INVOKABLE void confirmFolder(const QString &directory);
    /// Drop the pin that waits for the choice of the folder.
    Q_INVOKABLE void cancelFolderChoice();
    /// The translated reason that a folder cannot be used. Empty when it can be used. It does not create the folder.
    Q_INVOKABLE QString folderProblem(const QString &directory) const;
    /// The local path of the URL that a folder dialog gives.
    Q_INVOKABLE QString pathFromUrl(const QUrl &url) const;

    /// Move the files to another folder. Before the first choice it works as confirmFolder().
    Q_INVOKABLE void changeFolder(const QString &directory);
    Q_INVOKABLE void cancelMove();

    /// Set the quality of the next downloads. "original" with any bit rate is the original file. A value that is not allowed changes nothing.
    Q_INVOKABLE void setQuality(const QString &format, int bitRate);
    Q_INVOKABLE void redownloadAll();
    Q_INVOKABLE void retryFailed();
    Q_INVOKABLE void pause();
    /// Also the "Try again" of a problem: OfflineDownloader::resume() clears DiskFull and WriteError.
    Q_INVOKABLE void resume();
    /// Read the free space of the folder once. The call asks the file system, so a binding shall not call it.
    Q_INVOKABLE void refreshFreeSpace();

    // For OfflinePinsModel.
    /// The state of a pin, with the rule of albumState() (for a song pin: songState()).
    ItemState stateOfPin(const OfflinePin &pin) const;
    /// The size as a translated text, for example "1.2 GiB".
    static QString formatBytes(qint64 bytes);

Q_SIGNALS:
    void revisionChanged();
    void hasPinsChanged();
    void storageChanged();
    void qualityChanged();
    void overviewChanged();
    void freeTextChanged();
    void downloadingChanged();
    void pausedChanged();
    void batchChanged();
    void problemChanged();
    void moveChanged();
    void buttonVisibleChanged();

    /// A short translated text for a passive notification.
    void message(const QString &text);
    /// The user pinned something and has not chosen a folder. The folder dialog must open.
    void folderChoiceNeeded();
    /// A move ended. "text" is empty for a clean success.
    void moveFinished(bool ok, bool cancelled, const QString &text);

private:
    /// A pin that waits for the choice of the folder.
    struct Request {
        PinKind kind = PinKind::Song;
        QString itemId;
        QString name;
    };
    /// The state that one read of the database gives.
    struct Snapshot {
        QList<OfflinePin> pins;
        QHash<QString, OfflineStore::NeededSong> songs;
    };

    static QString keyOf(PinKind kind, const QString &itemId);
    ItemState containerState(PinKind kind, const QString &itemId) const;
    LibraryService *library() const;

    void bumpRevision();
    void onServerChanged();
    void reloadNow();
    void scheduleReload();
    void applySnapshot(Snapshot snapshot);
    void startPin(const Request &request);
    void onPinFinished(PinKind kind, const QString &itemId, PinError error);
    void onUnpinFinished(PinKind kind, const QString &itemId);
    void onStorageMoveFinished(bool ok, bool cancelled, StorageMoveError error);
    void onRedownloadQueued(int count);
    /// Read the overview and the stop reason again, and send the signals of the values that changed.
    void updateOverview();
    void updateStatus();
    void updateBatch();
    void updateMove(const OfflineStorage::MoveProgress &progress);
    void updateSettings();
    void onTick();
    /// Ask the library service to send libraryChanged, at most once each kLibraryNotifyDelayMs, and only in offline mode.
    void requestLibraryNotify();
    void sendLibraryNotify();

    Session *m_session;
    OfflineManager *m_manager;
    AppSettings *m_settings;
    OfflinePinsModel *m_pinsModel;
    QString m_defaultDirectory;
    OfflineSettings m_shown; ///< The settings that the properties show. They follow the stored settings of the application.
    QStringList m_formats;
    QList<int> m_bitRates;

    int m_revision = 0;
    quint64 m_generation = 0; ///< Changes with each server. The answer of an older read does nothing.

    // The state in memory.
    QList<OfflinePin> m_pins;
    QHash<QString, int> m_pinIndex; ///< Key "<kind>/<itemId>" to the index in m_pins.
    QHash<QString, OfflineStore::NeededSong> m_songs;
    QHash<QString, QString> m_pendingPins; ///< Keys of pins that the user asked for and that the pin list does not hold yet. The value is the name.
    QSet<QString> m_pendingUnpins; ///< Keys of pins that the user removed and that the pin list still holds.
    std::optional<Request> m_request;

    bool m_reloading = false;
    bool m_reloadAgain = false;
    bool m_reloadQueued = false; ///< A read of the pins waits for the event loop.
    QTimer m_reloadTimer;

    // The values of the downloader.
    OfflineDownloader::Overview m_overview;
    bool m_downloading = false;
    bool m_paused = false;
    Problem m_problem = NoProblem;
    QString m_problemText;
    bool m_buttonVisible = false;
    int m_batchDone = 0;
    int m_batchTotal = 0;
    int m_lastPending = 0;
    double m_progress = -1;
    QString m_freeText;
    bool m_revisionDirty = false;
    bool m_progressDirty = false;
    QTimer m_tickTimer;

    // The move of the folder.
    bool m_moving = false;
    double m_moveProgress = 0;
    int m_moveFilesDone = 0;
    int m_moveFilesTotal = 0;

    // The signals of the library service.
    bool m_notifyPending = false;
    QTimer m_notifyTimer;
};
} // namespace Araeplay
