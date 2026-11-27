// SPDX-License-Identifier: GPL-3.0-or-later
//! The messages of the clock sync, types 1 to 3 (`syncmessages.h` and `SyncWire` in
//! `synctransportlink.cpp` of the C++ code).
//! A payload is accepted only when it holds all fields and nothing more.
//! The `bool` byte is not checked here. Every byte that is not 0 is true, as in C++.

use crate::error::DecodeError;
use crate::qt::{Stream, Text, Writer};
use crate::reader::finish_fields;

/// Clock sync request from a member. `t1` is the time on the clock of the member at the send.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PingMessage {
    pub t1: i64,
}

/// Clock sync answer from the host. `t2` and `t3` are times on the clock of the host.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PongMessage {
    /// Copied from the ping.
    pub t1: i64,
    /// When the host received the ping.
    pub t2: i64,
    /// When the host sent this answer.
    pub t3: i64,
}

/// The state of the playback on the host.
#[derive(Clone, Debug, PartialEq)]
pub struct StateMessage {
    pub seq: u64,
    pub track_id: Text,
    pub position_ns: i64,
    pub host_time_ns: i64,
    pub playing: bool,
    pub speed: f64,
}

impl Default for StateMessage {
    fn default() -> Self {
        Self {
            seq: 0,
            track_id: Text::null(),
            position_ns: 0,
            host_time_ns: 0,
            playing: false,
            speed: 1.0,
        }
    }
}

pub fn encode_ping(ping: &PingMessage) -> Vec<u8> {
    let mut writer = Writer::new();
    writer.i64(ping.t1);
    writer.finish()
}

pub fn encode_pong(pong: &PongMessage) -> Vec<u8> {
    let mut writer = Writer::new();
    writer.i64(pong.t1).i64(pong.t2).i64(pong.t3);
    writer.finish()
}

pub fn encode_state(state: &StateMessage) -> Vec<u8> {
    let mut writer = Writer::new();
    writer
        .u64(state.seq)
        .text(&state.track_id)
        .i64(state.position_ns)
        .i64(state.host_time_ns)
        .bool(state.playing)
        .f64(state.speed);
    writer.finish()
}

pub fn decode_ping(payload: &[u8]) -> Result<PingMessage, DecodeError> {
    let mut stream = Stream::new(payload);
    let ping = PingMessage { t1: stream.i64() };
    finish_fields(&stream)?;
    Ok(ping)
}

pub fn decode_pong(payload: &[u8]) -> Result<PongMessage, DecodeError> {
    let mut stream = Stream::new(payload);
    let pong = PongMessage {
        t1: stream.i64(),
        t2: stream.i64(),
        t3: stream.i64(),
    };
    finish_fields(&stream)?;
    Ok(pong)
}

pub fn decode_state(payload: &[u8]) -> Result<StateMessage, DecodeError> {
    let mut stream = Stream::new(payload);
    let state = StateMessage {
        seq: stream.u64(),
        track_id: stream.text(),
        position_ns: stream.i64(),
        host_time_ns: stream.i64(),
        playing: stream.bool(),
        speed: stream.f64(),
    };
    finish_fields(&stream)?;
    Ok(state)
}
