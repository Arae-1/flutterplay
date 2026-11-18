// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/apierror.h"
#include "core/api/httptransport.h"
#include "core/api/nativeclient.h"
#include "core/api/serverprofile.h"
#include "core/api/subsonicclient.h"
#include "core/library/coverartcache.h"
#include "core/library/libraryservice.h"
#include "core/library/librarysync.h"
#include "core/library/profilestore.h"
#include "core/offline/offlinemode.h"
#include "core/offline/writequeue.h"
#include "integration/credentialstore.h"

#include <QDateTime>
#include <QNetworkAccessManager>
#include <QObject>

#include <memory>
#include <optional>

namespace Araeplay
{
/// The connection of the application to one Navidrome server.
///
/// The session loads the saved server profile at start, reads its password from the credential store,
/// opens the library cache, and syncs the library in the background. The user interface shows the cache
/// at once and the sync adds the changes. The session also makes a new profile from the setup form.
///
/// All texts that the properties give to the user interface are translated.
class Session : public QObject
{
    Q_OBJECT
    Q_PROPERTY(State state READ state NOTIFY stateChanged)
    /// The server address and the user name of the saved profile, or of the last form input. For the setup form.
    Q_PROPERTY(QString serverUrl READ serverUrl NOTIFY profileChanged)
    /// The name that the user gave to the server. Empty when there is none. For the setup form.
    Q_PROPERTY(QString profileName READ profileName NOTIFY profileChanged)
    /// The name for the title of the sidebar: the name of the user, or the host of the server when there is none.
    Q_PROPERTY(QString serverName READ serverName NOTIFY profileChanged)
    Q_PROPERTY(QString userName READ userName NOTIFY profileChanged)
    Q_PROPERTY(bool usesPlainHttp READ usesPlainHttp NOTIFY profileChanged)
    /// True when a connect attempt waits for the user to confirm a connection without encryption.
    /// Call confirmPlainHttp() or cancelPlainHttp() to go on.
    Q_PROPERTY(bool awaitingPlainHttpConfirmation READ isAwaitingPlainHttpConfirmation NOTIFY plainHttpConfirmationChanged)
    /// The reason that the last connect attempt or the start failed. Empty when there is no error.
    Q_PROPERTY(QString errorMessage READ errorMessage NOTIFY errorChanged)
    Q_PROPERTY(bool syncing READ isSyncing NOTIFY syncingChanged)
    /// A short text for the step of the sync. Empty when no sync runs.
    Q_PROPERTY(QString syncStatus READ syncStatus NOTIFY syncStatusChanged)
    /// Progress of the step from 0 to 1, or -1 when it is not known.
    Q_PROPERTY(double syncProgress READ syncProgress NOTIFY syncStatusChanged)
    /// The reason that the last sync failed. The cache stays usable. Empty when the last sync worked.
    Q_PROPERTY(QString syncError READ syncError NOTIFY syncErrorChanged)
    /// True when the last sync failed because the server refused the user name or the password.
    Q_PROPERTY(bool syncNeedsSignIn READ syncNeedsSignIn NOTIFY syncErrorChanged)
    /// The time at which the last sync ended without an error, as a date. Not valid when the library has no finished sync.
    Q_PROPERTY(QDateTime lastSyncTime READ lastSyncTime NOTIFY lastSyncTimeChanged)
    /// The cache of the library. Null until a server is set up.
    Q_PROPERTY(Araeplay::LibraryService *library READ library NOTIFY libraryChanged)
    /// The offline mode of the application. It decides when the application uses the network.
    Q_PROPERTY(Araeplay::OfflineMode *offlineMode READ offlineMode CONSTANT)
    /// The queue of the writes to the server of the active server. Null when no server is set up.
    Q_PROPERTY(Araeplay::WriteQueue *writeQueue READ writeQueue NOTIFY libraryChanged)

public:
    enum State {
        NoServer, ///< The setup form is needed.
        Connecting, ///< A connect attempt runs.
        Ready, ///< A server is set up. The library is available.
    };
    Q_ENUM(State)

    /// "dataDirectory" holds app.sqlite and the library cache of each profile. "cacheDirectory" holds the cover art.
    /// The credential store must outlive the session.
    Session(const QString &dataDirectory, const QString &cacheDirectory, CredentialStore *credentials, QObject *parent = nullptr);
    ~Session() override;

    State state() const
    {
        return m_state;
    }
    QString serverUrl() const;
    QString profileName() const
    {
        return m_formProfile.name;
    }
    QString serverName() const;
    QString userName() const
    {
        return m_formProfile.userName;
    }
    bool usesPlainHttp() const
    {
        return m_formProfile.usesPlainHttp();
    }
    bool isAwaitingPlainHttpConfirmation() const
    {
        return m_pendingConnect.has_value();
    }
    QString errorMessage() const
    {
        return m_errorMessage;
    }
    bool isSyncing() const;
    QString syncStatus() const
    {
        return m_syncStatus;
    }
    double syncProgress() const
    {
        return m_syncProgress;
    }
    QString syncError() const
    {
        return m_syncError;
    }
    bool syncNeedsSignIn() const
    {
        return m_syncNeedsSignIn;
    }
    QDateTime lastSyncTime() const
    {
        return m_lastSyncTime;
    }
    LibraryService *library() const;

