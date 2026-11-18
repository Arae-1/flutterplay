// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/discord/discordclient.h"

#include <QCoreApplication>
#include <QDir>
#include <QFileInfo>
#include <QUuid>

#include <algorithm>

Q_LOGGING_CATEGORY(discordLog, "araeplay.discord", QtWarningMsg)

namespace Araeplay
{
namespace
{
/// Discord numbers its sockets from 0. A second client (for example a test version) takes the next number.
constexpr int kSocketCount = 10;
} // namespace

DiscordClient::DiscordClient(QObject *parent)
    : QObject(parent)
    , m_directories(defaultSocketDirectories())
{
    m_clock.start();
    for (QTimer *timer : {&m_retryTimer, &m_handshakeTimer, &m_sendTimer}) {
        timer->setSingleShot(true);
    }
    connect(&m_retryTimer, &QTimer::timeout, this, &DiscordClient::startAttempt);
    connect(&m_handshakeTimer, &QTimer::timeout, this, [this]() {
        qCDebug(discordLog) << "Discord did not answer the handshake";
        fail(State::NotFound);
    });
    connect(&m_sendTimer, &QTimer::timeout, this, &DiscordClient::flush);
    connect(&m_socket, &QLocalSocket::connected, this, &DiscordClient::onConnected);
    connect(&m_socket, &QLocalSocket::readyRead, this, &DiscordClient::onReadyRead);
    connect(&m_socket, &QLocalSocket::errorOccurred, this, &DiscordClient::onSocketError);
    connect(&m_socket, &QLocalSocket::disconnected, this, &DiscordClient::onDisconnected);
}

DiscordClient::~DiscordClient()
{
    stop();
}

QStringList DiscordClient::defaultSocketDirectories()
{
    QStringList directories;
    const auto add = [&directories](const QString &directory) {
        if (!directory.isEmpty() && !directories.contains(directory)) {
            directories.append(directory);
        }
    };
    const QString runtime = qEnvironmentVariable("XDG_RUNTIME_DIR");
    add(runtime);
    if (!runtime.isEmpty()) {
        // The sandboxes of Discord keep the socket in their own folder of the runtime directory.
        add(QDir(runtime).filePath(QStringLiteral("app/com.discordapp.Discord")));
        add(QDir(runtime).filePath(QStringLiteral("snap.discord")));
    }
    for (const char *name : {"TMPDIR", "TMP", "TEMP"}) {
        add(qEnvironmentVariable(name));
    }
    add(QStringLiteral("/tmp"));
    return directories;
}

void DiscordClient::setSocketDirectories(const QStringList &directories)
{
    m_directories = directories;
}

void DiscordClient::setRetryDelaysMs(const QList<int> &delays)
{
    m_retryDelaysMs = delays.isEmpty() ? QList<int>{15'000} : delays;
}

void DiscordClient::setRateLimit(int count, int windowMs)
{
    m_limiter = RateLimiter(count, windowMs);
}

void DiscordClient::setHandshakeTimeoutMs(int ms)
{
    m_handshakeTimeoutMs = ms;
}

qint64 DiscordClient::nowMs() const
{
    return m_clock.elapsed();
}

void DiscordClient::setState(State state)
{
    if (m_state != state) {
        m_state = state;
        Q_EMIT stateChanged();
    }
}

void DiscordClient::start(const QString &applicationId)
{
    if (m_state != State::Stopped) {
        if (applicationId == m_applicationId) {
            return;
        }
        stop();
    }
    m_applicationId = applicationId;
    m_retryIndex = 0;
    startAttempt();
}

void DiscordClient::stop()
{
    if (m_state == State::Stopped) {
        return;
    }
    // Discord removes the activity when the connection closes. The explicit removal makes it sure, and it comes before the close.
    if (m_state == State::Connected && m_sent && m_socket.state() == QLocalSocket::ConnectedState) {
        send(std::nullopt);
        m_socket.flush();
        m_socket.waitForBytesWritten(200);
    }
    for (QTimer *timer : {&m_retryTimer, &m_handshakeTimer, &m_sendTimer}) {
        timer->stop();
    }
    closeSocket();
    m_applicationId.clear();
    m_wanted.reset();
    m_hasWanted = false;
    m_sent.reset();
    setState(State::Stopped);
}

void DiscordClient::startAttempt()
{
    m_candidates.clear();
    for (int number = 0; number < kSocketCount; ++number) {
        for (const QString &directory : std::as_const(m_directories)) {
            m_candidates.append(QDir(directory).filePath(QStringLiteral("discord-ipc-%1").arg(number)));
        }
    }
    m_candidateIndex = 0;
    connectNext();
}

void DiscordClient::connectNext()
{
    while (m_candidateIndex < m_candidates.size()) {
        const QString path = m_candidates.at(m_candidateIndex++);
        if (!QFileInfo::exists(path)) {
            continue;
        }
        qCDebug(discordLog) << "Try the socket" << path;
        m_handshakeSent = false;
        setState(State::Connecting);
        m_socket.connectToServer(path);
        return;
    }
    fail(State::NotFound);
}

void DiscordClient::onConnected()
{
    m_decoder = DiscordIpc::FrameDecoder();
    m_socket.write(DiscordIpc::encodeFrame(DiscordIpc::Op::Handshake, DiscordIpc::handshakePayload(m_applicationId)));
    m_handshakeSent = true;
    m_handshakeTimer.start(m_handshakeTimeoutMs);
}

void DiscordClient::onSocketError()
{
    // A socket file that nobody listens at, or that we may not use: try the next one. After the handshake, onDisconnected() does the work.
    // The socket sends the error from inside connectToServer(), so the next try waits for the event loop.
    if (!m_closing && m_state == State::Connecting && !m_handshakeSent) {
        QMetaObject::invokeMethod(this, &DiscordClient::tryNextCandidate, Qt::QueuedConnection);
    }
}

void DiscordClient::tryNextCandidate()
{
    if (m_state == State::Connecting && !m_handshakeSent && m_socket.state() == QLocalSocket::UnconnectedState) {
        connectNext();
    }
}

void DiscordClient::onDisconnected()
{
    if (m_closing || m_state == State::Stopped) {
        return;
    }
    qCDebug(discordLog) << "The connection to Discord is closed";
    fail(m_state == State::Rejected ? State::Rejected : State::NotFound);
}

void DiscordClient::onReadyRead()
{
    m_decoder.feed(m_socket.readAll());
    while (const std::optional<DiscordIpc::Frame> frame = m_decoder.next()) {
        handleFrame(*frame);
        if (m_state == State::Stopped || m_state == State::NotFound || m_state == State::Rejected) {
            return; // handleFrame() closed the connection.
        }
    }
    if (m_decoder.failed()) {
        qCDebug(discordLog) << "Discord sent a bad frame";
        fail(State::NotFound);
    }
}

void DiscordClient::handleFrame(const DiscordIpc::Frame &frame)
{
    using DiscordIpc::Op;
    switch (frame.op) {
    case Op::Ping:
        m_socket.write(DiscordIpc::encodeFrame(Op::Pong, frame.payload));
        break;
    case Op::Close: {
        const std::optional<DiscordIpc::Message> message = DiscordIpc::parseMessage(frame.payload);
        const int code = message ? message->errorCode : 0;
        qCDebug(discordLog) << "Discord closed the connection with the code" << code;
        fail(code == DiscordIpc::kInvalidClientId ? State::Rejected : State::NotFound);
        break;
    }
    case Op::Frame: {
        const std::optional<DiscordIpc::Message> message = DiscordIpc::parseMessage(frame.payload);
        if (!message) {
            break;
        }
        if (message->isReady() && m_state == State::Connecting) {
            m_handshakeTimer.stop();
            m_retryIndex = 0;
            m_sent.reset(); // A new connection starts with no activity.
            setState(State::Connected);
            flush();
        } else if (message->isError()) {
            // The answer to a command that failed. The message holds no data of the user. The next update tries again.
            qCDebug(discordLog) << "Discord answered with the error" << message->errorCode << message->errorMessage;
        }
        break;
    }
    case Op::Handshake:
    case Op::Pong:
        break;
    }
}

void DiscordClient::fail(State result)
{
    m_handshakeTimer.stop();
    m_sendTimer.stop();
    closeSocket();
    m_sent.reset();
    setState(result);
    const int index = std::min(m_retryIndex, static_cast<int>(m_retryDelaysMs.size()) - 1);
    // After "Invalid Client ID" the next attempt waits the longest time, because Discord limits the connections of one client.
    m_retryTimer.start(result == State::Rejected ? m_retryDelaysMs.last() : m_retryDelaysMs.at(index));
    ++m_retryIndex;
}

void DiscordClient::closeSocket()
{
    m_closing = true;
    m_socket.abort();
    m_closing = false;
    m_handshakeSent = false;
}

void DiscordClient::setActivity(const std::optional<Activity> &activity)
{
    if (m_state == State::Stopped) {
        return;
    }
    m_wanted = activity;
    m_hasWanted = true;
    flush();
}

void DiscordClient::flush()
{
    if (m_state != State::Connected || !m_hasWanted || m_wanted == m_sent || m_sendTimer.isActive()) {
        return;
    }
    const qint64 wait = m_limiter.waitMs(nowMs());
    if (wait > 0) {
        m_sendTimer.start(static_cast<int>(wait));
        return;
    }
    send(m_wanted);
}

void DiscordClient::send(const std::optional<Activity> &activity)
{
    std::optional<QJsonObject> json;
    if (activity) {
        json = activity->toJson();
    }
    const QString nonce = QUuid::createUuid().toString(QUuid::WithoutBraces);
    m_socket.write(
        DiscordIpc::encodeFrame(DiscordIpc::Op::Frame, DiscordIpc::setActivityPayload(QCoreApplication::applicationPid(), json, nonce)));
    m_limiter.record(nowMs());
    m_sent = activity;
}
} // namespace Araeplay
