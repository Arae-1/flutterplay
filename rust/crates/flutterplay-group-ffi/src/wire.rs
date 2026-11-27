//! Bridge of `flutterplay_group_wire`: the handshake frames, the control messages, the clock sync messages,
//! and the sanitizer of the name of a group.
//!
//! The bridge converts types only.
//! A shared struct of the bridge has the fields of the struct of the wire crate.
//! A `QString` crosses as `WireText`: the UTF-16 units, and a flag for null.
//! A `QByteArray` crosses as `WireBlob`: the bytes, and a flag for null.
//! The flag is needed because a null value and an empty value have different bytes.
//! An enum crosses as its byte.
//! An encoder gives the default value for a byte that is not in the range of its enum.
//! The C++ product code never makes such a byte.
//! A decoder writes its result into `out` and returns an empty text.
//! When the payload is wrong, it returns the text of the error.
//! The text of the error is the text that the C++ code wrote to the log.
//! The decoder leaves `out` as it was.

use flutterplay_group_wire::frames::{self, HandshakeType};
use flutterplay_group_wire::name;
use flutterplay_group_wire::session::{
    self, Command, CommandKind, CommandMessage, CommandResult, Hello, Members, ModeChanged, Notice,
    NoticeAction, Placement, Playback, Probe, QueueClear, QueueInsert, QueueMove, QueueRemove,
    ResultMessage, Snapshot, SuggestionAdded, SuggestionEnd, SuggestionRemoved,
};
use flutterplay_group_wire::state::{
    GroupMode, GroupState, MemberInfo, ProbeSample, QueueItem, RepeatMode, SongInfo, Suggestion,
};
use flutterplay_group_wire::sync::{self, PingMessage, PongMessage, StateMessage};
use flutterplay_group_wire::{Blob, DecodeError, Text};

#[cxx::bridge(namespace = "flutterplay::group")]
pub mod ffi {
    /// A `QString`. `units` is empty when `null` is true.
    #[derive(Default)]
    pub struct WireText {
        pub null: bool,
        pub units: Vec<u16>,
    }

    /// A `QByteArray`. `bytes` is empty when `null` is true.
    #[derive(Default)]
    pub struct WireBlob {
        pub null: bool,
        pub bytes: Vec<u8>,
    }

    /// A handshake frame that is split. `ok` is false when the frame is empty or has an unknown type.
    pub struct WireHandshakeFrame {
        pub ok: bool,
        pub kind: u8,
        pub body: Vec<u8>,
    }

    #[derive(Default)]
    pub struct WireJoin {
        pub version: WireBlob,
        pub guest_id: WireBlob,
    }

    #[derive(Default)]
    pub struct WireHostHello {
        pub version: WireBlob,
        pub host_id: WireBlob,
        pub group_id: WireBlob,
        pub sid: WireBlob,
    }

    #[derive(Default)]
    pub struct WireSong {
        pub song_id: WireText,
        pub title: WireText,
        pub artist: WireText,
        pub album: WireText,
        pub duration_ms: i64,
    }

    #[derive(Default)]
    pub struct WireProbeSample {
        pub song_id: WireText,
        pub title: WireText,
        pub artist: WireText,
    }

    #[derive(Default)]
    pub struct WireItem {
        pub item_id: u64,
        pub song: WireSong,
        pub added_by: WireText,
    }

    #[derive(Default)]
    pub struct WireSuggestion {
        pub suggestion_id: u64,
        pub member_id: u32,
        pub member_name: WireText,
        pub song: WireSong,
    }

    #[derive(Default)]
    pub struct WireMember {
        pub member_id: u32,
        pub name: WireText,
    }

    #[derive(Default)]
    pub struct WireState {
        pub group_name: WireText,
        pub mode: u8,
        pub version: u64,
        pub queue: Vec<WireItem>,
        pub current_item_id: u64,
        pub playing: bool,
        pub position_ns: i64,
        pub shuffle: bool,
        pub repeat: u8,
        pub upcoming_item_id: u64,
        pub advanced: bool,
        pub members: Vec<WireMember>,
        pub suggestions: Vec<WireSuggestion>,
    }

