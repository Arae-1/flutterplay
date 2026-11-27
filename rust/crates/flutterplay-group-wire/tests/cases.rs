// SPDX-License-Identifier: GPL-3.0-or-later
//! The wire cases of the C++ tests, ported:
//! - `tst_groupsession`: messagesSurviveTheEncoding, aGroupNameWithForbiddenCharactersOrTooLongIsRejected,
//!   aMessageThatCannotBeReadIsLoggedWithItsKindAndTheProblem, theLengthOfASongSurvivesTheEncodingAndHasLimits
//!   (the part of the codec), probeSurvivesTheEncodingAndHasLimits, badPayloadsAreRejected, and the
//!   payloads of garbageAndSpoofingAreHandled (the part of the codec).
//! - `tst_synctransportlink`: messagesSurviveTheEncoding.
//! - `tst_grouptransport`: the use of the handshake codec and of the payload limit.
//! - `tst_discovery`: sanitize, sanitizeNeverCutsCharacter.
//!
//! A kind that is out of range cannot be built in Rust, because the fields are enums.
//! So the C++ cases with `CommandKind(200)` and `CommandResult(13)` change the byte of the encoded payload.

use flutterplay_group_wire::frames::{
    self, HandshakeType, MAX_FRAME_SIZE, MAX_HANDSHAKE_FRAME_SIZE, MAX_PAYLOAD_SIZE, MessageType,
};
use flutterplay_group_wire::name::{MAX_NAME_BYTES, sanitize_group_name};
use flutterplay_group_wire::session::{
    self, Command, CommandKind, CommandMessage, CommandResult, Hello, Notice, NoticeAction,
    Placement, Playback, Probe, ResultMessage, Snapshot,
};
use flutterplay_group_wire::state::{
    GroupMode, GroupState, MemberInfo, ProbeSample, QueueItem, RepeatMode, SongInfo, Suggestion,
    limits,
};
use flutterplay_group_wire::sync::{self, PingMessage, PongMessage, StateMessage};
use flutterplay_group_wire::{Blob, DecodeError, Reason, Text};

fn t(text: &str) -> Text {
    Text::from(text)
}

fn repeat(unit: char, count: usize) -> Text {
    Text::from(unit.to_string().repeat(count).as_str())
}

/// The helper `song` of tst_groupsession.cpp.
fn song(id: &str) -> SongInfo {
    SongInfo {
        song_id: t(id),
        title: t(&format!("Title {id}")),
        artist: t(&format!("Artist {id}")),
        album: t(&format!("Album {id}")),
        duration_ms: 0,
    }
}

fn command(kind: CommandKind) -> Command {
    Command {
        kind,
        ..Command::default()
    }
}

fn add(id: &str, placement: Placement, target: u64) -> Command {
    Command {
        song: song(id),
        placement,
        target_id: target,
        ..command(CommandKind::Add)
    }
}

fn item(id: u64, song: SongInfo, added_by: &str) -> QueueItem {
    QueueItem {
        item_id: id,
        song,
        added_by: t(added_by),
    }
}

fn error_text(error: DecodeError) -> String {
    error.to_string()
}

