// SPDX-License-Identifier: GPL-3.0-or-later
//! The control messages between the session objects and their encoding (`sessionmessages.h` and
//! `sessionwire.cpp` of the C++ code).
//!
//! A payload is rejected when a field is out of range, a text is too long, or a list is too long.
//! A payload is also rejected when bytes follow the last field.
//! The encoders do not check limits, as in C++. A test can make a payload that the decoder rejects.
//! A kind that is out of range cannot be built in Rust, because the kinds are enums.

use crate::error::DecodeError;
use crate::qt::{Text, Writer};
use crate::reader::Reader;
use crate::state::{
    GroupMode, GroupState, MemberInfo, ProbeSample, QueueItem, RepeatMode, SongInfo, Suggestion,
    limits, wire_enum,
};

wire_enum! {
    /// What a command did. The host sends it to the sender of the command.
    CommandResult, default Ok, {
        Ok = 0,
        /// The mode or the role does not allow the command.
        NotAllowed = 1,
        /// The item is not in the queue any more.
        ItemGone = 2,
        SuggestionGone = 3,
        /// The suggestion belongs to another member.
        NotOwner = 4,
        /// The command has wrong fields.
        Invalid = 5,
        /// The queue or the suggestion list is full.
        LimitReached = 6,
        /// The queue is empty or no item is current.
        NothingToPlay = 7,
        /// A suggestion is only possible in mode 2.
        WrongMode = 8,
        /// The sender has not sent `hello`.
        NotMember = 9,
        /// The state changed since the member issued the command.
        Stale = 10,
        /// A pause came right after a play of another member. Playing wins.
        PlayWins = 11,
        /// A seek came right after a seek of another member. The first seek wins.
        SeekTaken = 12,
    }
}

wire_enum! {
    CommandKind, default Play, {
        /// Resume, or start the first item.
        Play = 1,
        Pause = 2,
        /// Uses `position_ns`.
        Seek = 3,
        Next = 4,
        Previous = 5,
        /// Uses `flag`.
        SetShuffle = 6,
        /// Uses `repeat`.
        SetRepeat = 7,
        /// Uses `song` and `placement` (and `target_id` for `AfterItem`).
        Add = 8,
        /// Uses `id`.
        Remove = 9,
        /// Uses `id` and `placement` (and `target_id` for `AfterItem`).
        Move = 10,
        Clear = 11,
        /// Uses `id`.
        PlayItem = 12,
        /// Uses `song`.
        Suggest = 13,
        /// Uses `id` (suggestion).
        Withdraw = 14,
        /// Uses `id` (suggestion) and `placement` (`AfterCurrent` or `End`).
        Accept = 15,
        /// Uses `id` (suggestion).
        Reject = 16,
        /// Uses `mode`.
        SetMode = 17,
        /// The member asks for a new snapshot.
        Resync = 18,
    }
}

impl CommandKind {
    /// True for the commands that the conflict rules of the host check: play, pause, seek, next, previous.
    pub fn is_transport_command(self) -> bool {
        matches!(
            self,
            Self::Play | Self::Pause | Self::Seek | Self::Next | Self::Previous
        )
    }
}

wire_enum! {
    /// Where a song goes in the queue.
    Placement, default End, {
        Front = 0,
        End = 1,
        AfterCurrent = 2,
        /// After the item `target_id`.
        AfterItem = 3,
    }
}

wire_enum! {
    /// A member action that the other members see as a short notice.
    NoticeAction, default Next, {
        Next = 1,
        Previous = 2,
        Seek = 3,
        Pause = 4,
        Resume = 5,
        Clear = 6,
    }
}

wire_enum! {
    /// How a suggestion ended.
    SuggestionEnd, default Rejected, {
        Accepted = 1,
        Rejected = 2,
        Withdrawn = 3,
    }
}

