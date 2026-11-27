//! One run of the CPace handshake for one device (`DESIGN.md` section 6.5). Port of `src/group/cpacesession.*`.
//!
//! The guest is the initiator and the host is the responder. The type does no input or output.
//! The caller sends the messages. The order of the calls is:
//!
//! - Guest: `create_message()`, send it. `process_peer_message(Yb)`. `verify_peer_confirmation(Tb)`. Then `local_confirmation()`, send it.
//! - Host: `create_message()`. `process_peer_message(Ya)`. Send the own message and `local_confirmation()`. `verify_peer_confirmation(Ta)`.
//!
//! After a successful `verify_peer_confirmation()` the caller takes the keys with `take_session_keys()`.
//! A failed step puts the session in a failed state and wipes all secrets. A session runs one handshake only.

use std::fmt;

use curve25519_dalek::scalar::Scalar;
use subtle::ConstantTimeEq;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::cpace::{self, ID_SIZE, POINT_SIZE, SCALAR_SIZE, SID_SIZE, TAG_SIZE};
use crate::join_key;
use crate::session_keys::{GroupRole, SessionKeys};

/// The input of one handshake. The fields are the same as in the C++ `CpaceSession::Parameters`.
pub struct Parameters {
    pub role: GroupRole,
    /// The join key, 6 characters (see [`crate::join_key`]). It is the password of the exchange.
    pub join_key: String,
    /// Random 16-byte IDs of the two devices and of the group.
    pub guest_id: Vec<u8>,
    pub host_id: Vec<u8>,
    pub group_id: Vec<u8>,
    /// Random 16-byte value of the attempt. The host makes it and sends it in the message `hello`.
    pub sid: Vec<u8>,
}

impl Drop for Parameters {
    fn drop(&mut self) {
        self.join_key.zeroize();
    }
}

impl ZeroizeOnDrop for Parameters {}

/// The reason of a failure. The values and their meaning are the same as in the C++ `CpaceSession::Error`
/// (the value `None` of the C++ code is `Option::None` of [`CpaceSession::error`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidParameters,
    WrongState,
    /// The message of the peer is not a valid point, or it is the identity element.
    InvalidPoint,
    /// The result of the key exchange is the identity element.
    InvalidSecret,
    /// The tag of the peer is wrong. For a host this counts as a failed attempt.
    ConfirmationFailed,
    /// The system gave no random bytes, or a key derivation failed.
    CryptoFailure,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Error::InvalidParameters => "invalid parameters",
            Error::WrongState => "call in the wrong state",
            Error::InvalidPoint => "invalid point",
            Error::InvalidSecret => "invalid shared secret",
            Error::ConfirmationFailed => "key confirmation failed",
            Error::CryptoFailure => "crypto failure",
        })
    }
}

impl std::error::Error for Error {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    New,
    MessageCreated,
    KeysDerived,
    Confirmed,
    KeysTaken,
    Failed,
}

pub struct CpaceSession {
    role: GroupRole,
    state: State,
    error: Option<Error>,
    prs: Zeroizing<Vec<u8>>,
    context: Vec<u8>,
    sid: Vec<u8>,
    scalar: Zeroizing<[u8; SCALAR_SIZE]>,
    message: [u8; POINT_SIZE],
    local_tag: Zeroizing<[u8; TAG_SIZE]>,
    expected_peer_tag: Zeroizing<[u8; TAG_SIZE]>,
    keys: SessionKeys,
}