#[test]
fn messages_survive_the_encoding() {
    let mut c = add("a", Placement::AfterItem, 9);
    c.position_ns = 5;
    c.flag = true;
    c.repeat = RepeatMode::One;
    c.mode = GroupMode::HostControl;
    let decoded = session::decode_command(&session::encode_command(&CommandMessage {
        request_id: 7,
        command: c.clone(),
    }))
    .unwrap();
    assert_eq!(decoded.request_id, 7);
    assert_eq!(decoded.command.song, c.song);
    assert_eq!(decoded.command.placement, Placement::AfterItem);
    assert_eq!(decoded.command.target_id, 9);
    assert_eq!(decoded.command.repeat, RepeatMode::One);
    assert_eq!(decoded.command.mode, GroupMode::HostControl);
    assert!(decoded.command.flag);
    assert!(!decoded.command.state_seen);

    let mut guarded = command(CommandKind::Next);
    guarded.state_seen = true;
    guarded.seen_item_id = 77;
    guarded.seen_playing = true;
    let seen = session::decode_command(&session::encode_command(&CommandMessage {
        request_id: 8,
        command: guarded,
    }))
    .unwrap();
    assert!(seen.command.state_seen);
    assert_eq!(seen.command.seen_item_id, 77);
    assert!(seen.command.seen_playing);

    let lost = session::decode_result(&session::encode_result(&ResultMessage {
        request_id: 9,
        result: CommandResult::Stale,
        winner_name: t("Sam"),
    }))
    .unwrap();
    assert_eq!(lost.result, CommandResult::Stale);
    assert!(lost.winner_name.same_text(&t("Sam")));
    for code in [CommandResult::PlayWins, CommandResult::SeekTaken] {
        let message = ResultMessage {
            request_id: 1,
            result: code,
            winner_name: Text::null(),
        };
        assert_eq!(
            session::decode_result(&session::encode_result(&message))
                .unwrap()
                .result,
            code
        );
    }

    let snapshot = Snapshot {
        state: GroupState {
            group_name: t("Friday"),
            mode: GroupMode::HostControl,
            version: 12,
            queue: vec![item(1, song("a"), "Sam")],
            current_item_id: 1,
            playing: true,
            position_ns: 123_456_789_012,
            shuffle: true,
            repeat: RepeatMode::All,
            members: vec![
                MemberInfo {
                    member_id: 0,
                    name: t("Host"),
                },
                MemberInfo {
                    member_id: 3,
                    name: t("Sam"),
                },
            ],
            suggestions: vec![Suggestion {
                suggestion_id: 4,
                member_id: 3,
                member_name: t("Sam"),
                song: song("b"),
            }],
            ..GroupState::default()
        },
        self_id: 3,
        self_name: t("Sam"),
    };
    let back = session::decode_snapshot(&session::encode_snapshot(&snapshot)).unwrap();
    assert_eq!(back.state, snapshot.state);
    assert_eq!(back.self_id, 3);
    assert!(back.self_name.same_text(&t("Sam")));

    let notice = session::decode_notice(&session::encode_notice(&Notice {
        member_name: t("Sam"),
        action: NoticeAction::Seek,
    }))
    .unwrap();
    assert_eq!(notice.action, NoticeAction::Seek);
    let playback = Playback {
        version: 3,
        current_item_id: 1,
        playing: true,
        position_ns: 5,
        shuffle: false,
        repeat: RepeatMode::One,
        upcoming_item_id: 0,
        advanced: false,
    };
    assert_eq!(
        session::decode_playback(&session::encode_playback(&playback)),
        Ok(playback)
    );
    assert!(
        session::decode_result(&session::encode_result(&ResultMessage {
            request_id: 1,
            result: CommandResult::ItemGone,
            winner_name: Text::null(),
        }))
        .is_ok()
    );
}

fn snapshot_with_group_name(name: Text) -> Vec<u8> {
    session::encode_snapshot(&Snapshot {
        state: GroupState {
            group_name: name,
            ..GroupState::default()
        },
        ..Snapshot::default()
    })
}

#[test]
fn a_group_name_with_forbidden_characters_or_too_long_is_rejected() {
    let bad = [
        t("Fri\nday"),
        t("Fri\u{1}day"),
        t("Fri\u{200B}day"),
        t(" Friday"),
        repeat('x', limits::MAX_GROUP_NAME_UNITS + 1),
        repeat('\u{E9}', MAX_NAME_BYTES / 2 + 1),
    ];
    let mut texts = Vec::new();
    for name in &bad {
        let result = session::decode_snapshot(&snapshot_with_group_name(name.clone()));
        let error = result.expect_err(&name.to_string_lossy());
        texts.push(error_text(error));
    }
    assert!(
        texts
            .iter()
            .any(|text| text
                .starts_with("the name of the group has characters that are not allowed"))
    );
    assert!(
        texts
            .iter()
            .any(|text| text.starts_with("a text is longer than the limit"))
    );
    assert!(session::decode_snapshot(&snapshot_with_group_name(t("Friday \u{E9}"))).is_ok());
}

