// SPDX-License-Identifier: GPL-3.0-or-later
//! Helpers of the tests: the text form of the fields ("dump", the same as in `golden/gen_golden.cpp`),
//! the table of the kinds of message, and the random generator.
#![allow(dead_code)]

use flutterplay_group_wire::frames::{self, HandshakeType};
use flutterplay_group_wire::name::sanitize_group_name;
use flutterplay_group_wire::session::{
    self, Command, CommandKind, CommandMessage, CommandResult, Hello, Members, ModeChanged, Notice,
    NoticeAction, Placement, Playback, Probe, QueueClear, QueueInsert, QueueMove, QueueRemove,
    ResultMessage, Snapshot, SuggestionAdded, SuggestionEnd, SuggestionRemoved,
};
use flutterplay_group_wire::state::{
    GroupMode, GroupState, MemberInfo, ProbeSample, QueueItem, RepeatMode, SongInfo, Suggestion,
    limits,
};
use flutterplay_group_wire::sync::{self, PingMessage, PongMessage, StateMessage};
use flutterplay_group_wire::{Blob, DecodeError, Text};

/// The kinds of the golden file, in the order of the file.
pub const KINDS: &[&str] = &[
    "command",
    "handshake",
    "hello",
    "hello_frame",
    "join",
    "members",
    "mode_changed",
    "notice",
    "ping",
    "plaintext",
    "playback",
    "pong",
    "probe",
    "queue_clear",
    "queue_insert",
    "queue_move",
    "queue_remove",
    "result",
    "sanitize",
    "snapshot",
    "state",
    "suggestion_added",
    "suggestion_removed",
];

/// The kinds with a payload that the decoder of the control messages reads. Their errors have a text.
pub fn has_message(kind: &str) -> bool {
    matches!(
        kind,
        "hello"
            | "command"
            | "snapshot"
            | "queue_insert"
            | "queue_remove"
            | "queue_move"
            | "queue_clear"
            | "playback"
            | "mode_changed"
            | "members"
            | "suggestion_added"
            | "suggestion_removed"
            | "notice"
            | "probe"
            | "result"
    )
}

// ---------------------------------------------------------------------------------------------------
// The text form.

#[derive(Default)]
pub struct Out(Vec<String>);

