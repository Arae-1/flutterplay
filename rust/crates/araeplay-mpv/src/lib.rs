// SPDX-License-Identifier: GPL-3.0-or-later
//! libmpv wrapper and the desktop implementation of [`araeplay_platform::AudioPlayer`].
//!
//! The crate has no Qt or KDE types. All `unsafe` code is in the module `ffi`. The crate denies
//! `unsafe_code` everywhere else.
//!
//! - [`MpvPlayer`] is the port of the C++ `MpvPlayer`. It runs in one thread. It does not block, and
//!   it reports its events through [`MpvPlayer::process_events`].
//! - [`MpvAudioPlayer`] runs one [`MpvPlayer`] in a thread of its own and pushes
//!   [`araeplay_platform::PlayerEvents`].

#![deny(unsafe_code)]

mod audio_player;
#[allow(unsafe_code)]
pub mod ffi;
mod player;

pub use audio_player::MpvAudioPlayer;
pub use player::{MpvPlayer, Options, PlayerEvent};