/// A command of a member or of the host UI. All items and suggestions are named by id, never by index.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Command {
    pub kind: CommandKind,
    pub id: u64,
    pub target_id: u64,
    pub placement: Placement,
    pub position_ns: i64,
    pub flag: bool,
    pub repeat: RepeatMode,
    pub mode: GroupMode,
    pub song: SongInfo,
    /// The play state that the sender saw when it issued a transport command. When `state_seen` is
    /// false, the host does not check for a stale command.
    pub state_seen: bool,
    pub seen_item_id: u64,
    pub seen_playing: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hello {
    pub name: Text,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandMessage {
    pub request_id: u32,
    pub command: Command,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub state: GroupState,
    pub self_id: u32,
    pub self_name: Text,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueueInsert {
    pub version: u64,
    pub after_item_id: u64,
    pub item: QueueItem,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueueRemove {
    pub version: u64,
    pub item_id: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueueMove {
    pub version: u64,
    pub item_id: u64,
    pub after_item_id: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueueClear {
    pub version: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Playback {
    pub version: u64,
    pub current_item_id: u64,
    pub playing: bool,
    pub position_ns: i64,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub upcoming_item_id: u64,
    pub advanced: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModeChanged {
    pub version: u64,
    pub mode: GroupMode,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Members {
    pub version: u64,
    pub members: Vec<MemberInfo>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SuggestionAdded {
    pub version: u64,
    pub suggestion: Suggestion,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SuggestionRemoved {
    pub version: u64,
    pub suggestion_id: u64,
    pub end: SuggestionEnd,
}

/// A notice for the other members (the C++ type is `Notice`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notice {
    pub member_name: Text,
    pub action: NoticeAction,
}

/// The host sends up to `limits::MAX_PROBE_SAMPLES` songs after the snapshot.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Probe {
    pub samples: Vec<ProbeSample>,
}

/// The answer to a command (the C++ type is `SessionMessages::Result`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResultMessage {
    pub request_id: u32,
    pub result: CommandResult,
    /// The name of the member whose command won, for `Stale`, `PlayWins`, and `SeekTaken`.
    pub winner_name: Text,
}

fn write_song(writer: &mut Writer, song: &SongInfo) {
    writer
        .text(&song.song_id)
        .text(&song.title)
        .text(&song.artist)
        .text(&song.album)
        .i64(song.duration_ms);
}

fn write_item(writer: &mut Writer, item: &QueueItem) {
    writer.u64(item.item_id);
    write_song(writer, &item.song);
    writer.text(&item.added_by);
}

fn write_suggestion(writer: &mut Writer, suggestion: &Suggestion) {
    writer
        .u64(suggestion.suggestion_id)
        .u32(suggestion.member_id)
        .text(&suggestion.member_name);
    write_song(writer, &suggestion.song);
}

fn write_member(writer: &mut Writer, member: &MemberInfo) {
    writer.u32(member.member_id).text(&member.name);
}

fn write_state(writer: &mut Writer, state: &GroupState) {
    writer.text(&state.group_name);
    writer
        .u8(state.mode as u8)
        .u64(state.version)
        .u64(state.current_item_id)
        .bool(state.playing)
        .i64(state.position_ns);
    writer
        .bool(state.shuffle)
        .u8(state.repeat as u8)
        .u64(state.upcoming_item_id)
        .bool(state.advanced);
    writer.count(state.queue.len());
    for item in &state.queue {
        write_item(writer, item);
    }
    writer.count(state.members.len());
    for member in &state.members {
        write_member(writer, member);
    }
    writer.count(state.suggestions.len());
    for suggestion in &state.suggestions {
        write_suggestion(writer, suggestion);
    }
}

fn read_state(reader: &mut Reader<'_>) -> GroupState {
    let group_name = reader.group_name();
    let mode = reader.enumeration();
    let version = reader.u64();
    let current_item_id = reader.u64();
    let playing = reader.boolean();
    let position_ns = reader.i64();
    let shuffle = reader.boolean();
    let repeat = reader.enumeration();
    let upcoming_item_id = reader.u64();
    let advanced = reader.boolean();
    let queue = reader.list(limits::MAX_QUEUE_ITEMS, Reader::item);
    let members = reader.list(limits::MAX_MEMBERS, Reader::member);
    let suggestions = reader.list(limits::MAX_SUGGESTIONS, Reader::suggestion);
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

pub fn encode_hello(message: &Hello) -> Vec<u8> {
    let mut writer = Writer::new();
    writer.text(&message.name);
    writer.finish()
}

pub fn encode_command(message: &CommandMessage) -> Vec<u8> {
    let c = &message.command;
    let mut writer = Writer::new();
    writer
        .u32(message.request_id)
        .u8(c.kind as u8)
        .u64(c.id)
        .u64(c.target_id)
        .u8(c.placement as u8)
        .i64(c.position_ns)
        .bool(c.flag)
        .u8(c.repeat as u8)
        .u8(c.mode as u8);
    write_song(&mut writer, &c.song);
    writer
        .bool(c.state_seen)
        .u64(c.seen_item_id)
        .bool(c.seen_playing);
    writer.finish()
}

pub fn encode_snapshot(message: &Snapshot) -> Vec<u8> {
    let mut writer = Writer::new();
    write_state(&mut writer, &message.state);
    writer.u32(message.self_id).text(&message.self_name);
    writer.finish()
}

pub fn encode_queue_insert(message: &QueueInsert) -> Vec<u8> {
    let mut writer = Writer::new();
    writer.u64(message.version).u64(message.after_item_id);
    write_item(&mut writer, &message.item);
    writer.finish()
}

pub fn encode_queue_remove(message: &QueueRemove) -> Vec<u8> {
    let mut writer = Writer::new();
    writer.u64(message.version).u64(message.item_id);
    writer.finish()
}

pub fn encode_queue_move(message: &QueueMove) -> Vec<u8> {
    let mut writer = Writer::new();
    writer
        .u64(message.version)
        .u64(message.item_id)
        .u64(message.after_item_id);
    writer.finish()
}

pub fn encode_queue_clear(message: &QueueClear) -> Vec<u8> {
    let mut writer = Writer::new();
    writer.u64(message.version);
    writer.finish()
}

pub fn encode_playback(message: &Playback) -> Vec<u8> {
    let mut writer = Writer::new();
    writer
        .u64(message.version)
        .u64(message.current_item_id)
        .bool(message.playing)
        .i64(message.position_ns)
        .bool(message.shuffle)
        .u8(message.repeat as u8)
        .u64(message.upcoming_item_id)
        .bool(message.advanced);
    writer.finish()
}

pub fn encode_mode_changed(message: &ModeChanged) -> Vec<u8> {
    let mut writer = Writer::new();
    writer.u64(message.version).u8(message.mode as u8);
    writer.finish()
}

pub fn encode_members(message: &Members) -> Vec<u8> {
    let mut writer = Writer::new();
    writer.u64(message.version).count(message.members.len());
    for member in &message.members {
        write_member(&mut writer, member);
    }
    writer.finish()
}

pub fn encode_suggestion_added(message: &SuggestionAdded) -> Vec<u8> {
    let mut writer = Writer::new();
    writer.u64(message.version);
    write_suggestion(&mut writer, &message.suggestion);
    writer.finish()
}

pub fn encode_suggestion_removed(message: &SuggestionRemoved) -> Vec<u8> {
    let mut writer = Writer::new();
    writer
        .u64(message.version)
        .u64(message.suggestion_id)
        .u8(message.end as u8);
    writer.finish()
}

pub fn encode_notice(message: &Notice) -> Vec<u8> {
    let mut writer = Writer::new();
    writer.text(&message.member_name).u8(message.action as u8);
    writer.finish()
}

pub fn encode_probe(message: &Probe) -> Vec<u8> {
    let mut writer = Writer::new();
    writer.count(message.samples.len());
    for sample in &message.samples {
        writer
            .text(&sample.song_id)
            .text(&sample.title)
            .text(&sample.artist);
    }
    writer.finish()
}

pub fn encode_result(message: &ResultMessage) -> Vec<u8> {
    let mut writer = Writer::new();
    writer
        .u32(message.request_id)
        .u8(message.result as u8)
        .text(&message.winner_name);
    writer.finish()
}

pub fn decode_hello(payload: &[u8]) -> Result<Hello, DecodeError> {
    let mut reader = Reader::new(payload);
    let message = Hello {
        name: reader.name(),
    };
    reader.finish()?;
    Ok(message)
}

pub fn decode_command(payload: &[u8]) -> Result<CommandMessage, DecodeError> {
    let mut reader = Reader::new(payload);
    let request_id = reader.u32();
    let kind = reader.enumeration();
    let id = reader.u64();
    let target_id = reader.u64();
    let placement = reader.enumeration();
    let position_ns = reader.i64();
    let flag = reader.boolean();
    let repeat = reader.enumeration();
    let mode = reader.enumeration();
    let song = reader.song();
    let state_seen = reader.boolean();
    let seen_item_id = reader.u64();
    let seen_playing = reader.boolean();
    reader.finish()?;
    Ok(CommandMessage {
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

pub fn decode_snapshot(payload: &[u8]) -> Result<Snapshot, DecodeError> {
    let mut reader = Reader::new(payload);
    let state = read_state(&mut reader);
    let self_id = reader.u32();
    let self_name = reader.name();
    reader.finish()?;
    Ok(Snapshot {
        state,
        self_id,
        self_name,
    })
}

pub fn decode_queue_insert(payload: &[u8]) -> Result<QueueInsert, DecodeError> {
    let mut reader = Reader::new(payload);
    let message = QueueInsert {
        version: reader.u64(),
        after_item_id: reader.u64(),
        item: reader.item(),
    };
    reader.finish()?;
    Ok(message)
}

pub fn decode_queue_remove(payload: &[u8]) -> Result<QueueRemove, DecodeError> {
    let mut reader = Reader::new(payload);
    let message = QueueRemove {
        version: reader.u64(),
        item_id: reader.u64(),
    };
    reader.finish()?;
    Ok(message)
}

pub fn decode_queue_move(payload: &[u8]) -> Result<QueueMove, DecodeError> {
    let mut reader = Reader::new(payload);
    let message = QueueMove {
        version: reader.u64(),
        item_id: reader.u64(),
        after_item_id: reader.u64(),
    };
    reader.finish()?;
    Ok(message)
}

pub fn decode_queue_clear(payload: &[u8]) -> Result<QueueClear, DecodeError> {
    let mut reader = Reader::new(payload);
    let message = QueueClear {
        version: reader.u64(),
    };
    reader.finish()?;
    Ok(message)
}

pub fn decode_playback(payload: &[u8]) -> Result<Playback, DecodeError> {
    let mut reader = Reader::new(payload);
    let message = Playback {
        version: reader.u64(),
        current_item_id: reader.u64(),
        playing: reader.boolean(),
        position_ns: reader.i64(),
        shuffle: reader.boolean(),
        repeat: reader.enumeration(),
        upcoming_item_id: reader.u64(),
        advanced: reader.boolean(),
    };
    reader.finish()?;
    Ok(message)
}

pub fn decode_mode_changed(payload: &[u8]) -> Result<ModeChanged, DecodeError> {
    let mut reader = Reader::new(payload);
    let message = ModeChanged {
        version: reader.u64(),
        mode: reader.enumeration(),
    };
    reader.finish()?;
    Ok(message)
}

pub fn decode_members(payload: &[u8]) -> Result<Members, DecodeError> {
    let mut reader = Reader::new(payload);
    let version = reader.u64();
    let members = reader.list(limits::MAX_MEMBERS, Reader::member);
    reader.finish()?;
    Ok(Members { version, members })
}

pub fn decode_suggestion_added(payload: &[u8]) -> Result<SuggestionAdded, DecodeError> {
    let mut reader = Reader::new(payload);
    let message = SuggestionAdded {
        version: reader.u64(),
        suggestion: reader.suggestion(),
    };
    reader.finish()?;
    Ok(message)
}

pub fn decode_suggestion_removed(payload: &[u8]) -> Result<SuggestionRemoved, DecodeError> {
    let mut reader = Reader::new(payload);
    let message = SuggestionRemoved {
        version: reader.u64(),
        suggestion_id: reader.u64(),
        end: reader.enumeration(),
    };
    reader.finish()?;
    Ok(message)
}

pub fn decode_notice(payload: &[u8]) -> Result<Notice, DecodeError> {
    let mut reader = Reader::new(payload);
    let message = Notice {
        member_name: reader.name(),
        action: reader.enumeration(),
    };
    reader.finish()?;
    Ok(message)
}

pub fn decode_probe(payload: &[u8]) -> Result<Probe, DecodeError> {
    let mut reader = Reader::new(payload);
    let samples = reader.list(limits::MAX_PROBE_SAMPLES, Reader::probe_sample);
    reader.finish()?;
    Ok(Probe { samples })
}

pub fn decode_result(payload: &[u8]) -> Result<ResultMessage, DecodeError> {
    let mut reader = Reader::new(payload);
    let message = ResultMessage {
        request_id: reader.u32(),
        result: reader.enumeration(),
        winner_name: reader.name(),
    };
    reader.finish()?;
    Ok(message)
}