#[test]
fn a_message_that_cannot_be_read_is_reported_with_the_problem() {
    let mut long_title = Snapshot::default();
    let mut long_song = song("a");
    long_song.title = repeat('x', limits::MAX_TEXT_CHARS + 1);
    long_title.state.queue.push(item(1, long_song, ""));
    let error = session::decode_snapshot(&session::encode_snapshot(&long_title)).unwrap_err();
    assert!(matches!(
        error,
        DecodeError::Field {
            reason: Reason::TextTooLong,
            ..
        }
    ));
    assert!(error_text(error).starts_with("a text is longer than the limit (at byte "));

    let mut bad_length = Snapshot::default();
    let mut long_song = song("a");
    long_song.duration_ms = limits::MAX_SONG_DURATION_MS + 1;
    bad_length.state.queue.push(item(1, long_song, ""));
    let error = session::decode_snapshot(&session::encode_snapshot(&bad_length)).unwrap_err();
    assert!(error_text(error).contains("the length of a song is outside the limits"));

    let result = session::encode_result(&ResultMessage {
        request_id: 1,
        result: CommandResult::Stale,
        winner_name: t("Sam"),
    });
    let error = session::decode_result(&result[..result.len() - 1]).unwrap_err();
    assert!(error_text(error).starts_with("the data ends too early"));
    let mut longer = result.clone();
    longer.push(b'x');
    let error = session::decode_result(&longer).unwrap_err();
    assert_eq!(error, DecodeError::TrailingBytes { count: 1 });
    assert!(error_text(error).contains("1 bytes are left after the last field"));
}

#[test]
fn the_length_of_a_song_survives_the_encoding_and_has_limits() {
    let mut with_length = song("a");
    with_length.duration_ms = 200_440;
    let mut c = add("a", Placement::End, 0);
    c.song = with_length;
    let back = session::decode_command(&session::encode_command(&CommandMessage {
        request_id: 1,
        command: c.clone(),
    }))
    .unwrap();
    assert_eq!(back.command.song.duration_ms, 200_440);

    for wrong in [-1, limits::MAX_SONG_DURATION_MS + 1] {
        c.song.duration_ms = wrong;
        assert!(!c.song.is_valid());
        let payload = session::encode_command(&CommandMessage {
            request_id: 1,
            command: c.clone(),
        });
        assert!(session::decode_command(&payload).is_err());
    }
    c.song.duration_ms = limits::MAX_SONG_DURATION_MS;
    assert!(c.song.is_valid());
    let payload = session::encode_command(&CommandMessage {
        request_id: 1,
        command: c,
    });
    assert!(session::decode_command(&payload).is_ok());
}

#[test]
fn probe_survives_the_encoding_and_has_limits() {
    let probe = Probe {
        samples: vec![
            ProbeSample {
                song_id: t("a"),
                title: t("Title"),
                artist: t("Artist"),
            },
            ProbeSample {
                song_id: t("b"),
                title: Text::null(),
                artist: Text::null(),
            },
        ],
    };
    let back = session::decode_probe(&session::encode_probe(&probe)).unwrap();
    assert_eq!(back, probe);
    assert!(session::decode_probe(&session::encode_probe(&Probe::default())).is_ok());

    let sample = |id: &str| ProbeSample {
        song_id: t(id),
        title: Text::null(),
        artist: Text::null(),
    };
    let mut full = Probe::default();
    for i in 0..limits::MAX_PROBE_SAMPLES {
        full.samples.push(sample(&i.to_string()));
    }
    assert!(session::decode_probe(&session::encode_probe(&full)).is_ok());
    full.samples.push(sample("x"));
    assert!(session::decode_probe(&session::encode_probe(&full)).is_err());

    let good = session::encode_probe(&probe);
    let mut longer = good.clone();
    longer.push(b'x');
    assert!(session::decode_probe(&longer).is_err());
    assert!(session::decode_probe(&good[..good.len() - 1]).is_err());
    let one = |sample: ProbeSample| {
        session::encode_probe(&Probe {
            samples: vec![sample],
        })
    };
    assert!(
        session::decode_probe(&one(ProbeSample {
            song_id: repeat('x', limits::MAX_SONG_ID_CHARS + 1),
            ..ProbeSample::default()
        }))
        .is_err()
    );
    assert!(
        session::decode_probe(&one(ProbeSample {
            song_id: t("a"),
            title: repeat('x', limits::MAX_TEXT_CHARS + 1),
            ..ProbeSample::default()
        }))
        .is_err()
    );
    assert!(
        session::decode_probe(&one(ProbeSample {
            song_id: t("a"),
            artist: repeat('x', limits::MAX_TEXT_CHARS + 1),
            ..ProbeSample::default()
        }))
        .is_err()
    );
}

