//! The test-only bridge of `flutterplay_group_crypto`.

use flutterplay_group_crypto::cpace::{self, POINT_SIZE, SCALAR_SIZE, TAG_SIZE};
use flutterplay_group_crypto::session_keys::SessionKeys;
use flutterplay_group_crypto::{AeadChannel, CpaceSession, GroupRole, Parameters};

#[cxx::bridge(namespace = "flutterplay::group::testing")]
pub mod ffi {
    /// The result of `testing_aead_seal` and `testing_aead_open`. `data` is empty when `ok` is false.
    pub struct TestingFrame {
        pub ok: bool,
        pub data: Vec<u8>,
    }

    extern "Rust" {
        type TestingSession;
        type TestingChannel;

        // The building blocks of CPace. An empty result means that the call failed.
        fn testing_prepend_len(data: &[u8]) -> Vec<u8>;
        fn testing_generator_string(
            dsi: &[u8],
            prs: &[u8],
            ci: &[u8],
            sid: &[u8],
            s_in_bytes: usize,
        ) -> Vec<u8>;
        fn testing_transcript_ir(ya: &[u8], ada: &[u8], yb: &[u8], adb: &[u8]) -> Vec<u8>;
        fn testing_calculate_generator(prs: &[u8], ci: &[u8], sid: &[u8]) -> Vec<u8>;
        fn testing_scalar_mult_vfy(scalar: &[u8], point: &[u8]) -> Vec<u8>;
        fn testing_is_acceptable_point(point: &[u8]) -> bool;
        fn testing_intermediate_session_key(sid: &[u8], k: &[u8], transcript: &[u8]) -> Vec<u8>;
        fn testing_mac_key(sid: &[u8], isk: &[u8]) -> Vec<u8>;
        fn testing_confirmation_tag(mac_key: &[u8], point: &[u8], ad: &[u8]) -> Vec<u8>;
        /// Write the two keys into the buffers (32 bytes each). Return false when the derivation fails.
        fn testing_derive_session_keys(
            sid: &[u8],
            isk: &[u8],
            guest_to_host: &mut [u8],
            host_to_guest: &mut [u8],
        ) -> bool;

        // A session with a fixed scalar.
        fn testing_session_new(
            is_host: bool,
            join_key: &str,
            guest_id: &[u8],
            host_id: &[u8],
            group_id: &[u8],
            sid: &[u8],
        ) -> Box<TestingSession>;
        /// Write the own point (32 bytes) into `message`. Return false on failure.
        fn testing_session_create_message_with_scalar(
            session: &mut TestingSession,
            scalar: &[u8],
            message: &mut [u8],
        ) -> bool;
        fn testing_session_process_peer_message(session: &mut TestingSession, peer: &[u8]) -> bool;
        /// Write the own tag (64 bytes) into `tag`. Return false when the call is not allowed yet.
        fn testing_session_local_confirmation(session: &TestingSession, tag: &mut [u8]) -> bool;
        fn testing_session_verify_peer_confirmation(
            session: &mut TestingSession,
            tag: &[u8],
        ) -> bool;
        fn testing_session_take_session_keys(
            session: &mut TestingSession,
            guest_to_host: &mut [u8],
            host_to_guest: &mut [u8],
        ) -> bool;
        fn testing_session_is_confirmed(session: &TestingSession) -> bool;
        fn testing_session_has_failed(session: &TestingSession) -> bool;

        // A channel with settable counters.
        fn testing_channel_new(
            is_host: bool,
            guest_to_host: &[u8],
            host_to_guest: &[u8],
        ) -> Box<TestingChannel>;
        fn testing_aead_seal(channel: &mut TestingChannel, plaintext: &[u8]) -> TestingFrame;
        fn testing_aead_open(channel: &mut TestingChannel, frame: &[u8]) -> TestingFrame;
        fn testing_aead_has_failed(channel: &TestingChannel) -> bool;
        fn testing_aead_set_send_counter(channel: &mut TestingChannel, value: u64);
        fn testing_aead_set_receive_counter(channel: &mut TestingChannel, value: u64);
    }
}

use ffi::TestingFrame;

pub struct TestingSession(CpaceSession);
pub struct TestingChannel(AeadChannel);

fn role(is_host: bool) -> GroupRole {
    if is_host {
        GroupRole::Host
    } else {
        GroupRole::Guest
    }
}

fn copy_keys_out(keys: &SessionKeys, guest_to_host: &mut [u8], host_to_guest: &mut [u8]) -> bool {
    if guest_to_host.len() != SessionKeys::KEY_SIZE || host_to_guest.len() != SessionKeys::KEY_SIZE
    {
        return false;
    }
    guest_to_host.copy_from_slice(&keys.guest_to_host);
    host_to_guest.copy_from_slice(&keys.host_to_guest);
    true
}

fn testing_prepend_len(data: &[u8]) -> Vec<u8> {
    cpace::prepend_len(data)
}

fn testing_generator_string(
    dsi: &[u8],
    prs: &[u8],
    ci: &[u8],
    sid: &[u8],
    s_in_bytes: usize,
) -> Vec<u8> {
    cpace::generator_string(dsi, prs, ci, sid, s_in_bytes)
}

fn testing_transcript_ir(ya: &[u8], ada: &[u8], yb: &[u8], adb: &[u8]) -> Vec<u8> {
    cpace::transcript_ir(ya, ada, yb, adb)
}

