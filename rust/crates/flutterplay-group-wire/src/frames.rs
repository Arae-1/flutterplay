// SPDX-License-Identifier: GPL-3.0-or-later
//! Handshake frames, the type bytes, the close codes, and the size limits (`groupwire.h` and
//! `groupwire.cpp` of the C++ code).
//! The handshake frames are plain.
//! The messages of the encrypted channel are `type byte + payload`.
//! The channel seals them. The crate of the crypto does that.

use crate::error::DecodeError;
use crate::qt::{Blob, Stream, Writer};
use crate::reader::finish_fields;

/// The type byte of a handshake frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum HandshakeType {
    Join = 1,
    Hello = 2,
    Pake = 3,
    Confirm = 4,
}

impl HandshakeType {
    pub fn from_u8(value: u8) -> Option<Self> {
        match value {
            1 => Some(Self::Join),
            2 => Some(Self::Hello),
            3 => Some(Self::Pake),
            4 => Some(Self::Confirm),
            _ => None,
        }
    }
}

/// The type byte of a message in the encrypted channel.
/// The transport passes the type as a number. So a type that is not in this list is not an error of the wire layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum MessageType {
    Ping = 1,
    Pong = 2,
    State = 3,

    // Host to member: the control layer.
    Snapshot = 16,
    QueueInsert = 17,
    QueueRemove = 18,
    QueueMove = 19,
    QueueClear = 20,
    Playback = 21,
    ModeChanged = 22,
    Members = 23,
    SuggestionAdded = 24,
    SuggestionRemoved = 25,
    Notice = 26,
    CommandResult = 27,
    Probe = 28,

    // Member to host: the control layer.
    Hello = 32,
    Command = 33,
}

impl MessageType {
    pub fn from_u8(value: u8) -> Option<Self> {
        Some(match value {
            1 => Self::Ping,
            2 => Self::Pong,
            3 => Self::State,
            16 => Self::Snapshot,
            17 => Self::QueueInsert,
            18 => Self::QueueRemove,
            19 => Self::QueueMove,
            20 => Self::QueueClear,
            21 => Self::Playback,
            22 => Self::ModeChanged,
            23 => Self::Members,
            24 => Self::SuggestionAdded,
            25 => Self::SuggestionRemoved,
            26 => Self::Notice,
            27 => Self::CommandResult,
            28 => Self::Probe,
            32 => Self::Hello,
            33 => Self::Command,
            _ => return None,
        })
    }

    /// True for the types of the control layer. The clock sync uses the lower types.
    pub fn is_control_type(type_byte: u8) -> bool {
        type_byte >= Self::Snapshot as u8
    }
}

/// The WebSocket close codes of the application (the range 4000 to 4999 is for private use).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub enum CloseCode {
    HandshakeFailed = 4000,
    VersionMismatch = 4001,
    Full = 4002,
    Kicked = 4003,
    SessionEnded = 4004,
    Busy = 4005,
    HandshakeTimeout = 4006,
    JoinClosed = 4007,
    /// The same guest joined again on a new connection. The host closes the old connection with this code.
    Replaced = 4008,
}

impl CloseCode {
    pub fn from_u16(value: u16) -> Option<Self> {
        Some(match value {
            4000 => Self::HandshakeFailed,
            4001 => Self::VersionMismatch,
            4002 => Self::Full,
            4003 => Self::Kicked,
            4004 => Self::SessionEnded,
            4005 => Self::Busy,
            4006 => Self::HandshakeTimeout,
            4007 => Self::JoinClosed,
            4008 => Self::Replaced,
            _ => return None,
        })
    }
}

/// The largest payload of one message, in bytes. The type byte and the tag are not part of it.
pub const MAX_PAYLOAD_SIZE: usize = 1 << 20;
/// The largest frame before and in the handshake, in bytes. The WebSocket layer enforces it.
pub const MAX_HANDSHAKE_FRAME_SIZE: usize = 1024;
/// The size of the tag of the encrypted channel, in bytes.
pub const TAG_SIZE: usize = 16;
/// The largest frame in the encrypted channel: type byte, payload, and tag. The WebSocket layer enforces it.
pub const MAX_FRAME_SIZE: usize = 1 + MAX_PAYLOAD_SIZE + TAG_SIZE;

/// A split handshake frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandshakeFrame {
    pub type_: HandshakeType,
    pub body: Vec<u8>,
}

/// Body of the handshake message `join`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Join {
    pub version: Blob,
    pub guest_id: Blob,
}

/// Body of the handshake message `hello`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hello {
    pub version: Blob,
    pub host_id: Blob,
    pub group_id: Blob,
    pub sid: Blob,
}

/// Make a handshake frame: the type byte and the body.
pub fn encode_handshake(type_: HandshakeType, body: &[u8]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(1 + body.len());
    frame.push(type_ as u8);
    frame.extend_from_slice(body);
    frame
}

/// Split a handshake frame. Return no value when the frame is empty or the type is not known.
/// The size of the frame is not checked here. The WebSocket layer does it.
pub fn decode_handshake(frame: &[u8]) -> Option<HandshakeFrame> {
    let (&type_byte, body) = frame.split_first()?;
    Some(HandshakeFrame {
        type_: HandshakeType::from_u8(type_byte)?,
        body: body.to_vec(),
    })
}

pub fn encode_join(join: &Join) -> Vec<u8> {
    let mut writer = Writer::new();
    writer.blob(&join.version).blob(&join.guest_id);
    writer.finish()
}

pub fn decode_join(body: &[u8]) -> Result<Join, DecodeError> {
    let mut stream = Stream::new(body);
    let join = Join {
        version: stream.blob(),
        guest_id: stream.blob(),
    };
    finish_fields(&stream)?;
    Ok(join)
}

pub fn encode_hello(hello: &Hello) -> Vec<u8> {
    let mut writer = Writer::new();
    writer
        .blob(&hello.version)
        .blob(&hello.host_id)
        .blob(&hello.group_id)
        .blob(&hello.sid);
    writer.finish()
}

pub fn decode_hello(body: &[u8]) -> Result<Hello, DecodeError> {
    let mut stream = Stream::new(body);
    let hello = Hello {
        version: stream.blob(),
        host_id: stream.blob(),
        group_id: stream.blob(),
        sid: stream.blob(),
    };
    finish_fields(&stream)?;
    Ok(hello)
}

/// Make the plaintext of a message for the encrypted channel: the type byte and the payload.
/// Return no value when the payload is larger than `MAX_PAYLOAD_SIZE`. The C++ transports refuse to send it.
pub fn plaintext_of_message(type_byte: u8, payload: &[u8]) -> Option<Vec<u8>> {
    if payload.len() > MAX_PAYLOAD_SIZE {
        return None;
    }
    let mut plaintext = Vec::with_capacity(1 + payload.len());
    plaintext.push(type_byte);
    plaintext.extend_from_slice(payload);
    Some(plaintext)
}

/// Split the plaintext of a received message into the type byte and the payload.
/// Return no value when the plaintext is empty. The C++ transports then close the connection.
pub fn split_plaintext(plaintext: &[u8]) -> Option<(u8, &[u8])> {
    plaintext
        .split_first()
        .map(|(&type_byte, rest)| (type_byte, rest))
}