/// The offset of the kind byte in a command: the request id (4 bytes) comes first.
const COMMAND_KIND_OFFSET: usize = 4;

#[test]
fn bad_payloads_are_rejected() {
    let good = session::encode_command(&CommandMessage {
        request_id: 1,
        command: add("a", Placement::End, 0),
    });
    assert!(session::decode_command(&good).is_ok());
    let mut longer = good.clone();
    longer.push(b'x');
    assert!(session::decode_command(&longer).is_err());
    assert!(session::decode_command(&good[..good.len() - 1]).is_err());
    assert!(session::decode_command(&[]).is_err());
    assert!(session::decode_command(&vec![0xFF; 5000]).is_err());

    let mut too_long = add("a", Placement::End, 0);
    too_long.song.title = repeat('x', limits::MAX_TEXT_CHARS + 1);
    assert!(
        session::decode_command(&session::encode_command(&CommandMessage {
            request_id: 1,
            command: too_long,
        }))
        .is_err()
    );

    // CommandKind(200)
    let mut bad_kind = session::encode_command(&CommandMessage {
        request_id: 1,
        command: command(CommandKind::Play),
    });
    bad_kind[COMMAND_KIND_OFFSET] = 200;
    assert!(session::decode_command(&bad_kind).is_err());

    // A list length above the limit is refused before the list is read.
    let mut snapshot = Snapshot::default();
    for i in 0..=limits::MAX_QUEUE_ITEMS {
        snapshot.state.queue.push(item(i as u64 + 1, song("a"), ""));
    }
    assert!(session::decode_snapshot(&session::encode_snapshot(&snapshot)).is_err());
    assert!(
        session::decode_hello(&session::encode_hello(&Hello {
            name: repeat('x', 100)
        }))
        .is_err()
    );

    let result = session::encode_result(&ResultMessage {
        request_id: 1,
        result: CommandResult::Stale,
        winner_name: t("Sam"),
    });
    assert!(session::decode_result(&result).is_ok());
    let mut longer = result.clone();
    longer.push(b'x');
    assert!(session::decode_result(&longer).is_err());
    assert!(session::decode_result(&result[..result.len() - 1]).is_err());
    assert!(
        session::decode_result(&session::encode_result(&ResultMessage {
            request_id: 1,
            result: CommandResult::Stale,
            winner_name: repeat('x', 100),
        }))
        .is_err()
    );
    // CommandResult(13): the byte after the request id.
    let mut bad_result = session::encode_result(&ResultMessage::default());
    bad_result[4] = 13;
    assert!(session::decode_result(&bad_result).is_err());
    bad_result[4] = 12;
    assert!(session::decode_result(&bad_result).is_ok());
}

