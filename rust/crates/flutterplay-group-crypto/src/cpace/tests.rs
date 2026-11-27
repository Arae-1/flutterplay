//! Port of `tst_cpace.cpp`: vectors from draft-irtf-cfrg-cpace-21, Appendix A and Appendix B.3 (ristretto255, SHA-512).
//! The values were compared with the text of the draft (see the commit message).

use sha2::{Digest, Sha512};

use super::*;
use crate::tests::support::{hex, range};

// Appendix B.3.1 to B.3.5.
fn prs() -> Vec<u8> {
    b"Password".to_vec()
}
fn ci() -> Vec<u8> {
    hex("0b415f696e69746961746f720b425f726573706f6e646572")
}
fn sid() -> Vec<u8> {
    hex("7e4b4791d6a8ef019b936c79fb7f2c57")
}
const ADA: &[u8] = b"ADa";
const ADB: &[u8] = b"ADb";
/// The scalar ya of the draft (little endian).
fn ya() -> Vec<u8> {
    hex("da3d23700a9e5699258aef94dc060dfda5ebb61f02a5ea77fad53f4ff0976d08")
}
/// The scalar yb of the draft (little endian).
fn yb() -> Vec<u8> {
    hex("d2316b454718c35362d83d69df6320f38578ed5984651435e2949762d900b80d")
}
fn generator() -> Vec<u8> {
    hex("222b6b195fe84b1652badb6f6a3ae3d24341e7306967f0b8115b40d5698c7e56")
}
/// The message Ya.
fn message_a() -> Vec<u8> {
    hex("d6bac480f2c386c394efc7c47adb9925dcd2630b64f240c50f8d0eec482b9157")
}
/// The message Yb.
fn message_b() -> Vec<u8> {
    hex("3ea7e0b19560d7c0b0f5734f63b955286dfa8232b5ebe63324e2d9e7433f7258")
}
fn secret_point() -> Vec<u8> {
    hex("80b69a8a76457ab6a4d7f887a4bf6b55a2f80ac19c333f917a05fc9887c8b40f")
}

#[test]
fn prepend_len_vectors() {
    // Appendix A.1.2.
    assert_eq!(prepend_len(b""), hex("00"));
    assert_eq!(prepend_len(b"1234"), hex("0431323334"));
    assert_eq!(prepend_len(&range(127)), [hex("7f"), range(127)].concat());
    assert_eq!(prepend_len(&range(128)), [hex("8001"), range(128)].concat());
}

#[test]
fn prepend_len_uses_leb128_for_long_input() {
    let data = vec![0u8; 16_384];
    // 16384 = 0b100_0000_0000_0000 gives 0x80 0x80 0x01.
    assert_eq!(&prepend_len(&data)[..3], &[0x80, 0x80, 0x01]);
}

#[test]
fn lv_cat_vector() {
    // Appendix A.1.4.
    assert_eq!(
        lv_cat(&[b"1234", b"5", b"", b"678"]),
        hex("043132333401350003363738")
    );
}

#[test]
fn transcript_ir_vectors() {
    // Appendix A.3.5.
    assert_eq!(
        transcript_ir(b"123", b"PartyA", b"234", b"PartyB"),
        hex("03313233065061727479410332333406506172747942")
    );
    assert_eq!(
        transcript_ir(b"3456", b"PartyA", b"2345", b"PartyB"),
        hex("043334353606506172747941043233343506506172747942")
    );
}

#[test]
fn generator_string_vector() {
    let expected = hex("11435061636552697374726574746f3235350850617373776f726464\
         00000000000000000000000000000000000000000000000000000000\
         00000000000000000000000000000000000000000000000000000000\
         00000000000000000000000000000000000000000000000000000000\
         00000000000000000000000000000000180b415f696e69746961746f\
         720b425f726573706f6e646572107e4b4791d6a8ef019b936c79fb7f\
         2c57");
    assert_eq!(expected.len(), 170);
    assert_eq!(
        generator_string(b"CPaceRistretto255", &prs(), &ci(), &sid(), HASH_BLOCK_SIZE),
        expected
    );
}

#[test]
fn generator_hash_vector() {
    let input = generator_string(b"CPaceRistretto255", &prs(), &ci(), &sid(), HASH_BLOCK_SIZE);
    let hash = Sha512::digest(&input);
    assert_eq!(
        hash.as_slice(),
        hex("da6d3ddc8802fca9058755ffd3ebde08a9c2c74945901a258482a288\
             b6663af06bf645c93cd1c51512307199c80e84908916d983b34af772\
             05f90851a657ee27")
    );
}

