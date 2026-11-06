// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/groupwire.h"

#include <QDataStream>
#include <QIODevice>

#include <sodium.h>

namespace Araeplay::GroupWire
{
namespace
{
constexpr int streamVersion = QDataStream::Qt_6_0;

// The reader accepts a body only when it holds all fields and nothing more.
template<typename... Fields>
bool readFields(QByteArrayView body, Fields &...fields)
{
    QDataStream in(body.toByteArray());
    in.setVersion(streamVersion);
    (in >> ... >> fields);
    return in.status() == QDataStream::Ok && in.atEnd();
}

template<typename... Fields>
QByteArray writeFields(const Fields &...fields)
{
    QByteArray out;
    QDataStream stream(&out, QIODevice::WriteOnly);
    stream.setVersion(streamVersion);
    (stream << ... << fields);
    return out;
}
} // namespace

QByteArray randomBytes(int size)
{
    // sodium_init is safe to call more than once. It returns -1 only when the library cannot start.
    if (sodium_init() < 0) {
        qFatal("libsodium cannot start");
    }
    QByteArray bytes(size, Qt::Uninitialized);
    randombytes_buf(bytes.data(), size_t(size));
    return bytes;
}

QByteArray encodeHandshake(HandshakeType type, QByteArrayView body)
{
    QByteArray frame;
    frame.reserve(1 + body.size());
    frame.append(char(type));
    frame.append(body);
    return frame;
}

std::optional<HandshakeFrame> decodeHandshake(QByteArrayView frame)
{
    if (frame.isEmpty()) {
        return std::nullopt;
    }
    const auto type = quint8(frame.at(0));
    if (type < quint8(HandshakeType::Join) || type > quint8(HandshakeType::Confirm)) {
        return std::nullopt;
    }
    return HandshakeFrame{HandshakeType(type), frame.sliced(1).toByteArray()};
}

QByteArray encodeJoin(const Join &join)
{
    return writeFields(join.version, join.guestId);
}

std::optional<Join> decodeJoin(QByteArrayView body)
{
    Join join;
    if (!readFields(body, join.version, join.guestId)) {
        return std::nullopt;
    }
    return join;
}

QByteArray encodeHello(const Hello &hello)
{
    return writeFields(hello.version, hello.hostId, hello.groupId, hello.sid, hello.serverHash);
}

std::optional<Hello> decodeHello(QByteArrayView body)
{
    Hello hello;
    if (!readFields(body, hello.version, hello.hostId, hello.groupId, hello.sid, hello.serverHash)) {
        return std::nullopt;
    }
    return hello;
}
} // namespace Araeplay::GroupWire