#[test]
fn garbage_payloads_are_rejected_by_every_decoder() {
    type Decoder = fn(&[u8]) -> bool;
    let decoders: [(&str, Decoder); 15] = [
        ("hello", |b| session::decode_hello(b).is_ok()),
        ("command", |b| session::decode_command(b).is_ok()),
        ("snapshot", |b| session::decode_snapshot(b).is_ok()),
        ("queue_insert", |b| session::decode_queue_insert(b).is_ok()),
        ("queue_remove", |b| session::decode_queue_remove(b).is_ok()),
        ("queue_move", |b| session::decode_queue_move(b).is_ok()),
        ("queue_clear", |b| session::decode_queue_clear(b).is_ok()),
        ("playback", |b| session::decode_playback(b).is_ok()),
        ("mode_changed", |b| session::decode_mode_changed(b).is_ok()),
        ("members", |b| session::decode_members(b).is_ok()),
        ("suggestion_added", |b| {
            session::decode_suggestion_added(b).is_ok()
        }),
        ("suggestion_removed", |b| {
            session::decode_suggestion_removed(b).is_ok()
        }),
        ("notice", |b| session::decode_notice(b).is_ok()),
        ("probe", |b| session::decode_probe(b).is_ok()),
        ("result", |b| session::decode_result(b).is_ok()),
    ];
    // The payloads of garbageAndSpoofingAreHandled: empty, 300 bytes of 0xFF, 2 000 000 bytes of 'x'.
    let payloads = [vec![], vec![0xFF; 300], vec![b'x'; 2_000_000]];
    for (name, decoder) in decoders {
        for payload in &payloads {
            assert!(
                !decoder(payload),
                "{name} accepts a payload of {} bytes",
                payload.len()
            );
        }
    }
    // The types of the same case: 99 and 0 are not message types.
    assert_eq!(MessageType::from_u8(99), None);
    assert_eq!(MessageType::from_u8(0), None);
}

#[test]
fn sync_messages_survive_the_encoding() {
    let pong = sync::decode_pong(&sync::encode_pong(&PongMessage {
        t1: 1,
        t2: 2,
        t3: 3,
    }))
    .unwrap();
    assert_eq!((pong.t1, pong.t2, pong.t3), (1, 2, 3));

    let second = 1_000_000_000;
    let state = StateMessage {
        seq: 7,
        track_id: t("song-1"),
        position_ns: 5 * second,
        host_time_ns: 9 * second,
        playing: true,
        speed: 0.99,
    };
    let decoded = sync::decode_state(&sync::encode_state(&state)).unwrap();
    assert_eq!(decoded, state);

    assert!(sync::decode_ping(b"short").is_err());
    assert!(sync::decode_pong(&sync::encode_ping(&PingMessage { t1: 1 })).is_err());
}

#[test]
fn a_clock_sync_flag_byte_that_is_not_0_or_1_means_true() {
    let mut bytes = sync::encode_state(&StateMessage {
        track_id: t("ab"),
        ..StateMessage::default()
    });
    // seq (8), track id (4 + 4), position (8), host time (8), then the flag byte.
    let flag = 8 + 8 + 8 + 8;
    assert_eq!(bytes[flag], 0);
    for value in [1, 2, 0xFF] {
        bytes[flag] = value;
        assert!(sync::decode_state(&bytes).unwrap().playing);
    }
}

#[test]
fn handshake_frames_and_bodies_survive_the_encoding() {
    for (type_, byte) in [
        (HandshakeType::Join, 1),
        (HandshakeType::Hello, 2),
        (HandshakeType::Pake, 3),
        (HandshakeType::Confirm, 4),
    ] {
        let frame = frames::encode_handshake(type_, b"body");
        assert_eq!(frame, [&[byte][..], b"body"].concat());
        let parsed = frames::decode_handshake(&frame).unwrap();
        assert_eq!(parsed.type_, type_);
        assert_eq!(parsed.body, b"body");
    }
    // An empty body is valid. An empty frame and an unknown type are not.
    assert_eq!(frames::decode_handshake(&[1]).unwrap().body, b"");
    assert!(frames::decode_handshake(&[]).is_none());
    for byte in [0, 5, 99, 255] {
        assert!(frames::decode_handshake(&[byte, 1, 2]).is_none());
    }

    let guest_id = Blob::from(vec![7; 16]);
    for version in [
        "flutterplay/0",
        "flutterplay/3 cpace-ristretto255-sha512 draft-irtf-cfrg-cpace-21",
    ] {
        let join = frames::Join {
            version: Blob::from(version.as_bytes()),
            guest_id: guest_id.clone(),
        };
        assert_eq!(frames::decode_join(&frames::encode_join(&join)), Ok(join));
    }
    let hello = frames::Hello {
        version: Blob::from(&b"flutterplay/0"[..]),
        host_id: Blob::from(vec![1; 16]),
        group_id: Blob::from(vec![2; 16]),
        sid: Blob::from(vec![3; 16]),
    };
    assert_eq!(
        frames::decode_hello(&frames::encode_hello(&hello)),
        Ok(hello)
    );

    // Bytes after the last field, and a body that is cut short, are errors.
    let join = frames::encode_join(&frames::Join::default());
    assert!(frames::decode_join(&join).is_ok());
    assert!(frames::decode_join(&[join.clone(), vec![0]].concat()).is_err());
    assert!(frames::decode_join(&join[..join.len() - 1]).is_err());
}

