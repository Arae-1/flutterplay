// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QByteArray>
#include <QDir>
#include <QJsonDocument>
#include <QJsonObject>
#include <QList>
#include <QLocalServer>
#include <QLocalSocket>
#include <QObject>
#include <QtEndian>

#include <optional>

namespace Flutterplay::Testing
{
namespace DiscordIpc
{
enum class Op : quint32 {
    Handshake = 0,
    Frame = 1,
    Close = 2,
    Ping = 3,
    Pong = 4,
};

inline constexpr int kHeaderSize = 8;
inline constexpr quint32 kMaxPayloadSize = 64 * 1024;

struct Frame {
    Op op = Op::Frame;
    QByteArray payload;
};

inline QByteArray encodeFrame(Op op, const QByteArray &payload)
{
    QByteArray bytes(kHeaderSize, Qt::Uninitialized);
    qToLittleEndian<quint32>(static_cast<quint32>(op), bytes.data());
    qToLittleEndian<quint32>(static_cast<quint32>(payload.size()), bytes.data() + 4);
    bytes.append(payload);
    return bytes;
}

class FrameDecoder
{
public:
    void feed(const QByteArray &bytes)
    {
        if (!m_failed) {
            m_buffer.append(bytes);
        }
    }

    std::optional<Frame> next()
    {
        if (m_failed || m_buffer.size() < kHeaderSize) {
            return std::nullopt;
        }
        const quint32 op = qFromLittleEndian<quint32>(m_buffer.constData());
        const quint32 length = qFromLittleEndian<quint32>(m_buffer.constData() + 4);
        if (op > static_cast<quint32>(Op::Pong) || length > kMaxPayloadSize) {
            m_failed = true;
            m_buffer.clear();
            return std::nullopt;
        }
        if (m_buffer.size() < kHeaderSize + static_cast<qsizetype>(length)) {
            return std::nullopt;
        }
        Frame frame;
        frame.op = static_cast<Op>(op);
        frame.payload = m_buffer.mid(kHeaderSize, length);
        m_buffer.remove(0, kHeaderSize + length);
        return frame;
    }

    bool failed() const
    {
        return m_failed;
    }

private:
    QByteArray m_buffer;
    bool m_failed = false;
};
} // namespace DiscordIpc

/// A stand-in for the Discord client: a server on a local socket "discord-ipc-N" in a folder of the test.
/// It records the frames that it gets, and it answers the handshake as the mode says.
class FakeDiscord : public QObject
{
public:
    enum class Mode {
        Ready, ///< Answer the handshake with READY.
        Reject, ///< Answer the handshake with a Close frame, code 4000.
        Silent, ///< Do not answer.
    };

    explicit FakeDiscord(const QString &directory, int number = 0, QObject *parent = nullptr)
        : QObject(parent)
        , m_path(QDir(directory).filePath(QStringLiteral("discord-ipc-%1").arg(number)))
    {
        connect(&m_server, &QLocalServer::newConnection, this, &FakeDiscord::accept);
    }

    ~FakeDiscord() override
    {
        m_server.close();
        // The sockets are children of the server. Their signals shall not reach this object while it is destroyed.
        const auto clients = m_clients;
        m_clients.clear();
        for (Client *client : clients) {
            client->socket->disconnect(this);
            delete client->socket;
            delete client;
        }
    }

    bool listen()
    {
        QLocalServer::removeServer(m_path);
        return m_server.listen(m_path);
    }

    /// Stop listening and drop the connections. The socket file goes away.
    void shutDown()
    {
        m_server.close();
        dropClients();
    }

    void dropClients()
    {
        const auto clients = m_clients;
        for (Client *client : clients) {
            client->socket->disconnectFromServer();
        }
    }

    void sendToClients(DiscordIpc::Op op, const QByteArray &payload)
    {
        sendRaw(DiscordIpc::encodeFrame(op, payload));
    }