impl Out {
    pub fn u(&mut self, value: impl std::fmt::Display) -> &mut Self {
        self.0.push(value.to_string());
        self
    }
    pub fn flag(&mut self, value: bool) -> &mut Self {
        self.u(u8::from(value))
    }
    pub fn s(&mut self, value: &Text) -> &mut Self {
        if value.is_null() {
            self.0.push("s~".to_string());
        } else {
            let mut text = String::from("s:");
            for unit in value.units() {
                text.push_str(&format!("{unit:04x}"));
            }
            self.0.push(text);
        }
        self
    }
    pub fn b(&mut self, value: &Blob) -> &mut Self {
        if value.is_null() {
            self.0.push("b~".to_string());
        } else {
            self.0.push(format!("b:{}", hex(value.bytes())));
        }
        self
    }
    pub fn d(&mut self, value: f64) -> &mut Self {
        self.0.push(format!("d:{:016x}", value.to_bits()));
        self
    }
    pub fn finish(&self) -> String {
        self.0.join(" ")
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn unhex(text: &str) -> Vec<u8> {
    if text == "-" {
        return Vec::new();
    }
    assert!(text.len().is_multiple_of(2), "odd hex length");
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

pub struct In<'a>(std::str::Split<'a, char>);

impl<'a> In<'a> {
    pub fn new(dump: &'a str) -> Self {
        Self(dump.split(' '))
    }
    fn token(&mut self) -> &'a str {
        self.0.next().expect("a token is missing")
    }
    pub fn u64(&mut self) -> u64 {
        self.token().parse().unwrap()
    }
    pub fn u32(&mut self) -> u32 {
        self.token().parse().unwrap()
    }
    pub fn u8(&mut self) -> u8 {
        self.token().parse().unwrap()
    }
    pub fn i64(&mut self) -> i64 {
        self.token().parse().unwrap()
    }
    pub fn usize(&mut self) -> usize {
        self.token().parse().unwrap()
    }
    pub fn flag(&mut self) -> bool {
        self.u8() == 1
    }
    pub fn s(&mut self) -> Text {
        let token = self.token();
        if token == "s~" {
            return Text::null();
        }
        let digits = token.strip_prefix("s:").expect("a text token");
        Text::from_units(
            (0..digits.len())
                .step_by(4)
                .map(|i| u16::from_str_radix(&digits[i..i + 4], 16).unwrap())
                .collect(),
        )
    }
    pub fn b(&mut self) -> Blob {
        let token = self.token();
        if token == "b~" {
            return Blob::null();
        }
        Blob::from(unhex_allow_empty(
            token.strip_prefix("b:").expect("a blob token"),
        ))
    }
    pub fn d(&mut self) -> f64 {
        let digits = self.token().strip_prefix("d:").expect("a double token");
        f64::from_bits(u64::from_str_radix(digits, 16).unwrap())
    }
}

fn unhex_allow_empty(text: &str) -> Vec<u8> {
    if text.is_empty() {
        Vec::new()
    } else {
        unhex(text)
    }
}

fn dump_song(out: &mut Out, song: &SongInfo) {
    out.s(&song.song_id)
        .s(&song.title)
        .s(&song.artist)
        .s(&song.album)
        .u(song.duration_ms);
}

fn parse_song(input: &mut In) -> SongInfo {
    SongInfo {
        song_id: input.s(),
        title: input.s(),
        artist: input.s(),
        album: input.s(),
        duration_ms: input.i64(),
    }
}

fn dump_item(out: &mut Out, item: &QueueItem) {
    out.u(item.item_id);
    dump_song(out, &item.song);
    out.s(&item.added_by);
}

fn parse_item(input: &mut In) -> QueueItem {
    QueueItem {
        item_id: input.u64(),
        song: parse_song(input),
        added_by: input.s(),
    }
}

fn dump_suggestion(out: &mut Out, suggestion: &Suggestion) {
    out.u(suggestion.suggestion_id)
        .u(suggestion.member_id)
        .s(&suggestion.member_name);
    dump_song(out, &suggestion.song);
}

fn parse_suggestion(input: &mut In) -> Suggestion {
    Suggestion {
        suggestion_id: input.u64(),
        member_id: input.u32(),
        member_name: input.s(),
        song: parse_song(input),
    }
}

fn dump_member(out: &mut Out, member: &MemberInfo) {
    out.u(member.member_id).s(&member.name);
}

fn parse_member(input: &mut In) -> MemberInfo {
    MemberInfo {
        member_id: input.u32(),
        name: input.s(),
    }
}

fn parse_list<T>(input: &mut In, mut parse: impl FnMut(&mut In) -> T) -> Vec<T> {
    let count = input.usize();
    (0..count).map(|_| parse(input)).collect()
}

fn dump_state(out: &mut Out, state: &GroupState) {
    out.s(&state.group_name)
        .u(state.mode as u8)
        .u(state.version)
        .u(state.queue.len());
    for item in &state.queue {
        dump_item(out, item);
    }
    out.u(state.current_item_id)
        .flag(state.playing)
        .u(state.position_ns)
        .flag(state.shuffle)
        .u(state.repeat as u8)
        .u(state.upcoming_item_id)
        .flag(state.advanced)
        .u(state.members.len());
    for member in &state.members {
        dump_member(out, member);
    }
    out.u(state.suggestions.len());
    for suggestion in &state.suggestions {
        dump_suggestion(out, suggestion);
    }
}

fn parse_state(input: &mut In) -> GroupState {
    let group_name = input.s();
    let mode = GroupMode::from_u8(input.u8()).unwrap();
    let version = input.u64();
    let queue = parse_list(input, parse_item);
    let current_item_id = input.u64();
    let playing = input.flag();
    let position_ns = input.i64();
    let shuffle = input.flag();
    let repeat = RepeatMode::from_u8(input.u8()).unwrap();
    let upcoming_item_id = input.u64();
    let advanced = input.flag();
    let members = parse_list(input, parse_member);
    let suggestions = parse_list(input, parse_suggestion);
    GroupState {
        group_name,
        mode,
        version,
        queue,
        current_item_id,
        playing,
        position_ns,
        shuffle,
        repeat,
        upcoming_item_id,
        advanced,
        members,
        suggestions,
    }
}

// ---------------------------------------------------------------------------------------------------
// The table of the kinds: decode and dump, and parse and encode.

type Decoded = Result<(String, Vec<u8>), String>;

fn run<T>(
    result: Result<T, DecodeError>,
    dump: impl FnOnce(&mut Out, &T),
    encode: impl FnOnce(&T) -> Vec<u8>,
) -> Decoded {
    match result {
        Ok(value) => {
            let mut out = Out::default();
            dump(&mut out, &value);
            Ok((out.finish(), encode(&value)))
        }
        Err(error) => Err(error.to_string()),
    }
}

fn text_of_units(bytes: &[u8]) -> Text {
    Text::from_units(
        bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_be_bytes(*pair))
            .collect(),
    )
}

