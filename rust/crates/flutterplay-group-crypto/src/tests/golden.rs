//! Golden vectors made by the C++ code (`golden/gen_golden.cpp`, output `golden/handshake.txt`).
//! The Rust code gets the same fixed inputs and shall reproduce every message, key, tag, and frame,
//! and every accept or reject decision of the C++ code.

use std::collections::HashMap;

use super::support::{array, hex, to_hex};
use crate::cpace;
use crate::{AeadChannel, CpaceSession, Error, GroupRole, Parameters, SessionKeys};

const GOLDEN: &str = include_str!("../../golden/handshake.txt");

struct Case {
    name: String,
    values: HashMap<String, String>,
}

impl Case {
    fn text(&self, key: &str) -> &str {
        self.values
            .get(key)
            .unwrap_or_else(|| panic!("{}: missing key {key}", self.name))
    }

    fn bytes(&self, key: &str) -> Vec<u8> {
        hex(self.text(key))
    }

    fn ok(&self, key: &str) -> bool {
        match self.text(key) {
            "ok" => true,
            "fail" => false,
            other => panic!("{}: {key} has the value {other}", self.name),
        }
    }

    fn has(&self, key: &str) -> bool {
        self.values.contains_key(key)
    }
}

fn cases() -> Vec<Case> {
    let mut cases: Vec<Case> = Vec::new();
    for line in GOLDEN.lines().filter(|line| !line.is_empty()) {
        if let Some(name) = line
            .strip_prefix("[case ")
            .and_then(|rest| rest.strip_suffix(']'))
        {
            cases.push(Case {
                name: name.to_string(),
                values: HashMap::new(),
            });
        } else {
            let (key, value) = line.split_once('=').expect("key=value");
            cases
                .last_mut()
                .expect("a case first")
                .values
                .insert(key.to_string(), value.to_string());
        }
    }
    cases
}

fn parameters(case: &Case, role: GroupRole) -> Parameters {
    Parameters {
        role,
        join_key: case
            .text(if role == GroupRole::Guest {
                "guest_join_key"
            } else {
                "host_join_key"
            })
            .to_string(),
        guest_id: case.bytes("guest_id"),
        host_id: case.bytes("host_id"),
        group_id: case.bytes("group_id"),
        sid: case.bytes("sid"),
    }
}

fn keys_of(case: &Case) -> SessionKeys {
    SessionKeys {
        guest_to_host: array(&case.bytes("key_guest_to_host")),
        host_to_guest: array(&case.bytes("key_host_to_guest")),
    }
}

fn channel(case: &Case, role: GroupRole) -> AeadChannel {
    AeadChannel::new(role, keys_of(case))
}

#[test]
fn the_golden_file_has_three_cases() {
    let names: Vec<String> = cases().into_iter().map(|case| case.name).collect();
    assert_eq!(names, ["draft_scalars", "high_scalars", "wrong_join_key"]);
}

#[test]
fn handshake_matches_the_cpp_code() {
    for case in cases() {
        let name = case.name.clone();
        let mut guest = CpaceSession::new(parameters(&case, GroupRole::Guest));
        let mut host = CpaceSession::new(parameters(&case, GroupRole::Host));
        let guest_scalar: [u8; 32] = array(&case.bytes("guest_scalar"));
        let host_scalar: [u8; 32] = array(&case.bytes("host_scalar"));
        let ya = guest
            .create_message_with_fixed_scalar(&guest_scalar)
            .unwrap();
        let yb = host.create_message_with_fixed_scalar(&host_scalar).unwrap();
        assert_eq!(to_hex(&ya), case.text("ya"), "{name} ya");
        assert_eq!(to_hex(&yb), case.text("yb"), "{name} yb");

        // The intermediate values from the building blocks.
        let context = cpace::lv_cat(&[
            &case.bytes("guest_id"),
            &case.bytes("host_id"),
            &case.bytes("group_id"),
            cpace::PROTOCOL_VERSION,
        ]);
        let generator = cpace::calculate_generator(
            case.text("guest_join_key").as_bytes(),
            &context,
            &case.bytes("sid"),
        );
        assert_eq!(
            to_hex(&generator),
            case.text("generator"),
            "{name} generator"
        );
        let k = cpace::scalar_mult_vfy(&guest_scalar, &yb).unwrap();
        assert_eq!(to_hex(&k), case.text("guest_k"), "{name} k");
        let transcript = cpace::transcript_ir(&ya, &[], &yb, &[]);
        assert_eq!(
            to_hex(&transcript),
            case.text("transcript"),
            "{name} transcript"
        );
        let isk = cpace::intermediate_session_key(&case.bytes("sid"), &k, &transcript);
        assert_eq!(to_hex(&*isk), case.text("guest_isk"), "{name} isk");
        let mac_key = cpace::mac_key(&case.bytes("sid"), &*isk).unwrap();
        assert_eq!(
            to_hex(&*mac_key),
            case.text("guest_mac_key"),
            "{name} mac key"
        );

        assert_eq!(
            host.process_peer_message(&ya).is_ok(),
            case.ok("host_process"),
            "{name}"
        );
        assert_eq!(
            guest.process_peer_message(&yb).is_ok(),
            case.ok("guest_process"),
            "{name}"
        );
        let host_tag = host.local_confirmation().unwrap();
        assert_eq!(to_hex(&host_tag), case.text("host_tag"), "{name} host tag");
        let guest_accepts = guest.verify_peer_confirmation(&host_tag);
        assert_eq!(
            guest_accepts.is_ok(),
            case.ok("guest_verify_host_tag"),
            "{name}"
        );
        if !case.ok("guest_verify_host_tag") {
            assert_eq!(case.text("guest_error"), "confirmation_failed");
            assert_eq!(guest_accepts, Err(Error::ConfirmationFailed));
            // The C++ code returns an empty array here. The Rust code returns no value.
            assert_eq!(case.text("guest_tag_after_failure"), "");
            assert!(guest.local_confirmation().is_none(), "{name}");
            assert!(!case.has("guest_tag"));
            continue;
        }
        let guest_tag = guest.local_confirmation().unwrap();
        assert_eq!(
            to_hex(&guest_tag),
            case.text("guest_tag"),
            "{name} guest tag"
        );
        assert_eq!(
            host.verify_peer_confirmation(&guest_tag).is_ok(),
            case.ok("host_verify_guest_tag"),
            "{name}"
        );

        let guest_keys = guest.take_session_keys().unwrap();
        let host_keys = host.take_session_keys().unwrap();
        assert_eq!(
            to_hex(&guest_keys.guest_to_host),
            case.text("key_guest_to_host"),
            "{name}"
        );
        assert_eq!(
            to_hex(&guest_keys.host_to_guest),
            case.text("key_host_to_guest"),
            "{name}"
        );
        assert_eq!(
            guest_keys.guest_to_host == host_keys.guest_to_host
                && guest_keys.host_to_guest == host_keys.host_to_guest,
            case.ok("host_keys_equal"),
            "{name}"
        );
    }
}

