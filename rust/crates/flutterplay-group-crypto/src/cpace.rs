//! Building blocks of the CPace key exchange with the suite CPACE-RISTR255-SHA512.
//!
//! Specification: draft-irtf-cfrg-cpace-21 (23 April 2026). `DESIGN.md` section 6.5 fixes the choices of flutterplay.
//! The functions have no state. [`crate::CpaceSession`] uses them in the right order.
//! This module is a port of `src/group/cpace.*`. Every label and every byte layout is the same as in the C++ code.

use curve25519_dalek::ristretto::{CompressedRistretto, RistrettoPoint};
use curve25519_dalek::scalar::Scalar;
use hkdf::Hkdf;
use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha512};
use subtle::ConstantTimeEq;
use zeroize::{Zeroize, Zeroizing};

use crate::session_keys::SessionKeys;

/// The version string of the protocol. Change it when the bytes on the wire change.
pub const PROTOCOL_VERSION: &[u8] =
    b"flutterplay/4 cpace-ristretto255-sha512 draft-irtf-cfrg-cpace-21";

pub const POINT_SIZE: usize = 32;
pub const SCALAR_SIZE: usize = 32;
pub const TAG_SIZE: usize = 64;
pub const ID_SIZE: usize = 16;
pub const SID_SIZE: usize = 16;
/// The input block size of SHA-512 (`H.s_in_bytes`).
pub const HASH_BLOCK_SIZE: usize = 128;
/// The size of a SHA-512 output.
pub const HASH_SIZE: usize = 64;

const DSI: &[u8] = b"CPaceRistretto255";
const DSI_ISK: &[u8] = b"CPaceRistretto255_ISK";
const MAC_LABEL: &[u8] = b"CPaceMac";
const GUEST_TO_HOST_LABEL: &[u8] = b"flutterplay/4 guest-to-host";
const HOST_TO_GUEST_LABEL: &[u8] = b"flutterplay/4 host-to-guest";

/// SHA-512 of the input. The caller owns a secret result and shall wipe it: the type does that.
fn sha512(input: &[u8]) -> Zeroizing<[u8; HASH_SIZE]> {
    let mut hasher = Sha512::new();
    hasher.update(input);
    let mut digest = hasher.finalize();
    let mut hash = Zeroizing::new([0u8; HASH_SIZE]);
    hash.copy_from_slice(&digest);
    digest.as_mut_slice().zeroize();
    hash
}

fn leb128_len(mut len: usize) -> usize {
    let mut count = 1;
    while len >= 0x80 {
        len >>= 7;
        count += 1;
    }
    count
}

fn write_leb128(out: &mut Vec<u8>, mut len: usize) {
    loop {
        let mut byte = (len & 0x7f) as u8;
        len >>= 7;
        if len != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if len == 0 {
            break;
        }
    }
}

fn push_len_prefixed(out: &mut Vec<u8>, data: &[u8]) {
    write_leb128(out, data.len());
    out.extend_from_slice(data);
}

/// Draft Appendix A.1.1: the LEB128 encoding of the length, followed by the data.
pub fn prepend_len(data: &[u8]) -> Vec<u8> {
    let mut result = Vec::with_capacity(leb128_len(data.len()) + data.len());
    push_len_prefixed(&mut result, data);
    result
}

/// Draft Appendix A.1.3: the concatenation of [`prepend_len`] of all fields.
pub fn lv_cat(fields: &[&[u8]]) -> Vec<u8> {
    let total: usize = fields.iter().map(|f| leb128_len(f.len()) + f.len()).sum();
    let mut result = Vec::with_capacity(total);
    for field in fields {
        push_len_prefixed(&mut result, field);
    }
    result
}

/// Draft Appendix A.2, with zero padding up to the first hash block.
pub fn generator_string(
    dsi: &[u8],
    prs: &[u8],
    ci: &[u8],
    sid: &[u8],
    s_in_bytes: usize,
) -> Vec<u8> {
    let used = leb128_len(dsi.len()) + dsi.len() + leb128_len(prs.len()) + prs.len();
    let padding = s_in_bytes.saturating_sub(1).saturating_sub(used);
    let total = used
        + leb128_len(padding)
        + padding
        + leb128_len(ci.len())
        + ci.len()
        + leb128_len(sid.len())
        + sid.len();
    let mut result = Vec::with_capacity(total);
    push_len_prefixed(&mut result, dsi);
    push_len_prefixed(&mut result, prs);
    write_leb128(&mut result, padding);
    result.resize(result.len() + padding, 0);
    push_len_prefixed(&mut result, ci);
    push_len_prefixed(&mut result, sid);
    result
}

/// Draft Appendix A.3.4, the transcript of the initiator-responder setting.
pub fn transcript_ir(ya: &[u8], ada: &[u8], yb: &[u8], adb: &[u8]) -> Vec<u8> {
    lv_cat(&[ya, ada, yb, adb])
}

