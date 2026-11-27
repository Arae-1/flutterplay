// SPDX-License-Identifier: GPL-3.0-or-later
//! Loops with a fixed seed:
//! - `decode(encode(x)) == x` for random messages that obey the limits.
//! - A decoder never panics, for random bytes and for changed bytes of valid messages.
//! - When a decoder accepts bytes, the encoder makes the same fields again (the bytes are the same,
//!   except a flag byte of a clock sync message that is not 0 or 1).

mod common;

use std::fmt::Debug;

use common::{
    KINDS, Lcg, decode_to_dump, mutate, random_bytes_of_kind, random_command, random_hello,
    random_members, random_notice, random_playback, random_probe, random_queue_insert,
    random_result, random_snapshot, random_state_message, random_suggestion_added,
    random_suggestion_removed,
};
use flutterplay_group_wire::frames::{self, HandshakeType};
use flutterplay_group_wire::session::{self, CommandMessage, Snapshot};
use flutterplay_group_wire::sync::{self, StateMessage};
use flutterplay_group_wire::{DecodeError, Text};

const ROUNDS: usize = 400;

fn round_trip<T: PartialEq + Debug>(
    name: &str,
    seed: u32,
    mut make: impl FnMut(&mut Lcg) -> T,
    encode: impl Fn(&T) -> Vec<u8>,
    decode: impl Fn(&[u8]) -> Result<T, DecodeError>,
) {
    let mut rng = Lcg::new(seed);
    for round in 0..ROUNDS {
        let value = make(&mut rng);
        let bytes = encode(&value);
        match decode(&bytes) {
            Ok(back) => assert_eq!(back, value, "{name} round {round}"),
            Err(error) => panic!("{name} round {round}: {error}"),
        }
        // The same bytes again from the decoded value.
        assert_eq!(
            encode(&decode(&bytes).unwrap()),
            bytes,
            "{name} round {round}"
        );
    }
}

#[test]
fn decode_of_encode_gives_the_same_message() {
    round_trip(
        "hello",
        1,
        |r| random_hello(r, true),
        session::encode_hello,
        session::decode_hello,
    );
    round_trip(
        "command",
        2,
        |r| random_command(r, true),
        session::encode_command,
        session::decode_command,
    );
    round_trip(
        "snapshot",
        3,
        |r| random_snapshot(r, true),
        session::encode_snapshot,
        session::decode_snapshot,
    );
    round_trip(
        "queue_insert",
        4,
        |r| random_queue_insert(r, true),
        session::encode_queue_insert,
        session::decode_queue_insert,
    );
    round_trip(
        "playback",
        5,
        random_playback,
        session::encode_playback,
        session::decode_playback,
    );
    round_trip(
        "members",
        6,
        |r| random_members(r, true),
        session::encode_members,
        session::decode_members,
    );
    round_trip(
        "suggestion_added",
        7,
        |r| random_suggestion_added(r, true),
        session::encode_suggestion_added,
        session::decode_suggestion_added,
    );
    round_trip(
        "suggestion_removed",
        8,
        random_suggestion_removed,
        session::encode_suggestion_removed,
        session::decode_suggestion_removed,
    );
    round_trip(
        "notice",
        9,
        |r| random_notice(r, true),
        session::encode_notice,
        session::decode_notice,
    );
    round_trip(
        "probe",
        10,
        |r| random_probe(r, true),
        session::encode_probe,
        session::decode_probe,
    );
    round_trip(
        "result",
        11,
        |r| random_result(r, true),
        session::encode_result,
        session::decode_result,
    );
}

fn same_state(a: &StateMessage, b: &StateMessage) -> bool {
    a.seq == b.seq
        && a.track_id == b.track_id
        && a.position_ns == b.position_ns
        && a.host_time_ns == b.host_time_ns
        && a.playing == b.playing
        && a.speed.to_bits() == b.speed.to_bits()
}

#[test]
fn clock_sync_messages_survive_the_encoding_bit_for_bit() {
    let mut rng = Lcg::new(12);
    for _ in 0..ROUNDS {
        let state = random_state_message(&mut rng);
        let back = sync::decode_state(&sync::encode_state(&state)).unwrap();
        assert!(same_state(&back, &state), "{state:?} gives {back:?}");
    }
    for value in [0, 1, -1, i64::MAX, i64::MIN] {
        let ping = sync::PingMessage { t1: value };
        assert_eq!(sync::decode_ping(&sync::encode_ping(&ping)), Ok(ping));
        let pong = sync::PongMessage {
            t1: value,
            t2: !value,
            t3: value / 2,
        };
        assert_eq!(sync::decode_pong(&sync::encode_pong(&pong)), Ok(pong));
    }
}

