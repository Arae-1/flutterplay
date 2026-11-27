//! Crypto of the flutterplay group protocol (`flutterplay/4`), as a pure Rust crate.
//!
//! The crate ports `src/group/cpace.*`, `cpacesession.*`, `aeadchannel.*`, `sessionkeys.h` and `joinkey.*`.
//! It shall interoperate bit for bit with the C++ code. No wire byte, label, or key schedule input differs.
//!
//! # Where the other rules live
//!
//! The limit of 5 failed attempts and the rotation of the join key are not in this layer.
//! They live in `GroupHostTransport` (`m_failedAttempts`, `maxFailedAttempts`, `rotateJoinKey()` in
//! `src/group/grouphosttransport.cpp`).
//! This crate only reports [`Error::ConfirmationFailed`] to the caller. The transport counts it.
//!
//! # Security notes (for the independent review)
//!
//! 1. **No unsafe code.** The crate sets `#![forbid(unsafe_code)]`.
//!    The unsafe code of the dependencies (`getrandom`, the SIMD backends of `curve25519-dalek`, `chacha20`) is outside this crate.
//! 2. **Primitives.** `curve25519-dalek` 5.0.0 (ristretto255, constant-time scalar multiplication),
//!    `sha2` 0.11.1, `hmac` 0.13.0, `hkdf` 0.13.0, `chacha20poly1305` 0.11.0 (XChaCha20-Poly1305), `subtle` 2.6.1,
//!    `zeroize` 1.9.2. The crate has no own implementation of a primitive.
//! 3. **Agreement with libsodium.** The C++ code uses libsodium. The tests compare this crate with libsodium
//!    (`libsodium-sys-stable` 1.24.6, a dev-dependency only).
//!    The C++ build uses the system libsodium 1.0.22, which the golden file covers.
//!    The tests run 10 000 random cases each for the group operations, the hashes, HKDF, and the AEAD.
//!    They also check the vectors of draft-irtf-cfrg-cpace-21 (Appendix B.3).
//!    They also check a golden handshake made by the C++ code (`golden/`).
//! 4. **Point validation.** [`cpace::is_acceptable_point`] and [`cpace::scalar_mult_vfy`] reject these inputs:
//!    a wrong size, a non-canonical or invalid encoding (`decompress` checks the canonical form), and the identity element.
//!    The shared point is also rejected when it is the identity. This is the `scalar_mult_vfy` of the draft.
//! 5. **Scalar input.** `scalar_mult_vfy` clears the top bit of the 32 input bytes.
//!    Then it reduces them modulo the group order.
//!    This equals `crypto_scalarmult_ristretto255` of libsodium.
//!    The group has prime order, so the reduction does not change the point.
//!    The random scalar of a session is 64 uniform random bytes, reduced modulo the group order.
//!    The result is a uniform value. The zero value is dropped.
//! 6. **Constant time.** The check of the peer tag uses `subtle::ConstantTimeEq`.
//!    The scalar multiplication, the HMAC, the HKDF, and the AEAD of the dependencies run in constant time.
//!    The comparison with the identity element uses `ConstantTimeEq`.
//!    Only public sizes cause an early return.
//! 7. **Zeroizing.** Secrets are the join key copy, scalar, shared point, ISK, MAC key, tags, session keys, and AEAD keys.
//!    They are in `Zeroizing` types or in [`SessionKeys`], which wipes itself on drop.
//!    Secret-bearing buffers in this crate are pre-allocated to exact length so they do not reallocate.
//!    The failed state of a session or of a channel wipes the secrets at once (reaching the send counter limit wipes only the send key).
//!    Limit (verified in `hkdf` 0.13.0, `hmac` 0.13.0, and `Cargo.lock`): `hkdf` 0.13.0 has no `zeroize` feature, so its stack
//!    temporaries (`prk` in `extract`/`finalize`, and `prev`/`output` in `expand_multi_info`) are not wiped on drop.
//!    `hmac` 0.13.0 enables `digest/zeroize` so `Hmac<Sha512>` wipes its internal hash cores and buffer on drop, though
//!    `HmacCore::new_from_slice` leaves a temporary block `buf` on the stack unwiped.
//!    Temporary values on the stack of `curve25519-dalek` (field elements, scalar copies) are also not wiped by this crate.
//!    The `String` of the caller (join key) is the caller's duty.
//!    The C++ code has the same kind of limits (copies in registers and stack).
//! 8. **No key material in logs.** `SessionKeys` has no `Clone`, no `PartialEq`, and its `Debug` output hides the bytes.
//! 9. **Nonce.** The nonce of a frame is the 64-bit little-endian message counter and 16 zero bytes.
//!    A direction has its own key.
//!    The counter starts at 0 for each new key. So a nonce never repeats under one key.
//!    The sender stops at the counter limit 2^48.
//!    The counter is not sent.
//!    The receiver uses its own count. So a replayed, dropped, or reordered frame fails.
//!    A failed channel refuses all later calls.
//! 10. **Associated data.** Each frame binds the protocol version and the direction label.
//!     So a frame of one direction cannot be reflected into the other.
//! 11. **Test-only entry points.** `CpaceSession::create_message_with_fixed_scalar` and the two functions of `AeadChannel` that set a counter exist only with the cargo feature `test-support`.
//!     The feature is off by default. The entry points also exist in the unit tests.
//!     The product bridge (`flutterplay_group_ffi`) does not enable the feature.
//!     The test bridge (`flutterplay_group_ffi_testing`) enables it. It is linked only into C++ test targets.
//!     The crate `flutterplay_group_ffi` holds the bridge to C++. So this crate keeps `forbid(unsafe_code)`.
//! 12. **Random source.** `getrandom` is the random source of the operating system.
//!     A failure gives [`Error::CryptoFailure`].
//!     It never gives a fixed value.

#![forbid(unsafe_code)]

pub mod aead_channel;
pub mod cpace;
pub mod cpace_session;
pub mod join_key;
pub mod session_keys;

pub use aead_channel::AeadChannel;
pub use cpace_session::{CpaceSession, Error, Parameters};
pub use session_keys::{GroupRole, SessionKeys};

#[cfg(test)]
mod tests;