/// Decode `bytes` as `kind`. Give the dump of the fields and the bytes that the encoder makes from the
/// fields, or the text of the error.
pub fn decode_to_dump(kind: &str, bytes: &[u8]) -> Decoded {
    match kind {
        "join" => run(
            frames::decode_join(bytes),
            |o, v| {
                o.b(&v.version).b(&v.guest_id);
            },
            frames::encode_join,
        ),
        "hello_frame" => run(
            frames::decode_hello(bytes),
            |o, v| {
                o.b(&v.version).b(&v.host_id).b(&v.group_id).b(&v.sid);
            },
            frames::encode_hello,
        ),
        "handshake" => match frames::decode_handshake(bytes) {
            Some(frame) => {
                let mut out = Out::default();
                out.u(frame.type_ as u8).b(&Blob::from(frame.body.clone()));
                Ok((
                    out.finish(),
                    frames::encode_handshake(frame.type_, &frame.body),
                ))
            }
            None => Err(String::new()),
        },
        "plaintext" => match frames::split_plaintext(bytes) {
            Some((type_byte, payload)) => {
                let mut out = Out::default();
                out.u(type_byte).b(&Blob::from(payload));
                Ok((out.finish(), bytes.to_vec()))
            }
            None => Err(String::new()),
        },
        "sanitize" => {
            let mut out = Out::default();
            out.s(&sanitize_group_name(&text_of_units(bytes)));
            Ok((out.finish(), bytes.to_vec()))
        }
        "hello" => run(
            session::decode_hello(bytes),
            |o, v| {
                o.s(&v.name);
            },
            session::encode_hello,
        ),
        "command" => run(
            session::decode_command(bytes),
            |o, v| {
                let c = &v.command;
                o.u(v.request_id)
                    .u(c.kind as u8)
                    .u(c.id)
                    .u(c.target_id)
                    .u(c.placement as u8)
                    .u(c.position_ns)
                    .flag(c.flag)
                    .u(c.repeat as u8)
                    .u(c.mode as u8);
                dump_song(o, &c.song);
                o.flag(c.state_seen).u(c.seen_item_id).flag(c.seen_playing);
            },
            session::encode_command,
        ),
        "snapshot" => run(
            session::decode_snapshot(bytes),
            |o, v| {
                dump_state(o, &v.state);
                o.u(v.self_id).s(&v.self_name);
            },
            session::encode_snapshot,
        ),
        "queue_insert" => run(
            session::decode_queue_insert(bytes),
            |o, v| {
                o.u(v.version).u(v.after_item_id);
                dump_item(o, &v.item);
            },
            session::encode_queue_insert,
        ),
        "queue_remove" => run(
            session::decode_queue_remove(bytes),
            |o, v| {
                o.u(v.version).u(v.item_id);
            },
            session::encode_queue_remove,
        ),
        "queue_move" => run(
            session::decode_queue_move(bytes),
            |o, v| {
                o.u(v.version).u(v.item_id).u(v.after_item_id);
            },
            session::encode_queue_move,
        ),
        "queue_clear" => run(
            session::decode_queue_clear(bytes),
            |o, v| {
                o.u(v.version);
            },
            session::encode_queue_clear,
        ),
        "playback" => run(
            session::decode_playback(bytes),
            |o, v| {
                o.u(v.version)
                    .u(v.current_item_id)
                    .flag(v.playing)
                    .u(v.position_ns)
                    .flag(v.shuffle)
                    .u(v.repeat as u8)
                    .u(v.upcoming_item_id)
                    .flag(v.advanced);
            },
            session::encode_playback,
        ),
        "mode_changed" => run(
            session::decode_mode_changed(bytes),
            |o, v| {
                o.u(v.version).u(v.mode as u8);
            },
            session::encode_mode_changed,
        ),
        "members" => run(
            session::decode_members(bytes),
            |o, v| {
                o.u(v.version).u(v.members.len());
                for member in &v.members {
                    dump_member(o, member);
                }
            },
            session::encode_members,
        ),
        "suggestion_added" => run(
            session::decode_suggestion_added(bytes),
            |o, v| {
                o.u(v.version);
                dump_suggestion(o, &v.suggestion);
            },
            session::encode_suggestion_added,
        ),
        "suggestion_removed" => run(
            session::decode_suggestion_removed(bytes),
            |o, v| {
                o.u(v.version).u(v.suggestion_id).u(v.end as u8);
            },
            session::encode_suggestion_removed,
        ),
        "notice" => run(
            session::decode_notice(bytes),
            |o, v| {
                o.s(&v.member_name).u(v.action as u8);
            },
            session::encode_notice,
        ),
        "probe" => run(
            session::decode_probe(bytes),
            |o, v| {
                o.u(v.samples.len());
                for sample in &v.samples {
                    o.s(&sample.song_id).s(&sample.title).s(&sample.artist);
                }
            },
            session::encode_probe,
        ),
        "result" => run(
            session::decode_result(bytes),
            |o, v| {
                o.u(v.request_id).u(v.result as u8).s(&v.winner_name);
            },
            session::encode_result,
        ),
        "ping" => run(
            sync::decode_ping(bytes),
            |o, v| {
                o.u(v.t1);
            },
            sync::encode_ping,
        ),
        "pong" => run(
            sync::decode_pong(bytes),
            |o, v| {
                o.u(v.t1).u(v.t2).u(v.t3);
            },
            sync::encode_pong,
        ),
        "state" => run(
            sync::decode_state(bytes),
            |o, v| {
                o.u(v.seq)
                    .s(&v.track_id)
                    .u(v.position_ns)
                    .u(v.host_time_ns)
                    .flag(v.playing)
                    .d(v.speed);
            },
            sync::encode_state,
        ),
        other => panic!("unknown kind {other}"),
    }
}