/// Draft section 8.3 with the group ristretto255 and SHA-512: the generator `g` of the password.
pub fn calculate_generator(prs: &[u8], ci: &[u8], sid: &[u8]) -> [u8; POINT_SIZE] {
    let input = Zeroizing::new(generator_string(DSI, prs, ci, sid, HASH_BLOCK_SIZE));
    let hash = sha512(&input);
    RistrettoPoint::from_uniform_bytes(&hash)
        .compress()
        .to_bytes()
}

/// Draft section 8.3: `scalar * point`.
/// Return `None` when a size is wrong, when the point is not a valid encoding, or when the result is the identity element.
/// This is the `scalar_mult_vfy` of the draft.
///
/// The scalar is read as 32 little-endian bytes with the top bit cleared. Then it is reduced modulo the group order.
/// This is the same computation as `crypto_scalarmult_ristretto255` of libsodium.
/// The group has prime order, so the reduction does not change the result.
pub fn scalar_mult_vfy(scalar: &[u8], point: &[u8]) -> Option<[u8; POINT_SIZE]> {
    let mut scalar_bytes = Zeroizing::new([0u8; SCALAR_SIZE]);
    scalar_bytes.copy_from_slice(<&[u8; SCALAR_SIZE]>::try_from(scalar).ok()?);
    scalar_bytes[SCALAR_SIZE - 1] &= 127;
    let point = CompressedRistretto::from_slice(point).ok()?.decompress()?;
    let mut scalar = Scalar::from_bytes_mod_order(*scalar_bytes);
    let result = (point * scalar).compress().to_bytes();
    scalar.zeroize();
    if is_zero(&result) { None } else { Some(result) }
}

fn is_zero(bytes: &[u8; POINT_SIZE]) -> bool {
    bool::from(bytes.ct_eq(&[0u8; POINT_SIZE]))
}

/// Return true when the bytes are a valid ristretto255 encoding of a point that is not the identity element.
pub fn is_acceptable_point(point: &[u8]) -> bool {
    let Ok(compressed) = CompressedRistretto::from_slice(point) else {
        return false;
    };
    compressed.decompress().is_some() && !is_zero(compressed.as_bytes())
}

/// Draft section 6.2.2 and Appendix B.3.5: `ISK = H(lv_cat(DSI_ISK, sid, K) || transcript_ir(...))`.
pub fn intermediate_session_key(
    sid: &[u8],
    k: &[u8],
    transcript: &[u8],
) -> Zeroizing<[u8; HASH_SIZE]> {
    let prefix_len: usize = [DSI_ISK, sid, k]
        .iter()
        .map(|f| leb128_len(f.len()) + f.len())
        .sum();
    let mut input = Zeroizing::new(Vec::with_capacity(prefix_len + transcript.len()));
    for field in [DSI_ISK, sid, k] {
        push_len_prefixed(&mut input, field);
    }
    input.extend_from_slice(transcript);
    sha512(&input)
}

/// Draft section 10.4: `mac_key = H(b"CPaceMac" || sid || ISK)`.
/// Return `None` when `sid` is not [`SID_SIZE`] bytes.
pub fn mac_key(sid: &[u8], isk: &[u8]) -> Option<Zeroizing<[u8; HASH_SIZE]>> {
    if sid.len() != SID_SIZE {
        return None;
    }
    let mut input = Zeroizing::new(Vec::with_capacity(MAC_LABEL.len() + sid.len() + isk.len()));
    input.extend_from_slice(MAC_LABEL);
    input.extend_from_slice(sid);
    input.extend_from_slice(isk);
    Some(sha512(&input))
}

/// Draft section 10.4: `HMAC-SHA512(mac_key, lv_cat(Y, AD))`.
pub fn confirmation_tag(mac_key: &[u8], point: &[u8], ad: &[u8]) -> [u8; TAG_SIZE] {
    let message = lv_cat(&[point, ad]);
    // HMAC accepts a key of any size. A key longer than the block is hashed first.
    let mut mac =
        <Hmac<Sha512> as KeyInit>::new_from_slice(mac_key).expect("HMAC accepts keys of any size");
    mac.update(&message);
    let mut output = mac.finalize().into_bytes();
    let mut tag = [0u8; TAG_SIZE];
    tag.copy_from_slice(&output);
    output.as_mut_slice().zeroize();
    tag
}

/// Derive session keys directly into `keys`, wiping `keys` on failure.
pub(crate) fn derive_session_keys_into(sid: &[u8], isk: &[u8], keys: &mut SessionKeys) -> bool {
    let hkdf = Hkdf::<Sha512>::new(Some(sid), isk);
    let ok = hkdf
        .expand(GUEST_TO_HOST_LABEL, &mut keys.guest_to_host)
        .is_ok()
        && hkdf
            .expand(HOST_TO_GUEST_LABEL, &mut keys.host_to_guest)
            .is_ok();
    if !ok {
        keys.wipe();
    }
    ok
}

/// `DESIGN.md` section 6.5: HKDF-SHA512 with salt `sid`, one 32-byte key for each direction.
/// Return `None` when the key derivation fails.
pub fn derive_session_keys(sid: &[u8], isk: &[u8]) -> Option<SessionKeys> {
    let mut keys = SessionKeys::default();
    derive_session_keys_into(sid, isk, &mut keys).then_some(keys)
}

#[cfg(test)]
mod tests;
