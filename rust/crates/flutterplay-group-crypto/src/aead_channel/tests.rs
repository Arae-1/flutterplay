//! Port of `tst_aeadchannel.cpp`, plus negative tests.

use super::*;

fn random_keys() -> SessionKeys {
    let mut keys = SessionKeys::default();
    getrandom::fill(&mut keys.guest_to_host).unwrap();
    getrandom::fill(&mut keys.host_to_guest).unwrap();
    keys
}

fn copy_of(keys: &SessionKeys) -> SessionKeys {
    SessionKeys {
        guest_to_host: keys.guest_to_host,
        host_to_guest: keys.host_to_guest,
    }
}

struct Pair {
    guest: AeadChannel,
    host: AeadChannel,
}

impl Pair {
    fn new() -> Self {
        Self::with_keys(&random_keys())
    }

    fn with_keys(keys: &SessionKeys) -> Self {
        Self {
            guest: AeadChannel::new(GroupRole::Guest, copy_of(keys)),
            host: AeadChannel::new(GroupRole::Host, copy_of(keys)),
        }
    }
}

#[test]
fn round_trip_in_both_directions() {
    let mut pair = Pair::new();
    for index in 0..5 {
        let message = format!("to host {index}").into_bytes();
        let frame = pair.guest.seal(&message).unwrap();
        assert_eq!(frame.len(), message.len() + TAG_SIZE);
        assert_eq!(pair.host.open(&frame), Some(message));

        let answer = format!("to guest {index}").into_bytes();
        let answer_frame = pair.host.seal(&answer).unwrap();
        assert_eq!(pair.guest.open(&answer_frame), Some(answer));
    }
}

#[test]
fn empty_message() {
    let mut pair = Pair::new();
    let frame = pair.guest.seal(&[]).unwrap();
    assert_eq!(frame.len(), TAG_SIZE);
    assert_eq!(pair.host.open(&frame), Some(Vec::new()));
}

#[test]
fn same_message_gives_different_frames() {
    let mut pair = Pair::new();
    assert_ne!(pair.guest.seal(b"same"), pair.guest.seal(b"same"));
}

#[test]
fn first_frame_uses_counter_zero() {
    // The nonce is the 64-bit little endian counter and 16 zero bytes. A receiver at counter 1 cannot open frame 0.
    let mut pair = Pair::new();
    let first = pair.guest.seal(b"a").unwrap();
    pair.host.set_counters_for_test(0, 1);
    assert!(pair.host.open(&first).is_none());
}

#[test]
fn nonce_layout() {
    let nonce = make_nonce(0x0102_0304_0506_0708);
    assert_eq!(nonce[..8], [8, 7, 6, 5, 4, 3, 2, 1]);
    assert!(nonce[8..].iter().all(|&byte| byte == 0));
    assert_eq!(nonce.len(), 24);
}

#[test]
fn replay_fails() {
    let mut pair = Pair::new();
    let frame = pair.guest.seal(b"once").unwrap();
    assert!(pair.host.open(&frame).is_some());
    assert!(pair.host.open(&frame).is_none());
    assert!(pair.host.has_failed());
}

#[test]
fn reorder_fails() {
    let mut pair = Pair::new();
    let first = pair.guest.seal(b"first").unwrap();
    let second = pair.guest.seal(b"second").unwrap();
    assert!(pair.host.open(&second).is_none());
    assert!(pair.host.has_failed());
    // After the failure even the right frame is refused.
    assert!(pair.host.open(&first).is_none());
}

#[test]
fn drop_fails() {
    let mut pair = Pair::new();
    pair.guest.seal(b"lost").unwrap();
    let second = pair.guest.seal(b"second").unwrap();
    assert!(pair.host.open(&second).is_none());
}

#[test]
fn wrong_key_fails() {
    let mut pair = Pair::new();
    let mut other = AeadChannel::new(GroupRole::Host, random_keys());
    let frame = pair.guest.seal(b"secret").unwrap();
    assert!(other.open(&frame).is_none());
}

#[test]
fn tampered_frames_fail() {
    let message = b"secret message";
    for position in [0, 5, message.len(), message.len() + TAG_SIZE - 1] {
        let mut pair = Pair::new();
        let mut bad = pair.guest.seal(message).unwrap();
        bad[position] ^= 1;
        assert!(pair.host.open(&bad).is_none(), "position {position}");
    }
}

#[test]
fn every_byte_of_a_frame_counts() {
    let message = b"abcdef";
    let keys = random_keys();
    let frame = Pair::with_keys(&keys).guest.seal(message).unwrap();
    for position in 0..frame.len() {
        for bit in 0..8 {
            let mut bad = frame.clone();
            bad[position] ^= 1 << bit;
            assert!(
                Pair::with_keys(&keys).host.open(&bad).is_none(),
                "byte {position} bit {bit}"
            );
        }
    }
    assert_eq!(
        Pair::with_keys(&keys).host.open(&frame).as_deref(),
        Some(&message[..])
    );
}

#[test]
fn truncated_and_extended_frames_fail() {
    let keys = random_keys();
    let frame = Pair::with_keys(&keys).guest.seal(b"payload").unwrap();
    assert!(
        Pair::with_keys(&keys)
            .host
            .open(&frame[..frame.len() - 1])
            .is_none()
    );
    let mut longer = frame.clone();
    longer.push(0);
    assert!(Pair::with_keys(&keys).host.open(&longer).is_none());
}

