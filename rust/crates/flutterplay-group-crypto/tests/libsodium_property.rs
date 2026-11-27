//! Property tests against libsodium (`libsodium-sys-stable`, a dev-dependency only).
//! The C++ code uses libsodium, so equal results mean that the Rust code and the C++ code agree.
//! Each test runs 10 000 random cases with a fixed seed, so a run is repeatable.
//! This file holds the only unsafe code of the test suite: the calls of the C functions of libsodium.
//! The crate itself has `#![forbid(unsafe_code)]`.

#![allow(dead_code)]

use flutterplay_group_crypto::cpace::{self, POINT_SIZE, TAG_SIZE};
use flutterplay_group_crypto::{AeadChannel, GroupRole, SessionKeys};

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// SplitMix64. The tests use a fixed seed, so a run is repeatable.
pub struct TestRng(u64);

impl TestRng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub fn fill(&mut self, buffer: &mut [u8]) {
        for chunk in buffer.chunks_mut(8) {
            let word = self.next_u64().to_le_bytes();
            chunk.copy_from_slice(&word[..chunk.len()]);
        }
    }

    pub fn bytes(&mut self, count: usize) -> Vec<u8> {
        let mut buffer = vec![0u8; count];
        self.fill(&mut buffer);
        buffer
    }

    pub fn array<const N: usize>(&mut self) -> [u8; N] {
        let mut buffer = [0u8; N];
        self.fill(&mut buffer);
        buffer
    }

    /// A value below `limit`.
    pub fn bytes_upto(&mut self, limit: usize) -> Vec<u8> {
        let count = self.below(limit);
        self.bytes(count)
    }

    /// A value below `limit`.
    pub fn below(&mut self, limit: usize) -> usize {
        (self.next_u64() % limit as u64) as usize
    }
}

const CASES: usize = 10_000;

fn init() {
    // SAFETY: sodium_init has no preconditions and is safe to call more than once.
    assert!(unsafe { libsodium_sys::sodium_init() } >= 0);
}

fn sodium_sha512(input: &[u8]) -> [u8; 64] {
    let mut out = [0u8; 64];
    // SAFETY: the output has 64 bytes. The input pointer and length come from one slice.
    unsafe {
        libsodium_sys::crypto_hash_sha512(out.as_mut_ptr(), input.as_ptr(), input.len() as u64)
    };
    out
}

fn sodium_hmac_sha512(key: &[u8], message: &[u8]) -> [u8; 64] {
    let mut out = [0u8; 64];
    // SAFETY: the state is plain data that init fills. The pointers and lengths come from slices.
    unsafe {
        let mut state: libsodium_sys::crypto_auth_hmacsha512_state = std::mem::zeroed();
        libsodium_sys::crypto_auth_hmacsha512_init(&mut state, key.as_ptr(), key.len());
        libsodium_sys::crypto_auth_hmacsha512_update(
            &mut state,
            message.as_ptr(),
            message.len() as u64,
        );
        libsodium_sys::crypto_auth_hmacsha512_final(&mut state, out.as_mut_ptr());
    }
    out
}

fn sodium_from_hash(hash: &[u8; 64]) -> Option<[u8; 32]> {
    let mut point = [0u8; 32];
    // SAFETY: the output has 32 bytes and the input has 64 bytes.
    let status = unsafe {
        libsodium_sys::crypto_core_ristretto255_from_hash(point.as_mut_ptr(), hash.as_ptr())
    };
    (status == 0).then_some(point)
}

/// `crypto_scalarmult_ristretto255` as the C++ code uses it: `None` for an invalid point or an identity result.
fn sodium_scalar_mult(scalar: &[u8; 32], point: &[u8; 32]) -> Option<[u8; 32]> {
    let mut result = [0u8; 32];
    // SAFETY: every pointer has 32 readable or writable bytes.
    let status = unsafe {
        libsodium_sys::crypto_scalarmult_ristretto255(
            result.as_mut_ptr(),
            scalar.as_ptr(),
            point.as_ptr(),
        )
    };
    (status == 0).then_some(result)
}

fn sodium_is_acceptable(point: &[u8; 32]) -> bool {
    // SAFETY: the pointer has 32 readable bytes.
    let valid =
        unsafe { libsodium_sys::crypto_core_ristretto255_is_valid_point(point.as_ptr()) } == 1;
    valid && point.iter().any(|&byte| byte != 0)
}