#[test]
fn the_payload_limit_and_the_sizes_of_frames() {
    assert_eq!(MAX_PAYLOAD_SIZE, 1 << 20);
    assert_eq!(MAX_HANDSHAKE_FRAME_SIZE, 1024);
    assert_eq!(MAX_FRAME_SIZE, 1 + (1 << 20) + 16);
    // tst_grouptransport: a payload of the largest size goes, a payload of one byte more does not.
    let largest = frames::plaintext_of_message(1, &vec![b'x'; MAX_PAYLOAD_SIZE]).unwrap();
    assert_eq!(largest.len(), 1 + MAX_PAYLOAD_SIZE);
    assert!(frames::plaintext_of_message(1, &vec![b'x'; MAX_PAYLOAD_SIZE + 1]).is_none());
    // The transport splits the plaintext of a received frame. An empty plaintext is an error.
    assert_eq!(
        frames::split_plaintext(&[16, 1, 2]),
        Some((16, &[1, 2][..]))
    );
    assert_eq!(frames::split_plaintext(&[16]), Some((16, &[][..])));
    assert_eq!(frames::split_plaintext(&[]), None);
}

#[test]
fn the_numbers_of_the_types_and_the_close_codes_are_the_numbers_of_the_wire() {
    let types = [
        (MessageType::Ping, 1),
        (MessageType::Pong, 2),
        (MessageType::State, 3),
        (MessageType::Snapshot, 16),
        (MessageType::QueueInsert, 17),
        (MessageType::QueueRemove, 18),
        (MessageType::QueueMove, 19),
        (MessageType::QueueClear, 20),
        (MessageType::Playback, 21),
        (MessageType::ModeChanged, 22),
        (MessageType::Members, 23),
        (MessageType::SuggestionAdded, 24),
        (MessageType::SuggestionRemoved, 25),
        (MessageType::Notice, 26),
        (MessageType::CommandResult, 27),
        (MessageType::Probe, 28),
        (MessageType::Hello, 32),
        (MessageType::Command, 33),
    ];
    for (type_, number) in types {
        assert_eq!(type_ as u8, number);
        assert_eq!(MessageType::from_u8(number), Some(type_));
    }
    for number in 0..=255u8 {
        assert_eq!(
            MessageType::from_u8(number).is_some(),
            types.iter().any(|(_, n)| *n == number)
        );
    }
    // The control layer starts at `Snapshot`. The clock sync uses the lower types.
    assert!(!MessageType::is_control_type(3));
    assert!(MessageType::is_control_type(16));
    assert!(MessageType::is_control_type(99));

    for code in 4000..=4008u16 {
        assert_eq!(
            frames::CloseCode::from_u16(code).map(|c| c as u16),
            Some(code)
        );
    }
    assert!(frames::CloseCode::from_u16(3999).is_none());
    assert!(frames::CloseCode::from_u16(4009).is_none());
    assert_eq!(MessageType::Hello as u8, 32);
}

#[test]
fn a_song_is_valid_inside_the_limits() {
    let valid = SongInfo {
        song_id: t("a"),
        ..SongInfo::default()
    };
    assert!(valid.is_valid());
    let no_id = SongInfo::default();
    assert!(!no_id.is_valid());
    let long_id = SongInfo {
        song_id: repeat('i', limits::MAX_SONG_ID_CHARS + 1),
        ..SongInfo::default()
    };
    assert!(!long_id.is_valid());
}

