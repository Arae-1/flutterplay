// SPDX-License-Identifier: GPL-3.0-or-later
//! Simulation tools for the tests and for a sync test tool (feature `testing`; the unit tests of the crate always
//! have them). They are not part of the product API.
//!
//! - `clock`: `ManualClock` and `SkewedClock` (`clock.h` of the C++ code).
//! - `random`: the random numbers of the C++ tests (`std::mt19937_64` and three distributions).
//! - `delaymodel`, `delayedchannel`, `simulatedlink`: the simulated network (`delaymodel.*`, `delayedchannel.*`,
//!   `simulatedlink.*`).
//! - `timers`: timers in virtual time, for the `TimerCommand` values of the state machines.
//! - `scripted`: a player that records the calls (`ScriptedPlayer` of `tst_syncguest.cpp`).
//! - `simplayer`: a model of the mpv player for the simulation of a whole group.
//! - `rig` and `world`: a member alone, and a group with a host, in virtual time.

pub mod clock;
pub mod delayedchannel;
pub mod delaymodel;
pub mod random;
pub mod rig;
pub mod scripted;
pub mod simplayer;
pub mod simulatedlink;
pub mod timers;
pub mod world;