impl CpaceSession {
    /// Make a session. When a parameter is not valid, the session is in the failed state with
    /// [`Error::InvalidParameters`].
    pub fn new(parameters: Parameters) -> Self {
        let mut session = Self {
            role: parameters.role,
            state: State::New,
            error: None,
            prs: Zeroizing::new(Vec::new()),
            context: Vec::new(),
            sid: Vec::new(),
            scalar: Zeroizing::new([0; SCALAR_SIZE]),
            message: [0; POINT_SIZE],
            local_tag: Zeroizing::new([0; TAG_SIZE]),
            expected_peer_tag: Zeroizing::new([0; TAG_SIZE]),
            keys: SessionKeys::default(),
        };
        let valid = join_key::is_valid(&parameters.join_key)
            && parameters.guest_id.len() == ID_SIZE
            && parameters.host_id.len() == ID_SIZE
            && parameters.group_id.len() == ID_SIZE
            && parameters.sid.len() == SID_SIZE;
        if !valid {
            session.fail(Error::InvalidParameters);
            return session;
        }
        session.prs = Zeroizing::new(parameters.join_key.as_bytes().to_vec());
        session.context = cpace::lv_cat(&[
            &parameters.guest_id,
            &parameters.host_id,
            &parameters.group_id,
            cpace::PROTOCOL_VERSION,
        ]);
        session.sid = parameters.sid.clone();
        session
    }

    /// Make the own message (the point Ya for a guest, Yb for a host).
    pub fn create_message(&mut self) -> Result<[u8; POINT_SIZE], Error> {
        if self.state != State::New {
            return Err(self.fail(Error::WrongState));
        }
        let scalar = Self::random_scalar().ok_or_else(|| self.fail(Error::CryptoFailure))?;
        self.create_message_with_scalar(&scalar)
    }

    /// A random scalar with a uniform distribution: 64 random bytes reduced modulo the group order.
    /// The zero scalar is not used.
    fn random_scalar() -> Option<Zeroizing<[u8; SCALAR_SIZE]>> {
        Self::random_scalar_from(|buf| getrandom::fill(buf).is_ok())
    }

    fn random_scalar_from(
        mut fill: impl FnMut(&mut [u8]) -> bool,
    ) -> Option<Zeroizing<[u8; SCALAR_SIZE]>> {
        let mut wide = Zeroizing::new([0u8; 64]);
        loop {
            if !fill(wide.as_mut_slice()) {
                return None;
            }
            let mut scalar = Scalar::from_bytes_mod_order_wide(&wide);
            let bytes = Zeroizing::new(scalar.to_bytes());
            scalar.zeroize();
            if bytes.iter().any(|&byte| byte != 0) {
                return Some(bytes);
            }
        }
    }

    /// The deterministic form of [`CpaceSession::create_message`]. Only the tests use it, with the scalars of the
    /// draft and of the golden file. A real handshake uses `create_message`.
    /// The feature `test-support` is off by default, so the product library has no entry point that takes a scalar from outside.
    #[cfg(any(test, feature = "test-support"))]
    pub fn create_message_with_fixed_scalar(
        &mut self,
        scalar: &[u8; SCALAR_SIZE],
    ) -> Result<[u8; POINT_SIZE], Error> {
        self.create_message_with_scalar(scalar)
    }

    fn create_message_with_scalar(
        &mut self,
        scalar: &[u8; SCALAR_SIZE],
    ) -> Result<[u8; POINT_SIZE], Error> {
        if self.state != State::New {
            return Err(self.fail(Error::WrongState));
        }
        let mut generator = cpace::calculate_generator(&self.prs, &self.context, &self.sid);
        let message = cpace::scalar_mult_vfy(scalar, &generator);
        generator.zeroize();
        let Some(message) = message else {
            return Err(self.fail(Error::CryptoFailure));
        };
        *self.scalar = *scalar;
        self.message = message;
        self.state = State::MessageCreated;
        Ok(message)
    }

