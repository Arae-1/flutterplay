// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QByteArray>
#include <QByteArrayView>
#include <QtGlobal>

#include <optional>

namespace Araeplay::GroupWire
{
/// The type byte of a handshake frame (DESIGN.md section 6.5). The frames are plain, not encrypted.
enum class HandshakeType : quint8 {
    Join = 1,
    Hello = 2,
    Pake = 3,
    Confirm = 4,
};

/// The type byte of a message in the encrypted channel (DESIGN.md section 6.8).
/// The transport passes the type as a number, so that a later step can add types.
enum class MessageType : quint8 {
    Ping = 1,
    Pong = 2,
    State = 3,

    // Host to member: the control layer (DESIGN.md section 6.13).
    Snapshot = 16,
    QueueInsert = 17,
    QueueRemove = 18,
    QueueMove = 19,
    QueueClear = 20,
    Playback = 21,
    ModeChanged = 22,
    Members = 23,
    SuggestionAdded = 24,
    SuggestionRemoved = 25,
    Notice = 26,
    CommandResult = 27,
    Probe = 28,

    // Member to host: the control layer.
    Hello = 32,
    Command = 33,
};

/// WebSocket close codes of the application. The range 4000 to 4999 is for private use (RFC 6455 section 7.4.2).
enum class CloseCode : quint16 {
    HandshakeFailed = 4000,
    VersionMismatch = 4001,
    Full = 4002,
    Kicked = 4003,
    SessionEnded = 4004,
    Busy = 4005,
    HandshakeTimeout = 4006,
    JoinClosed = 4007,
    /// The same guest joined again on a new connection. The host closes the old connection with this code.
    Replaced = 4008,
};

/// The largest payload of one message, in bytes. The type byte and the tag are not part of it.
inline constexpr qsizetype maxPayloadSize = 1 << 20;
/// The largest frame before and in the handshake, in bytes.
inline constexpr qsizetype maxHandshakeFrameSize = 1024;
/// The largest frame in the encrypted channel: type byte, payload, and tag.
inline constexpr qsizetype maxFrameSize = 1 + maxPayloadSize + 16;

struct HandshakeFrame {
    HandshakeType type = HandshakeType::Join;
    QByteArray body;
};

/// Body of the message `join`.
struct Join {
    QByteArray version;
    QByteArray guestId;
};

/// Body of the message `hello`.
struct Hello {
    QByteArray version;
    QByteArray hostId;
    QByteArray groupId;
    QByteArray sid;
};

/// Make random bytes with libsodium. The function starts the library when needed.
QByteArray randomBytes(int size);

/// Make a handshake frame: the type byte and the body.
QByteArray encodeHandshake(HandshakeType type, QByteArrayView body);
/// Split a handshake frame. Return no value when the frame is empty or the type is not known.
std::optional<HandshakeFrame> decodeHandshake(QByteArrayView frame);

QByteArray encodeJoin(const Join &join);
std::optional<Join> decodeJoin(QByteArrayView body);
QByteArray encodeHello(const Hello &hello);
std::optional<Hello> decodeHello(QByteArrayView body);
} // namespace Araeplay::GroupWire