fn sodium_hkdf(salt: &[u8], ikm: &[u8], info: &[u8]) -> [u8; 32] {
    let mut prk = [0u8; 64];
    let mut out = [0u8; 32];
    // SAFETY: prk has 64 bytes (crypto_kdf_hkdf_sha512_KEYBYTES). The other pointers and lengths come from slices.
    unsafe {
        assert_eq!(
            libsodium_sys::crypto_kdf_hkdf_sha512_extract(
                prk.as_mut_ptr(),
                salt.as_ptr(),
                salt.len(),
                ikm.as_ptr(),
                ikm.len()
            ),
            0
        );
        assert_eq!(
            libsodium_sys::crypto_kdf_hkdf_sha512_expand(
                out.as_mut_ptr(),
                out.len(),
                info.as_ptr().cast(),
                info.len(),
                prk.as_ptr()
            ),
            0
        );
    }
    out
}

fn nonce_of(counter: u64) -> [u8; 24] {
    let mut nonce = [0u8; 24];
    nonce[..8].copy_from_slice(&counter.to_le_bytes());
    nonce
}

fn sodium_seal(key: &[u8; 32], counter: u64, aad: &[u8], plain: &[u8]) -> Vec<u8> {
    let mut frame = vec![0u8; plain.len() + 16];
    let mut length: u64 = 0;
    let nonce = nonce_of(counter);
    // SAFETY: the output has plain.len() + 16 bytes. The nonce has 24 bytes and the key has 32 bytes.
    unsafe {
        libsodium_sys::crypto_aead_xchacha20poly1305_ietf_encrypt(
            frame.as_mut_ptr(),
            &mut length,
            plain.as_ptr(),
            plain.len() as u64,
            aad.as_ptr(),
            aad.len() as u64,
            std::ptr::null(),
            nonce.as_ptr(),
            key.as_ptr(),
        );
    }
    assert_eq!(length as usize, frame.len());
    frame
}

fn sodium_open(key: &[u8; 32], counter: u64, aad: &[u8], frame: &[u8]) -> Option<Vec<u8>> {
    if frame.len() < 16 {
        return None;
    }
    let mut plain = vec![0u8; frame.len() - 16];
    let mut length: u64 = 0;
    let nonce = nonce_of(counter);
    // SAFETY: the output has frame.len() - 16 bytes. The nonce has 24 bytes and the key has 32 bytes.
    let status = unsafe {
        libsodium_sys::crypto_aead_xchacha20poly1305_ietf_decrypt(
            plain.as_mut_ptr(),
            &mut length,
            std::ptr::null_mut(),
            frame.as_ptr(),
            frame.len() as u64,
            aad.as_ptr(),
            aad.len() as u64,
            nonce.as_ptr(),
            key.as_ptr(),
        )
    };
    (status == 0).then_some(plain)
}

/// A valid point made by libsodium, from random bytes.
fn random_valid_point(rng: &mut TestRng) -> [u8; 32] {
    let hash: [u8; 64] = rng.array();
    sodium_from_hash(&hash).expect("from_hash always works")
}

#[test]
fn scalar_mult_and_point_validation_match_libsodium() {
    init();
    let mut rng = TestRng::new(1);
    let (mut valid_seen, mut invalid_seen) = (0, 0);
    for case in 0..CASES {
        let scalar: [u8; 32] = rng.array();
        let point: [u8; 32] = match case % 4 {
            0 | 1 => random_valid_point(&mut rng),
            // A valid point with one flipped bit: mostly invalid, sometimes valid.
            2 => {
                let mut point = random_valid_point(&mut rng);
                point[rng.below(32)] ^= 1 << rng.below(8);
                point
            }
            _ => rng.array(),
        };
        let expected = sodium_scalar_mult(&scalar, &point);
        assert_eq!(
            cpace::scalar_mult_vfy(&scalar, &point),
            expected,
            "case {case}: scalar {} point {}",
            to_hex(&scalar),
            to_hex(&point)
        );
        assert_eq!(
            cpace::is_acceptable_point(&point),
            sodium_is_acceptable(&point),
            "case {case}: point {}",
            to_hex(&point)
        );
        if expected.is_some() {
            valid_seen += 1
        } else {
            invalid_seen += 1
        }
    }
    // The test shall cover both outcomes.
    assert!(
        valid_seen > 4000 && invalid_seen > 1000,
        "{valid_seen} {invalid_seen}"
    );
}

#[test]
fn scalar_mult_edge_scalars_match_libsodium() {
    init();
    let mut rng = TestRng::new(2);
    let mut edge: Vec<[u8; 32]> = vec![[0; 32], [0xff; 32], [0x80; 32]];
    let mut one = [0u8; 32];
    one[0] = 1;
    edge.push(one);
    // The group order L and its neighbours (little endian).
    let order: [u8; 32] = [
        0xed, 0xd3, 0xf5, 0x5c, 0x1a, 0x63, 0x12, 0x58, 0xd6, 0x9c, 0xf7, 0xa2, 0xde, 0xf9, 0xde,
        0x14, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x10,
    ];
    edge.push(order);
    let mut order_minus_one = order;
    order_minus_one[0] -= 1;
    edge.push(order_minus_one);
    let mut order_plus_one = order;
    order_plus_one[0] += 1;
    edge.push(order_plus_one);
    // The top bit and the bit below it.
    let mut high = [0xffu8; 32];
    high[31] = 0x7f;
    edge.push(high);
    for scalar in edge {
        for _ in 0..50 {
            let point = random_valid_point(&mut rng);
            assert_eq!(
                cpace::scalar_mult_vfy(&scalar, &point),
                sodium_scalar_mult(&scalar, &point),
                "scalar {}",
                to_hex(&scalar)
            );
        }
    }
}

