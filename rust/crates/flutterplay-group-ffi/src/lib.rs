//! The cxx bridge of the group crates for C++.
//!
//! The crates `flutterplay_group_crypto` and `flutterplay_group_wire` have `forbid(unsafe_code)`. They have no cxx.
//! So the bridge is a separate crate. The bridge holds no logic.
//! It converts the types and calls the crates.
//! A secret that crosses the bridge goes into a buffer of the caller. The caller wipes the buffer.
//! The bridge has no test entry point. The crate `flutterplay_group_ffi_testing` has them.
//! Only C++ tests link that crate.

// Links the crate that gives all cxx bridges the same build of cxx. See its Cargo.toml.
use flutterplay_cxx_unify as _;

mod crypto;
mod wire;

pub use crypto::{ChannelHandle, CpaceHandle};
