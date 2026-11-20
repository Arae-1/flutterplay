//! Bridge of `araeplay_group_crypto`: CPace, the session, the frame channel, and the join key.

use araeplay_group_crypto::cpace::{self, POINT_SIZE, SCALAR_SIZE, TAG_SIZE};
use araeplay_group_crypto::session_keys::SessionKeys;
use araeplay_group_crypto::{AeadChannel, CpaceSession, Error, GroupRole, Parameters, join_key};

#[cxx::bridge(namespace = "araeplay::group")]
pub mod ffi {
    /// The reason of a failure of a session. The values are the values of `CpaceSession::Error` of C++.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[repr(u8)]
    pub enum CpaceError {
        None,
        InvalidParameters,
        WrongState,
        InvalidPoint,
        InvalidSecret,
        ConfirmationFailed,
        CryptoFailure,
    }

    /// The result of `aead_seal` and `aead_open`. `data` is empty when `ok` is false.
    pub struct Frame {
        pub ok: bool,
        pub data: Vec<u8>,
    }

    extern "Rust" {
        type CpaceHandle;
        type ChannelHandle;

        // The building blocks of CPace. An empty result means that the call failed.
        fn cpace_prepend_len(data: &[u8]) -> Vec<u8>;
        fn cpace_generator_string(
            dsi: &[u8],
            prs: &[u8],
            ci: &[u8],
            sid: &[u8],
            s_in_bytes: usize,
        ) -> Vec<u8>;
        fn cpace_transcript_ir(ya: &[u8], ada: &[u8], yb: &[u8], adb: &[u8]) -> Vec<u8>;
        fn cpace_calculate_generator(prs: &[u8], ci: &[u8], sid: &[u8]) -> Vec<u8>;
        fn cpace_scalar_mult_vfy(scalar: &[u8], point: &[u8]) -> Vec<u8>;
        fn cpace_is_acceptable_point(point: &[u8]) -> bool;
        fn cpace_intermediate_session_key(sid: &[u8], k: &[u8], transcript: &[u8]) -> Vec<u8>;
        fn cpace_mac_key(sid: &[u8], isk: &[u8]) -> Vec<u8>;
        fn cpace_confirmation_tag(mac_key: &[u8], point: &[u8], ad: &[u8]) -> Vec<u8>;
        /// Write the two keys into the buffers (32 bytes each). Return false when the derivation fails.
        fn cpace_derive_session_keys(
            sid: &[u8],
            isk: &[u8],
            guest_to_host: &mut [u8],
            host_to_guest: &mut [u8],
        ) -> bool;

        // One handshake.
        fn cpace_session_new(
            is_host: bool,
            join_key: &str,
            guest_id: &[u8],
            host_id: &[u8],
            group_id: &[u8],
            sid: &[u8],
        ) -> Box<CpaceHandle>;
        /// Write the own point (32 bytes) into `message`.
        fn cpace_create_message(session: &mut CpaceHandle, message: &mut [u8]) -> CpaceError;
        /// Like `cpace_create_message`, with a fixed scalar. For tests only.
        fn cpace_create_message_with_scalar(
            session: &mut CpaceHandle,
            scalar: &[u8],
            message: &mut [u8],
        ) -> CpaceError;
        fn cpace_process_peer_message(session: &mut CpaceHandle, peer: &[u8]) -> CpaceError;
        /// Write the own tag (64 bytes) into `tag`. Return false when the call is not allowed yet.
        fn cpace_local_confirmation(session: &CpaceHandle, tag: &mut [u8]) -> bool;
        fn cpace_verify_peer_confirmation(session: &mut CpaceHandle, tag: &[u8]) -> CpaceError;
        /// Write the keys into the buffers (32 bytes each). Return false when the session has no keys to give.
        fn cpace_take_session_keys(
            session: &mut CpaceHandle,
            guest_to_host: &mut [u8],
            host_to_guest: &mut [u8],
        ) -> bool;
        fn cpace_is_confirmed(session: &CpaceHandle) -> bool;
        fn cpace_has_failed(session: &CpaceHandle) -> bool;
        fn cpace_error(session: &CpaceHandle) -> CpaceError;

        // The frame channel.
        fn aead_channel_new(
            is_host: bool,
            guest_to_host: &[u8],
            host_to_guest: &[u8],
        ) -> Box<ChannelHandle>;
        fn aead_seal(channel: &mut ChannelHandle, plaintext: &[u8]) -> Frame;
        fn aead_open(channel: &mut ChannelHandle, frame: &[u8]) -> Frame;
        fn aead_has_failed(channel: &ChannelHandle) -> bool;
        /// Set the counter of the sender. For tests only.
        fn aead_set_send_counter(channel: &mut ChannelHandle, value: u64);
        /// Set the counter of the receiver. For tests only.
        fn aead_set_receive_counter(channel: &mut ChannelHandle, value: u64);

        // The join key.
        fn join_key_is_valid(text: &str) -> bool;
        /// Return an empty string when the system gives no random bytes.
        fn join_key_generate() -> String;
    }
}