    OfflineMode *offlineMode()
    {
        return &m_offline;
    }
    /// The writes of the user to the server (scrobbles, stars, ratings, the saved play queue) go through this queue. See WriteQueue.
    WriteQueue *writeQueue() const;

    /// The cover art cache of the active server. Null when no server is set up.
    CoverArtCache *coverArtCache() const;

    /// The folder with app.sqlite. The application database holds the profiles and the plays that wait for the server.
    QString dataDirectory() const
    {
        return m_dataDirectory;
    }
    /// The id of the profile of the active server. Empty when no server is set up.
    QString profileId() const;

    /// The client of the active server. Null when no server is set up. The pointer is valid until the next
    /// libraryChanged() signal.
    SubsonicClient *subsonic() const;

    /// The transport of the network requests, for the objects that make their own requests (the offline cache).
    HttpTransport *transport()
    {
        return &m_transport;
    }

    /// Load the saved profile. Call this once after the construction.
    Q_INVOKABLE void start();

    /// Test the login and save the profile and the password. The name may be empty. The address may omit the scheme.
    /// Then "https" is used.
    /// An http address that the user has not confirmed before does not connect at once. The session waits for
    /// confirmPlainHttp() or cancelPlainHttp().
    Q_INVOKABLE void connectToServer(const QString &name, const QString &url, const QString &userName, const QString &password);

    /// Connect with the waiting attempt and save the confirmation with the profile.
    Q_INVOKABLE void confirmPlainHttp();

    /// Drop the waiting attempt.
    Q_INVOKABLE void cancelPlainHttp();

    /// True when the address (as typed) leads to a connection without TLS.
    Q_INVOKABLE bool isPlainHttp(const QString &url) const;

    /// Read the library from the server again. Nothing happens in offline mode. With "force" the sync also reads the albums and songs
    /// when the server reports no change.
    Q_INVOKABLE void refresh(bool force = false);

    /// Go back to the setup form with the address and user name of the saved profile. The profile and the cache stay.
    Q_INVOKABLE void signInAgain();

    /// Delete the profile, the saved password, and the cache.
    Q_INVOKABLE void forgetServer();

    /// A translated text for an error of an API call.
    QString describe(const ApiError &error) const;

    /// Format a duration as "m:ss" or "h:mm:ss".
    Q_INVOKABLE static QString formatDuration(qint64 durationMs);

    /// The initials of an artist name for the placeholder of an artist image (see artistInitials()).
    Q_INVOKABLE static QString artistInitials(const QString &name);

Q_SIGNALS:
    void stateChanged();
    void profileChanged();
    void errorChanged();
    void plainHttpConfirmationChanged();
    void syncingChanged();
    void syncStatusChanged();
    void syncErrorChanged();
    void libraryChanged();
    /// A sync of the library ended without an error. The rows of the library cache are current.
    void syncFinished();
    void lastSyncTimeChanged();

private:
    /// The objects of one set-up server.
    struct Server;

    /// A connect attempt that waits for the confirmation of the user.
    struct PendingConnect {
        ServerProfile profile;
        QString password;
    };

    static ServerProfile profileFromForm(const QString &name, const QString &url, const QString &userName);

    void setState(State state);
    void setError(const QString &message);
    void setSyncError(const QString &message, bool needsSignIn);
    void setSyncStatus(const QString &status, double progress);

    /// Create the clients for a profile and password.
    std::unique_ptr<Server> makeServer(const ServerProfile &profile, const QString &password);
    /// Open the library cache of the server and show it. The offline mode then checks the server (see OfflineMode::start()), and the sync
    /// starts when the server answers. "fresh" is true after a connect of the user: that leaves a manual offline mode.
    void openLibrary(std::unique_ptr<Server> server, bool fresh);
    /// The server cannot be reached, or the user chose offline mode. The application shows the library cache. A profile that never
    /// synced has no cache: then the setup form shows the reason.
    void checkCachedLibrary();
    /// The server answered after the state was offline, or at the start: sync the library and send the writes that wait.
    void serverReachable();
    /// The time between the open library and the first answer of the server counts as a sync that runs: the sync starts when the server answers.
    void setAwaitingServer(bool awaiting);
    void discardServer();
    void connectSyncSignals();
    /// Read the time of the last sync from the library cache.
    void readLastSyncTime();
    void setLastSyncTime(const QDateTime &time);

    void startConnect(const ServerProfile &profile, const QString &password);
    void finishConnect(std::unique_ptr<Server> server, const QString &password);

    QString m_dataDirectory;
    QString m_cacheDirectory;
    CredentialStore *m_credentials;
    QNetworkAccessManager m_manager;
    HttpTransport m_transport;
    OfflineMode m_offline{&m_transport};
    ProfileStore m_profiles;

    State m_state = NoServer;
    ServerProfile m_formProfile; ///< The profile for the setup form.
    QString m_errorMessage;
    QString m_syncStatus;
    double m_syncProgress = -1;
    QString m_syncError;
    bool m_syncNeedsSignIn = false;
    QDateTime m_lastSyncTime;
    std::optional<PendingConnect> m_pendingConnect;
    std::unique_ptr<Server> m_server;
    bool m_awaitingServer = false;
    int m_connectRun = 0; ///< Changes when a connect attempt starts or ends. Callbacks of an old attempt do nothing.
};
} // namespace Araeplay