    #[derive(Default)]
    pub struct WireCommand {
        pub kind: u8,
        pub id: u64,
        pub target_id: u64,
        pub placement: u8,
        pub position_ns: i64,
        pub flag: bool,
        pub repeat: u8,
        pub mode: u8,
        pub song: WireSong,
        pub state_seen: bool,
        pub seen_item_id: u64,
        pub seen_playing: bool,
    }

    #[derive(Default)]
    pub struct WireSessionHello {
        pub name: WireText,
    }

    #[derive(Default)]
    pub struct WireCommandMessage {
        pub request_id: u32,
        pub command: WireCommand,
    }

    #[derive(Default)]
    pub struct WireSnapshot {
        pub state: WireState,
        pub self_id: u32,
        pub self_name: WireText,
    }

    #[derive(Default)]
    pub struct WireQueueInsert {
        pub version: u64,
        pub after_item_id: u64,
        pub item: WireItem,
    }

    #[derive(Default)]
    pub struct WireQueueRemove {
        pub version: u64,
        pub item_id: u64,
    }

    #[derive(Default)]
    pub struct WireQueueMove {
        pub version: u64,
        pub item_id: u64,
        pub after_item_id: u64,
    }

    #[derive(Default)]
    pub struct WireQueueClear {
        pub version: u64,
    }

    #[derive(Default)]
    pub struct WirePlayback {
        pub version: u64,
        pub current_item_id: u64,
        pub playing: bool,
        pub position_ns: i64,
        pub shuffle: bool,
        pub repeat: u8,
        pub upcoming_item_id: u64,
        pub advanced: bool,
    }

    #[derive(Default)]
    pub struct WireModeChanged {
        pub version: u64,
        pub mode: u8,
    }

    #[derive(Default)]
    pub struct WireMembers {
        pub version: u64,
        pub members: Vec<WireMember>,
    }

    #[derive(Default)]
    pub struct WireSuggestionAdded {
        pub version: u64,
        pub suggestion: WireSuggestion,
    }

    #[derive(Default)]
    pub struct WireSuggestionRemoved {
        pub version: u64,
        pub suggestion_id: u64,
        pub end: u8,
    }

    #[derive(Default)]
    pub struct WireNotice {
        pub member_name: WireText,
        pub action: u8,
    }

    #[derive(Default)]
    pub struct WireProbe {
        pub samples: Vec<WireProbeSample>,
    }

    #[derive(Default)]
    pub struct WireResult {
        pub request_id: u32,
        pub result: u8,
        pub winner_name: WireText,
    }

    #[derive(Default)]
    pub struct WirePing {
        pub t1: i64,
    }

    #[derive(Default)]
    pub struct WirePong {
        pub t1: i64,
        pub t2: i64,
        pub t3: i64,
    }

    #[derive(Default)]
    pub struct WireSyncState {
        pub seq: u64,
        pub track_id: WireText,
        pub position_ns: i64,
        pub host_time_ns: i64,
        pub playing: bool,
        pub speed: f64,
    }

