// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/apierror.h"
#include "core/api/httptransport.h"
#include "core/api/records.h"
#include "core/api/subsonicclient.h"
#include "core/library/libraryservice.h"
#include "core/lyrics/lyricsservice.h"
#include "core/offline/offlinedownloader.h"
#include "core/offline/offlineerror.h"
#include "core/offline/offlinelocalfiles.h"
#include "core/offline/offlinesettings.h"
#include "core/offline/offlinestorage.h"
#include "core/offline/offlinestore.h"

#include <QObject>
#include <QPointer>
#include <QSet>
#include <QThread>

#include <atomic>
#include <functional>
#include <memory>
#include <optional>

namespace Araeplay
{
/// What a sync of the pins did.
struct OfflineSyncReport {
    enum class Outcome {
        Done, ///< All pins were looked at. A pin can have failed (see "pinsFailed").
        Unreachable, ///< The server could not be reached, or refused the login. The sync stopped. Nothing is deleted.
        NotAllowed, ///< The offline mode is on.
        NoServer,
    };
    Outcome outcome = Outcome::Done;
    QString error; ///< English text of the error that stopped the sync, or of the last failed pin.
    int pinsChecked = 0;
    int pinsFailed = 0; ///< Pins that the server answered with an error that is not a lost connection.
    int songsAdded = 0; ///< New members of albums and playlists.
    int songsRemoved = 0; ///< Songs that are not members of a container any more. A song that no pin needs is deleted.
    int songsChanged = 0; ///< Songs that the server changed. They are downloaded again.
    int songsMissing = 0; ///< Songs that the server has not any more. They stay.
};

/// The offline cache: the pins, the sync with the server, the folder, and the downloader.
///
/// The manager owns an OfflineDownloader. It does not store its settings: the application settings do. The user interface gives the
/// settings with setSettings() and listens to settingsChanged() for the change of the folder.
///
/// Thread: the object and its network calls live in the main thread. The database work runs on the thread of the LibraryService.
/// The copy of the files to a new folder runs on its own thread with a low priority.
///
/// The lyrics service of the application asks the manager first (LyricsService::setLocalSource): a song that has a record in the
/// offline cache gets its lyrics, or "none", from the cache and causes no lookup on a server.
///
/// The rows of the library cache that a pin needs (see DESIGN.md): the songs of the pin, the album and the artist of an album pin,
/// the playlist and its entries of a playlist pin. They stay in the cache when a sync of the library does not list them any more.
///
/// How the sync decides, for each pin, one after the other (the server is asked about one container at a time):
///  - The members of an album or playlist are the songs that the server lists now. A new song is a new member and is downloaded.
///  - A song that the container lost: when the server still has the song (getSong), it leaves the pin. When no pin needs it
///    any more, its file is deleted. When the server has no more the song (error 70), it stays a member and is marked "missing".
///  - A song that the server changed is marked "changed": size, suffix, or update time differ from the values that the file had.
///    The update time is the one of the library cache, which the native API of the library sync fills. So a change of the
///    update time alone shows after the next sync of the library. The old file stays playable until the new file is final.
///  - A missing song that is back becomes current.
///  - An album that the server deleted: its songs are marked "missing". A playlist that the server deleted: nothing changes.
///  - A song that the user pinned alone is never deleted by the change of a container.
///  - A lost connection (network, TLS, login, or an HTTP error) stops the sync at once and changes nothing more.
///    Another error of one pin only marks that pin as failed.
class OfflineManager : public QObject
{
    Q_OBJECT

public:
    explicit OfflineManager(HttpTransport *transport, QObject *parent = nullptr);
    ~OfflineManager() override;

    // Environment.
    /// The active server: the library cache, the client, and the lyrics source. A null client or a null library stops everything that
    /// needs the server. "lyrics" may be null. A new library ends a sync and the pins that run, and the old library shall stay valid
    /// until this call returns. Call it again when the server of the application changes.
    void setServer(LibraryService *library, SubsonicClient *client, LyricsService *lyrics, const QString &profileId);
    /// The settings of the application. Call it at the start and when the user changes the quality. The folder is changed by
    /// changeStorageDirectory(): a call of setSettings() during a move does nothing.
    void setSettings(const OfflineSettings &settings, const QString &dataDirectory);
    const OfflineSettings &settings() const
    {
        return m_settings;
    }
    /// The folder that the files use now.
    QString storageRoot() const;
    /// False until the user has chosen a folder on the first run. Nothing is downloaded then.
    bool storageChosen() const
    {
        return m_settings.storageChosen;
    }
    OfflineDownloader *downloader()
    {
        return &m_downloader;
    }
    /// The playable files in memory. The player and the cover provider use it. See OfflineLocalFiles.
    OfflineLocalFiles *localFiles()
    {
        return &m_files;
    }
    /// A caller found that the file of a song is not on the disk or cannot be read. The song leaves the index at once, and its record
    /// loses the file and is queued, so the downloader makes the file again.
    void reportLostFile(const QString &songId);
    /// Start the downloader. Call it once, after setServer() and setSettings().
    void start();
    /// The offline mode of the application sets this to false. Then nothing uses the network: no download and no sync.
    void setAllowed(bool allowed);
    bool isAllowed() const
    {
        return m_allowed;
    }

    // Pins. The results come by signals.
    /// Pin an album, a playlist, or a song: read it from the server, store the rows, and queue the downloads.
    /// A pin that exists is read again.
    void pin(PinKind kind, const QString &itemId);
    /// Remove a pin. The files that no other pin needs are deleted.
    void unpin(PinKind kind, const QString &itemId);
    /// The pins with the sums of their songs, sorted by name.
    void pins(QObject *context, std::function<void(QList<OfflinePin>)> done);
    void pinById(PinKind kind, const QString &itemId, QObject *context, std::function<void(std::optional<OfflinePin>)> done);

