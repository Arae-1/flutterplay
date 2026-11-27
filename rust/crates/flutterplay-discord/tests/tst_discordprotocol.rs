// SPDX-License-Identifier: GPL-3.0-or-later
//! The port of tst_discordprotocol.cpp.
use flutterplay_discord::protocol::{
    FrameDecoder, INVALID_CLIENT_ID, MAX_PAYLOAD_SIZE, Op, encode_frame, handshake_payload,
    parse_message, set_activity_payload,
};
use serde_json::{Map, Value, json};

fn object(bytes: &[u8]) -> Map<String, Value> {
    match serde_json::from_slice::<Value>(bytes).unwrap() {
        Value::Object(object) => object,
        other => panic!("no object: {other}"),
    }
}

#[test]
fn frame_has_little_endian_header() {
    let bytes = encode_frame(Op::Frame, b"abc");
    assert_eq!(bytes[..8], [1, 0, 0, 0, 3, 0, 0, 0]);
    assert_eq!(&bytes[8..], b"abc");
}

#[test]
fn handshake_frame_has_version_one_and_the_id() {
    let payload = handshake_payload("700000000000000001");
    let value = object(&payload);
    assert_eq!(value["v"].as_i64(), Some(1));
    assert_eq!(value["client_id"].as_str(), Some("700000000000000001"));
    let bytes = encode_frame(Op::Handshake, &payload);
    assert_eq!(bytes[..4], [0, 0, 0, 0]);
    assert_eq!(bytes[4], payload.len() as u8);
}

#[test]
fn decodes_what_the_encoder_makes() {
    let mut decoder = FrameDecoder::new();
    decoder.feed(&encode_frame(Op::Ping, b"x"));
    let frame = decoder.next_frame().unwrap();
    assert_eq!(frame.op, Op::Ping);
    assert_eq!(frame.payload, b"x");
    assert!(decoder.next_frame().is_none());
    assert!(!decoder.failed());
}

#[test]
fn empty_payload_is_a_frame() {
    let mut decoder = FrameDecoder::new();
    decoder.feed(&encode_frame(Op::Pong, b""));
    let frame = decoder.next_frame().unwrap();
    assert_eq!(frame.op, Op::Pong);
    assert!(frame.payload.is_empty());
}

#[test]
fn frame_in_single_bytes() {
    let bytes = encode_frame(Op::Frame, br#"{"evt":"READY"}"#);
    let mut decoder = FrameDecoder::new();
    for byte in &bytes[..bytes.len() - 1] {
        decoder.feed(&[*byte]);
        assert!(decoder.next_frame().is_none());
    }
    decoder.feed(&bytes[bytes.len() - 1..]);
    assert_eq!(decoder.next_frame().unwrap().payload, br#"{"evt":"READY"}"#);
}

#[test]
fn two_frames_in_one_piece() {
    let mut decoder = FrameDecoder::new();
    let third = encode_frame(Op::Frame, b"three");
    let mut piece = encode_frame(Op::Frame, b"one");
    piece.extend(encode_frame(Op::Close, b"two"));
    piece.extend_from_slice(&third[..10]);
    decoder.feed(&piece);
    assert_eq!(decoder.next_frame().unwrap().payload, b"one");
    let second = decoder.next_frame().unwrap();
    assert_eq!(second.op, Op::Close);
    assert_eq!(second.payload, b"two");
    assert!(decoder.next_frame().is_none()); // The third frame is not complete: the header is here, but not the whole payload.
    assert!(!decoder.failed());
    decoder.feed(&third[10..]);
    assert_eq!(decoder.next_frame().unwrap().payload, b"three");
}

#[test]
fn unknown_operation_is_a_bad_frame() {
    let mut decoder = FrameDecoder::new();
    decoder.feed(&[9, 0, 0, 0, 0, 0, 0, 0]);
    assert!(decoder.next_frame().is_none());
    assert!(decoder.failed());
    // After a bad frame the decoder stays failed, even when good frames follow.
    decoder.feed(&encode_frame(Op::Frame, b"ok"));
    assert!(decoder.next_frame().is_none());
    assert!(decoder.failed());
}

#[test]
fn too_large_length_is_a_bad_frame() {
    let mut decoder = FrameDecoder::new();
    decoder.feed(&[1, 0, 0, 0, 0xff, 0xff, 0xff, 0xff]);
    assert!(decoder.next_frame().is_none());
    assert!(decoder.failed());
}

#[test]
fn largest_allowed_payload_is_accepted() {
    let mut decoder = FrameDecoder::new();
    decoder.feed(&encode_frame(
        Op::Frame,
        &vec![b'a'; MAX_PAYLOAD_SIZE as usize],
    ));
    let frame = decoder.next_frame().unwrap();
    assert_eq!(frame.payload.len(), MAX_PAYLOAD_SIZE as usize);
}

#[test]
fn set_activity_payload_has_pid_activity_and_nonce() {
    let activity = json!({"type": 2, "details": "Song"});
    let Value::Object(activity) = activity else {
        unreachable!()
    };
    let command = object(&set_activity_payload(4242, Some(&activity), "n-1"));
    assert_eq!(command["cmd"].as_str(), Some("SET_ACTIVITY"));
    assert_eq!(command["nonce"].as_str(), Some("n-1"));
    let args = command["args"].as_object().unwrap();
    assert_eq!(args["pid"].as_i64(), Some(4242));
    assert_eq!(args["activity"].as_object().unwrap(), &activity);
}

#[test]
fn clear_command_has_null_activity() {
    let command = object(&set_activity_payload(7, None, "n"));
    let args = command["args"].as_object().unwrap();
    assert!(args.contains_key("activity"));
    assert!(args["activity"].is_null());
}

#[test]
fn reads_ready_event() {
    let message =
        parse_message(br#"{"cmd":"DISPATCH","data":{"v":1,"config":{}},"evt":"READY"}"#).unwrap();
    assert!(message.is_ready());
    assert!(!message.is_error());
}

#[test]
fn reads_error_event() {
    let message = parse_message(
        br#"{"cmd":"SET_ACTIVITY","data":{"code":4000,"message":"bad"},"evt":"ERROR","nonce":"n"}"#,
    )
    .unwrap();
    assert!(message.is_error());
    assert_eq!(message.error_code, 4000);
    assert_eq!(message.error_message, "bad");
    assert_eq!(message.nonce, "n");
}

#[test]
fn reads_close_payload() {
    let message = parse_message(br#"{"code":4000,"message":"Invalid Client ID"}"#).unwrap();
    assert_eq!(message.error_code, INVALID_CLIENT_ID);
}

#[test]
fn text_that_is_no_object_gives_nothing() {
    assert!(parse_message(b"not json").is_none());
    assert!(parse_message(b"[1,2]").is_none());
    assert!(parse_message(b"").is_none());
}
