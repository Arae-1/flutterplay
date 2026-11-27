// SPDX-License-Identifier: GPL-3.0-or-later
//! libmpv wrapper and the desktop implementation of [`flutterplay_platform::AudioPlayer`].
//!
//! The crate has no Qt or KDE types.
//! All `unsafe` code is in the private module `ffi`.
//! The modules `player` and `audio_player` have `#![forbid(unsafe_code)]`.
//!
//! - [`MpvPlayer`] is the port of the C++ `MpvPlayer`. It runs in one thread and it does not block.
//!   It reports its events through [`MpvPlayer::process_events`].
//! - [`MpvAudioPlayer`] runs one [`MpvPlayer`] in a thread of its own and pushes
//!   [`flutterplay_platform::PlayerEvents`].

mod audio_player;
mod ffi;
mod player;

pub use audio_player::MpvAudioPlayer;
pub use ffi::client_api_version;
pub use player::{MpvPlayer, Options, PlayerEvent, SeekState};