    // Sync.
    /// Read the pinned containers from the server and apply the changes (see the class text). Call it at the start, after a refresh,
    /// and after a reconnect, and best after the sync of the library. Nothing happens while a sync runs.
    void sync();
    bool isSyncing() const
    {
        return m_syncing;
    }

    // Folder and quality.
    /// Move all files to another folder. The old folder stays in use until the copy is complete and checked. A failure or a cancel
    /// leaves the old folder in use. Part files of downloads that run are not moved: the downloads start again in the new folder.
    /// The result comes by storageMoveFinished(). A call during a move does nothing.
    void changeStorageDirectory(const QString &newDirectory);
    void cancelStorageMove();
    bool isMovingStorage() const
    {
        return m_moving;
    }
    /// Queue all files again that have another quality than the setting. The old files stay playable until the new files are final.
    void redownloadAll();

Q_SIGNALS:
    /// A pin and its rows are stored (error is None), or the pin failed.
    void pinFinished(Araeplay::PinKind kind, const QString &itemId, Araeplay::PinError error);
    void unpinFinished(Araeplay::PinKind kind, const QString &itemId);
    /// The user pinned something and has not chosen a folder. The pin is stored. The downloads wait for the folder.
    void storageNotChosen();
    /// The pins, or the state of their songs, changed. The lists of pins read again.
    void pinsChanged();
    void syncStarted();
    void syncFinished(const Araeplay::OfflineSyncReport &report);
    /// The manager changed the folder. The receiver shall store the settings at once, in this call.
    void settingsChanged(const Araeplay::OfflineSettings &settings);
    void storageMoveProgress(const Araeplay::OfflineStorage::MoveProgress &progress);
    /// The move ended. With "ok" the folder is the new one, and "error" is OldNotRemoved when the files of the old folder could not all be
    /// removed. A move that the user cancelled has "cancelled" and the error None.
    void storageMoveFinished(bool ok, bool cancelled, Araeplay::StorageMoveError error);
    /// The number of files that wait for a new download after redownloadAll(). -1 when the database failed.
    void redownloadQueued(int count);

private:
    /// A container as the server lists it now.
    struct Container {
        PinKind kind = PinKind::Song;
        QString id;
        QString name;
        QString coverArtId;
        QList<Song> songs;
        std::optional<Album> album;
        std::optional<Playlist> playlist;
    };
    struct ApplyResult {
        bool ok = false;
        QString error;
        int added = 0;
        int removed = 0;
        int changed = 0;
        int missing = 0;
    };
    struct SyncRun;

    void fetchContainer(PinKind kind, const QString &itemId, std::function<void(ApiResult<Container>)> done);
    void applyContainer(const Container &container, bool create, const QStringList &keepMissing, std::function<void(ApplyResult)> done);
    void markAllMissing(PinKind kind, const QString &itemId, std::function<void(ApplyResult)> done);
    /// Read the paths of the playable files and the songs that have lyrics from the database into memory. Calls that come during
    /// a read give one more read.
    void reloadLocalState();
    /// The local source of the lyrics service: the lyrics that the offline cache stores for a song.
    void lookUpLyrics(const QString &songId, QObject *context, std::function<void(std::optional<LyricsResult>)> answer);
    /// Set the folder of the downloader and of the index.
    void applyStorage();
    /// Store the album rows (and their artist rows) of the songs that the library cache has not. The pin of a playlist or of a song needs
    /// them for the display of its songs. The rows come after the pin is stored.
    void requestAlbumRows(const QList<Song> &songs);
    void pumpAlbumRows();
    void fetchAlbumRows(QStringList missing, QList<Album> found);
    void syncNext();
    void syncPin(const OfflinePin &pin);
    void checkRemoved(const Container &container, const QStringList &removed, int index, QStringList keep, QStringList missing);
    void finishSync(OfflineSyncReport::Outcome outcome, const QString &error);
    void finishMove(bool ok, bool cancelled, StorageMoveError error);
    static bool isLostConnection(const ApiError &error);
    static PinError pinErrorOf(const ApiError &error);
    static QString describe(const ApiError &error);

    LibraryService *m_library = nullptr;
    HttpTransport *m_transport;
    quint64 m_serverGeneration = 0; ///< Changes with each call of setServer(). The answers of an older server do nothing.
    SubsonicClient *m_client = nullptr;
    QString m_profileId;
    OfflineDownloader m_downloader;
    OfflineLocalFiles m_files;
    QSet<QString> m_songsWithLyrics; ///< The needed songs that have a lyrics record. The service asks the database for these only.
    QPointer<LyricsService> m_lyricsService;
    bool m_reloadingFiles = false;
    bool m_reloadFilesAgain = false;
    QSet<QString> m_albumRowIds; ///< The albums that wait for their rows.
    bool m_albumRowsBusy = false;
    OfflineSettings m_settings;
    QString m_dataDirectory;
    bool m_allowed = true;
    QSet<QString> m_pinning; ///< The pins that are read from the server now.

    bool m_syncing = false;
    std::unique_ptr<SyncRun> m_run;

    bool m_moving = false;
    std::shared_ptr<std::atomic<bool>> m_moveCancelled;
    QPointer<QThread> m_moveThread; ///< The thread of the copy, and then the thread that removes the old files.
};
} // namespace Araeplay

Q_DECLARE_METATYPE(Araeplay::OfflineSyncReport)
Q_DECLARE_METATYPE(Araeplay::OfflineSettings)
Q_DECLARE_METATYPE(Araeplay::PinKind)
Q_DECLARE_METATYPE(Araeplay::OfflineStorage::MoveProgress)