/// Make the fields from a dump and encode them. This is the path "fields to bytes" of the golden test.
pub fn encode_from_dump(kind: &str, dump: &str) -> Vec<u8> {
    let mut input = In::new(dump);
    let input = &mut input;
    match kind {
        "join" => frames::encode_join(&frames::Join {
            version: input.b(),
            guest_id: input.b(),
        }),
        "hello_frame" => frames::encode_hello(&frames::Hello {
            version: input.b(),
            host_id: input.b(),
            group_id: input.b(),
            sid: input.b(),
        }),
        "handshake" => {
            let type_ = HandshakeType::from_u8(input.u8()).unwrap();
            frames::encode_handshake(type_, input.b().bytes())
        }
        "plaintext" => {
            let type_byte = input.u8();
            frames::plaintext_of_message(type_byte, input.b().bytes()).unwrap()
        }
        "hello" => session::encode_hello(&Hello { name: input.s() }),
        "command" => {
            let request_id = input.u32();
            let kind = CommandKind::from_u8(input.u8()).unwrap();
            let id = input.u64();
            let target_id = input.u64();
            let placement = Placement::from_u8(input.u8()).unwrap();
            let position_ns = input.i64();
            let flag = input.flag();
            let repeat = RepeatMode::from_u8(input.u8()).unwrap();
            let mode = GroupMode::from_u8(input.u8()).unwrap();
            let song = parse_song(input);
            let state_seen = input.flag();
            let seen_item_id = input.u64();
            let seen_playing = input.flag();
            session::encode_command(&CommandMessage {
                request_id,
                command: Command {
                    kind,
                    id,
                    target_id,
                    placement,
                    position_ns,
                    flag,
                    repeat,
                    mode,
                    song,
                    state_seen,
                    seen_item_id,
                    seen_playing,
                },
            })
        }
        "snapshot" => {
            let state = parse_state(input);
            let self_id = input.u32();
            let self_name = input.s();
            session::encode_snapshot(&Snapshot {
                state,
                self_id,
                self_name,
            })
        }
        "queue_insert" => session::encode_queue_insert(&QueueInsert {
            version: input.u64(),
            after_item_id: input.u64(),
            item: parse_item(input),
        }),
        "queue_remove" => session::encode_queue_remove(&QueueRemove {
            version: input.u64(),
            item_id: input.u64(),
        }),
        "queue_move" => session::encode_queue_move(&QueueMove {
            version: input.u64(),
            item_id: input.u64(),
            after_item_id: input.u64(),
        }),
        "queue_clear" => session::encode_queue_clear(&QueueClear {
            version: input.u64(),
        }),
        "playback" => session::encode_playback(&Playback {
            version: input.u64(),
            current_item_id: input.u64(),
            playing: input.flag(),
            position_ns: input.i64(),
            shuffle: input.flag(),
            repeat: RepeatMode::from_u8(input.u8()).unwrap(),
            upcoming_item_id: input.u64(),
            advanced: input.flag(),
        }),
        "mode_changed" => session::encode_mode_changed(&ModeChanged {
            version: input.u64(),
            mode: GroupMode::from_u8(input.u8()).unwrap(),
        }),
        "members" => {
            let version = input.u64();
            let members = parse_list(input, parse_member);
            session::encode_members(&Members { version, members })
        }
        "suggestion_added" => session::encode_suggestion_added(&SuggestionAdded {
            version: input.u64(),
            suggestion: parse_suggestion(input),
        }),
        "suggestion_removed" => session::encode_suggestion_removed(&SuggestionRemoved {
            version: input.u64(),
            suggestion_id: input.u64(),
            end: SuggestionEnd::from_u8(input.u8()).unwrap(),
        }),
        "notice" => session::encode_notice(&Notice {
            member_name: input.s(),
            action: NoticeAction::from_u8(input.u8()).unwrap(),
        }),
        "probe" => {
            let samples = parse_list(input, |i| ProbeSample {
                song_id: i.s(),
                title: i.s(),
                artist: i.s(),
            });
            session::encode_probe(&Probe { samples })
        }
        "result" => session::encode_result(&ResultMessage {
            request_id: input.u32(),
            result: CommandResult::from_u8(input.u8()).unwrap(),
            winner_name: input.s(),
        }),
        "ping" => sync::encode_ping(&PingMessage { t1: input.i64() }),
        "pong" => sync::encode_pong(&PongMessage {
            t1: input.i64(),
            t2: input.i64(),
            t3: input.i64(),
        }),
        "state" => sync::encode_state(&StateMessage {
            seq: input.u64(),
            track_id: input.s(),
            position_ns: input.i64(),
            host_time_ns: input.i64(),
            playing: input.flag(),
            speed: input.d(),
        }),
        other => panic!("kind {other} has no encoder"),
    }
}