use ffi::{CpaceError, Frame};

pub struct CpaceHandle(CpaceSession);
pub struct ChannelHandle(AeadChannel);

fn role(is_host: bool) -> GroupRole {
    if is_host {
        GroupRole::Host
    } else {
        GroupRole::Guest
    }
}

fn error_code(error: Error) -> CpaceError {
    match error {
        Error::InvalidParameters => CpaceError::InvalidParameters,
        Error::WrongState => CpaceError::WrongState,
        Error::InvalidPoint => CpaceError::InvalidPoint,
        Error::InvalidSecret => CpaceError::InvalidSecret,
        Error::ConfirmationFailed => CpaceError::ConfirmationFailed,
        Error::CryptoFailure => CpaceError::CryptoFailure,
    }
}

fn result_code<T>(result: Result<T, Error>) -> CpaceError {
    result.map_or_else(error_code, |_| CpaceError::None)
}

/// Copy the keys into the buffers of the caller. Return false when a buffer has the wrong size.
fn copy_keys(keys: &SessionKeys, guest_to_host: &mut [u8], host_to_guest: &mut [u8]) -> bool {
    if guest_to_host.len() != SessionKeys::KEY_SIZE || host_to_guest.len() != SessionKeys::KEY_SIZE
    {
        return false;
    }
    guest_to_host.copy_from_slice(&keys.guest_to_host);
    host_to_guest.copy_from_slice(&keys.host_to_guest);
    true
}

fn cpace_prepend_len(data: &[u8]) -> Vec<u8> {
    cpace::prepend_len(data)
}

fn cpace_generator_string(
    dsi: &[u8],
    prs: &[u8],
    ci: &[u8],
    sid: &[u8],
    s_in_bytes: usize,
) -> Vec<u8> {
    cpace::generator_string(dsi, prs, ci, sid, s_in_bytes)
}

fn cpace_transcript_ir(ya: &[u8], ada: &[u8], yb: &[u8], adb: &[u8]) -> Vec<u8> {
    cpace::transcript_ir(ya, ada, yb, adb)
}

fn cpace_calculate_generator(prs: &[u8], ci: &[u8], sid: &[u8]) -> Vec<u8> {
    cpace::calculate_generator(prs, ci, sid).to_vec()
}

fn cpace_scalar_mult_vfy(scalar: &[u8], point: &[u8]) -> Vec<u8> {
    cpace::scalar_mult_vfy(scalar, point).map_or_else(Vec::new, |result| result.to_vec())
}

fn cpace_is_acceptable_point(point: &[u8]) -> bool {
    cpace::is_acceptable_point(point)
}

fn cpace_intermediate_session_key(sid: &[u8], k: &[u8], transcript: &[u8]) -> Vec<u8> {
    cpace::intermediate_session_key(sid, k, transcript).to_vec()
}

fn cpace_mac_key(sid: &[u8], isk: &[u8]) -> Vec<u8> {
    cpace::mac_key(sid, isk).to_vec()
}

fn cpace_confirmation_tag(mac_key: &[u8], point: &[u8], ad: &[u8]) -> Vec<u8> {
    cpace::confirmation_tag(mac_key, point, ad).to_vec()
}

fn cpace_derive_session_keys(
    sid: &[u8],
    isk: &[u8],
    guest_to_host: &mut [u8],
    host_to_guest: &mut [u8],
) -> bool {
    cpace::derive_session_keys(sid, isk)
        .is_some_and(|keys| copy_keys(&keys, guest_to_host, host_to_guest))
}

