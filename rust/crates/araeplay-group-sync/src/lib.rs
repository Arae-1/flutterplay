// SPDX-License-Identifier: GPL-3.0-or-later
//! The sync logic of the group protocol `araeplay/4`, ported from `src/group` of the C++ code.
//!
//! The crate has no runtime, no socket, no thread, no file path, and no Qt type. It never reads a clock by
//! itself: a type that needs the time gets a [`Clock`]. It never starts a timer: a state machine gives
//! [`TimerCommand`] values in its output, and the owner runs the timers and calls `on_timer`. It never sends a
//! message: a state machine gives the messages in its output, and the owner sends them.
//!
//! - [`clock`]: the [`Clock`] trait.
//! - [`clocksync`]: the estimate of the offset between the clock of the host and the clock of a member.
//! - [`driftcontroller`]: the choice between a change of the speed and a seek.
//! - [`syncmath`]: the target position and the offset between two readings.
//! - [`syncplayer`]: the [`SyncPlayer`] trait of the audio player.
//! - [`synchost`] and [`syncguest`]: the state machines of the host and a member.
//! - [`peerwatchdog`]: the finder of a peer that has vanished.
//! - `testing` (feature `testing`): simulation tools.
//!
//! The messages are the types of `araeplay_group_wire`.

pub mod clock;
pub mod clocksync;
pub mod driftcontroller;
pub mod peerwatchdog;
mod stdsort;
pub mod syncguest;
pub mod synchost;
pub mod syncmath;
pub mod syncplayer;
mod timer;

#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use araeplay_group_wire::Text;
pub use araeplay_group_wire::sync::{PingMessage, PongMessage, StateMessage};
pub use clock::Clock;
pub use syncplayer::SyncPlayer;
pub use timer::TimerCommand;