// ---------------------------------------------------------------------------------------------------
// The random generator.

/// The same linear congruential generator as in `golden/gen_golden.cpp`.
pub struct Lcg(u32);

impl Lcg {
    pub fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(2_654_435_761).wrapping_add(12345))
    }
    pub fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.0 >> 8
    }
    pub fn below(&mut self, limit: u32) -> u32 {
        self.next() % limit
    }
    pub fn u64(&mut self) -> u64 {
        match self.below(6) {
            0 => 0,
            1 => u64::MAX,
            2 => u64::from(self.next()),
            _ => {
                (u64::from(self.next()) << 32)
                    ^ (u64::from(self.next()) << 8)
                    ^ u64::from(self.next())
            }
        }
    }
    pub fn i64(&mut self) -> i64 {
        match self.below(6) {
            0 => i64::MIN,
            1 => i64::MAX,
            2 => -(i64::from(self.next())),
            _ => self.u64() as i64,
        }
    }
    pub fn flag(&mut self) -> bool {
        self.below(2) == 1
    }
}

/// A random UTF-16 unit. The units come from a small set of ranges, with surrogates in it.
fn random_unit(rng: &mut Lcg) -> u16 {
    match rng.below(10) {
        0..=3 => 0x20 + rng.below(0x5F) as u16,
        4 | 5 => rng.below(0x100) as u16,
        6 => 0x2000 + rng.below(0x70) as u16,
        7 => 0xD800 + rng.below(0x800) as u16,
        _ => rng.below(0x10000) as u16,
    }
}

/// A random text with at most `max_units` units. With `well_formed`, the units are scalar values.
pub fn random_text(rng: &mut Lcg, max_units: usize, well_formed: bool) -> Text {
    match rng.below(12) {
        0 => return Text::null(),
        1 => return Text::empty(),
        _ => {}
    }
    let length = match rng.below(5) {
        0 => max_units,
        _ => rng.below(max_units.min(12) as u32 + 1) as usize,
    };
    let mut units = Vec::with_capacity(length);
    while units.len() < length {
        let unit = random_unit(rng);
        if (0xD800..0xE000).contains(&unit) {
            if well_formed && length - units.len() >= 2 {
                units.push(0xD83D);
                units.push(0xDE00);
            } else if !well_formed {
                units.push(unit);
            }
        } else {
            units.push(unit);
        }
    }
    Text::from_units(units)
}