fn cpace_session_new(
    is_host: bool,
    join_key: &str,
    guest_id: &[u8],
    host_id: &[u8],
    group_id: &[u8],
    sid: &[u8],
) -> Box<CpaceHandle> {
    Box::new(CpaceHandle(CpaceSession::new(Parameters {
        role: role(is_host),
        join_key: join_key.to_owned(),
        guest_id: guest_id.to_vec(),
        host_id: host_id.to_vec(),
        group_id: group_id.to_vec(),
        sid: sid.to_vec(),
    })))
}

fn cpace_create_message(session: &mut CpaceHandle, message: &mut [u8]) -> CpaceError {
    if message.len() != POINT_SIZE {
        return CpaceError::InvalidParameters;
    }
    match session.0.create_message() {
        Ok(point) => {
            message.copy_from_slice(&point);
            CpaceError::None
        }
        Err(error) => error_code(error),
    }
}

fn cpace_create_message_with_scalar(
    session: &mut CpaceHandle,
    scalar: &[u8],
    message: &mut [u8],
) -> CpaceError {
    let Ok(scalar) = <&[u8; SCALAR_SIZE]>::try_from(scalar) else {
        return CpaceError::InvalidParameters;
    };
    if message.len() != POINT_SIZE {
        return CpaceError::InvalidParameters;
    }
    match session.0.create_message_with_fixed_scalar(scalar) {
        Ok(point) => {
            message.copy_from_slice(&point);
            CpaceError::None
        }
        Err(error) => error_code(error),
    }
}

fn cpace_process_peer_message(session: &mut CpaceHandle, peer: &[u8]) -> CpaceError {
    result_code(session.0.process_peer_message(peer))
}

fn cpace_local_confirmation(session: &CpaceHandle, tag: &mut [u8]) -> bool {
    match session.0.local_confirmation() {
        Some(own) if tag.len() == TAG_SIZE => {
            tag.copy_from_slice(&own);
            true
        }
        _ => false,
    }
}

fn cpace_verify_peer_confirmation(session: &mut CpaceHandle, tag: &[u8]) -> CpaceError {
    result_code(session.0.verify_peer_confirmation(tag))
}

fn cpace_take_session_keys(
    session: &mut CpaceHandle,
    guest_to_host: &mut [u8],
    host_to_guest: &mut [u8],
) -> bool {
    session
        .0
        .take_session_keys()
        .is_some_and(|keys| copy_keys(&keys, guest_to_host, host_to_guest))
}

fn cpace_is_confirmed(session: &CpaceHandle) -> bool {
    session.0.is_confirmed()
}

fn cpace_has_failed(session: &CpaceHandle) -> bool {
    session.0.has_failed()
}

fn cpace_error(session: &CpaceHandle) -> CpaceError {
    session.0.error().map_or(CpaceError::None, error_code)
}

fn aead_channel_new(
    is_host: bool,
    guest_to_host: &[u8],
    host_to_guest: &[u8],
) -> Box<ChannelHandle> {
    let mut keys = SessionKeys::default();
    // A key of the wrong size leaves the key at zero. C++ always passes 32 bytes.
    if guest_to_host.len() == SessionKeys::KEY_SIZE && host_to_guest.len() == SessionKeys::KEY_SIZE
    {
        keys.guest_to_host.copy_from_slice(guest_to_host);
        keys.host_to_guest.copy_from_slice(host_to_guest);
    }
    Box::new(ChannelHandle(AeadChannel::new(role(is_host), keys)))
}

fn frame(result: Option<Vec<u8>>) -> Frame {
    match result {
        Some(data) => Frame { ok: true, data },
        None => Frame {
            ok: false,
            data: Vec::new(),
        },
    }
}

fn aead_seal(channel: &mut ChannelHandle, plaintext: &[u8]) -> Frame {
    frame(channel.0.seal(plaintext))
}

fn aead_open(channel: &mut ChannelHandle, data: &[u8]) -> Frame {
    frame(channel.0.open(data))
}

fn aead_has_failed(channel: &ChannelHandle) -> bool {
    channel.0.has_failed()
}

fn aead_set_send_counter(channel: &mut ChannelHandle, value: u64) {
    channel.0.set_send_counter_for_test(value);
}

fn aead_set_receive_counter(channel: &mut ChannelHandle, value: u64) {
    channel.0.set_receive_counter_for_test(value);
}

fn join_key_is_valid(text: &str) -> bool {
    join_key::is_valid(text)
}

fn join_key_generate() -> String {
    join_key::generate().unwrap_or_default()
}
