// SPDX-License-Identifier: GPL-3.0-or-later
//! The wire layer of the group protocol `flutterplay/4`.
//!
//! The crate reads and writes exactly the bytes of the C++ code.
//! The C++ files are in `src/group`: `groupwire.*`, `sessionwire.cpp`, `sessionmessages.h`, and `SyncWire` of `synctransportlink.cpp`.
//! The crate has no Qt type, no I/O, and no crypto.
//! No input makes a function of this crate panic.
//!
//! - `qt`: the subset of `QDataStream` (`Qt_6_0`), with `Text` (`QString`) and `Blob` (`QByteArray`).
//! - `frames`: handshake frames, the type bytes, the close codes, and the size limits.
//! - `session`: the control messages (type 16 and higher).
//! - `sync`: the clock sync messages (types 1 to 3).
//! - `state`: the data types of the session and their limits.
//! - `name`: the sanitizer of the name of a group.

mod error;
pub mod frames;
pub mod name;
pub mod qt;
mod reader;
pub mod session;
pub mod state;
pub mod sync;
mod unicode_tables;

pub use error::{DecodeError, Reason};
pub use qt::{Blob, Text};
