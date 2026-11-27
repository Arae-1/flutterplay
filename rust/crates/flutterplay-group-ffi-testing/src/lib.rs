//! The cxx bridge of the group crypto for the C++ tests.
//!
//! The product bridge `flutterplay_group_ffi` has no test entry point. This crate has them.
//! It has the building blocks of CPace (with the shared point K, the ISK, and the MAC key as plain bytes).
//! It also has a session with a fixed scalar, and a channel with settable counters.
//! The crate has its own types. It has no link to the handles of the product bridge.
//! Only the test targets of C++ link it. The product library and the application never link it.

// Links the crate that gives all cxx bridges the same build of cxx. See its Cargo.toml.
use flutterplay_cxx_unify as _;

mod testing;