    /// Check the message of the peer and compute the keys.
    pub fn process_peer_message(&mut self, peer_message: &[u8]) -> Result<(), Error> {
        if self.state != State::MessageCreated {
            return Err(self.fail(Error::WrongState));
        }
        if !cpace::is_acceptable_point(peer_message) || bool::from(self.message.ct_eq(peer_message))
        {
            return Err(self.fail(Error::InvalidPoint));
        }
        let Some(k) = cpace::scalar_mult_vfy(&*self.scalar, peer_message).map(Zeroizing::new)
        else {
            return Err(self.fail(Error::InvalidSecret));
        };

        let is_guest = self.role == GroupRole::Guest;
        let (ya, yb): (&[u8], &[u8]) = if is_guest {
            (&self.message, peer_message)
        } else {
            (peer_message, &self.message)
        };
        // The data ADa and ADb are empty. The IDs are in the context (DESIGN.md section 6.5).
        let isk = cpace::intermediate_session_key(
            &self.sid,
            &*k,
            &cpace::transcript_ir(ya, &[], yb, &[]),
        );
        drop(k);
        self.scalar.zeroize();

        let Some(mac_key) = cpace::mac_key(&self.sid, &*isk) else {
            return Err(self.fail(Error::CryptoFailure));
        };
        let tag_a = Zeroizing::new(cpace::confirmation_tag(&*mac_key, ya, &[]));
        let tag_b = Zeroizing::new(cpace::confirmation_tag(&*mac_key, yb, &[]));
        drop(mac_key);
        if is_guest {
            self.local_tag.copy_from_slice(&*tag_a);
            self.expected_peer_tag.copy_from_slice(&*tag_b);
        } else {
            self.local_tag.copy_from_slice(&*tag_b);
            self.expected_peer_tag.copy_from_slice(&*tag_a);
        }
        drop(tag_a);
        drop(tag_b);

        if !cpace::derive_session_keys_into(&self.sid, &*isk, &mut self.keys) {
            return Err(self.fail(Error::CryptoFailure));
        }
        self.state = State::KeysDerived;
        Ok(())
    }

    /// The own key confirmation tag (Ta for a guest, Tb for a host). Return `None` when the call is not allowed yet.
    /// A guest gets the tag only after the tag of the host is correct.
    pub fn local_confirmation(&self) -> Option<[u8; TAG_SIZE]> {
        let allowed = match self.role {
            GroupRole::Host => self.state == State::KeysDerived,
            GroupRole::Guest => self.is_confirmed(),
        };
        allowed.then_some(*self.local_tag)
    }

    /// Check the tag of the peer in constant time.
    pub fn verify_peer_confirmation(&mut self, peer_tag: &[u8]) -> Result<(), Error> {
        if self.state != State::KeysDerived {
            return Err(self.fail(Error::WrongState));
        }
        // The size of a tag is public. Only the content needs a constant-time compare.
        let equal =
            peer_tag.len() == TAG_SIZE && bool::from(self.expected_peer_tag.ct_eq(peer_tag));
        if !equal {
            return Err(self.fail(Error::ConfirmationFailed));
        }
        self.expected_peer_tag.zeroize();
        self.state = State::Confirmed;
        Ok(())
    }

    /// Return the keys one time, after both tags are correct. After that the session holds no keys.
    pub fn take_session_keys(&mut self) -> Option<SessionKeys> {
        if self.state != State::Confirmed {
            return None;
        }
        self.state = State::KeysTaken;
        Some(std::mem::take(&mut self.keys))
    }

    pub fn role(&self) -> GroupRole {
        self.role
    }

    pub fn is_confirmed(&self) -> bool {
        matches!(self.state, State::Confirmed | State::KeysTaken)
    }

    pub fn has_failed(&self) -> bool {
        self.state == State::Failed
    }

    /// The first error of the session. A call in the failed state does not hide the cause.
    pub fn error(&self) -> Option<Error> {
        self.error
    }

    /// Wipe all secrets and put the session in the failed state. Return the reason, for the caller to pass on.
    fn fail(&mut self, reason: Error) -> Error {
        self.wipe_secrets();
        if self.state != State::Failed {
            self.state = State::Failed;
            self.error = Some(reason);
        }
        reason
    }

    fn wipe_secrets(&mut self) {
        self.prs.zeroize();
        self.scalar.zeroize();
        self.local_tag.zeroize();
        self.expected_peer_tag.zeroize();
        self.keys.wipe();
    }
}

impl Drop for CpaceSession {
    fn drop(&mut self) {
        self.wipe_secrets();
    }
}

#[cfg(test)]
mod tests;