// tst_discovery: sanitize
#[test]
fn sanitize_group_name_cases() {
    let long_name = "x".repeat(400);
    let cases: Vec<(String, &str, String)> = vec![
        ("plain".into(), "Kitchen", "Kitchen".into()),
        ("trim".into(), "  Kitchen \t", "Kitchen".into()),
        ("control".into(), "Kit\nchen\u{1}\u{7f}", "Kitchen".into()),
        ("bidi".into(), "Kit\u{202E}chen", "Kitchen".into()),
        ("line separator".into(), "Kit\u{2028}chen", "Kitchen".into()),
        ("empty".into(), "", "".into()),
        ("only control".into(), "\n\t", "".into()),
        (
            "unicode".into(),
            "K\u{fc}che \u{1F3B5}",
            "K\u{fc}che \u{1F3B5}".into(),
        ),
        ("long ascii".into(), &long_name, "x".repeat(MAX_NAME_BYTES)),
    ];
    for (name, input, expected) in cases {
        assert!(
            sanitize_group_name(&t(input)).same_text(&t(&expected)),
            "{name}"
        );
    }
}

#[test]
fn sanitize_group_name_never_cuts_a_character() {
    // 2-byte characters: 250 bytes allow 125 of them. 4-byte emoji: 62 of them (248 bytes).
    let two_byte = sanitize_group_name(&t(&"\u{fc}".repeat(200))).to_string_lossy();
    assert_eq!(two_byte.len(), MAX_NAME_BYTES);
    let emoji = sanitize_group_name(&t(&"\u{1F3B5}".repeat(100))).to_string_lossy();
    assert_eq!(emoji.len(), 248);
    assert_eq!(emoji.chars().count(), 62);
}

#[test]
fn sanitize_group_name_changes_an_unpaired_surrogate_to_the_replacement_character() {
    let name = Text::from_units(vec![0x61, 0xD800, 0x62]);
    let clean = sanitize_group_name(&name);
    assert_eq!(clean.units(), [0x61, 0xFFFD, 0x62]);
    // So a snapshot with such a group name is rejected.
    assert!(session::decode_snapshot(&snapshot_with_group_name(name)).is_err());
}

#[test]
fn a_null_text_and_an_empty_text_have_different_bytes_and_equal_meaning() {
    let null = session::encode_hello(&Hello { name: Text::null() });
    let empty = session::encode_hello(&Hello {
        name: Text::empty(),
    });
    assert_eq!(null, [0xFF, 0xFF, 0xFF, 0xFF]);
    assert_eq!(empty, [0, 0, 0, 0]);
    let from_null = session::decode_hello(&null).unwrap();
    let from_empty = session::decode_hello(&empty).unwrap();
    assert!(from_null.name.is_null());
    assert!(!from_empty.name.is_null());
    assert!(from_null.name.same_text(&from_empty.name));
    assert_ne!(from_null, from_empty);
}

#[test]
fn the_bytes_of_a_text_are_utf_16_big_endian() {
    let bytes = session::encode_hello(&Hello {
        name: t("a\u{1F600}"),
    });
    assert_eq!(bytes, [0, 0, 0, 6, 0x00, 0x61, 0xD8, 0x3D, 0xDE, 0x00]);
    // An odd byte count is an error. A text that is cut short is an error.
    assert!(session::decode_hello(&[0, 0, 0, 3, 0, 0x61, 0]).is_err());
    assert!(session::decode_hello(&[0, 0, 0, 4, 0, 0x61]).is_err());
    // The largest count does not make the decoder allocate: the count is checked against the bytes.
    assert!(session::decode_hello(&[0x7F, 0xFF, 0xFF, 0xFE, 0, 0x61]).is_err());
    assert!(session::decode_hello(&[0xFF, 0xFF, 0xFF, 0xFE, 0, 0x61]).is_err());
}
