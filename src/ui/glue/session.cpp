// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/session.h"

#include "core/library/artistinitials.h"
#include "core/library/song.h"

#include <KLocalizedString>

#include <QDir>

namespace Araeplay
{
/// The clients and the library objects of one server. They live and end together.
struct Session::Server {
    ServerProfile profile;
    QString password;
    std::unique_ptr<SubsonicClient> subsonic;
    std::unique_ptr<NativeClient> native;
    // The library objects exist after openLibrary().
    std::unique_ptr<LibraryService> library;
    std::unique_ptr<LibrarySync> sync;
    std::unique_ptr<CoverArtCache> coverArt;
    std::unique_ptr<WriteQueue> writes;
};

Session::Session(const QString &dataDirectory, const QString &cacheDirectory, CredentialStore *credentials, QObject *parent)
    : QObject(parent)
    , m_dataDirectory(dataDirectory)
    , m_cacheDirectory(cacheDirectory)
    , m_credentials(credentials)
    , m_transport(&m_manager)
{
    connect(&m_offline, &OfflineMode::wentOnline, this, &Session::serverReachable);
    connect(&m_offline, &OfflineMode::startedOffline, this, &Session::checkCachedLibrary);
    connect(&m_offline, &OfflineMode::goOnlineFailed, this, [this]() {
        setAwaitingServer(false);
    });
}

Session::~Session() = default;

QString Session::serverUrl() const
{
    return m_formProfile.baseUrl.toString();
}

QString Session::serverName() const
{
    return m_formProfile.displayName();
}

bool Session::isSyncing() const
{
    return m_server && m_server->sync && (m_awaitingServer || m_server->sync->isRunning());
}

void Session::setAwaitingServer(bool awaiting)
{
    if (m_awaitingServer != awaiting) {
        m_awaitingServer = awaiting;
        Q_EMIT syncingChanged();
    }
}

LibraryService *Session::library() const
{
    return m_server ? m_server->library.get() : nullptr;
}

WriteQueue *Session::writeQueue() const
{
    return m_server ? m_server->writes.get() : nullptr;
}

CoverArtCache *Session::coverArtCache() const
{
    return m_server ? m_server->coverArt.get() : nullptr;
}

QString Session::profileId() const
{
    return m_server ? m_server->profile.id : QString();
}

SubsonicClient *Session::subsonic() const
{
    return m_server ? m_server->subsonic.get() : nullptr;
}

QString Session::formatDuration(qint64 durationMs)
{
    return Araeplay::formatDuration(durationMs);
}

QString Session::artistInitials(const QString &name)
{
    return Araeplay::artistInitials(name);
}

void Session::setState(State state)
{
    if (m_state != state) {
        m_state = state;
        Q_EMIT stateChanged();
    }
}

void Session::setError(const QString &message)
{
    if (m_errorMessage != message) {
        m_errorMessage = message;
        Q_EMIT errorChanged();
    }
}

void Session::setSyncError(const QString &message, bool needsSignIn)
{
    if (m_syncError != message || m_syncNeedsSignIn != needsSignIn) {
        m_syncError = message;
        m_syncNeedsSignIn = needsSignIn;
        Q_EMIT syncErrorChanged();
    }
}

void Session::setSyncStatus(const QString &status, double progress)
{
    m_syncStatus = status;
    m_syncProgress = progress;
    Q_EMIT syncStatusChanged();
}

QString Session::describe(const ApiError &error) const
{
    switch (error.kind) {
    case ApiError::Kind::Network:
        return i18nc("@info", "Cannot reach the server: %1", error.detail);
    case ApiError::Kind::Certificate:
        return i18nc("@info", "The certificate of the server is not trusted: %1", error.detail);
    case ApiError::Kind::NotTls:
        return i18nc("@info", "The server does not answer with HTTPS. Try http:// instead.");
    case ApiError::Kind::TlsFailed:
        return i18nc("@info", "Secure connection failed: %1", error.detail);
    case ApiError::Kind::NeedsTls:
        return i18nc("@info", "The server may need HTTPS. Try https:// instead.");
    case ApiError::Kind::Auth:
        return i18nc("@info", "The server refused the user name or the password.");
    case ApiError::Kind::Http:
        return i18nc("@info", "The server answered with the error %1.", error.code);
    case ApiError::Kind::Server:
        return i18nc("@info", "The server reported an error: %1", error.detail);
    case ApiError::Kind::Parse:
        return i18nc("@info", "The answer of the server is not valid. Check that the address is the one of a Navidrome server.");
    case ApiError::Kind::Storage:
        return i18nc("@info", "The library cache failed: %1", error.detail);
    case ApiError::Kind::Offline:
        return i18nc("@info", "The application is offline.");
    case ApiError::Kind::None:
        break;
    }
    return {};
}

ServerProfile Session::profileFromForm(const QString &name, const QString &url, const QString &userName)
{
    QString text = url.trimmed();
    // An address without a scheme is a secure address.
    if (!text.isEmpty() && !text.contains(QLatin1String("://"))) {
        text.prepend(QLatin1String("https://"));
    }
    ServerProfile profile;
    profile.baseUrl = QUrl(text);
    profile.userName = userName.trimmed();
    profile.name = name.trimmed();
    return profile;
}

bool Session::isPlainHttp(const QString &url) const
{
    return profileFromForm(QString(), url, QString()).usesPlainHttp();
}

std::unique_ptr<Session::Server> Session::makeServer(const ServerProfile &profile, const QString &password)
{
    auto server = std::make_unique<Server>();
    server->profile = profile;
    server->password = password;
    server->subsonic = std::make_unique<SubsonicClient>(profile, password, &m_transport);
    server->native = std::make_unique<NativeClient>(profile, password, &m_transport);
    return server;
}

void Session::start()
{
    if (!QDir().mkpath(m_dataDirectory) || !m_profiles.open(m_dataDirectory + QLatin1String("/app.sqlite"))) {
        setError(i18nc("@info", "The application database cannot be opened: %1", m_profiles.lastError()));
        return;
    }
    const QList<ServerProfile> profiles = m_profiles.profiles();
    if (profiles.isEmpty()) {
        return;
    }

    // One profile is supported in the interface for now.
    const ServerProfile profile = profiles.first();
    m_formProfile = profile;
    Q_EMIT profileChanged();

    setState(Connecting);
    const int run = ++m_connectRun;
    m_credentials->readPassword(profile.id, this, [this, run, profile](CredentialResult result) {
        if (run != m_connectRun) {
            return;
        }
        if (result.status != CredentialResult::Status::Ok) {
            setState(NoServer);
            setError(result.status == CredentialResult::Status::NotFound
                         ? i18nc("@info", "The password of this server is not saved. Enter it to sign in.")
                         : i18nc("@info", "The saved password cannot be read from the wallet: %1", result.error));
            return;
        }
        openLibrary(makeServer(profile, result.password), false);
    });
}

void Session::connectToServer(const QString &name, const QString &url, const QString &userName, const QString &password)
{
    cancelPlainHttp();
    ServerProfile profile = profileFromForm(name, url, userName);
    m_formProfile = profile;
    Q_EMIT profileChanged();
    setError({});

    if (!profile.isValid()) {
        setError(i18nc("@info", "Enter the address of the server and the user name. The address starts with http:// or https://."));
        return;
    }
    if (password.isEmpty()) {
        setError(i18nc("@info", "Enter the password."));
        return;
    }

    // The same address and user name give the same profile, so the cache and the confirmation stay.
    for (const ServerProfile &known : m_profiles.profiles()) {
        if (known.baseUrl == profile.baseUrl && known.userName == profile.userName) {
            const QString formName = profile.name;
            profile = known;
            profile.name = formName;
        }
    }
    if (profile.needsPlainHttpConfirmation()) {
        m_pendingConnect = PendingConnect{profile, password};
        Q_EMIT plainHttpConfirmationChanged();
        return;
    }
    startConnect(profile, password);
}

void Session::confirmPlainHttp()
{
    if (!m_pendingConnect) {
        return;
    }
    PendingConnect pending = std::move(*m_pendingConnect);
    m_pendingConnect.reset();
    Q_EMIT plainHttpConfirmationChanged();
    pending.profile.confirmPlainHttp();
    startConnect(pending.profile, pending.password);
}

void Session::cancelPlainHttp()
{
    if (m_pendingConnect) {
        m_pendingConnect.reset();
        Q_EMIT plainHttpConfirmationChanged();
    }
}

void Session::startConnect(const ServerProfile &profile, const QString &password)
{
    discardServer();
    setState(Connecting);
    const int run = ++m_connectRun;
    auto server = std::make_shared<std::unique_ptr<Server>>(makeServer(profile, password));
    SubsonicClient *client = (*server)->subsonic.get();
    client->ping(this, [this, run, server, password](ApiResult<ServerInfo> result) mutable {
        if (run != m_connectRun) {
            return;
        }
        if (!result.ok()) {
            setState(NoServer);
            setError(describe(result.error()));
            // The failed client ends after this callback returns.
            QMetaObject::invokeMethod(
                this,
                [server]() {
                    server->reset();
                },
                Qt::QueuedConnection);
            return;
        }
        finishConnect(std::move(*server), password);
    });
}

void Session::finishConnect(std::unique_ptr<Server> server, const QString &password)
{
    ServerProfile profile = server->profile;
    if (!m_profiles.save(profile)) {
        setState(NoServer);
        setError(i18nc("@info", "The server profile cannot be saved: %1", m_profiles.lastError()));
        return;
    }
    server->profile = profile;
    m_formProfile = profile;

    // The wallet may ask the user for a password. The library does not wait for it.
    m_credentials->writePassword(profile.id, password, this, [this](CredentialResult result) {
        if (result.status != CredentialResult::Status::Ok) {
            // The session works without the saved password. The next start asks for it again.
            setError(i18nc("@info", "The password could not be saved in the wallet: %1", result.error));
        }
    });
    openLibrary(std::move(server), true);
}

void Session::openLibrary(std::unique_ptr<Server> server, bool fresh)
{
    const QString profileDirectory = m_dataDirectory + QLatin1Char('/') + server->profile.id;
    if (!QDir().mkpath(profileDirectory)) {
        setState(NoServer);
        setError(i18nc("@info", "The folder %1 cannot be created.", profileDirectory));
        return;
    }

    server->library = std::make_unique<LibraryService>();
    server->sync = std::make_unique<LibrarySync>(server->subsonic.get(), server->native.get(), server->library.get());
    server->coverArt = std::make_unique<CoverArtCache>(server->subsonic.get(),
                                                       &m_transport,
                                                       m_cacheDirectory + QLatin1Char('/') + server->profile.id + QLatin1String("/covers"));

    LibraryService *library = server->library.get();
    server->writes = std::make_unique<WriteQueue>(library, server->subsonic.get(), &m_offline);
    const int run = ++m_connectRun;
    auto holder = std::make_shared<std::unique_ptr<Server>>(std::move(server));
    library->open(profileDirectory + QLatin1String("/library.sqlite"), this, [this, run, holder, fresh](QString error) mutable {
        if (run != m_connectRun) {
            return;
        }
        if (!error.isEmpty()) {
            setState(NoServer);
            setError(i18nc("@info", "The library cache cannot be opened: %1", error));
            return;
        }
        discardServer();
        m_server = std::move(*holder);
        m_formProfile = m_server->profile;
        connectSyncSignals();
        readLastSyncTime();
        m_offline.setClient(m_server->subsonic.get());
        Q_EMIT libraryChanged();
        Q_EMIT profileChanged();
        setState(Ready);
        if (m_offline.isManualOffline() && !fresh) {
            checkCachedLibrary();
        } else {
            // The server answers, and the sync starts (serverReachable()). A connect of the user ends the manual offline mode.
            setAwaitingServer(true);
            if (m_offline.isManualOffline()) {
                m_offline.goOnline();
            } else {
                m_offline.start();
            }
        }
    });
}

void Session::serverReachable()
{
    refresh();
    setAwaitingServer(false);
    if (m_server && m_server->writes) {
        m_server->writes->flush();
    }
}

void Session::checkCachedLibrary()
{
    setAwaitingServer(false);
    LibraryService *service = library();
    if (!service) {
        return;
    }
    service->run<QDateTime>(
        [](LibraryStore &store) {
            return LibrarySync::lastSyncTime(store);
        },
        this,
        [this, service](QDateTime time) {
            // The answer of a server that has gone away does not count. A library that synced once is the cache that the application shows.
            if (service != library() || time.isValid()) {
                return;
            }
            discardServer();
            setState(NoServer);
            setError(i18nc("@info", "The server cannot be reached, and there is no copy of its library on this computer yet. Check the connection and sign in again."));
        });
}

void Session::connectSyncSignals()
{
    LibrarySync *sync = m_server->sync.get();
    connect(sync, &LibrarySync::phaseChanged, this, [this](LibrarySync::Phase phase) {
        Q_EMIT syncingChanged();
        switch (phase) {
        case LibrarySync::Phase::Idle:
            setSyncStatus({}, -1);
            break;
        case LibrarySync::Phase::Checking:
            setSyncStatus(i18nc("@info:status", "Checking for changes…"), -1);
            break;
        case LibrarySync::Phase::Artists:
            setSyncStatus(i18nc("@info:status", "Reading artists…"), -1);
            break;
        case LibrarySync::Phase::Albums:
            setSyncStatus(i18nc("@info:status", "Reading albums…"), -1);
            break;
        case LibrarySync::Phase::Songs:
            setSyncStatus(i18nc("@info:status", "Reading songs…"), -1);
            break;
        case LibrarySync::Phase::Genres:
            setSyncStatus(i18nc("@info:status", "Reading genres…"), -1);
            break;
        case LibrarySync::Phase::Playlists:
            setSyncStatus(i18nc("@info:status", "Reading playlists…"), -1);
            break;
        case LibrarySync::Phase::Starred:
            setSyncStatus(i18nc("@info:status", "Reading favorites…"), -1);
            break;
        }
    });
    connect(sync, &LibrarySync::progress, this, [this](int done, int total) {
        m_syncProgress = total > 0 ? static_cast<double>(done) / total : -1;
        Q_EMIT syncStatusChanged();
    });
    connect(sync, &LibrarySync::finished, this, [this]() {
        readLastSyncTime();
        setSyncError({}, false);
        Q_EMIT syncFinished();
    });
    connect(sync, &LibrarySync::failed, this, [this](const ApiError &error) {
        setSyncError(describe(error), error.kind == ApiError::Kind::Auth);
    });
}

void Session::readLastSyncTime()
{
    LibraryService *service = library();
    service->run<QDateTime>(
        [](LibraryStore &store) {
            return LibrarySync::lastSyncTime(store);
        },
        this,
        [this, service](QDateTime time) {
            // The answer of a server that has gone away does not count.
            if (service == library()) {
                setLastSyncTime(time);
            }
        });
}

void Session::setLastSyncTime(const QDateTime &time)
{
    if (m_lastSyncTime != time) {
        m_lastSyncTime = time;
        Q_EMIT lastSyncTimeChanged();
    }
}

void Session::refresh(bool force)
{
    // Offline mode: the sync needs the server, and it would only fail.
    if (m_server && m_server->sync && !m_offline.isOffline()) {
        setSyncError({}, false);
        m_server->sync->start(force);
    }
}

void Session::discardServer()
{
    if (!m_server) {
        return;
    }
    // Models may still hold the pointer to the library until they have seen the signal.
    m_offline.setClient(nullptr);
    m_awaitingServer = false;
    std::unique_ptr<Server> old = std::move(m_server);
    old->sync->cancel();
    Q_EMIT libraryChanged();
    Q_EMIT syncingChanged();
    setLastSyncTime({});
    setSyncStatus({}, -1);
    setSyncError({}, false);
    // Delete later: the call may come from a callback of this server.
    Server *raw = old.release();
    QMetaObject::invokeMethod(
        this,
        [raw]() {
            delete raw;
        },
        Qt::QueuedConnection);
}

void Session::signInAgain()
{
    discardServer();
    setError({});
    setState(NoServer);
}

void Session::forgetServer()
{
    const QString id = m_formProfile.id;
    discardServer();
    setError({});
    if (!id.isEmpty()) {
        m_profiles.remove(id);
        m_credentials->deletePassword(id, this, [](CredentialResult) {});
        QDir(m_dataDirectory + QLatin1Char('/') + id).removeRecursively();
        QDir(m_cacheDirectory + QLatin1Char('/') + id).removeRecursively();
    }
    m_formProfile = ServerProfile();
    Q_EMIT profileChanged();
    setState(NoServer);
}
} // namespace Araeplay
