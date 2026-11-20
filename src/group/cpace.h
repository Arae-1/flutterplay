// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QByteArray>
#include <QByteArrayView>

/// Constants of the CPace key exchange with the suite CPACE-RISTR255-SHA512.
/// Specification: draft-irtf-cfrg-cpace-21 (23 April 2026). DESIGN.md section 6.5 fixes the choices of araeplay.
/// The calculation is in the Rust crate araeplay_group_crypto. CpaceSession is a wrapper of the handshake of the crate.
/// The building blocks of CPace are only in the test library (src/group/autotests/groupcryptotesting.h).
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

/// Overwrite the content of the array with zeros.
void wipe(QByteArray &data);
} // namespace Araeplay::Cpace
