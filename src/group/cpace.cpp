// SPDX-License-Identifier: GPL-3.0-or-later
// The calculation is in the Rust crate araeplay_group_crypto (rust/crates/araeplay-group-crypto). This file converts the types
// and calls the crate through the bridge of araeplay_group_ffi.
#include "group/cpace.h"

#include "group/rustbytes.h"

#include <sodium.h>

namespace Araeplay::Cpace
{
using RustBytes::toArray;
using RustBytes::view;

QByteArray prependLen(QByteArrayView data)
{
    return toArray(araeplay::group::cpace_prepend_len(view(data)));
}

QByteArray lvCat(std::initializer_list<QByteArrayView> fields)
{
    QByteArray result;
    for (const QByteArrayView field : fields) {
        result.append(prependLen(field));
    }
    return result;
}

QByteArray generatorString(QByteArrayView dsi, QByteArrayView prs, QByteArrayView ci, QByteArrayView sid, int sInBytes)
{
    return toArray(araeplay::group::cpace_generator_string(view(dsi), view(prs), view(ci), view(sid), static_cast<std::size_t>(sInBytes)));
}

QByteArray transcriptIr(QByteArrayView ya, QByteArrayView ada, QByteArrayView yb, QByteArrayView adb)
{
    return toArray(araeplay::group::cpace_transcript_ir(view(ya), view(ada), view(yb), view(adb)));
}

QByteArray calculateGenerator(QByteArrayView prs, QByteArrayView ci, QByteArrayView sid)
{
    return toArray(araeplay::group::cpace_calculate_generator(view(prs), view(ci), view(sid)));
}

QByteArray scalarMultVfy(QByteArrayView scalar, QByteArrayView point)
{
    return toArray(araeplay::group::cpace_scalar_mult_vfy(view(scalar), view(point)));
}

bool isAcceptablePoint(QByteArrayView point)
{
    return araeplay::group::cpace_is_acceptable_point(view(point));
}

QByteArray intermediateSessionKey(QByteArrayView sid, QByteArrayView k, QByteArrayView transcript)
{
    return toArray(araeplay::group::cpace_intermediate_session_key(view(sid), view(k), view(transcript)));
}

QByteArray macKey(QByteArrayView sid, QByteArrayView isk)
{
    return toArray(araeplay::group::cpace_mac_key(view(sid), view(isk)));
}

QByteArray confirmationTag(QByteArrayView macKey, QByteArrayView point, QByteArrayView ad)
{
    return toArray(araeplay::group::cpace_confirmation_tag(view(macKey), view(point), view(ad)));
}

bool deriveSessionKeys(QByteArrayView sid, QByteArrayView isk, SessionKeys &keys)
{
    return araeplay::group::cpace_derive_session_keys(view(sid), view(isk), RustBytes::writable(keys.guestToHost), RustBytes::writable(keys.hostToGuest));
}

void wipe(QByteArray &data)
{
    if (!data.isEmpty()) {
        sodium_memzero(data.data(), static_cast<size_t>(data.size()));
    }
}
} // namespace Araeplay::Cpace