fn random_song(rng: &mut Lcg, valid: bool) -> SongInfo {
    let limit = |rng: &mut Lcg, max: usize| {
        if valid || rng.below(8) != 0 {
            max
        } else {
            max + 1
        }
    };
    let id_max = limit(rng, limits::MAX_SONG_ID_CHARS);
    let mut song_id = random_text(rng, id_max, false);
    if valid && song_id.is_empty() {
        song_id = Text::from("id");
    }
    let title_max = limit(rng, limits::MAX_TEXT_CHARS);
    let artist_max = limit(rng, limits::MAX_TEXT_CHARS);
    let album_max = limit(rng, limits::MAX_TEXT_CHARS);
    SongInfo {
        song_id,
        title: random_text(rng, title_max, false),
        artist: random_text(rng, artist_max, false),
        album: random_text(rng, album_max, false),
        duration_ms: if valid || rng.below(8) != 0 {
            (rng.u64() % (limits::MAX_SONG_DURATION_MS as u64 + 1)) as i64
        } else {
            rng.i64()
        },
    }
}

fn random_name(rng: &mut Lcg, valid: bool) -> Text {
    let max = if valid || rng.below(8) != 0 {
        limits::MAX_NAME_UNITS
    } else {
        limits::MAX_NAME_UNITS + 1
    };
    random_text(rng, max, false)
}

fn random_group_name(rng: &mut Lcg, valid: bool) -> Text {
    let raw = random_text(rng, limits::MAX_GROUP_NAME_UNITS, false);
    if valid || rng.below(4) != 0 {
        let clean = sanitize_group_name(&raw);
        if rng.below(4) == 0 && clean.is_empty() {
            Text::null()
        } else {
            clean
        }
    } else {
        raw
    }
}

fn random_list<T>(
    rng: &mut Lcg,
    max: usize,
    valid: bool,
    mut make: impl FnMut(&mut Lcg) -> T,
) -> Vec<T> {
    let count = if valid || rng.below(8) != 0 {
        rng.below(max.min(6) as u32 + 1) as usize
    } else {
        max + 1
    };
    (0..count).map(|_| make(rng)).collect()
}

fn random_item(rng: &mut Lcg, valid: bool) -> QueueItem {
    QueueItem {
        item_id: rng.u64(),
        song: random_song(rng, valid),
        added_by: random_name(rng, valid),
    }
}

fn random_suggestion(rng: &mut Lcg, valid: bool) -> Suggestion {
    Suggestion {
        suggestion_id: rng.u64(),
        member_id: rng.next(),
        member_name: random_name(rng, valid),
        song: random_song(rng, valid),
    }
}

fn random_member(rng: &mut Lcg, valid: bool) -> MemberInfo {
    MemberInfo {
        member_id: rng.next(),
        name: random_name(rng, valid),
    }
}

fn pick<E: Copy>(rng: &mut Lcg, values: &[E]) -> E {
    values[rng.below(values.len() as u32) as usize]
}

const MODES: [GroupMode; 2] = [GroupMode::Equal, GroupMode::HostControl];
const REPEATS: [RepeatMode; 3] = [RepeatMode::Off, RepeatMode::All, RepeatMode::One];

pub fn random_state(rng: &mut Lcg, valid: bool) -> GroupState {
    GroupState {
        group_name: random_group_name(rng, valid),
        mode: pick(rng, &MODES),
        version: rng.u64(),
        queue: random_list(rng, limits::MAX_QUEUE_ITEMS, valid, |r| {
            random_item(r, valid)
        }),
        current_item_id: rng.u64(),
        playing: rng.flag(),
        position_ns: rng.i64(),
        shuffle: rng.flag(),
        repeat: pick(rng, &REPEATS),
        upcoming_item_id: rng.u64(),
        advanced: rng.flag(),
        members: random_list(rng, limits::MAX_MEMBERS, valid, |r| random_member(r, valid)),
        suggestions: random_list(rng, limits::MAX_SUGGESTIONS, valid, |r| {
            random_suggestion(r, valid)
        }),
    }
}

pub fn random_snapshot(rng: &mut Lcg, valid: bool) -> Snapshot {
    Snapshot {
        state: random_state(rng, valid),
        self_id: rng.next(),
        self_name: random_name(rng, valid),
    }
}