    extern "Rust" {
        // The handshake.
        fn wire_encode_handshake(kind: u8, body: &[u8]) -> Vec<u8>;
        fn wire_decode_handshake(frame: &[u8]) -> WireHandshakeFrame;
        fn wire_encode_join(join: &WireJoin) -> Vec<u8>;
        fn wire_decode_join(body: &[u8], out: &mut WireJoin) -> String;
        fn wire_encode_host_hello(hello: &WireHostHello) -> Vec<u8>;
        fn wire_decode_host_hello(body: &[u8], out: &mut WireHostHello) -> String;

        // The name of a group.
        fn wire_sanitize_group_name(name: &WireText) -> WireText;

        // The control messages.
        fn wire_encode_session_hello(message: &WireSessionHello) -> Vec<u8>;
        fn wire_encode_command(message: &WireCommandMessage) -> Vec<u8>;
        fn wire_encode_snapshot(message: &WireSnapshot) -> Vec<u8>;
        fn wire_encode_queue_insert(message: &WireQueueInsert) -> Vec<u8>;
        fn wire_encode_queue_remove(message: &WireQueueRemove) -> Vec<u8>;
        fn wire_encode_queue_move(message: &WireQueueMove) -> Vec<u8>;
        fn wire_encode_queue_clear(message: &WireQueueClear) -> Vec<u8>;
        fn wire_encode_playback(message: &WirePlayback) -> Vec<u8>;
        fn wire_encode_mode_changed(message: &WireModeChanged) -> Vec<u8>;
        fn wire_encode_members(message: &WireMembers) -> Vec<u8>;
        fn wire_encode_suggestion_added(message: &WireSuggestionAdded) -> Vec<u8>;
        fn wire_encode_suggestion_removed(message: &WireSuggestionRemoved) -> Vec<u8>;
        fn wire_encode_notice(message: &WireNotice) -> Vec<u8>;
        fn wire_encode_probe(message: &WireProbe) -> Vec<u8>;
        fn wire_encode_result(message: &WireResult) -> Vec<u8>;

        fn wire_decode_session_hello(payload: &[u8], out: &mut WireSessionHello) -> String;
        fn wire_decode_command(payload: &[u8], out: &mut WireCommandMessage) -> String;
        fn wire_decode_snapshot(payload: &[u8], out: &mut WireSnapshot) -> String;
        fn wire_decode_queue_insert(payload: &[u8], out: &mut WireQueueInsert) -> String;
        fn wire_decode_queue_remove(payload: &[u8], out: &mut WireQueueRemove) -> String;
        fn wire_decode_queue_move(payload: &[u8], out: &mut WireQueueMove) -> String;
        fn wire_decode_queue_clear(payload: &[u8], out: &mut WireQueueClear) -> String;
        fn wire_decode_playback(payload: &[u8], out: &mut WirePlayback) -> String;
        fn wire_decode_mode_changed(payload: &[u8], out: &mut WireModeChanged) -> String;
        fn wire_decode_members(payload: &[u8], out: &mut WireMembers) -> String;
        fn wire_decode_suggestion_added(payload: &[u8], out: &mut WireSuggestionAdded) -> String;
        fn wire_decode_suggestion_removed(
            payload: &[u8],
            out: &mut WireSuggestionRemoved,
        ) -> String;
        fn wire_decode_notice(payload: &[u8], out: &mut WireNotice) -> String;
        fn wire_decode_probe(payload: &[u8], out: &mut WireProbe) -> String;
        fn wire_decode_result(payload: &[u8], out: &mut WireResult) -> String;

        // The clock sync messages.
        fn wire_encode_ping(message: &WirePing) -> Vec<u8>;
        fn wire_encode_pong(message: &WirePong) -> Vec<u8>;
        fn wire_encode_sync_state(message: &WireSyncState) -> Vec<u8>;
        fn wire_decode_ping(payload: &[u8], out: &mut WirePing) -> String;
        fn wire_decode_pong(payload: &[u8], out: &mut WirePong) -> String;
        fn wire_decode_sync_state(payload: &[u8], out: &mut WireSyncState) -> String;
    }
}

use ffi::*;

// ---------------------------------------------------------------------------------------------------------
// The conversions of the types.

impl From<&WireText> for Text {
    fn from(text: &WireText) -> Self {
        if text.null {
            Text::null()
        } else {
            Text::from_units(text.units.clone())
        }
    }
}

impl From<&Text> for WireText {
    fn from(text: &Text) -> Self {
        Self {
            null: text.is_null(),
            units: text.units().to_vec(),
        }
    }
}

impl From<&WireBlob> for Blob {
    fn from(blob: &WireBlob) -> Self {
        if blob.null {
            Blob::null()
        } else {
            Blob::from(blob.bytes.clone())
        }
    }
}

