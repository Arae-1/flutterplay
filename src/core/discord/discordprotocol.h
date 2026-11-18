// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QByteArray>
#include <QJsonObject>
#include <QString>

#include <optional>

namespace Araeplay::DiscordIpc
{
/// The operation codes of the local socket of Discord ("RPC over IPC").
enum class Op : quint32 {
    Handshake = 0, ///< Client to Discord: the first frame of a connection.
    Frame = 1, ///< A command, a reply, or an event, as JSON.
    Close = 2, ///< Either side ends the connection. The payload can hold a code and a text.
    Ping = 3, ///< Discord asks for an answer. The answer is a Pong with the same payload.
    Pong = 4,
};

/// A frame has a header of 8 bytes: the operation code and the length of the payload, both as 32-bit unsigned numbers in little-endian order.
inline constexpr int kHeaderSize = 8;
/// The largest payload that the decoder accepts. A larger length is a bad frame. (Discord documents no limit. A real frame is far smaller.)
inline constexpr quint32 kMaxPayloadSize = 64 * 1024;

struct Frame {
    Op op = Op::Frame;
    QByteArray payload;
};

QByteArray encodeFrame(Op op, const QByteArray &payload);

/// Cuts a stream of bytes into frames. The bytes of one frame can come in many pieces, and one piece can hold many frames.
/// A frame with an unknown operation code or a too large length is a bad frame: the decoder then stays in the failed state,
/// because the position of the next frame is not known.
class FrameDecoder
{
public:
    void feed(const QByteArray &bytes);
    /// The next complete frame, or nothing when the bytes of the next frame are not all here.
    std::optional<Frame> next();
    bool failed() const
    {
        return m_failed;
    }

private:
    QByteArray m_buffer;
    bool m_failed = false;
};

/// The payload of the handshake: the version 1 of the protocol and the application ID.
QByteArray handshakePayload(const QString &applicationId);

/// The payload of the command SET_ACTIVITY. Without an activity, the command clears the activity of the process.
QByteArray setActivityPayload(qint64 pid, const std::optional<QJsonObject> &activity, const QString &nonce);

/// What the application needs from a JSON message of Discord.
struct Message {
    QString cmd;
    QString evt;
    QString nonce;
    /// The values of an error (the event "ERROR", or the payload of a Close frame). 0 when there is none.
    int errorCode = 0;
    QString errorMessage;

    bool isReady() const
    {
        return evt == QLatin1String("READY");
    }
    bool isError() const
    {
        return evt == QLatin1String("ERROR");
    }
};

/// Read a message. Nothing for a payload that is not a JSON object.
std::optional<Message> parseMessage(const QByteArray &payload);

/// The code of the error that Discord gives for an application ID that it does not know ("Invalid Client ID").
inline constexpr int kInvalidClientId = 4000;
} // namespace Araeplay::DiscordIpc
