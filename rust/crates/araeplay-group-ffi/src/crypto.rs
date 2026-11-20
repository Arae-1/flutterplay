//! Bridge of `araeplay_group_crypto`: CPace, the session, the frame channel, and the join key.

use araeplay_group_crypto::cpace::{POINT_SIZE, TAG_SIZE};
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

/// Copy two keys of the caller into `keys`. Return false when a key has the wrong size.
fn copy_keys_in(keys: &mut SessionKeys, guest_to_host: &[u8], host_to_guest: &[u8]) -> bool {
    if guest_to_host.len() != SessionKeys::KEY_SIZE || host_to_guest.len() != SessionKeys::KEY_SIZE
    {
        return false;
    }
    keys.guest_to_host.copy_from_slice(guest_to_host);
    keys.host_to_guest.copy_from_slice(host_to_guest);
    true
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

/// A key of the wrong size gives a channel in the failed state: it refuses every call.
/// It never runs with a key that is not from the handshake.
fn aead_channel_new(
    is_host: bool,
    guest_to_host: &[u8],
    host_to_guest: &[u8],
) -> Box<ChannelHandle> {
    let mut keys = SessionKeys::default();
    if !copy_keys_in(&mut keys, guest_to_host, host_to_guest) {
        return Box::new(ChannelHandle(AeadChannel::failed(role(is_host))));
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

fn join_key_is_valid(text: &str) -> bool {
    join_key::is_valid(text)
}

fn join_key_generate() -> String {
    join_key::generate().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_of_the_wrong_size_gives_a_failed_channel() {
        let good = [7u8; SessionKeys::KEY_SIZE];
        for (first, second) in [
            (&good[..16], &good[..]),
            (&good[..], &good[..]),
            (&good[..], &[][..]),
        ] {
            let mut channel = aead_channel_new(true, first, second);
            let expected_failed = first.len() != 32 || second.len() != 32;
            assert_eq!(aead_has_failed(&channel), expected_failed);
            assert_eq!(aead_seal(&mut channel, b"data").ok, !expected_failed);
        }
    }

    #[test]
    fn a_failed_channel_refuses_every_call() {
        let mut channel = aead_channel_new(false, &[1u8; 5], &[2u8; 32]);
        assert!(!aead_seal(&mut channel, b"data").ok);
        assert!(!aead_open(&mut channel, &[0u8; 64]).ok);
        assert!(aead_has_failed(&channel));
    }
}