impl From<&Blob> for WireBlob {
    fn from(blob: &Blob) -> Self {
        Self {
            null: blob.is_null(),
            bytes: blob.bytes().to_vec(),
        }
    }
}

impl From<&WireSong> for SongInfo {
    fn from(song: &WireSong) -> Self {
        Self {
            song_id: (&song.song_id).into(),
            title: (&song.title).into(),
            artist: (&song.artist).into(),
            album: (&song.album).into(),
            duration_ms: song.duration_ms,
        }
    }
}

impl From<&SongInfo> for WireSong {
    fn from(song: &SongInfo) -> Self {
        Self {
            song_id: (&song.song_id).into(),
            title: (&song.title).into(),
            artist: (&song.artist).into(),
            album: (&song.album).into(),
            duration_ms: song.duration_ms,
        }
    }
}

impl From<&WireProbeSample> for ProbeSample {
    fn from(sample: &WireProbeSample) -> Self {
        Self {
            song_id: (&sample.song_id).into(),
            title: (&sample.title).into(),
            artist: (&sample.artist).into(),
        }
    }
}

impl From<&ProbeSample> for WireProbeSample {
    fn from(sample: &ProbeSample) -> Self {
        Self {
            song_id: (&sample.song_id).into(),
            title: (&sample.title).into(),
            artist: (&sample.artist).into(),
        }
    }
}

impl From<&WireItem> for QueueItem {
    fn from(item: &WireItem) -> Self {
        Self {
            item_id: item.item_id,
            song: (&item.song).into(),
            added_by: (&item.added_by).into(),
        }
    }
}

impl From<&QueueItem> for WireItem {
    fn from(item: &QueueItem) -> Self {
        Self {
            item_id: item.item_id,
            song: (&item.song).into(),
            added_by: (&item.added_by).into(),
        }
    }
}

impl From<&WireSuggestion> for Suggestion {
    fn from(suggestion: &WireSuggestion) -> Self {
        Self {
            suggestion_id: suggestion.suggestion_id,
            member_id: suggestion.member_id,
            member_name: (&suggestion.member_name).into(),
            song: (&suggestion.song).into(),
        }
    }
}

impl From<&Suggestion> for WireSuggestion {
    fn from(suggestion: &Suggestion) -> Self {
        Self {
            suggestion_id: suggestion.suggestion_id,
            member_id: suggestion.member_id,
            member_name: (&suggestion.member_name).into(),
            song: (&suggestion.song).into(),
        }
    }
}

impl From<&WireMember> for MemberInfo {
    fn from(member: &WireMember) -> Self {
        Self {
            member_id: member.member_id,
            name: (&member.name).into(),
        }
    }
}

impl From<&MemberInfo> for WireMember {
    fn from(member: &MemberInfo) -> Self {
        Self {
            member_id: member.member_id,
            name: (&member.name).into(),
        }
    }
}

/// Convert a list. `T` is the type of the bridge and `U` the type of the wire crate.
fn list_in<'a, T: 'a, U: From<&'a T>>(list: &'a [T]) -> Vec<U> {
    list.iter().map(U::from).collect()
}

/// A byte that is not in the range of its enum gives the default value (see the module text).
fn enum_in<T: Default>(value: u8, from_u8: fn(u8) -> Option<T>) -> T {
    from_u8(value).unwrap_or_default()
}

impl From<&WireState> for GroupState {
    fn from(state: &WireState) -> Self {
        Self {
            group_name: (&state.group_name).into(),
            mode: enum_in(state.mode, GroupMode::from_u8),
            version: state.version,
            queue: list_in(&state.queue),
            current_item_id: state.current_item_id,
            playing: state.playing,
            position_ns: state.position_ns,
            shuffle: state.shuffle,
            repeat: enum_in(state.repeat, RepeatMode::from_u8),
            upcoming_item_id: state.upcoming_item_id,
            advanced: state.advanced,
            members: list_in(&state.members),
            suggestions: list_in(&state.suggestions),
        }
    }
}

