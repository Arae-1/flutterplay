// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "group/sessionkeys.h"

#include <QByteArray>
#include <QByteArrayView>

#include <initializer_list>

/// Building blocks of the CPace key exchange with the suite CPACE-RISTR255-SHA512.
/// Specification: draft-irtf-cfrg-cpace-21 (23 April 2026). DESIGN.md section 6.5 fixes the choices of araeplay.
/// The functions have no state. They call the Rust crate araeplay_group_crypto. The tests use them. CpaceSession is a wrapper of the
/// handshake of the crate.
namespace Araeplay::Cpace
{
/// The version string of the protocol. Change it when the bytes on the wire change.
inline constexpr QByteArrayView protocolVersion = "araeplay/4 cpace-ristretto255-sha512 draft-irtf-cfrg-cpace-21";

inline constexpr int pointSize = 32;
inline constexpr int scalarSize = 32;
inline constexpr int tagSize = 64;
inline constexpr int idSize = 16;
inline constexpr int sidSize = 16;
/// The input block size of SHA-512 (H.s_in_bytes).
inline constexpr int hashBlockSize = 128;

/// Draft Appendix A.1.1: the LEB128 encoding of the length, followed by the data.
QByteArray prependLen(QByteArrayView data);

/// Draft Appendix A.1.3: the concatenation of prependLen() of all fields.
QByteArray lvCat(std::initializer_list<QByteArrayView> fields);

/// Draft Appendix A.2, with zero padding up to the first hash block.
QByteArray generatorString(QByteArrayView dsi, QByteArrayView prs, QByteArrayView ci, QByteArrayView sid, int sInBytes);

/// Draft Appendix A.3.4, the transcript of the initiator-responder setting.
QByteArray transcriptIr(QByteArrayView ya, QByteArrayView ada, QByteArrayView yb, QByteArrayView adb);

/// Draft section 8.3 with the group ristretto255 and SHA-512: the generator g of the password.
QByteArray calculateGenerator(QByteArrayView prs, QByteArrayView ci, QByteArrayView sid);

/// Draft section 8.3: scalar * point. Return an empty array when the point is not a valid encoding
/// or when the result is the identity element (scalar_mult_vfy of the draft).
QByteArray scalarMultVfy(QByteArrayView scalar, QByteArrayView point);

/// Return true when the bytes are a valid ristretto255 encoding of a point that is not the identity element.
bool isAcceptablePoint(QByteArrayView point);

/// Draft section 6.2.2 and Appendix B.3.5: ISK = H(lv_cat(DSI_ISK, sid, K) || transcript_ir(...)). The result has 64 bytes.
QByteArray intermediateSessionKey(QByteArrayView sid, QByteArrayView k, QByteArrayView transcript);

/// Draft section 10.4: mac_key = H(b"CPaceMac" || sid || ISK). The result has 64 bytes.
QByteArray macKey(QByteArrayView sid, QByteArrayView isk);

/// Draft section 10.4: HMAC-SHA512(mac_key, lv_cat(Y, AD)). The result has 64 bytes.
QByteArray confirmationTag(QByteArrayView macKey, QByteArrayView point, QByteArrayView ad);

/// DESIGN.md section 6.5: HKDF-SHA512 with salt sid, one 32-byte key for each direction.
/// Return false when the derivation fails.
bool deriveSessionKeys(QByteArrayView sid, QByteArrayView isk, SessionKeys &keys);

/// Overwrite the content of the array with zeros.
void wipe(QByteArray &data);
} // namespace Araeplay::Cpace
