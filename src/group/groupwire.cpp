// SPDX-License-Identifier: GPL-3.0-or-later
// The bytes of the handshake are made and read by the Rust crate araeplay_group_wire. This file converts the types and calls the crate.
#include "group/groupwire.h"

#include "group/rustwire.h"

#include <sodium.h>

namespace Araeplay::GroupWire
{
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
    return RustBytes::toArray(araeplay::group::wire_encode_handshake(quint8(type), RustBytes::view(body)));
}

std::optional<HandshakeFrame> decodeHandshake(QByteArrayView frame)
{
    const auto split = araeplay::group::wire_decode_handshake(RustBytes::view(frame));
    if (!split.ok) {
        return std::nullopt;
    }
    return HandshakeFrame{HandshakeType(split.kind), RustBytes::toArray(split.body)};
}

QByteArray encodeJoin(const Join &join)
{
    using namespace RustWire;
    return RustBytes::toArray(araeplay::group::wire_encode_join({toWire(join.version), toWire(join.guestId)}));
}

std::optional<Join> decodeJoin(QByteArrayView body)
{
    using namespace RustWire;
    araeplay::group::WireJoin wire;
    if (!araeplay::group::wire_decode_join(RustBytes::view(body), wire).empty()) {
        return std::nullopt;
    }
    return Join{toByteArray(wire.version), toByteArray(wire.guest_id)};
}

QByteArray encodeHello(const Hello &hello)
{
    using namespace RustWire;
    return RustBytes::toArray(
        araeplay::group::wire_encode_host_hello({toWire(hello.version), toWire(hello.hostId), toWire(hello.groupId), toWire(hello.sid)}));
}

std::optional<Hello> decodeHello(QByteArrayView body)
{
    using namespace RustWire;
    araeplay::group::WireHostHello wire;
    if (!araeplay::group::wire_decode_host_hello(RustBytes::view(body), wire).empty()) {
        return std::nullopt;
    }
    return Hello{toByteArray(wire.version), toByteArray(wire.host_id), toByteArray(wire.group_id), toByteArray(wire.sid)};
}
} // namespace Araeplay::GroupWire