impl From<&GroupState> for WireState {
    fn from(state: &GroupState) -> Self {
        Self {
            group_name: (&state.group_name).into(),
            mode: state.mode as u8,
            version: state.version,
            queue: list_in(&state.queue),
            current_item_id: state.current_item_id,
            playing: state.playing,
            position_ns: state.position_ns,
            shuffle: state.shuffle,
            repeat: state.repeat as u8,
            upcoming_item_id: state.upcoming_item_id,
            advanced: state.advanced,
            members: list_in(&state.members),
            suggestions: list_in(&state.suggestions),
        }
    }
}

impl From<&WireCommand> for Command {
    fn from(command: &WireCommand) -> Self {
        Self {
            kind: enum_in(command.kind, CommandKind::from_u8),
            id: command.id,
            target_id: command.target_id,
            placement: enum_in(command.placement, Placement::from_u8),
            position_ns: command.position_ns,
            flag: command.flag,
            repeat: enum_in(command.repeat, RepeatMode::from_u8),
            mode: enum_in(command.mode, GroupMode::from_u8),
            song: (&command.song).into(),
            state_seen: command.state_seen,
            seen_item_id: command.seen_item_id,
            seen_playing: command.seen_playing,
        }
    }
}

impl From<&Command> for WireCommand {
    fn from(command: &Command) -> Self {
        Self {
            kind: command.kind as u8,
            id: command.id,
            target_id: command.target_id,
            placement: command.placement as u8,
            position_ns: command.position_ns,
            flag: command.flag,
            repeat: command.repeat as u8,
            mode: command.mode as u8,
            song: (&command.song).into(),
            state_seen: command.state_seen,
            seen_item_id: command.seen_item_id,
            seen_playing: command.seen_playing,
        }
    }
}

// ---------------------------------------------------------------------------------------------------------
// The handshake.

fn wire_encode_handshake(kind: u8, body: &[u8]) -> Vec<u8> {
    // The C++ caller passes a `HandshakeType`, so the byte is in the range.
    let kind = HandshakeType::from_u8(kind).unwrap_or(HandshakeType::Join);
    frames::encode_handshake(kind, body)
}

fn wire_decode_handshake(frame: &[u8]) -> WireHandshakeFrame {
    match frames::decode_handshake(frame) {
        Some(split) => WireHandshakeFrame {
            ok: true,
            kind: split.type_ as u8,
            body: split.body,
        },
        None => WireHandshakeFrame {
            ok: false,
            kind: 0,
            body: Vec::new(),
        },
    }
}

fn wire_encode_join(join: &WireJoin) -> Vec<u8> {
    frames::encode_join(&frames::Join {
        version: (&join.version).into(),
        guest_id: (&join.guest_id).into(),
    })
}

fn wire_encode_host_hello(hello: &WireHostHello) -> Vec<u8> {
    frames::encode_hello(&frames::Hello {
        version: (&hello.version).into(),
        host_id: (&hello.host_id).into(),
        group_id: (&hello.group_id).into(),
        sid: (&hello.sid).into(),
    })
}

/// Write the value into `out` and return an empty text, or return the text of the error.
fn finish<T, W>(
    result: Result<T, DecodeError>,
    out: &mut W,
    convert: impl FnOnce(&T) -> W,
) -> String {
    match result {
        Ok(value) => {
            *out = convert(&value);
            String::new()
        }
        Err(error) => error.to_string(),
    }
}

fn wire_decode_join(body: &[u8], out: &mut WireJoin) -> String {
    finish(frames::decode_join(body), out, |join| WireJoin {
        version: (&join.version).into(),
        guest_id: (&join.guest_id).into(),
    })
}

fn wire_decode_host_hello(body: &[u8], out: &mut WireHostHello) -> String {
    finish(frames::decode_hello(body), out, |hello| WireHostHello {
        version: (&hello.version).into(),
        host_id: (&hello.host_id).into(),
        group_id: (&hello.group_id).into(),
        sid: (&hello.sid).into(),
    })
}

