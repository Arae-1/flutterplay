// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/cpace.h"

#include <sodium.h>

namespace Araeplay::Cpace
{
namespace
{
constexpr QByteArrayView dsi = "CPaceRistretto255";
constexpr QByteArrayView dsiIsk = "CPaceRistretto255_ISK";
constexpr QByteArrayView macLabel = "CPaceMac";
constexpr QByteArrayView guestToHostLabel = "araeplay/4 guest-to-host";
constexpr QByteArrayView hostToGuestLabel = "araeplay/4 host-to-guest";

const unsigned char *bytes(QByteArrayView data)
{
    return reinterpret_cast<const unsigned char *>(data.constData());
}

unsigned char *bytes(QByteArray &data)
{
    return reinterpret_cast<unsigned char *>(data.data());
}

QByteArray sha512(const QByteArray &input)
{
    QByteArray hash(crypto_hash_sha512_BYTES, Qt::Uninitialized);
    crypto_hash_sha512(bytes(hash), bytes(input), static_cast<unsigned long long>(input.size()));
    return hash;
}
} // namespace

QByteArray prependLen(QByteArrayView data)
{
    QByteArray result;
    auto length = static_cast<quint64>(data.size());
    do {
        auto byte = static_cast<char>(length & 0x7f);
        length >>= 7;
        if (length != 0) {
            byte = static_cast<char>(byte | 0x80);
        }
        result.append(byte);
    } while (length != 0);
    result.append(data);
    return result;
}

QByteArray lvCat(std::initializer_list<QByteArrayView> fields)
{
    QByteArray result;
    for (const QByteArrayView field : fields) {
        result.append(prependLen(field));
    }
    return result;
}

QByteArray generatorString(QByteArrayView dsiValue, QByteArrayView prs, QByteArrayView ci, QByteArrayView sid, int sInBytes)
{
    const qsizetype padding = qMax<qsizetype>(0, sInBytes - 1 - prependLen(prs).size() - prependLen(dsiValue).size());
    const QByteArray zeros(padding, '\0');
    return lvCat({dsiValue, prs, zeros, ci, sid});
}

QByteArray transcriptIr(QByteArrayView ya, QByteArrayView ada, QByteArrayView yb, QByteArrayView adb)
{
    QByteArray result = lvCat({ya, ada});
    result.append(lvCat({yb, adb}));
    return result;
}

QByteArray calculateGenerator(QByteArrayView prs, QByteArrayView ci, QByteArrayView sid)
{
    QByteArray input = generatorString(dsi, prs, ci, sid, hashBlockSize);
    QByteArray hash = sha512(input);
    wipe(input);
    QByteArray generator(pointSize, Qt::Uninitialized);
    const int status = crypto_core_ristretto255_from_hash(bytes(generator), bytes(hash));
    wipe(hash);
    return status == 0 ? generator : QByteArray();
}

QByteArray scalarMultVfy(QByteArrayView scalar, QByteArrayView point)
{
    if (scalar.size() != scalarSize || point.size() != pointSize) {
        return {};
    }
    QByteArray result(pointSize, Qt::Uninitialized);
    // libsodium returns -1 for an invalid encoding and for an identity result.
    if (crypto_scalarmult_ristretto255(bytes(result), bytes(scalar), bytes(point)) != 0) {
        return {};
    }
    return result;
}

bool isAcceptablePoint(QByteArrayView point)
{
    return point.size() == pointSize && crypto_core_ristretto255_is_valid_point(bytes(point)) == 1 && sodium_is_zero(bytes(point), pointSize) == 0;
}

QByteArray intermediateSessionKey(QByteArrayView sid, QByteArrayView k, QByteArrayView transcript)
{
    QByteArray input = lvCat({dsiIsk, sid, k});
    input.append(transcript);
    QByteArray isk = sha512(input);
    wipe(input);
    return isk;
}

QByteArray macKey(QByteArrayView sid, QByteArrayView isk)
{
    QByteArray input = macLabel.toByteArray();
    input.append(sid);
    input.append(isk);
    QByteArray key = sha512(input);
    wipe(input);
    return key;
}

QByteArray confirmationTag(QByteArrayView macKey, QByteArrayView point, QByteArrayView ad)
{
    // The key has 64 bytes. The one-shot function of libsodium takes only 32-byte keys, so use the incremental form.
    const QByteArray message = lvCat({point, ad});
    crypto_auth_hmacsha512_state state;
    QByteArray tag(tagSize, Qt::Uninitialized);
    crypto_auth_hmacsha512_init(&state, bytes(macKey), static_cast<size_t>(macKey.size()));
    crypto_auth_hmacsha512_update(&state, bytes(message), static_cast<unsigned long long>(message.size()));
    crypto_auth_hmacsha512_final(&state, bytes(tag));
    sodium_memzero(&state, sizeof state);
    return tag;
}

bool deriveSessionKeys(QByteArrayView sid, QByteArrayView isk, SessionKeys &keys)
{
    unsigned char prk[crypto_kdf_hkdf_sha512_KEYBYTES];
    bool ok = crypto_kdf_hkdf_sha512_extract(prk, bytes(sid), static_cast<size_t>(sid.size()), bytes(isk), static_cast<size_t>(isk.size())) == 0;
    ok = ok
        && crypto_kdf_hkdf_sha512_expand(keys.guestToHost.data(), keys.guestToHost.size(), guestToHostLabel.constData(), guestToHostLabel.size(), prk) == 0;
    ok = ok
        && crypto_kdf_hkdf_sha512_expand(keys.hostToGuest.data(), keys.hostToGuest.size(), hostToGuestLabel.constData(), hostToGuestLabel.size(), prk) == 0;
    sodium_memzero(prk, sizeof prk);
    if (!ok) {
        keys.wipe();
    }
    return ok;
}

void wipe(QByteArray &data)
{
    if (!data.isEmpty()) {
        sodium_memzero(data.data(), static_cast<size_t>(data.size()));
    }
}
} // namespace Araeplay::Cpace
