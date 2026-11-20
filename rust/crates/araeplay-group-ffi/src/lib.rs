//! The cxx bridge of the group crates for C++.
//!
//! The crates `araeplay_group_crypto` and `araeplay_group_wire` have `forbid(unsafe_code)` and no cxx, so the bridge is a separate crate. The bridge holds no logic.
//! It converts the types and calls the crates. A secret that crosses the bridge goes into a buffer of the caller,
//! and the caller wipes the buffer.
//! The bridge has no test entry point. The crate `araeplay_group_ffi_testing` has them, and only C++ tests link it.

// Links the crate that gives all cxx bridges the same build of cxx. See its Cargo.toml.
use araeplay_cxx_unify as _;

mod crypto;
mod wire;

pub use crypto::{ChannelHandle, CpaceHandle};