/// The element derivation of the draft equals `RistrettoPoint::from_uniform_bytes` of the crate.
#[test]
fn generator_vector() {
    assert_eq!(
        calculate_generator(&prs(), &ci(), &sid()).to_vec(),
        generator()
    );
}

#[test]
fn message_vectors() {
    assert_eq!(
        scalar_mult_vfy(&ya(), &generator()).unwrap().to_vec(),
        message_a()
    );
    assert_eq!(
        scalar_mult_vfy(&yb(), &generator()).unwrap().to_vec(),
        message_b()
    );
}

#[test]
fn secret_point_vectors() {
    assert_eq!(
        scalar_mult_vfy(&ya(), &message_b()).unwrap().to_vec(),
        secret_point()
    );
    assert_eq!(
        scalar_mult_vfy(&yb(), &message_a()).unwrap().to_vec(),
        secret_point()
    );
}

#[test]
fn transcript_vector() {
    let expected = hex("20d6bac480f2c386c394efc7c47adb9925dcd2630b64f240c50f8d0e\
         ec482b915703414461203ea7e0b19560d7c0b0f5734f63b955286dfa\
         8232b5ebe63324e2d9e7433f725803414462");
    assert_eq!(
        transcript_ir(&message_a(), ADA, &message_b(), ADB),
        expected
    );
}

#[test]
fn isk_input_vector() {
    let expected = hex("15435061636552697374726574746f3235355f49534b107e4b4791d6\
         a8ef019b936c79fb7f2c572080b69a8a76457ab6a4d7f887a4bf6b55\
         a2f80ac19c333f917a05fc9887c8b40f20d6bac480f2c386c394efc7\
         c47adb9925dcd2630b64f240c50f8d0eec482b915703414461203ea7\
         e0b19560d7c0b0f5734f63b955286dfa8232b5ebe63324e2d9e7433f\
         725803414462");
    let input = [
        lv_cat(&[b"CPaceRistretto255_ISK", &sid(), &secret_point()]),
        transcript_ir(&message_a(), ADA, &message_b(), ADB),
    ]
    .concat();
    assert_eq!(input.len(), 146);
    assert_eq!(input, expected);
}

#[test]
fn isk_vector() {
    let transcript = transcript_ir(&message_a(), ADA, &message_b(), ADB);
    let isk = intermediate_session_key(&sid(), &secret_point(), &transcript);
    assert_eq!(
        isk.to_vec(),
        hex("b69effbf61b51d56401c0f65601abe428de8206feaaf0e32198896dc\
             ae7b35cd2b38950a39dfd5d4a79164614c2984f7daa460b588c1e80c\
             3fa2068af7900447")
    );
}

/// Appendix B.3.10.
#[test]
fn scalar_mult_valid() {
    let s = hex("7cd0e075fa7955ba52c02759a6c90dbbfc10e6d40aea8d283e407d88cf538a05");
    let x = hex("2c3c6b8c4f3800e7aef6864025b4ed79bd599117e427c41bd47d93d654b4a51c");
    assert_eq!(
        scalar_mult_vfy(&s, &x).unwrap().to_vec(),
        hex("7c13645fe790a468f62c39beb7388e541d8405d1ade69d1778c5fe3e7f6b600e")
    );
}

/// Appendix B.3.11: both inputs shall give no result. The protocol shall abort.
#[test]
fn invalid_inputs() {
    let s = hex("7cd0e075fa7955ba52c02759a6c90dbbfc10e6d40aea8d283e407d88cf538a05");
    let invalid = hex("2b3c6b8c4f3800e7aef6864025b4ed79bd599117e427c41bd47d93d654b4a51c");
    let identity = [0u8; POINT_SIZE];

    assert!(scalar_mult_vfy(&s, &invalid).is_none());
    assert!(scalar_mult_vfy(&s, &identity).is_none());
    assert!(!is_acceptable_point(&invalid));
    assert!(!is_acceptable_point(&identity));
    assert!(is_acceptable_point(&message_a()));
    assert!(!is_acceptable_point(&message_a()[..31]));
    assert!(!is_acceptable_point(&[0xff; POINT_SIZE]));
}