#[test]
fn short_frame_fails() {
    let mut pair = Pair::new();
    assert!(pair.host.open(&[0u8; TAG_SIZE - 1]).is_none());
    assert!(pair.host.has_failed());
}

#[test]
fn directions_are_separated() {
    // A frame of the guest shall not open at the guest, as a reflection of its own frame.
    let mut pair = Pair::new();
    let frame = pair.guest.seal(b"reflect").unwrap();
    assert!(pair.guest.open(&frame).is_none());
}

#[test]
fn direction_keys_must_match_the_role() {
    // Same two keys, but swapped between the roles: the host cannot open the frame of the guest.
    let keys = random_keys();
    let swapped = SessionKeys {
        guest_to_host: keys.host_to_guest,
        host_to_guest: keys.guest_to_host,
    };
    let mut guest = AeadChannel::new(GroupRole::Guest, copy_of(&keys));
    let mut host = AeadChannel::new(GroupRole::Host, swapped);
    assert!(host.open(&guest.seal(b"x").unwrap()).is_none());
}

#[test]
fn associated_data_binds_the_direction() {
    // The same key in both directions: the label in the associated data shall still separate them.
    let key = [7u8; 32];
    let keys = SessionKeys {
        guest_to_host: key,
        host_to_guest: key,
    };
    let mut pair = Pair::with_keys(&keys);
    let frame = pair.guest.seal(b"x").unwrap();
    // The host receives with the label guest-to-host and opens it. The guest receives with host-to-guest and fails.
    assert!(pair.host.open(&frame).is_some());
    assert!(pair.guest.open(&frame).is_none());
}

#[test]
fn failed_channel_refuses_all_calls() {
    let mut pair = Pair::new();
    assert!(pair.host.open(&[b'x'; 40]).is_none());
    assert!(pair.host.seal(b"after failure").is_none());
    let frame = pair.guest.seal(b"ok").unwrap();
    assert!(pair.host.open(&frame).is_none());
}

#[test]
fn a_failed_channel_wipes_its_keys() {
    let mut pair = Pair::new();
    assert!(pair.host.open(&[b'x'; 40]).is_none());
    assert!(pair.host.keys.guest_to_host.iter().all(|&byte| byte == 0));
    assert!(pair.host.keys.host_to_guest.iter().all(|&byte| byte == 0));
}

#[test]
fn counters_move_only_on_success() {
    let mut pair = Pair::new();
    let frame = pair.guest.seal(b"one").unwrap();
    assert_eq!(pair.guest.send_counter, 1);
    assert_eq!(pair.host.receive_counter, 0);
    assert!(pair.host.open(&frame).is_some());
    assert_eq!(pair.host.receive_counter, 1);
    assert!(pair.host.open(&frame).is_none());
    assert_eq!(pair.host.receive_counter, 1);
}

#[test]
fn reused_nonce_gives_the_same_ciphertext_but_the_api_cannot_do_it() {
    // Two senders with the same key at the same counter make the same frame. This is why a direction shall have one sender.
    let keys = random_keys();
    let mut first = AeadChannel::new(GroupRole::Guest, copy_of(&keys));
    let mut second = AeadChannel::new(GroupRole::Guest, copy_of(&keys));
    assert_eq!(first.seal(b"same"), second.seal(b"same"));
    // One channel never repeats a counter.
    assert_ne!(first.seal(b"same"), first.seal(b"same"));
}

#[test]
fn sender_stops_at_counter_limit() {
    let mut pair = Pair::new();
    pair.guest.set_counters_for_test(COUNTER_LIMIT - 1, 0);
    pair.host.set_counters_for_test(0, COUNTER_LIMIT - 1);
    let last = pair.guest.seal(b"last").unwrap();
    assert_eq!(pair.host.open(&last), Some(b"last".to_vec()));
    assert!(pair.guest.seal(b"too many").is_none());
    // Counter limit on seal fails only the send direction and keeps the receive key intact.
    assert!(!pair.guest.has_failed());
    assert!(pair.guest.keys.guest_to_host.iter().all(|&b| b == 0));
    assert!(pair.guest.keys.host_to_guest.iter().any(|&b| b != 0));
    assert!(pair.guest.seal(b"still refused").is_none());

    let reply = pair.host.seal(b"receive still works").unwrap();
    assert_eq!(
        pair.guest.open(&reply),
        Some(b"receive still works".to_vec())
    );
}

#[test]
fn receiver_stops_at_counter_limit() {
    let mut pair = Pair::new();
    pair.host.set_counters_for_test(0, COUNTER_LIMIT);
    let frame = pair.guest.seal(b"x").unwrap();
    assert!(pair.host.open(&frame).is_none());
}

#[test]
fn large_message() {
    let mut pair = Pair::new();
    let message = vec![b'z'; 1 << 20];
    let frame = pair.guest.seal(&message).unwrap();
    assert_eq!(pair.host.open(&frame), Some(message));
}

#[test]
fn a_failed_channel_has_no_key_and_refuses_every_call() {
    let mut channel = AeadChannel::failed(GroupRole::Guest);
    assert!(channel.has_failed());
    assert!(channel.seal(b"data").is_none());
    assert!(channel.open(&[0u8; 64]).is_none());
}