fn testing_calculate_generator(prs: &[u8], ci: &[u8], sid: &[u8]) -> Vec<u8> {
    cpace::calculate_generator(prs, ci, sid).to_vec()
}

fn testing_scalar_mult_vfy(scalar: &[u8], point: &[u8]) -> Vec<u8> {
    cpace::scalar_mult_vfy(scalar, point).map_or_else(Vec::new, |result| result.to_vec())
}

fn testing_is_acceptable_point(point: &[u8]) -> bool {
    cpace::is_acceptable_point(point)
}

fn testing_intermediate_session_key(sid: &[u8], k: &[u8], transcript: &[u8]) -> Vec<u8> {
    cpace::intermediate_session_key(sid, k, transcript).to_vec()
}

fn testing_mac_key(sid: &[u8], isk: &[u8]) -> Vec<u8> {
    cpace::mac_key(sid, isk).map_or_else(Vec::new, |key| key.to_vec())
}

fn testing_confirmation_tag(mac_key: &[u8], point: &[u8], ad: &[u8]) -> Vec<u8> {
    cpace::confirmation_tag(mac_key, point, ad).to_vec()
}

fn testing_derive_session_keys(
    sid: &[u8],
    isk: &[u8],
    guest_to_host: &mut [u8],
    host_to_guest: &mut [u8],
) -> bool {
    cpace::derive_session_keys(sid, isk)
        .is_some_and(|keys| copy_keys_out(&keys, guest_to_host, host_to_guest))
}

fn testing_session_new(
    is_host: bool,
    join_key: &str,
    guest_id: &[u8],
    host_id: &[u8],
    group_id: &[u8],
    sid: &[u8],
) -> Box<TestingSession> {
    Box::new(TestingSession(CpaceSession::new(Parameters {
        role: role(is_host),
        join_key: join_key.to_owned(),
        guest_id: guest_id.to_vec(),
        host_id: host_id.to_vec(),
        group_id: group_id.to_vec(),
        sid: sid.to_vec(),
    })))
}

fn testing_session_create_message_with_scalar(
    session: &mut TestingSession,
    scalar: &[u8],
    message: &mut [u8],
) -> bool {
    let Ok(scalar) = <&[u8; SCALAR_SIZE]>::try_from(scalar) else {
        return false;
    };
    if message.len() != POINT_SIZE {
        return false;
    }
    match session.0.create_message_with_fixed_scalar(scalar) {
        Ok(point) => {
            message.copy_from_slice(&point);
            true
        }
        Err(_) => false,
    }
}

fn testing_session_process_peer_message(session: &mut TestingSession, peer: &[u8]) -> bool {
    session.0.process_peer_message(peer).is_ok()
}

fn testing_session_local_confirmation(session: &TestingSession, tag: &mut [u8]) -> bool {
    match session.0.local_confirmation() {
        Some(own) if tag.len() == TAG_SIZE => {
            tag.copy_from_slice(&own);
            true
        }
        _ => false,
    }
}

fn testing_session_verify_peer_confirmation(session: &mut TestingSession, tag: &[u8]) -> bool {
    session.0.verify_peer_confirmation(tag).is_ok()
}

fn testing_session_take_session_keys(
    session: &mut TestingSession,
    guest_to_host: &mut [u8],
    host_to_guest: &mut [u8],
) -> bool {
    session
        .0
        .take_session_keys()
        .is_some_and(|keys| copy_keys_out(&keys, guest_to_host, host_to_guest))
}

fn testing_session_is_confirmed(session: &TestingSession) -> bool {
    session.0.is_confirmed()
}

fn testing_session_has_failed(session: &TestingSession) -> bool {
    session.0.has_failed()
}

fn testing_channel_new(
    is_host: bool,
    guest_to_host: &[u8],
    host_to_guest: &[u8],
) -> Box<TestingChannel> {
    let mut keys = SessionKeys::default();
    if guest_to_host.len() != SessionKeys::KEY_SIZE || host_to_guest.len() != SessionKeys::KEY_SIZE
    {
        return Box::new(TestingChannel(AeadChannel::failed(role(is_host))));
    }
    keys.guest_to_host.copy_from_slice(guest_to_host);
    keys.host_to_guest.copy_from_slice(host_to_guest);
    Box::new(TestingChannel(AeadChannel::new(role(is_host), keys)))
}

fn frame(result: Option<Vec<u8>>) -> TestingFrame {
    match result {
        Some(data) => TestingFrame { ok: true, data },
        None => TestingFrame {
            ok: false,
            data: Vec::new(),
        },
    }
}

fn testing_aead_seal(channel: &mut TestingChannel, plaintext: &[u8]) -> TestingFrame {
    frame(channel.0.seal(plaintext))
}

fn testing_aead_open(channel: &mut TestingChannel, data: &[u8]) -> TestingFrame {
    frame(channel.0.open(data))
}

fn testing_aead_has_failed(channel: &TestingChannel) -> bool {
    channel.0.has_failed()
}

fn testing_aead_set_send_counter(channel: &mut TestingChannel, value: u64) {
    channel.0.set_send_counter_for_test(value);
}

fn testing_aead_set_receive_counter(channel: &mut TestingChannel, value: u64) {
    channel.0.set_receive_counter_for_test(value);
}