#[test]
fn scalar_mult_rejects_wrong_sizes() {
    assert!(scalar_mult_vfy(&ya()[..31], &generator()).is_none());
    assert!(scalar_mult_vfy(&[ya(), vec![0]].concat(), &generator()).is_none());
    assert!(scalar_mult_vfy(&ya(), &generator()[..31]).is_none());
    assert!(scalar_mult_vfy(&ya(), &[]).is_none());
}

#[test]
fn zero_scalar_gives_no_result() {
    assert!(scalar_mult_vfy(&[0u8; SCALAR_SIZE], &generator()).is_none());
}

#[test]
fn tags_are_distinct_and_repeatable() {
    let key = mac_key(&sid(), b"isk").unwrap();
    assert_eq!(key.len(), 64);
    let tag_a = confirmation_tag(&*key, &message_a(), &[]);
    let tag_b = confirmation_tag(&*key, &message_b(), &[]);
    assert_eq!(tag_a.len(), TAG_SIZE);
    assert_ne!(tag_a, tag_b);
    assert_eq!(confirmation_tag(&*key, &message_a(), &[]), tag_a);
}

#[test]
fn mac_key_rejects_non_16_byte_sid() {
    assert!(mac_key(&[], b"isk").is_none());
    assert!(mac_key(&[0u8; 15], b"isk").is_none());
    assert!(mac_key(&[0u8; 17], b"isk").is_none());
    assert!(mac_key(&[0u8; 16], b"isk").is_some());
}

#[test]
fn pinned_golden_tags_and_hkdf_keys() {
    // Pinned vectors from `golden/handshake.txt` (`draft_scalars` and `high_scalars`).
    let draft_isk = hex(
        "6e3911e5c9abdfe0982e63c8cf9e02e35341c40d6aabf1daea044bbb4d5228a3\
         a1575d63309b37100e42d84b1bf56d43606495d86fdcb3cedf1c5343d6d4c866",
    );
    let draft_ya = hex("76ac4e562a9f0b8d2dcaf896b36ce232393a56895bf9da15c3a68521631f6f12");
    let draft_yb = hex("cadd6e5f4d755d819af1423ff4f222c77aedd04dfbff36058a92473e142d504d");
    let draft_mac = mac_key(&sid(), &draft_isk).unwrap();
    assert_eq!(
        draft_mac.as_slice(),
        hex(
            "5c15d6ba3f76b9ba52f5eab5b86f1f39a42be862954dfe40f5cf84ee58ec5997\
             289888f8f449eb1b75139663b754f9536ca170dd770574ec3db67463058be533"
        )
    );
    assert_eq!(
        confirmation_tag(&*draft_mac, &draft_yb, &[]).as_slice(),
        hex(
            "b2e68a12aa2b46f80fa3790df62cabac5089ce553072a81e3806bf7b320f1891\
             3131f054425e9efdd82d1aabd83602b869f79f9038a4995169d1b6c4f922381c"
        )
    );
    assert_eq!(
        confirmation_tag(&*draft_mac, &draft_ya, &[]).as_slice(),
        hex(
            "a184ccdfb7e3f85513d3262e2f65555e0958edc73d2e50ddd2269c0b29717c66\
             efa56c812a7483afbe35b64f96605afd669724f291ca4861475562554d4a9127"
        )
    );
    let draft_keys = derive_session_keys(&sid(), &draft_isk).unwrap();
    assert_eq!(
        draft_keys.guest_to_host.as_slice(),
        hex("cbf91144f1cf6d5e0174b88e26ca9da6c156b6d707a4310c52317423ab3da1b9")
    );
    assert_eq!(
        draft_keys.host_to_guest.as_slice(),
        hex("0b1f1ceeab44e7e5f7d0097d51cb090fd6f30b848c9b1251ccfa53bb82943e80")
    );

    let high_sid = hex("aaadb0b3b6b9bcbfc2c5c8cbced1d4d7");
    let high_isk = hex(
        "edb74790ac8c81e7b27ce652df28371959e68b6f6e541d26a2b1debcb11ab0ff\
         0b9a7fd3bc96a9e4318e2afb1d5807ce174f2f39c41076b74652be30356e4c76",
    );
    let high_ya = hex("220f3426ed3cae91e1cd70b61085e6949c9e7bb04d7bca2e39f22de079314505");
    let high_yb = hex("fa7f357d42a9bb53eac6e1b485d96617e615c8504e9c2f7b67660ffb2e215135");
    let high_mac = mac_key(&high_sid, &high_isk).unwrap();
    assert_eq!(
        confirmation_tag(&*high_mac, &high_yb, &[]).as_slice(),
        hex(
            "5e9509247ad07c1a1d726ea10689bb74348d0221ec3a41e0cf7d1945a79f7cec\
             04cdf3d77e435057b18ccef727293163975704162a3706a177688011e5f75347"
        )
    );
    assert_eq!(
        confirmation_tag(&*high_mac, &high_ya, &[]).as_slice(),
        hex(
            "546c5e0cefdc4d37016de05283291abd62f217e7e50ceea8a8a69b81ca54cb26\
             066f8ec8ab96121315d08dde3c4351de31e006219c2b6ec126bc58c78607451e"
        )
    );
    let high_keys = derive_session_keys(&high_sid, &high_isk).unwrap();
    assert_eq!(
        high_keys.guest_to_host.as_slice(),
        hex("4f5626bde0511f530f37bc3515e5d3b45e7f842561b3a99f845ab9124b15ea2a")
    );
    assert_eq!(
        high_keys.host_to_guest.as_slice(),
        hex("7c249ce37c7471201c0b5530d74d024e990ad4029917834b5cb20699737c7b13")
    );
}

