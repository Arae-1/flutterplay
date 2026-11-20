//! The cxx bridge of the group crates for C++.
//!
//! The crate `araeplay_group_crypto` has `forbid(unsafe_code)`, so the bridge is a separate crate. The bridge holds no logic.
//! It converts the types and calls the crypto crate. A secret that crosses the bridge goes into a buffer of the caller,
//! and the caller wipes the buffer. The functions of the module `cpace` are the building blocks of the handshake. Only the
//! tests of C++ call them.

mod crypto;

pub use crypto::{ChannelHandle, CpaceHandle};