fn wire_sanitize_group_name(text: &WireText) -> WireText {
    (&name::sanitize_group_name(&text.into())).into()
}

// ---------------------------------------------------------------------------------------------------------
// The control messages.

fn wire_encode_session_hello(message: &WireSessionHello) -> Vec<u8> {
    session::encode_hello(&Hello {
        name: (&message.name).into(),
    })
}

fn wire_encode_command(message: &WireCommandMessage) -> Vec<u8> {
    session::encode_command(&CommandMessage {
        request_id: message.request_id,
        command: (&message.command).into(),
    })
}

fn wire_encode_snapshot(message: &WireSnapshot) -> Vec<u8> {
    session::encode_snapshot(&Snapshot {
        state: (&message.state).into(),
        self_id: message.self_id,
        self_name: (&message.self_name).into(),
    })
}

fn wire_encode_queue_insert(message: &WireQueueInsert) -> Vec<u8> {
    session::encode_queue_insert(&QueueInsert {
        version: message.version,
        after_item_id: message.after_item_id,
        item: (&message.item).into(),
    })
}

fn wire_encode_queue_remove(message: &WireQueueRemove) -> Vec<u8> {
    session::encode_queue_remove(&QueueRemove {
        version: message.version,
        item_id: message.item_id,
    })
}

fn wire_encode_queue_move(message: &WireQueueMove) -> Vec<u8> {
    session::encode_queue_move(&QueueMove {
        version: message.version,
        item_id: message.item_id,
        after_item_id: message.after_item_id,
    })
}

fn wire_encode_queue_clear(message: &WireQueueClear) -> Vec<u8> {
    session::encode_queue_clear(&QueueClear {
        version: message.version,
    })
}

fn wire_encode_playback(message: &WirePlayback) -> Vec<u8> {
    session::encode_playback(&Playback {
        version: message.version,
        current_item_id: message.current_item_id,
        playing: message.playing,
        position_ns: message.position_ns,
        shuffle: message.shuffle,
        repeat: enum_in(message.repeat, RepeatMode::from_u8),
        upcoming_item_id: message.upcoming_item_id,
        advanced: message.advanced,
    })
}

fn wire_encode_mode_changed(message: &WireModeChanged) -> Vec<u8> {
    session::encode_mode_changed(&ModeChanged {
        version: message.version,
        mode: enum_in(message.mode, GroupMode::from_u8),
    })
}

fn wire_encode_members(message: &WireMembers) -> Vec<u8> {
    session::encode_members(&Members {
        version: message.version,
        members: list_in(&message.members),
    })
}

fn wire_encode_suggestion_added(message: &WireSuggestionAdded) -> Vec<u8> {
    session::encode_suggestion_added(&SuggestionAdded {
        version: message.version,
        suggestion: (&message.suggestion).into(),
    })
}

fn wire_encode_suggestion_removed(message: &WireSuggestionRemoved) -> Vec<u8> {
    session::encode_suggestion_removed(&SuggestionRemoved {
        version: message.version,
        suggestion_id: message.suggestion_id,
        end: enum_in(message.end, SuggestionEnd::from_u8),
    })
}

fn wire_encode_notice(message: &WireNotice) -> Vec<u8> {
    session::encode_notice(&Notice {
        member_name: (&message.member_name).into(),
        action: enum_in(message.action, NoticeAction::from_u8),
    })
}

fn wire_encode_probe(message: &WireProbe) -> Vec<u8> {
    session::encode_probe(&Probe {
        samples: list_in(&message.samples),
    })
}

fn wire_encode_result(message: &WireResult) -> Vec<u8> {
    session::encode_result(&ResultMessage {
        request_id: message.request_id,
        result: enum_in(message.result, CommandResult::from_u8),
        winner_name: (&message.winner_name).into(),
    })
}

fn wire_decode_session_hello(payload: &[u8], out: &mut WireSessionHello) -> String {
    finish(session::decode_hello(payload), out, |message| {
        WireSessionHello {
            name: (&message.name).into(),
        }
    })
}

