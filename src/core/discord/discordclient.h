// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/discord/discordprotocol.h"
#include "core/discord/presenceactivity.h"
#include "core/discord/ratelimiter.h"

#include <QElapsedTimer>
#include <QList>
#include <QLocalSocket>
#include <QLoggingCategory>
#include <QObject>
#include <QStringList>
#include <QTimer>

#include <optional>

/// The messages of the connection to Discord. The category is on warning level by default. A debug line holds no application ID and no song data.
Q_DECLARE_LOGGING_CATEGORY(discordLog)

namespace Araeplay
{
/// The connection to the local Discord client: the Unix socket "discord-ipc-N" (see DiscordIpc).
///
/// While the client is started, it looks for the socket, makes the handshake, and keeps the connection. When Discord is not there, or the connection
/// breaks, it tries again after a growing delay. All this is quiet: the only result is state(). A stopped client makes no connection at all.
///
/// The client holds one wanted activity (setActivity()), always the newest. It sends the activity when the connection is ready and the rate
/// limit of Discord allows it, and it sends nothing when Discord already shows the same activity. Many calls in a short time give one message.
/// A new connection starts with no activity, because Discord removes the activity of a connection that closes.
class DiscordClient : public QObject
{
    Q_OBJECT

public:
    enum class State {
        Stopped, ///< No connection and no search. The client is off.
        NotFound, ///< No socket, or no answer. The client waits and tries again.
        Connecting, ///< A socket is open and the handshake is not finished.
        Connected, ///< Discord sent READY.
        Rejected, ///< Discord closed the connection with "Invalid Client ID". The client tries again after the longest delay.
    };
    Q_ENUM(State)

    explicit DiscordClient(QObject *parent = nullptr);
    ~DiscordClient() override;

    /// The folders in which Discord can put its socket, in the order of Discord: XDG_RUNTIME_DIR, the folders of its Flatpak and Snap, then
    /// TMPDIR, TMP, TEMP, and /tmp.
    static QStringList defaultSocketDirectories();

    /// The settings below are for tests. They apply from the next attempt.
    void setSocketDirectories(const QStringList &directories);
    /// The delays between two attempts, in milliseconds. The last value repeats. The default is 15 s, 30 s, 60 s.
    void setRetryDelaysMs(const QList<int> &delays);
    void setRateLimit(int count, int windowMs);
    /// The time that Discord has to answer the handshake. The default is 5 s.
    void setHandshakeTimeoutMs(int ms);

    State state() const
    {
        return m_state;
    }

    /// Start the search and the connection with this application ID. The call does nothing when the client runs with the same ID.
    /// With another ID, the client stops first and then starts again.
    void start(const QString &applicationId);
    /// Remove the activity, close the connection, and stop all attempts. The removal goes out at once, with no regard for the rate limit.
    void stop();

    /// Set the activity that Discord shall show. No activity removes it. The call has no effect while the client is stopped.
    void setActivity(const std::optional<Activity> &activity);

Q_SIGNALS:
    void stateChanged();

private:
    void setState(State state);
    void startAttempt();
    void connectNext();
    void onConnected();
    void onReadyRead();
    void onSocketError();
    void tryNextCandidate();
    void onDisconnected();
    void handleFrame(const DiscordIpc::Frame &frame);
    /// Close the socket and wait for the next attempt. The state is the result of this attempt.
    void fail(State result);
    void closeSocket();
    void flush();
    void send(const std::optional<Activity> &activity);
    qint64 nowMs() const;

    QLocalSocket m_socket;
    DiscordIpc::FrameDecoder m_decoder;
    State m_state = State::Stopped;
    QString m_applicationId;
    QStringList m_directories;
    QStringList m_candidates;
    int m_candidateIndex = 0;
    bool m_handshakeSent = false;
    bool m_closing = false;
    QList<int> m_retryDelaysMs{15'000, 30'000, 60'000};
    int m_retryIndex = 0;
    int m_handshakeTimeoutMs = 5000;
    QTimer m_retryTimer;
    QTimer m_handshakeTimer;
    QTimer m_sendTimer;
    RateLimiter m_limiter{5, 20'000};
    QElapsedTimer m_clock;
    /// The activity that the user of the class wants. "m_hasWanted" is false until the first call of setActivity().
    std::optional<Activity> m_wanted;
    bool m_hasWanted = false;
    /// The activity that Discord shows now, as far as the client knows.
    std::optional<Activity> m_sent;
};
} // namespace Araeplay