#[test]
fn generator_matches_libsodium() {
    init();
    let mut rng = TestRng::new(3);
    const ALPHABET: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    for case in 0..CASES {
        let prs: Vec<u8> = (0..6)
            .map(|_| ALPHABET[rng.below(ALPHABET.len())])
            .collect();
        let ci = rng.bytes_upto(120);
        let sid = rng.bytes(16);
        let input = cpace::generator_string(
            b"CPaceRistretto255",
            &prs,
            &ci,
            &sid,
            cpace::HASH_BLOCK_SIZE,
        );
        let expected = sodium_from_hash(&sodium_sha512(&input)).unwrap();
        assert_eq!(
            cpace::calculate_generator(&prs, &ci, &sid),
            expected,
            "case {case}"
        );
    }
}

#[test]
fn cpace_exchange_and_key_schedule_match_libsodium() {
    init();
    let mut rng = TestRng::new(4);
    for case in 0..CASES {
        let prs = rng.bytes(6);
        let ci = cpace::lv_cat(&[
            &rng.bytes(16),
            &rng.bytes(16),
            &rng.bytes(16),
            cpace::PROTOCOL_VERSION,
        ]);
        let sid = rng.bytes(16);
        let generator_input = cpace::generator_string(
            b"CPaceRistretto255",
            &prs,
            &ci,
            &sid,
            cpace::HASH_BLOCK_SIZE,
        );
        let generator = sodium_from_hash(&sodium_sha512(&generator_input)).unwrap();
        assert_eq!(cpace::calculate_generator(&prs, &ci, &sid), generator);

        // Both sides, with random scalars.
        let (a, b): ([u8; 32], [u8; 32]) = (rng.array(), rng.array());
        let ya = sodium_scalar_mult(&a, &generator).unwrap();
        let yb = sodium_scalar_mult(&b, &generator).unwrap();
        assert_eq!(cpace::scalar_mult_vfy(&a, &generator), Some(ya));
        assert_eq!(cpace::scalar_mult_vfy(&b, &generator), Some(yb));
        let k_guest = sodium_scalar_mult(&a, &yb).unwrap();
        let k_host = sodium_scalar_mult(&b, &ya).unwrap();
        assert_eq!(k_guest, k_host, "the shared secret of libsodium");
        assert_eq!(
            cpace::scalar_mult_vfy(&a, &yb),
            Some(k_guest),
            "case {case}"
        );
        assert_eq!(
            cpace::scalar_mult_vfy(&b, &ya),
            Some(k_guest),
            "case {case}"
        );

        // ISK, MAC key, tags.
        let transcript = cpace::transcript_ir(&ya, &[], &yb, &[]);
        let isk_input = [
            cpace::lv_cat(&[b"CPaceRistretto255_ISK", &sid, &k_guest]),
            transcript.clone(),
        ]
        .concat();
        let isk = sodium_sha512(&isk_input);
        assert_eq!(
            *cpace::intermediate_session_key(&sid, &k_guest, &transcript),
            isk
        );
        let mac_key = sodium_sha512(&[b"CPaceMac".as_slice(), &sid, &isk].concat());
        assert_eq!(*cpace::mac_key(&sid, &isk).unwrap(), mac_key);
        for point in [ya, yb] {
            let expected = sodium_hmac_sha512(&mac_key, &cpace::lv_cat(&[&point, &[]]));
            assert_eq!(cpace::confirmation_tag(&mac_key, &point, &[]), expected);
        }

        // The session keys.
        let keys = cpace::derive_session_keys(&sid, &isk).unwrap();
        assert_eq!(
            keys.guest_to_host,
            sodium_hkdf(&sid, &isk, b"flutterplay/4 guest-to-host")
        );
        assert_eq!(
            keys.host_to_guest,
            sodium_hkdf(&sid, &isk, b"flutterplay/4 host-to-guest")
        );
    }
}