fn wire_decode_command(payload: &[u8], out: &mut WireCommandMessage) -> String {
    finish(session::decode_command(payload), out, |message| {
        WireCommandMessage {
            request_id: message.request_id,
            command: (&message.command).into(),
        }
    })
}

fn wire_decode_snapshot(payload: &[u8], out: &mut WireSnapshot) -> String {
    finish(session::decode_snapshot(payload), out, |message| {
        WireSnapshot {
            state: (&message.state).into(),
            self_id: message.self_id,
            self_name: (&message.self_name).into(),
        }
    })
}

fn wire_decode_queue_insert(payload: &[u8], out: &mut WireQueueInsert) -> String {
    finish(session::decode_queue_insert(payload), out, |message| {
        WireQueueInsert {
            version: message.version,
            after_item_id: message.after_item_id,
            item: (&message.item).into(),
        }
    })
}

fn wire_decode_queue_remove(payload: &[u8], out: &mut WireQueueRemove) -> String {
    finish(session::decode_queue_remove(payload), out, |message| {
        WireQueueRemove {
            version: message.version,
            item_id: message.item_id,
        }
    })
}

fn wire_decode_queue_move(payload: &[u8], out: &mut WireQueueMove) -> String {
    finish(session::decode_queue_move(payload), out, |message| {
        WireQueueMove {
            version: message.version,
            item_id: message.item_id,
            after_item_id: message.after_item_id,
        }
    })
}

fn wire_decode_queue_clear(payload: &[u8], out: &mut WireQueueClear) -> String {
    finish(session::decode_queue_clear(payload), out, |message| {
        WireQueueClear {
            version: message.version,
        }
    })
}

fn wire_decode_playback(payload: &[u8], out: &mut WirePlayback) -> String {
    finish(session::decode_playback(payload), out, |message| {
        WirePlayback {
            version: message.version,
            current_item_id: message.current_item_id,
            playing: message.playing,
            position_ns: message.position_ns,
            shuffle: message.shuffle,
            repeat: message.repeat as u8,
            upcoming_item_id: message.upcoming_item_id,
            advanced: message.advanced,
        }
    })
}

fn wire_decode_mode_changed(payload: &[u8], out: &mut WireModeChanged) -> String {
    finish(session::decode_mode_changed(payload), out, |message| {
        WireModeChanged {
            version: message.version,
            mode: message.mode as u8,
        }
    })
}

fn wire_decode_members(payload: &[u8], out: &mut WireMembers) -> String {
    finish(session::decode_members(payload), out, |message| {
        WireMembers {
            version: message.version,
            members: list_in(&message.members),
        }
    })
}

fn wire_decode_suggestion_added(payload: &[u8], out: &mut WireSuggestionAdded) -> String {
    finish(session::decode_suggestion_added(payload), out, |message| {
        WireSuggestionAdded {
            version: message.version,
            suggestion: (&message.suggestion).into(),
        }
    })
}

fn wire_decode_suggestion_removed(payload: &[u8], out: &mut WireSuggestionRemoved) -> String {
    finish(
        session::decode_suggestion_removed(payload),
        out,
        |message| WireSuggestionRemoved {
            version: message.version,
            suggestion_id: message.suggestion_id,
            end: message.end as u8,
        },
    )
}

fn wire_decode_notice(payload: &[u8], out: &mut WireNotice) -> String {
    finish(session::decode_notice(payload), out, |message| WireNotice {
        member_name: (&message.member_name).into(),
        action: message.action as u8,
    })
}

fn wire_decode_probe(payload: &[u8], out: &mut WireProbe) -> String {
    finish(session::decode_probe(payload), out, |message| WireProbe {
        samples: list_in(&message.samples),
    })
}

fn wire_decode_result(payload: &[u8], out: &mut WireResult) -> String {
    finish(session::decode_result(payload), out, |message| WireResult {
        request_id: message.request_id,
        result: message.result as u8,
        winner_name: (&message.winner_name).into(),
    })
}

// ---------------------------------------------------------------------------------------------------------
// The clock sync messages.