pub fn random_command(rng: &mut Lcg, valid: bool) -> CommandMessage {
    let kinds: Vec<CommandKind> = (1..=18).filter_map(CommandKind::from_u8).collect();
    let placements: Vec<Placement> = (0..=3).filter_map(Placement::from_u8).collect();
    CommandMessage {
        request_id: rng.next(),
        command: Command {
            kind: pick(rng, &kinds),
            id: rng.u64(),
            target_id: rng.u64(),
            placement: pick(rng, &placements),
            position_ns: rng.i64(),
            flag: rng.flag(),
            repeat: pick(rng, &REPEATS),
            mode: pick(rng, &MODES),
            song: random_song(rng, valid),
            state_seen: rng.flag(),
            seen_item_id: rng.u64(),
            seen_playing: rng.flag(),
        },
    }
}

pub fn random_hello(rng: &mut Lcg, valid: bool) -> Hello {
    Hello {
        name: random_name(rng, valid),
    }
}

pub fn random_queue_insert(rng: &mut Lcg, valid: bool) -> QueueInsert {
    QueueInsert {
        version: rng.u64(),
        after_item_id: rng.u64(),
        item: random_item(rng, valid),
    }
}

pub fn random_playback(rng: &mut Lcg) -> Playback {
    Playback {
        version: rng.u64(),
        current_item_id: rng.u64(),
        playing: rng.flag(),
        position_ns: rng.i64(),
        shuffle: rng.flag(),
        repeat: pick(rng, &REPEATS),
        upcoming_item_id: rng.u64(),
        advanced: rng.flag(),
    }
}

pub fn random_members(rng: &mut Lcg, valid: bool) -> Members {
    Members {
        version: rng.u64(),
        members: random_list(rng, limits::MAX_MEMBERS, valid, |r| random_member(r, valid)),
    }
}

pub fn random_suggestion_added(rng: &mut Lcg, valid: bool) -> SuggestionAdded {
    SuggestionAdded {
        version: rng.u64(),
        suggestion: random_suggestion(rng, valid),
    }
}

pub fn random_suggestion_removed(rng: &mut Lcg) -> SuggestionRemoved {
    let ends = [
        SuggestionEnd::Accepted,
        SuggestionEnd::Rejected,
        SuggestionEnd::Withdrawn,
    ];
    SuggestionRemoved {
        version: rng.u64(),
        suggestion_id: rng.u64(),
        end: pick(rng, &ends),
    }
}

pub fn random_notice(rng: &mut Lcg, valid: bool) -> Notice {
    let actions: Vec<NoticeAction> = (1..=6).filter_map(NoticeAction::from_u8).collect();
    Notice {
        member_name: random_name(rng, valid),
        action: pick(rng, &actions),
    }
}

pub fn random_probe(rng: &mut Lcg, valid: bool) -> Probe {
    Probe {
        samples: random_list(rng, limits::MAX_PROBE_SAMPLES, valid, |r| ProbeSample {
            song_id: random_text(r, limits::MAX_SONG_ID_CHARS, false),
            title: random_text(r, limits::MAX_TEXT_CHARS, false),
            artist: random_text(r, limits::MAX_TEXT_CHARS, false),
        }),
    }
}

pub fn random_result(rng: &mut Lcg, valid: bool) -> ResultMessage {
    let results: Vec<CommandResult> = (0..=12).filter_map(CommandResult::from_u8).collect();
    ResultMessage {
        request_id: rng.next(),
        result: pick(rng, &results),
        winner_name: random_name(rng, valid),
    }
}

pub fn random_state_message(rng: &mut Lcg) -> StateMessage {
    let speeds = [
        1.0,
        0.99,
        0.0,
        -0.0,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
        f64::from_bits(rng.u64()),
    ];
    StateMessage {
        seq: rng.u64(),
        track_id: random_text(rng, 40, false),
        position_ns: rng.i64(),
        host_time_ns: rng.i64(),
        playing: rng.flag(),
        speed: pick(rng, &speeds),
    }
}

fn random_blob(rng: &mut Lcg, max: u32) -> Blob {
    match rng.below(8) {
        0 => Blob::null(),
        1 => Blob::from(Vec::new()),
        _ => Blob::from(
            (0..rng.below(max))
                .map(|_| rng.below(256) as u8)
                .collect::<Vec<u8>>(),
        ),
    }
}

