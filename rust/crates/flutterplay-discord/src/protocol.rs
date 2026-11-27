// SPDX-License-Identifier: GPL-3.0-or-later
//! The protocol of the local socket of Discord ("RPC over IPC"): the frames, the payloads, and the messages.

use serde_json::{Map, Value, json};

/// The operation codes of the local socket of Discord.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Op {
    /// Client to Discord: the first frame of a connection.
    Handshake = 0,
    /// A command, a reply, or an event, as JSON.
    Frame = 1,
    /// Either side ends the connection. The payload can hold a code and a text.
    Close = 2,
    /// Discord asks for an answer. The answer is a Pong with the same payload.
    Ping = 3,
    Pong = 4,
}

impl Op {
    fn from_code(code: u32) -> Option<Op> {
        Some(match code {
            0 => Op::Handshake,
            1 => Op::Frame,
            2 => Op::Close,
            3 => Op::Ping,
            4 => Op::Pong,
            _ => return None,
        })
    }
}

/// A frame has a header of 8 bytes: the operation code and the length of the payload, both as 32-bit unsigned numbers in little-endian order.
pub const HEADER_SIZE: usize = 8;
/// The largest payload that the decoder accepts. A larger length is a bad frame. (Discord documents no limit. A real frame is far smaller.)
pub const MAX_PAYLOAD_SIZE: u32 = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub op: Op,
    pub payload: Vec<u8>,
}

pub fn encode_frame(op: Op, payload: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(HEADER_SIZE + payload.len());
    bytes.extend_from_slice(&(op as u32).to_le_bytes());
    bytes.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    bytes.extend_from_slice(payload);
    bytes
}

/// Cuts a stream of bytes into frames. The bytes of one frame can come in many pieces, and one piece can hold many frames.
/// A frame with an unknown operation code or a too large length is a bad frame: the decoder then stays in the failed state,
/// because the position of the next frame is not known.
#[derive(Debug, Default)]
pub struct FrameDecoder {
    buffer: Vec<u8>,
    failed: bool,
}

impl FrameDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        if !self.failed {
            self.buffer.extend_from_slice(bytes);
        }
    }

    /// The next complete frame, or nothing when the bytes of the next frame are not all here.
    pub fn next_frame(&mut self) -> Option<Frame> {
        if self.failed || self.buffer.len() < HEADER_SIZE {
            return None;
        }
        let code = u32::from_le_bytes(self.buffer[0..4].try_into().ok()?);
        let length = u32::from_le_bytes(self.buffer[4..8].try_into().ok()?);
        let op = match Op::from_code(code) {
            Some(op) if length <= MAX_PAYLOAD_SIZE => op,
            _ => {
                self.failed = true;
                self.buffer.clear();
                return None;
            }
        };
        let end = HEADER_SIZE + length as usize;
        if self.buffer.len() < end {
            return None;
        }
        let payload = self.buffer[HEADER_SIZE..end].to_vec();
        self.buffer.drain(..end);
        Some(Frame { op, payload })
    }

    pub fn failed(&self) -> bool {
        self.failed
    }
}

/// The payload of the handshake: the version 1 of the protocol and the application ID.
pub fn handshake_payload(application_id: &str) -> Vec<u8> {
    json!({"v": 1, "client_id": application_id})
        .to_string()
        .into_bytes()
}

/// The payload of the command SET_ACTIVITY. Without an activity, the command clears the activity of the process.
pub fn set_activity_payload(
    pid: i64,
    activity: Option<&Map<String, Value>>,
    nonce: &str,
) -> Vec<u8> {
    let activity = activity.map_or(Value::Null, |object| Value::Object(object.clone()));
    json!({"cmd": "SET_ACTIVITY", "args": {"pid": pid, "activity": activity}, "nonce": nonce})
        .to_string()
        .into_bytes()
}

/// What the application needs from a JSON message of Discord.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Message {
    pub cmd: String,
    pub evt: String,
    pub nonce: String,
    /// The values of an error (the event "ERROR", or the payload of a Close frame). 0 when there is none.
    pub error_code: i32,
    pub error_message: String,
}

impl Message {
    pub fn is_ready(&self) -> bool {
        self.evt == "READY"
    }

    pub fn is_error(&self) -> bool {
        self.evt == "ERROR"
    }
}

/// The code of the error that Discord gives for an application ID that it does not know ("Invalid Client ID").
pub const INVALID_CLIENT_ID: i32 = 4000;

fn text(object: &Map<String, Value>, key: &str) -> String {
    object
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// Read a message. Nothing for a payload that is not a JSON object.
pub fn parse_message(payload: &[u8]) -> Option<Message> {
    let Value::Object(object) = serde_json::from_slice::<Value>(payload).ok()? else {
        return None;
    };
    // An error event holds its values in "data". The payload of a Close frame holds them at the top.
    let empty = Map::new();
    let data = object
        .get("data")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let source = if data.contains_key("code") {
        data
    } else {
        &object
    };
    let error_code = source
        .get("code")
        .and_then(|code| {
            code.as_i64()
                .or_else(|| code.as_f64().map(|number| number as i64))
        })
        .unwrap_or(0) as i32;
    Some(Message {
        cmd: text(&object, "cmd"),
        evt: text(&object, "evt"),
        nonce: text(&object, "nonce"),
        error_code,
        error_message: text(source, "message"),
    })
}