#[test]
fn hkdf_with_random_lengths_matches_libsodium() {
    init();
    let mut rng = TestRng::new(5);
    for case in 0..CASES {
        let sid = rng.bytes_upto(80);
        let isk = rng.bytes_upto(200);
        let keys = cpace::derive_session_keys(&sid, &isk).unwrap();
        assert_eq!(
            keys.guest_to_host,
            sodium_hkdf(&sid, &isk, b"flutterplay/4 guest-to-host"),
            "case {case}"
        );
        assert_eq!(
            keys.host_to_guest,
            sodium_hkdf(&sid, &isk, b"flutterplay/4 host-to-guest"),
            "case {case}"
        );
    }
}

#[test]
fn hmac_with_random_lengths_matches_libsodium() {
    init();
    let mut rng = TestRng::new(6);
    for case in 0..CASES {
        // Key sizes below, at, and above the block size of 128 bytes.
        let key = rng.bytes_upto(300);
        let point = rng.bytes_upto(70);
        let ad = rng.bytes_upto(200);
        let expected = sodium_hmac_sha512(&key, &cpace::lv_cat(&[&point, &ad]));
        assert_eq!(
            cpace::confirmation_tag(&key, &point, &ad),
            expected,
            "case {case}"
        );
        assert_eq!(expected.len(), TAG_SIZE);
    }
}

fn aad(label: &[u8]) -> Vec<u8> {
    cpace::lv_cat(&[cpace::PROTOCOL_VERSION, label])
}

#[test]
fn aead_frames_match_libsodium_in_both_directions() {
    init();
    let mut rng = TestRng::new(7);
    let guest_aad = aad(b"guest-to-host");
    let host_aad = aad(b"host-to-guest");
    for case in 0..CASES {
        let keys = SessionKeys {
            guest_to_host: rng.array(),
            host_to_guest: rng.array(),
        };
        let (g2h, h2g) = (keys.guest_to_host, keys.host_to_guest);
        let mut guest = AeadChannel::new(
            GroupRole::Guest,
            SessionKeys {
                guest_to_host: g2h,
                host_to_guest: h2g,
            },
        );
        let mut host = AeadChannel::new(GroupRole::Host, keys);
        for counter in 0..(1 + rng.below(3) as u64) {
            // The sizes cover empty frames, the block borders of ChaCha20 (64 bytes), and longer messages.
            let size =
                [0, 1, 15, 16, 17, 63, 64, 65, 127, 128, 129, 300][rng.below(12)] + rng.below(3);
            let plain = rng.bytes(size);

            // Rust seals, libsodium opens, and the frames are equal.
            let frame = guest.seal(&plain).unwrap();
            assert_eq!(
                frame,
                sodium_seal(&g2h, counter, &guest_aad, &plain),
                "case {case} counter {counter}"
            );
            assert_eq!(
                sodium_open(&g2h, counter, &guest_aad, &frame),
                Some(plain.clone())
            );
            assert_eq!(host.open(&frame), Some(plain.clone()), "case {case}");

            // libsodium seals, Rust opens (the other direction).
            let answer = rng.bytes_upto(100);
            let sodium_frame = sodium_seal(&h2g, counter, &host_aad, &answer);
            assert_eq!(host.seal(&answer).unwrap(), sodium_frame);
            assert_eq!(guest.open(&sodium_frame), Some(answer));
        }
    }
}

#[test]
fn aead_rejects_what_libsodium_rejects() {
    init();
    let mut rng = TestRng::new(8);
    let guest_aad = aad(b"guest-to-host");
    for case in 0..CASES {
        let key: [u8; 32] = rng.array();
        let plain = rng.bytes_upto(100);
        let frame = sodium_seal(&key, 0, &guest_aad, &plain);
        let mut bad = frame.clone();
        let position = rng.below(bad.len());
        bad[position] ^= 1 << rng.below(8);
        let new_host = || {
            AeadChannel::new(
                GroupRole::Host,
                SessionKeys {
                    guest_to_host: key,
                    host_to_guest: [0; 32],
                },
            )
        };
        assert!(sodium_open(&key, 0, &guest_aad, &bad).is_none());
        assert!(new_host().open(&bad).is_none(), "case {case}");
        // A wrong counter: libsodium and Rust both fail.
        assert!(sodium_open(&key, 1, &guest_aad, &frame).is_none());
        let mut late_host = new_host();
        assert!(late_host.open(&frame).is_some());
        assert!(late_host.open(&frame).is_none());
    }
}

#[test]
fn point_size_constant_is_the_size_of_libsodium() {
    init();
    // SAFETY: these functions only return constants.
    unsafe {
        assert_eq!(libsodium_sys::crypto_core_ristretto255_bytes(), POINT_SIZE);
        assert_eq!(libsodium_sys::crypto_core_ristretto255_hashbytes(), 64);
        assert_eq!(
            libsodium_sys::crypto_aead_xchacha20poly1305_ietf_abytes(),
            16
        );
        assert_eq!(
            libsodium_sys::crypto_aead_xchacha20poly1305_ietf_npubbytes(),
            24
        );
    }
}
