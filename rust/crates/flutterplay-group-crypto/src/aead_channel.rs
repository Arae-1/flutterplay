//! The encrypted frames of one connection (`DESIGN.md` section 6.6): XChaCha20-Poly1305 IETF.
//! Port of `src/group/aeadchannel.*`.
//!
//! Each direction has its own key and its own message counter. The counter makes the nonce and is not sent.
//! The connection keeps the order of the frames. A lost, repeated, or reordered frame fails to decrypt.
//! After a failure the channel refuses all calls. The caller shall close the connection.

use chacha20poly1305::{AeadInOut, KeyInit, XChaCha20Poly1305, XNonce};
use zeroize::Zeroize;

use crate::cpace::{self, PROTOCOL_VERSION};
use crate::session_keys::{GroupRole, SessionKeys};

/// The size of the tag at the end of a frame.
pub const TAG_SIZE: usize = 16;
/// The sender shall close the connection before the counter reaches this value.
pub const COUNTER_LIMIT: u64 = 1 << 48;

const GUEST_TO_HOST_LABEL: &[u8] = b"guest-to-host";
const HOST_TO_GUEST_LABEL: &[u8] = b"host-to-guest";

/// The nonce has 24 bytes: the counter as 64-bit little endian, then 16 zero bytes.
fn make_nonce(counter: u64) -> XNonce {
    let mut nonce = XNonce::default();
    nonce[..8].copy_from_slice(&counter.to_le_bytes());
    nonce
}

fn associated_data(direction_label: &[u8]) -> Vec<u8> {
    cpace::lv_cat(&[PROTOCOL_VERSION, direction_label])
}

pub struct AeadChannel {
    keys: SessionKeys,
    role: GroupRole,
    send_counter: u64,
    receive_counter: u64,
    send_associated_data: Vec<u8>,
    receive_associated_data: Vec<u8>,
    send_failed: bool,
    failed: bool,
}

impl AeadChannel {
    pub fn new(role: GroupRole, keys: SessionKeys) -> Self {
        let is_guest = role == GroupRole::Guest;
        let (send_label, receive_label) = if is_guest {
            (GUEST_TO_HOST_LABEL, HOST_TO_GUEST_LABEL)
        } else {
            (HOST_TO_GUEST_LABEL, GUEST_TO_HOST_LABEL)
        };
        Self {
            keys,
            role,
            send_counter: 0,
            receive_counter: 0,
            send_associated_data: associated_data(send_label),
            receive_associated_data: associated_data(receive_label),
            send_failed: false,
            failed: false,
        }
    }

    /// Make a channel in the failed state. It holds no key, and every call returns `None`.
    /// The bridge uses it when the caller gives a key of the wrong size.
    /// A channel shall never run with a key that is not from the handshake.
    pub fn failed(role: GroupRole) -> Self {
        let mut channel = Self::new(role, SessionKeys::default());
        channel.fail();
        channel
    }

    fn send_key(&self) -> &[u8; SessionKeys::KEY_SIZE] {
        match self.role {
            GroupRole::Guest => &self.keys.guest_to_host,
            GroupRole::Host => &self.keys.host_to_guest,
        }
    }

    fn send_key_mut(&mut self) -> &mut [u8; SessionKeys::KEY_SIZE] {
        match self.role {
            GroupRole::Guest => &mut self.keys.guest_to_host,
            GroupRole::Host => &mut self.keys.host_to_guest,
        }
    }

    fn receive_key(&self) -> &[u8; SessionKeys::KEY_SIZE] {
        match self.role {
            GroupRole::Guest => &self.keys.host_to_guest,
            GroupRole::Host => &self.keys.guest_to_host,
        }
    }

    /// Encrypt one message. The result is `ciphertext || tag(16)`.
    /// Return `None` when the channel has failed or the send counter limit is reached.
    /// Reaching the send counter limit fails only the send direction and keeps the receive key.
    pub fn seal(&mut self, plaintext: &[u8]) -> Option<Vec<u8>> {
        if self.failed || self.send_failed {
            return None;
        }
        if self.send_counter >= COUNTER_LIMIT {
            self.fail_send();
            return None;
        }
        let cipher = XChaCha20Poly1305::new(self.send_key().into());
        let mut frame = Vec::with_capacity(plaintext.len() + TAG_SIZE);
        frame.extend_from_slice(plaintext);
        if cipher
            .encrypt_in_place(
                &make_nonce(self.send_counter),
                &self.send_associated_data,
                &mut frame,
            )
            .is_err()
        {
            self.fail();
            return None;
        }
        self.send_counter += 1;
        Some(frame)
    }

    /// Decrypt one frame. Return `None` when the frame is not valid. The channel then fails.
    pub fn open(&mut self, frame: &[u8]) -> Option<Vec<u8>> {
        if self.failed || self.receive_counter >= COUNTER_LIMIT || frame.len() < TAG_SIZE {
            self.fail();
            return None;
        }
        let cipher = XChaCha20Poly1305::new(self.receive_key().into());
        let mut plaintext = frame.to_vec();
        if cipher
            .decrypt_in_place(
                &make_nonce(self.receive_counter),
                &self.receive_associated_data,
                &mut plaintext,
            )
            .is_err()
        {
            self.fail();
            return None;
        }
        self.receive_counter += 1;
        Some(plaintext)
    }

    pub fn has_failed(&self) -> bool {
        self.failed
    }

    fn fail_send(&mut self) {
        self.send_failed = true;
        self.send_key_mut().zeroize();
    }

    fn fail(&mut self) {
        self.send_failed = true;
        self.failed = true;
        self.keys.wipe();
    }

    /// Set the counter of the sender. This is for tests only (the limit tests need it).
    /// The feature `test-support` is off by default, so the product library has no such function.
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_send_counter_for_test(&mut self, value: u64) {
        self.send_counter = value;
    }

    /// Set the counter of the receiver. This is for tests only (the limit tests need it).
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_receive_counter_for_test(&mut self, value: u64) {
        self.receive_counter = value;
    }

    #[cfg(test)]
    pub(crate) fn set_counters_for_test(&mut self, send: u64, receive: u64) {
        self.send_counter = send;
        self.receive_counter = receive;
    }
}

#[cfg(test)]
mod tests;