/// The draft has no vector for the tag. Compare the tag with HMAC-SHA512 computed from its definition.
#[test]
fn confirmation_tag_is_hmac_sha512() {
    let key = [0x0bu8; 64];
    let message = lv_cat(&[&message_a(), &[]]);
    // HMAC(K, m) = H((K ^ opad) || H((K ^ ipad) || m)) with the key padded to the 128-byte block.
    let mut inner = vec![0x36u8; 128];
    let mut outer = vec![0x5cu8; 128];
    for (index, byte) in key.iter().enumerate() {
        inner[index] ^= byte;
        outer[index] ^= byte;
    }
    let inner_hash = Sha512::digest([inner, message].concat());
    let expected = Sha512::digest([outer, inner_hash.to_vec()].concat());
    assert_eq!(
        confirmation_tag(&key, &message_a(), &[]).to_vec(),
        expected.to_vec()
    );
}

#[test]
fn session_keys_differ_per_direction_and_sid() {
    let isk = [b'x'; 64];
    let first = derive_session_keys(&sid(), &isk).unwrap();
    let second = derive_session_keys(&sid(), &isk).unwrap();
    let other = derive_session_keys(&[b'y'; 16], &isk).unwrap();
    assert_ne!(first.guest_to_host, first.host_to_guest);
    assert_eq!(first.guest_to_host, second.guest_to_host);
    assert_eq!(first.host_to_guest, second.host_to_guest);
    assert_ne!(first.guest_to_host, other.guest_to_host);
}

/// A fixed value of the key schedule (HKDF-SHA512, salt sid, the two labels), made with the C++ code.
#[test]
fn key_schedule_labels() {
    let isk = hex("b69effbf61b51d56401c0f65601abe428de8206feaaf0e32198896dc\
         ae7b35cd2b38950a39dfd5d4a79164614c2984f7daa460b588c1e80c\
         3fa2068af7900447");
    let keys = derive_session_keys(&sid(), &isk).unwrap();
    // HKDF-Extract and Expand from the definition (RFC 5869) with HMAC-SHA512.
    let prk = hmac_sha512(&sid(), &isk);
    let expected_g2h = hmac_sha512(
        &prk,
        &[b"flutterplay/4 guest-to-host".as_slice(), &[1]].concat(),
    );
    let expected_h2g = hmac_sha512(
        &prk,
        &[b"flutterplay/4 host-to-guest".as_slice(), &[1]].concat(),
    );
    assert_eq!(keys.guest_to_host[..], expected_g2h[..32]);
    assert_eq!(keys.host_to_guest[..], expected_h2g[..32]);
}

fn hmac_sha512(key: &[u8], message: &[u8]) -> Vec<u8> {
    let mut block = [0u8; 128];
    block[..key.len()].copy_from_slice(key);
    let inner: Vec<u8> = block
        .iter()
        .map(|byte| byte ^ 0x36)
        .chain(message.iter().copied())
        .collect();
    let outer: Vec<u8> = block
        .iter()
        .map(|byte| byte ^ 0x5c)
        .chain(Sha512::digest(&inner).iter().copied())
        .collect();
    Sha512::digest(&outer).to_vec()
}