#[test]
fn frames_match_the_cpp_code() {
    for case in cases().iter().filter(|case| case.has("key_guest_to_host")) {
        let name = &case.name;
        let mut sender = channel(case, GroupRole::Guest);
        let mut host_sender = channel(case, GroupRole::Host);
        for (index, key) in ["frame_g2h_0", "frame_g2h_1", "frame_g2h_2"]
            .into_iter()
            .enumerate()
        {
            let plain = case.bytes(&format!("plain_g2h_{index}"));
            assert_eq!(
                to_hex(&sender.seal(&plain).unwrap()),
                case.text(key),
                "{name} {key}"
            );
        }
        for (index, key) in ["frame_h2g_0", "frame_h2g_1"].into_iter().enumerate() {
            let plain = case.bytes(&format!("plain_h2g_{index}"));
            assert_eq!(
                to_hex(&host_sender.seal(&plain).unwrap()),
                case.text(key),
                "{name} {key}"
            );
        }
    }
}

#[test]
fn rust_opens_the_frames_of_the_cpp_code() {
    for case in cases().iter().filter(|case| case.has("key_guest_to_host")) {
        let name = &case.name;
        let mut receiver = channel(case, GroupRole::Host);
        let in_order = (0..3).all(|index| {
            receiver.open(&case.bytes(&format!("frame_g2h_{index}")))
                == Some(case.bytes(&format!("plain_g2h_{index}")))
        });
        assert_eq!(in_order, case.ok("open_g2h_in_order"), "{name}");
        let mut guest_receiver = channel(case, GroupRole::Guest);
        let in_order = (0..2).all(|index| {
            guest_receiver.open(&case.bytes(&format!("frame_h2g_{index}")))
                == Some(case.bytes(&format!("plain_h2g_{index}")))
        });
        assert_eq!(in_order, case.ok("open_h2g_in_order"), "{name}");
    }
}

#[test]
fn rejections_match_the_cpp_code() {
    for case in cases().iter().filter(|case| case.has("key_guest_to_host")) {
        let name = &case.name;
        let frame0 = case.bytes("frame_g2h_0");
        let frame1 = case.bytes("frame_g2h_1");

        // A lost frame: the frame with the counter 1 arrives first.
        let mut channel_a = channel(case, GroupRole::Host);
        assert_eq!(
            channel_a.open(&frame1).is_some(),
            case.ok("reject_wrong_counter"),
            "{name}"
        );
        assert_eq!(
            channel_a.has_failed(),
            case.ok("channel_failed_after_wrong_counter"),
            "{name}"
        );
        assert_eq!(
            channel_a.open(&frame0).is_some(),
            case.ok("open_right_frame_after_failure"),
            "{name}"
        );

        // A tampered tag. The tampered frame is the same bytes as the C++ frame.
        let mut tampered = frame0.clone();
        *tampered.last_mut().unwrap() ^= 1;
        assert_eq!(
            to_hex(&tampered),
            case.text("frame_g2h_0_tampered"),
            "{name}"
        );
        let mut channel_b = channel(case, GroupRole::Host);
        assert_eq!(
            channel_b.open(&tampered).is_some(),
            case.ok("reject_tampered_tag"),
            "{name}"
        );

        // A replayed counter.
        let mut channel_c = channel(case, GroupRole::Host);
        assert_eq!(
            channel_c.open(&frame0).is_some(),
            case.ok("replay_first"),
            "{name}"
        );
        assert_eq!(
            channel_c.open(&frame0).is_some(),
            case.ok("replay_second"),
            "{name}"
        );

        // A reflected frame.
        let mut channel_d = channel(case, GroupRole::Guest);
        assert_eq!(
            channel_d.open(&frame0).is_some(),
            case.ok("reject_reflection"),
            "{name}"
        );
    }
}