#[test]
fn handshake_frames_survive_the_encoding() {
    let mut rng = Lcg::new(13);
    let types = [
        HandshakeType::Join,
        HandshakeType::Hello,
        HandshakeType::Pake,
        HandshakeType::Confirm,
    ];
    for round in 0..ROUNDS {
        let body: Vec<u8> = (0..rng.below(200)).map(|_| rng.below(256) as u8).collect();
        let type_ = types[round % 4];
        let frame = frames::encode_handshake(type_, &body);
        let parsed = frames::decode_handshake(&frame).unwrap();
        assert_eq!((parsed.type_, parsed.body), (type_, body));
    }
}

/// An error for a Snapshot is also an error for the same bytes with a changed group name.
/// The sanitizer does not make a name valid when it changes the name.
#[test]
fn a_group_name_that_the_sanitizer_changes_is_rejected_and_a_clean_name_is_accepted() {
    let mut rng = Lcg::new(14);
    for round in 0..ROUNDS {
        let raw = common::random_text(&mut rng, 250, false);
        let clean = flutterplay_group_wire::name::sanitize_group_name(&raw);
        let snapshot = |name: Text| {
            session::encode_snapshot(&Snapshot {
                state: flutterplay_group_wire::state::GroupState {
                    group_name: name,
                    ..Default::default()
                },
                ..Snapshot::default()
            })
        };
        assert!(
            session::decode_snapshot(&snapshot(clean.clone())).is_ok(),
            "round {round}: a sanitized name must pass"
        );
        let accepted = session::decode_snapshot(&snapshot(raw.clone())).is_ok();
        assert_eq!(accepted, clean.same_text(&raw), "round {round}");
    }
}

#[test]
fn no_decoder_panics_for_random_bytes() {
    let mut rng = Lcg::new(15);
    for kind in KINDS {
        for _ in 0..ROUNDS {
            let length = rng.below(120) as usize;
            let bytes: Vec<u8> = (0..length).map(|_| rng.below(256) as u8).collect();
            let _ = decode_to_dump(kind, &bytes);
        }
        // Counts that are too large for the bytes that follow.
        for count in [
            0x7FFF_FFFEu32,
            0xFFFF_FFFE,
            0xFFFF_FFFF,
            0x8000_0000,
            1 << 20,
        ] {
            let mut bytes = count.to_be_bytes().to_vec();
            bytes.extend([0; 3]);
            let _ = decode_to_dump(kind, &bytes);
            let mut inner = vec![0; 20];
            inner.extend(count.to_be_bytes());
            inner.extend([0; 8]);
            let _ = decode_to_dump(kind, &inner);
        }
    }
}

#[test]
fn no_decoder_panics_for_changed_bytes_and_accepted_bytes_encode_back() {
    let mut rng = Lcg::new(16);
    let mut accepted = 0;
    let mut rejected = 0;
    for kind in KINDS {
        for _ in 0..ROUNDS {
            let valid = rng.below(3) != 0;
            let good = random_bytes_of_kind(kind, &mut rng, valid);
            let mut candidates = vec![good.clone()];
            for _ in 0..6 {
                candidates.push(mutate(&good, &mut rng));
            }
            // Every prefix of a short message.
            if good.len() <= 24 {
                candidates.extend((0..good.len()).map(|n| good[..n].to_vec()));
            }
            for bytes in candidates {
                match decode_to_dump(kind, &bytes) {
                    Ok((dump, canonical)) => {
                        accepted += 1;
                        // The encoder makes the same fields again, and the decoder reads them back.
                        let again = decode_to_dump(kind, &canonical).unwrap();
                        assert_eq!(again.0, dump, "{kind}");
                        if *kind != "state" && *kind != "sanitize" {
                            assert_eq!(canonical, bytes, "{kind}");
                        }
                    }
                    Err(_) => rejected += 1,
                }
            }
        }
    }
    assert!(accepted > 3000, "accepted {accepted}");
    assert!(rejected > 3000, "rejected {rejected}");
}

#[test]
fn a_valid_command_is_accepted_and_the_same_command_with_a_limit_broken_is_not() {
    let mut rng = Lcg::new(17);
    for _ in 0..ROUNDS {
        let message: CommandMessage = random_command(&mut rng, true);
        assert!(session::decode_command(&session::encode_command(&message)).is_ok());
        let mut broken = message.clone();
        broken.command.song.duration_ms = -1;
        assert!(session::decode_command(&session::encode_command(&broken)).is_err());
    }
}