fn wire_encode_ping(message: &WirePing) -> Vec<u8> {
    sync::encode_ping(&PingMessage { t1: message.t1 })
}

fn wire_encode_pong(message: &WirePong) -> Vec<u8> {
    sync::encode_pong(&PongMessage {
        t1: message.t1,
        t2: message.t2,
        t3: message.t3,
    })
}

fn wire_encode_sync_state(message: &WireSyncState) -> Vec<u8> {
    sync::encode_state(&StateMessage {
        seq: message.seq,
        track_id: (&message.track_id).into(),
        position_ns: message.position_ns,
        host_time_ns: message.host_time_ns,
        playing: message.playing,
        speed: message.speed,
    })
}

fn wire_decode_ping(payload: &[u8], out: &mut WirePing) -> String {
    finish(sync::decode_ping(payload), out, |message| WirePing {
        t1: message.t1,
    })
}

fn wire_decode_pong(payload: &[u8], out: &mut WirePong) -> String {
    finish(sync::decode_pong(payload), out, |message| WirePong {
        t1: message.t1,
        t2: message.t2,
        t3: message.t3,
    })
}

fn wire_decode_sync_state(payload: &[u8], out: &mut WireSyncState) -> String {
    finish(sync::decode_state(payload), out, |message| WireSyncState {
        seq: message.seq,
        track_id: (&message.track_id).into(),
        position_ns: message.position_ns,
        host_time_ns: message.host_time_ns,
        playing: message.playing,
        speed: message.speed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_null_text_and_an_empty_text_keep_their_bytes() {
        let null = WireSessionHello {
            name: WireText {
                null: true,
                units: Vec::new(),
            },
        };
        let empty = WireSessionHello {
            name: WireText {
                null: false,
                units: Vec::new(),
            },
        };
        assert_eq!(wire_encode_session_hello(&null), [0xFF; 4]);
        assert_eq!(wire_encode_session_hello(&empty), [0; 4]);
        let mut out = WireSessionHello::default();
        assert_eq!(wire_decode_session_hello(&[0; 4], &mut out), "");
        assert!(!out.name.null);
        assert_eq!(wire_decode_session_hello(&[0xFF; 4], &mut out), "");
        assert!(out.name.null);
    }

    #[test]
    fn a_wrong_payload_gives_the_text_of_the_error_and_leaves_the_value() {
        let mut out = WireQueueClear { version: 7 };
        assert_eq!(
            wire_decode_queue_clear(&[0; 3], &mut out),
            "the data ends too early (3 bytes)"
        );
        assert_eq!(out.version, 7);
        assert_eq!(
            wire_decode_queue_clear(&[0; 9], &mut out),
            "1 bytes are left after the last field"
        );
    }

    #[test]
    fn a_command_goes_through_the_bridge_and_back() {
        let message = WireCommandMessage {
            request_id: 9,
            command: WireCommand {
                kind: CommandKind::Move as u8,
                id: 3,
                target_id: 4,
                placement: Placement::AfterItem as u8,
                song: WireSong {
                    song_id: (&Text::from("s1")).into(),
                    duration_ms: 1000,
                    ..WireSong::default()
                },
                ..WireCommand::default()
            },
        };
        let bytes = wire_encode_command(&message);
        let mut back = WireCommandMessage::default();
        assert_eq!(wire_decode_command(&bytes, &mut back), "");
        assert_eq!(wire_encode_command(&back), bytes);
        assert_eq!(back.command.kind, CommandKind::Move as u8);
    }

    #[test]
    fn a_handshake_frame_is_split() {
        let frame = wire_encode_handshake(HandshakeType::Pake as u8, b"abc");
        let split = wire_decode_handshake(&frame);
        assert!(split.ok);
        assert_eq!(split.kind, HandshakeType::Pake as u8);
        assert_eq!(split.body, b"abc");
        assert!(!wire_decode_handshake(&[]).ok);
        assert!(!wire_decode_handshake(&[9, 1]).ok);
    }
}