    void sendRaw(const QByteArray &bytes)
    {
        for (Client *client : std::as_const(m_clients)) {
            client->socket->write(bytes);
        }
    }

    Mode mode = Mode::Ready;
    /// When true, the server answers each SET_ACTIVITY with an error event.
    bool answerCommandsWithError = false;

    int connectionCount() const
    {
        return m_connections;
    }
    /// Every frame that a client sent, in order.
    const QList<DiscordIpc::Frame> &frames() const
    {
        return m_frames;
    }
    /// The payloads of the frames of the operation "Frame" that hold the command SET_ACTIVITY.
    QList<QJsonObject> commands() const
    {
        QList<QJsonObject> result;
        for (const DiscordIpc::Frame &frame : m_frames) {
            if (frame.op != DiscordIpc::Op::Frame) {
                continue;
            }
            const QJsonObject object = QJsonDocument::fromJson(frame.payload).object();
            if (object.value(QLatin1String("cmd")).toString() == QLatin1String("SET_ACTIVITY")) {
                result.append(object);
            }
        }
        return result;
    }
    /// The activity of a SET_ACTIVITY command. A null value (the clear command) gives an empty object.
    static QJsonObject activityOf(const QJsonObject &command)
    {
        return command.value(QLatin1String("args")).toObject().value(QLatin1String("activity")).toObject();
    }
    static bool isClear(const QJsonObject &command)
    {
        return command.value(QLatin1String("args")).toObject().value(QLatin1String("activity")).isNull();
    }
    QList<QJsonObject> handshakes() const
    {
        QList<QJsonObject> result;
        for (const DiscordIpc::Frame &frame : m_frames) {
            if (frame.op == DiscordIpc::Op::Handshake) {
                result.append(QJsonDocument::fromJson(frame.payload).object());
            }
        }
        return result;
    }
    int countOf(DiscordIpc::Op op) const
    {
        int count = 0;
        for (const DiscordIpc::Frame &frame : m_frames) {
            count += frame.op == op ? 1 : 0;
        }
        return count;
    }

private:
    struct Client {
        QLocalSocket *socket = nullptr;
        DiscordIpc::FrameDecoder decoder;
    };

    void accept()
    {
        while (QLocalSocket *socket = m_server.nextPendingConnection()) {
            ++m_connections;
            auto *client = new Client{socket, {}};
            m_clients.append(client);
            connect(socket, &QLocalSocket::readyRead, this, [this, client]() {
                client->decoder.feed(client->socket->readAll());
                while (const auto frame = client->decoder.next()) {
                    m_frames.append(*frame);
                    handle(client, *frame);
                }
            });
            connect(socket, &QLocalSocket::disconnected, this, [this, client]() {
                m_clients.removeOne(client);
                client->socket->deleteLater();
                delete client;
            });
        }
    }

    void handle(Client *client, const DiscordIpc::Frame &frame)
    {
        using DiscordIpc::Op;
        if (frame.op == Op::Handshake) {
            if (mode == Mode::Ready) {
                client->socket->write(DiscordIpc::encodeFrame(Op::Frame, QByteArrayLiteral(R"({"cmd":"DISPATCH","data":{"v":1},"evt":"READY"})")));
            } else if (mode == Mode::Reject) {
                client->socket->write(DiscordIpc::encodeFrame(Op::Close, QByteArrayLiteral(R"({"code":4000,"message":"Invalid Client ID"})")));
            }
        } else if (frame.op == Op::Frame && answerCommandsWithError) {
            client->socket->write(DiscordIpc::encodeFrame(Op::Frame, QByteArrayLiteral(R"({"cmd":"SET_ACTIVITY","data":{"code":4000,"message":"bad"},"evt":"ERROR"})")));
        }
    }

    QString m_path;
    QLocalServer m_server;
    QList<Client *> m_clients;
    QList<DiscordIpc::Frame> m_frames;
    int m_connections = 0;
};
} // namespace Flutterplay::Testing
