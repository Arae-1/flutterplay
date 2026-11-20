//! The role of a device and the two keys of a connection. Port of `src/group/sessionkeys.h`.

use zeroize::{Zeroize, ZeroizeOnDrop};

/// The role of a device in the group handshake. The guest is the initiator. The host is the responder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupRole {
    Guest,
    Host,
}

/// The two keys of a connection, one for each direction (`DESIGN.md` section 6.5).
/// The object wipes the keys when it is dropped. A copy is not possible: the type has no `Clone`.
#[derive(Default)]
pub struct SessionKeys {
    pub guest_to_host: [u8; SessionKeys::KEY_SIZE],
    pub host_to_guest: [u8; SessionKeys::KEY_SIZE],
}

impl SessionKeys {
    pub const KEY_SIZE: usize = 32;

    /// Overwrite both keys with zeros.
    pub fn wipe(&mut self) {
        self.guest_to_host.zeroize();
        self.host_to_guest.zeroize();
    }
}

impl std::fmt::Debug for SessionKeys {
    /// The output never shows key bytes.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("SessionKeys(..)")
    }
}

impl Drop for SessionKeys {
    fn drop(&mut self) {
        self.wipe();
    }
}

impl ZeroizeOnDrop for SessionKeys {}