/// Make the bytes of a random message of `kind`. With `valid` false, a field can break a limit.
pub fn random_bytes_of_kind(kind: &str, rng: &mut Lcg, valid: bool) -> Vec<u8> {
    match kind {
        "join" => frames::encode_join(&frames::Join {
            version: random_blob(rng, 70),
            guest_id: random_blob(rng, 20),
        }),
        "hello_frame" => frames::encode_hello(&frames::Hello {
            version: random_blob(rng, 70),
            host_id: random_blob(rng, 20),
            group_id: random_blob(rng, 20),
            sid: random_blob(rng, 20),
        }),
        "handshake" => {
            let types = [
                HandshakeType::Join,
                HandshakeType::Hello,
                HandshakeType::Pake,
                HandshakeType::Confirm,
            ];
            let body: Vec<u8> = (0..rng.below(80)).map(|_| rng.below(256) as u8).collect();
            frames::encode_handshake(pick(rng, &types), &body)
        }
        "plaintext" => {
            let mut bytes = vec![rng.below(256) as u8];
            bytes.extend((0..rng.below(60)).map(|_| rng.below(256) as u8));
            bytes
        }
        "sanitize" => {
            let text = random_text(rng, 40, false);
            text.units()
                .iter()
                .flat_map(|unit| unit.to_be_bytes())
                .collect()
        }
        "hello" => session::encode_hello(&random_hello(rng, valid)),
        "command" => session::encode_command(&random_command(rng, valid)),
        "snapshot" => session::encode_snapshot(&random_snapshot(rng, valid)),
        "queue_insert" => session::encode_queue_insert(&random_queue_insert(rng, valid)),
        "queue_remove" => session::encode_queue_remove(&QueueRemove {
            version: rng.u64(),
            item_id: rng.u64(),
        }),
        "queue_move" => session::encode_queue_move(&QueueMove {
            version: rng.u64(),
            item_id: rng.u64(),
            after_item_id: rng.u64(),
        }),
        "queue_clear" => session::encode_queue_clear(&QueueClear { version: rng.u64() }),
        "playback" => session::encode_playback(&random_playback(rng)),
        "mode_changed" => session::encode_mode_changed(&ModeChanged {
            version: rng.u64(),
            mode: pick(rng, &MODES),
        }),
        "members" => session::encode_members(&random_members(rng, valid)),
        "suggestion_added" => {
            session::encode_suggestion_added(&random_suggestion_added(rng, valid))
        }
        "suggestion_removed" => session::encode_suggestion_removed(&random_suggestion_removed(rng)),
        "notice" => session::encode_notice(&random_notice(rng, valid)),
        "probe" => session::encode_probe(&random_probe(rng, valid)),
        "result" => session::encode_result(&random_result(rng, valid)),
        "ping" => sync::encode_ping(&PingMessage { t1: rng.i64() }),
        "pong" => sync::encode_pong(&PongMessage {
            t1: rng.i64(),
            t2: rng.i64(),
            t3: rng.i64(),
        }),
        "state" => sync::encode_state(&random_state_message(rng)),
        other => panic!("unknown kind {other}"),
    }
}

/// Cut or change the bytes: a prefix, bytes at the end, or other bytes in the middle.
pub fn mutate(good: &[u8], rng: &mut Lcg) -> Vec<u8> {
    let mut bytes = good.to_vec();
    match rng.below(4) {
        0 => bytes.truncate(rng.below(good.len() as u32 + 1) as usize),
        1 => bytes.push(rng.below(256) as u8),
        _ => {
            if !bytes.is_empty() {
                let position = rng.below(bytes.len() as u32) as usize;
                let values = [0x00, 0x01, 0x02, 0x7F, 0x80, 0xFE, 0xFF];
                bytes[position] = if rng.below(3) == 0 {
                    rng.below(256) as u8
                } else {
                    values[rng.below(7) as usize]
                };
            }
        }
    }
    bytes
}

/// A line of the golden format for these bytes, made with the Rust decoder.
pub fn golden_line(kind: &str, bytes: &[u8]) -> String {
    let shown = if bytes.is_empty() {
        "-".to_string()
    } else {
        hex(bytes)
    };
    match decode_to_dump(kind, bytes) {
        Err(message) => {
            // The kinds without a log text have an empty text.
            let message = if has_message(kind) {
                message
            } else {
                String::new()
            };
            format!("fail {kind} {shown} {message}")
        }
        Ok((dump, canonical)) if canonical == bytes => format!("ok {kind} {shown} {dump}"),
        Ok((dump, canonical)) => {
            let shown_canonical = if canonical.is_empty() {
                "-".to_string()
            } else {
                hex(&canonical)
            };
            format!("lenient {kind} {shown} {shown_canonical} {dump}")
        }
    }
}
