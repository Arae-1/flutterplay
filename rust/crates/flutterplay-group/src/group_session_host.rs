// SPDX-License-Identifier: GPL-3.0-or-later
//! Host session state machine (`groupsessionhost.*` of the C++ code).

use std::sync::Arc;

use flutterplay_group_sync::Clock;
use flutterplay_group_wire::Text;
use flutterplay_group_wire::frames::MessageType;
use flutterplay_group_wire::name::sanitize_group_name;

use crate::session_messages::{
    Command, CommandKind, CommandResult, Members, ModeChanged, Notice, NoticeAction, Placement,
    Playback, Probe, QueueClear, QueueInsert, QueueMove, QueueRemove, ResultMessage, Snapshot,
    SuggestionAdded, SuggestionEnd, SuggestionRemoved, decode_command, decode_hello, decode_logged,
    encode_members, encode_mode_changed, encode_notice, encode_playback, encode_probe,
    encode_queue_clear, encode_queue_insert, encode_queue_move, encode_queue_remove, encode_result,
    encode_snapshot, encode_suggestion_added, encode_suggestion_removed,
};
use crate::session_state::{
    GroupMode, GroupState, GroupStateExt, HOST_MEMBER_ID, MemberInfo, ProbeSample, QueueItem,
    RepeatMode, SongInfo, Suggestion, TRANSPORT_DEBOUNCE_NS, limits, sanitize_member_name,
};

/// Transport sink used by [`GroupSessionHost`] to send control messages to members.
pub trait HostSender: Send + Sync {
    fn send(&self, member: u32, msg_type: u8, payload: Vec<u8>);
}

/// Song sampler callback for the host probe.
pub type SongSampler = Arc<dyn Fn(usize) -> Vec<SongInfo> + Send + Sync>;

/// Configuration for [`GroupSessionHost`].
pub struct GroupSessionHostConfig<C: Clock> {
    pub mode: GroupMode,
    pub host_name: String,
    pub clock: C,
    pub sample_songs: Option<SongSampler>,
    pub group_name: String,
}

/// Events emitted by [`GroupSessionHost`] after state transitions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostSessionEvent {
    CurrentItemChanged(u64),
    PlayingChanged(bool),
    SeekRequested(i64),
    QueueChanged,
    PlaybackChanged,
    ModeChanged(GroupMode),
    MembersChanged,
    SuggestionsChanged,
    Notice(Notice),
    MemberJoined(Text),
    MemberLeft(Text),
    SuggestionAdded(Suggestion),
}

#[derive(Clone, Debug)]
struct LastTransport {
    sender: u32,
    kind: CommandKind,
    name: Text,
    time_ns: i64,
    valid: bool,
}

impl Default for LastTransport {
    fn default() -> Self {
        Self {
            sender: 0,
            kind: CommandKind::Play,
            name: Text::null(),
            time_ns: 0,
            valid: false,
        }
    }
}

/// Authoritative host logic for the group queue, modes, suggestions, and notices.
pub struct GroupSessionHost<C: Clock> {
    sender: Arc<dyn HostSender>,
    state: GroupState,
    next_item_id: u64,
    next_suggestion_id: u64,
    shuffle_pick: u64,
    clock: C,
    last: LastTransport,
    sample_songs: Option<SongSampler>,
    events: Vec<HostSessionEvent>,
}

impl<C: Clock> GroupSessionHost<C> {
    pub fn new(sender: Arc<dyn HostSender>, config: GroupSessionHostConfig<C>) -> Self {
        let mut state = GroupState {
            mode: config.mode,
            group_name: sanitize_group_name(&Text::from(config.group_name.as_str())),
            ..GroupState::default()
        };
        state.members.push(MemberInfo {
            member_id: HOST_MEMBER_ID,
            name: sanitize_member_name(&Text::from(config.host_name.as_str()), "Host"),
        });
        Self {
            sender,
            state,
            next_item_id: 1,
            next_suggestion_id: 1,
            shuffle_pick: 0,
            clock: config.clock,
            last: LastTransport::default(),
            sample_songs: config.sample_songs,
            events: Vec::new(),
        }
    }

    pub fn state(&self) -> &GroupState {
        &self.state
    }

    /// Take all events emitted since the last call.
    pub fn take_events(&mut self) -> Vec<HostSessionEvent> {
        std::mem::take(&mut self.events)
    }

    /// Run one command from the host or a member. Return the result and optional winner name.
    pub fn apply_command(&mut self, sender: u32, command: &Command) -> (CommandResult, Text) {
        let Some(who) = self.state.find_member(sender).cloned() else {
            return (CommandResult::NotMember, Text::null());
        };
        let from_host = sender == HOST_MEMBER_ID;

        match command.kind {
            CommandKind::Resync => {
                if !from_host {
                    self.send_snapshot(sender);
                }
                return (CommandResult::Ok, Text::null());
            }
            CommandKind::Suggest => return (self.suggest(&who, &command.song), Text::null()),
            CommandKind::Withdraw => return (self.withdraw(&who, command.id), Text::null()),
            CommandKind::SetMode | CommandKind::Accept | CommandKind::Reject => {
                if !from_host {
                    return (CommandResult::NotAllowed, Text::null());
                }
                let result = if command.kind == CommandKind::SetMode {
                    self.run_mode(command)
                } else {
                    self.resolve(
                        command.id,
                        command.placement,
                        command.kind == CommandKind::Accept,
                    )
                };
                return (result, Text::null());
            }
            _ => {}
        }

        if !from_host && self.state.mode == GroupMode::HostControl {
            return (CommandResult::NotAllowed, Text::null());
        }
        match command.kind {
            CommandKind::Add | CommandKind::Remove | CommandKind::Move | CommandKind::Clear => {
                return (self.run_queue(&who, command), Text::null());
            }
            _ => {}
        }

        if !command.kind.is_transport_command() {
            return (self.run_transport(&who, command), Text::null());
        }
        let conflict = self.check_conflict(&who, command);
        if conflict != CommandResult::Ok {
            return (conflict, self.last.name.clone());
        }
        let version_before = self.state.version;
        let result = self.run_transport(&who, command);
        if result == CommandResult::Ok && self.state.version != version_before {
            self.last = LastTransport {
                sender: who.member_id,
                kind: command.kind,
                name: who.name,
                time_ns: self.clock.now_ns(),
                valid: true,
            };
        }
        (result, Text::null())
    }

    /// Handle one decoded control message from `member`.
    pub fn handle_message(&mut self, member: u32, msg_type: u8, payload: &[u8]) {
        if member == HOST_MEMBER_ID {
            return;
        }
        if msg_type == MessageType::Hello as u8 {
            let Some(hello) = decode_logged("Hello", payload, decode_hello) else {
                return;
            };
            if self.state.find_member(member).is_some()
                || self.state.members.len() >= limits::MAX_MEMBERS
            {
                return;
            }
            let name = self.unique_name(&sanitize_member_name(&hello.name, "Member"));
            self.state.members.push(MemberInfo {
                member_id: member,
                name: name.clone(),
            });
            self.state.version += 1;
            self.send_snapshot(member);
            self.send_probe(member);
            self.publish_members(member);
            self.events.push(HostSessionEvent::MembersChanged);
            self.events.push(HostSessionEvent::MemberJoined(name));
        } else if msg_type == MessageType::Command as u8
            && let Some(message) = decode_logged("Command", payload, decode_command)
        {
            let (result, winner_name) = self.apply_command(member, &message.command);
            self.sender.send(
                member,
                MessageType::CommandResult as u8,
                encode_result(&ResultMessage {
                    request_id: message.request_id,
                    result,
                    winner_name,
                }),
            );
        }
    }

    /// Remove a member that left or dropped.
    pub fn member_disconnected(&mut self, member: u32) {
        let Some(known) = (member != HOST_MEMBER_ID)
            .then(|| self.state.find_member(member))
            .flatten()
        else {
            return;
        };
        let name = known.name.clone();
        self.state.members.retain(|info| info.member_id != member);
        self.state.version += 1;
        self.publish_members(HOST_MEMBER_ID);
        self.events.push(HostSessionEvent::MembersChanged);
        self.events.push(HostSessionEvent::MemberLeft(name));
    }

    /// Record the current song position for late-joiner snapshots.
    pub fn report_position(&mut self, position_ns: i64) {
        self.state.position_ns = position_ns;
    }

    /// Advance playback when the host player finishes the current track.
    pub fn track_finished(&mut self) {
        if self.state.current_item_id == 0 {
            return;
        }
        self.refresh_upcoming();
        if self.state.upcoming_item_id != 0 {
            self.start(self.state.upcoming_item_id, true);
        } else {
            self.stop();
        }
        self.publish_playback();
    }

    fn check_conflict(&self, who: &MemberInfo, command: &Command) -> CommandResult {
        let in_window = self.last.valid
            && self.last.sender != who.member_id
            && self.clock.now_ns().wrapping_sub(self.last.time_ns) < TRANSPORT_DEBOUNCE_NS;
        if !in_window {
            return CommandResult::Ok;
        }
        match command.kind {
            CommandKind::Play => return CommandResult::Ok,
            CommandKind::Pause => {
                if !self.state.playing {
                    return CommandResult::Ok;
                }
                if self.last.kind == CommandKind::Play {
                    return CommandResult::PlayWins;
                }
            }
            CommandKind::Seek if self.last.kind == CommandKind::Seek => {
                return CommandResult::SeekTaken;
            }
            _ => {}
        }
        let stale = command.state_seen
            && (command.seen_item_id != self.state.current_item_id
                || command.seen_playing != self.state.playing);
        if stale {
            CommandResult::Stale
        } else {
            CommandResult::Ok
        }
    }

    fn run_transport(&mut self, who: &MemberInfo, command: &Command) -> CommandResult {
        match command.kind {
            CommandKind::Play => {
                if self.state.current_item_id == 0 {
                    let Some(first) = self.state.queue.first() else {
                        return CommandResult::NothingToPlay;
                    };
                    self.start(first.item_id, false);
                } else if self.state.playing {
                    return CommandResult::Ok;
                } else {
                    self.state.playing = true;
                    self.events.push(HostSessionEvent::PlayingChanged(true));
                }
                self.publish_playback();
                self.announce(who.member_id, NoticeAction::Resume);
                CommandResult::Ok
            }
            CommandKind::Pause => {
                if self.state.current_item_id == 0 {
                    return CommandResult::NothingToPlay;
                }
                if self.state.playing {
                    self.state.playing = false;
                    self.events.push(HostSessionEvent::PlayingChanged(false));
                    self.publish_playback();
                    self.announce(who.member_id, NoticeAction::Pause);
                }
                CommandResult::Ok
            }
            CommandKind::Seek => {
                if command.position_ns < 0 {
                    return CommandResult::Invalid;
                }
                if self.state.current_item_id == 0 {
                    return CommandResult::NothingToPlay;
                }
                self.state.position_ns = command.position_ns;
                self.events
                    .push(HostSessionEvent::SeekRequested(command.position_ns));
                self.publish_playback();
                self.announce(who.member_id, NoticeAction::Seek);
                CommandResult::Ok
            }
            CommandKind::Next | CommandKind::Previous => {
                let forward = command.kind == CommandKind::Next;
                let result = self.skip(forward);
                if result == CommandResult::Ok {
                    self.announce(
                        who.member_id,
                        if forward {
                            NoticeAction::Next
                        } else {
                            NoticeAction::Previous
                        },
                    );
                }
                result
            }
            CommandKind::SetShuffle => {
                self.state.shuffle = command.flag;
                self.publish_playback();
                CommandResult::Ok
            }
            CommandKind::SetRepeat => {
                self.state.repeat = command.repeat;
                self.publish_playback();
                CommandResult::Ok
            }
            CommandKind::PlayItem => {
                if self.state.find_item(command.id).is_none() {
                    return CommandResult::ItemGone;
                }
                self.start(command.id, false);
                self.publish_playback();
                CommandResult::Ok
            }
            _ => CommandResult::Invalid,
        }
    }

    fn run_queue(&mut self, who: &MemberInfo, command: &Command) -> CommandResult {
        match command.kind {
            CommandKind::Add => self.add(who, command),
            CommandKind::Remove => self.remove(command.id),
            CommandKind::Move => self.move_item(command),
            CommandKind::Clear => {
                let was_empty = self.state.queue.is_empty();
                let result = self.clear();
                if !was_empty {
                    self.announce(who.member_id, NoticeAction::Clear);
                }
                result
            }
            _ => CommandResult::Invalid,
        }
    }

    fn run_mode(&mut self, command: &Command) -> CommandResult {
        if self.state.mode == command.mode {
            return CommandResult::Ok;
        }
        self.state.mode = command.mode;
        self.state.version += 1;
        self.send_to_all(
            MessageType::ModeChanged as u8,
            &encode_mode_changed(&ModeChanged {
                version: self.state.version,
                mode: self.state.mode,
            }),
            HOST_MEMBER_ID,
        );
        self.events
            .push(HostSessionEvent::ModeChanged(self.state.mode));

        if self.state.mode == GroupMode::Equal {
            let open = std::mem::take(&mut self.state.suggestions);
            for suggestion in open {
                if self.state.queue.len() >= limits::MAX_QUEUE_ITEMS {
                    break;
                }
                let after = self.state.queue.last().map_or(0, |item| item.item_id);
                self.insert_item(after, suggestion.song, suggestion.member_name);
            }
            self.events.push(HostSessionEvent::SuggestionsChanged);
        }
        CommandResult::Ok
    }

    fn add(&mut self, who: &MemberInfo, command: &Command) -> CommandResult {
        if !command.song.is_valid() {
            return CommandResult::Invalid;
        }
        if self.state.queue.len() >= limits::MAX_QUEUE_ITEMS {
            return CommandResult::LimitReached;
        }
        let Some(after) = self.resolve_placement(command.placement, command.target_id) else {
            return CommandResult::ItemGone;
        };
        self.insert_item(after, command.song.clone(), who.name.clone());
        CommandResult::Ok
    }

    fn move_item(&mut self, command: &Command) -> CommandResult {
        if self.state.find_item(command.id).is_none() {
            return CommandResult::ItemGone;
        }
        let Some(after) = self.resolve_placement(command.placement, command.target_id) else {
            return CommandResult::ItemGone;
        };
        if after == command.id {
            return CommandResult::Ok;
        }
        self.state.move_after(command.id, after);
        self.state.version += 1;
        self.send_to_all(
            MessageType::QueueMove as u8,
            &encode_queue_move(&QueueMove {
                version: self.state.version,
                item_id: command.id,
                after_item_id: after,
            }),
            HOST_MEMBER_ID,
        );
        self.queue_edited();
        CommandResult::Ok
    }

    fn remove(&mut self, item_id: u64) -> CommandResult {
        let Some(index) = self.state.index_of(item_id) else {
            return CommandResult::ItemGone;
        };
        let was_current = item_id == self.state.current_item_id;
        let successor = if was_current && index + 1 < self.state.queue.len() {
            self.state.queue[index + 1].item_id
        } else {
            0
        };

        self.state.remove_item(item_id);
        self.state.version += 1;
        self.send_to_all(
            MessageType::QueueRemove as u8,
            &encode_queue_remove(&QueueRemove {
                version: self.state.version,
                item_id,
            }),
            HOST_MEMBER_ID,
        );
        self.events.push(HostSessionEvent::QueueChanged);

        if was_current {
            self.set_current(successor, self.state.playing && successor != 0, false);
            self.publish_playback();
        } else if self.refresh_upcoming() {
            self.publish_playback();
        }
        CommandResult::Ok
    }

    fn clear(&mut self) -> CommandResult {
        if self.state.queue.is_empty() {
            return CommandResult::Ok;
        }
        self.state.queue.clear();
        self.state.version += 1;
        self.send_to_all(
            MessageType::QueueClear as u8,
            &encode_queue_clear(&QueueClear {
                version: self.state.version,
            }),
            HOST_MEMBER_ID,
        );
        self.set_current(0, false, false);
        self.state.upcoming_item_id = 0;
        self.events.push(HostSessionEvent::QueueChanged);
        self.events.push(HostSessionEvent::PlaybackChanged);
        CommandResult::Ok
    }

    fn suggest(&mut self, who: &MemberInfo, song: &SongInfo) -> CommandResult {
        if who.member_id == HOST_MEMBER_ID {
            return CommandResult::NotAllowed;
        }
        if self.state.mode != GroupMode::HostControl {
            return CommandResult::WrongMode;
        }
        if !song.is_valid() {
            return CommandResult::Invalid;
        }
        let own = self
            .state
            .suggestions
            .iter()
            .filter(|s| s.member_id == who.member_id)
            .count();
        if own >= limits::MAX_SUGGESTIONS_PER_MEMBER
            || self.state.suggestions.len() >= limits::MAX_SUGGESTIONS
        {
            return CommandResult::LimitReached;
        }
        let suggestion = Suggestion {
            suggestion_id: self.next_suggestion_id,
            member_id: who.member_id,
            member_name: who.name.clone(),
            song: song.clone(),
        };
        self.next_suggestion_id += 1;
        self.state.suggestions.push(suggestion.clone());
        self.state.version += 1;
        self.send_to_all(
            MessageType::SuggestionAdded as u8,
            &encode_suggestion_added(&SuggestionAdded {
                version: self.state.version,
                suggestion: suggestion.clone(),
            }),
            HOST_MEMBER_ID,
        );
        self.events.push(HostSessionEvent::SuggestionsChanged);
        self.events
            .push(HostSessionEvent::SuggestionAdded(suggestion));
        CommandResult::Ok
    }

    fn withdraw(&mut self, who: &MemberInfo, suggestion_id: u64) -> CommandResult {
        let Some(found) = self
            .state
            .suggestions
            .iter()
            .find(|s| s.suggestion_id == suggestion_id)
        else {
            return CommandResult::SuggestionGone;
        };
        if found.member_id != who.member_id {
            return CommandResult::NotOwner;
        }
        self.remove_suggestion(suggestion_id, SuggestionEnd::Withdrawn);
        CommandResult::Ok
    }

    fn resolve(&mut self, suggestion_id: u64, placement: Placement, accept: bool) -> CommandResult {
        let Some(suggestion) = self
            .state
            .suggestions
            .iter()
            .find(|s| s.suggestion_id == suggestion_id)
            .cloned()
        else {
            return CommandResult::SuggestionGone;
        };
        let mut after = 0;
        if accept {
            if placement != Placement::AfterCurrent && placement != Placement::End {
                return CommandResult::Invalid;
            }
            if self.state.queue.len() >= limits::MAX_QUEUE_ITEMS {
                return CommandResult::LimitReached;
            }
            after = self.resolve_placement(placement, 0).unwrap_or(0);
        }
        self.remove_suggestion(
            suggestion_id,
            if accept {
                SuggestionEnd::Accepted
            } else {
                SuggestionEnd::Rejected
            },
        );
        if accept {
            self.insert_item(after, suggestion.song, suggestion.member_name);
        }
        CommandResult::Ok
    }

    fn skip(&mut self, forward: bool) -> CommandResult {
        if self.state.queue.is_empty() {
            return CommandResult::NothingToPlay;
        }
        if forward {
            let target = self.next_item_id(self.state.repeat != RepeatMode::Off);
            if target == 0 {
                self.stop();
            } else {
                self.start(target, false);
            }
        } else {
            let Some(index) = self.state.index_of(self.state.current_item_id) else {
                return CommandResult::NothingToPlay;
            };
            if index > 0 {
                let id = self.state.queue[index - 1].item_id;
                self.start(id, false);
            } else if self.state.repeat == RepeatMode::All && self.state.queue.len() > 1 {
                let id = self.state.queue.last().expect("non-empty").item_id;
                self.start(id, false);
            } else {
                let id = self.state.current_item_id;
                self.start(id, false);
            }
        }
        self.publish_playback();
        CommandResult::Ok
    }

    fn resolve_placement(&self, placement: Placement, target_id: u64) -> Option<u64> {
        match placement {
            Placement::Front => Some(0),
            Placement::End => Some(self.state.queue.last().map_or(0, |item| item.item_id)),
            Placement::AfterCurrent => Some(self.state.current_item_id),
            Placement::AfterItem => self.state.find_item(target_id).map(|_| target_id),
        }
    }

    fn next_item_id(&mut self, wrap: bool) -> u64 {
        let size = self.state.queue.len();
        if size == 0 {
            return 0;
        }
        let current = self.state.index_of(self.state.current_item_id);
        if self.state.shuffle {
            if size == 1 {
                return if wrap || current.is_none() {
                    self.state.queue[0].item_id
                } else {
                    0
                };
            }
            if self.state.index_of(self.shuffle_pick).is_none()
                || self.shuffle_pick == self.state.current_item_id
            {
                let bound = if current.is_none() { size } else { size - 1 };
                let mut pick = random_bounded(bound);
                if let Some(cur) = current
                    && pick >= cur
                {
                    pick += 1;
                }
                self.shuffle_pick = self.state.queue[pick].item_id;
            }
            return self.shuffle_pick;
        }
        if let Some(cur) = current {
            if cur + 1 < size {
                return self.state.queue[cur + 1].item_id;
            }
            if wrap {
                return self.state.queue[0].item_id;
            }
            return 0;
        }
        if size > 0 {
            self.state.queue[0].item_id
        } else {
            0
        }
    }

    fn refresh_upcoming(&mut self) -> bool {
        let upcoming = if self.state.index_of(self.state.current_item_id).is_some() {
            if self.state.repeat == RepeatMode::One {
                self.state.current_item_id
            } else {
                self.next_item_id(self.state.repeat == RepeatMode::All)
            }
        } else {
            0
        };
        if upcoming == self.state.upcoming_item_id {
            return false;
        }
        self.state.upcoming_item_id = upcoming;
        true
    }

    fn queue_edited(&mut self) {
        self.events.push(HostSessionEvent::QueueChanged);
        if self.refresh_upcoming() {
            self.publish_playback();
        }
    }

    fn set_current(&mut self, item_id: u64, playing: bool, advanced: bool) {
        let was_playing = self.state.playing;
        self.state.current_item_id = item_id;
        self.state.advanced = advanced;
        self.state.position_ns = 0;
        self.state.playing = playing;
        self.events
            .push(HostSessionEvent::CurrentItemChanged(item_id));
        if playing != was_playing {
            self.events.push(HostSessionEvent::PlayingChanged(playing));
        }
    }

    fn start(&mut self, item_id: u64, advanced: bool) {
        self.set_current(item_id, true, advanced);
    }

    fn stop(&mut self) {
        let was_playing = self.state.playing;
        self.state.playing = false;
        self.state.position_ns = 0;
        if was_playing {
            self.events.push(HostSessionEvent::PlayingChanged(false));
        }
        self.events.push(HostSessionEvent::SeekRequested(0));
    }

    fn insert_item(&mut self, after_item_id: u64, song: SongInfo, added_by: Text) {
        let item = QueueItem {
            item_id: self.next_item_id,
            song,
            added_by,
        };
        self.next_item_id += 1;
        self.state.insert_after(after_item_id, item.clone());
        self.state.version += 1;
        self.send_to_all(
            MessageType::QueueInsert as u8,
            &encode_queue_insert(&QueueInsert {
                version: self.state.version,
                after_item_id,
                item,
            }),
            HOST_MEMBER_ID,
        );
        self.queue_edited();
    }

    fn remove_suggestion(&mut self, suggestion_id: u64, end: SuggestionEnd) {
        self.state
            .suggestions
            .retain(|s| s.suggestion_id != suggestion_id);
        self.state.version += 1;
        self.send_to_all(
            MessageType::SuggestionRemoved as u8,
            &encode_suggestion_removed(&SuggestionRemoved {
                version: self.state.version,
                suggestion_id,
                end,
            }),
            HOST_MEMBER_ID,
        );
        self.events.push(HostSessionEvent::SuggestionsChanged);
    }

    fn announce(&mut self, sender: u32, action: NoticeAction) {
        if sender == HOST_MEMBER_ID || self.state.mode != GroupMode::Equal {
            return;
        }
        let Some(member) = self.state.find_member(sender) else {
            return;
        };
        let message = Notice {
            member_name: member.name.clone(),
            action,
        };
        self.send_to_all(MessageType::Notice as u8, &encode_notice(&message), sender);
        self.events.push(HostSessionEvent::Notice(message));
    }

    fn publish_playback(&mut self) {
        self.refresh_upcoming();
        self.state.version += 1;
        let message = Playback {
            version: self.state.version,
            current_item_id: self.state.current_item_id,
            playing: self.state.playing,
            position_ns: self.state.position_ns,
            shuffle: self.state.shuffle,
            repeat: self.state.repeat,
            upcoming_item_id: self.state.upcoming_item_id,
            advanced: self.state.advanced,
        };
        self.send_to_all(
            MessageType::Playback as u8,
            &encode_playback(&message),
            HOST_MEMBER_ID,
        );
        self.events.push(HostSessionEvent::PlaybackChanged);
    }

    fn publish_members(&self, except: u32) {
        self.send_to_all(
            MessageType::Members as u8,
            &encode_members(&Members {
                version: self.state.version,
                members: self.state.members.clone(),
            }),
            except,
        );
    }

    fn send_snapshot(&self, member: u32) {
        let Some(info) = self.state.find_member(member) else {
            return;
        };
        self.sender.send(
            member,
            MessageType::Snapshot as u8,
            encode_snapshot(&Snapshot {
                state: self.state.clone(),
                self_id: member,
                self_name: info.name.clone(),
            }),
        );
    }

    fn send_probe(&self, member: u32) {
        let mut probe = Probe::default();
        let add = |samples: &mut Vec<ProbeSample>, song: &SongInfo| {
            let known = samples.iter().any(|s| s.song_id == song.song_id);
            if !known && song.is_valid() && samples.len() < limits::MAX_PROBE_SAMPLES {
                samples.push(ProbeSample {
                    song_id: song.song_id.clone(),
                    title: song.title.clone(),
                    artist: song.artist.clone(),
                });
            }
        };
        for item in &self.state.queue {
            add(&mut probe.samples, &item.song);
        }
        if let Some(sampler) = &self.sample_songs
            && probe.samples.len() < limits::MAX_PROBE_SAMPLES
        {
            for song in sampler(limits::MAX_PROBE_SAMPLES - probe.samples.len()) {
                add(&mut probe.samples, &song);
            }
        }
        if !probe.samples.is_empty() {
            self.sender
                .send(member, MessageType::Probe as u8, encode_probe(&probe));
        }
    }

    fn send_to_all(&self, msg_type: u8, payload: &[u8], except: u32) {
        for member in &self.state.members {
            if member.member_id != HOST_MEMBER_ID && member.member_id != except {
                self.sender
                    .send(member.member_id, msg_type, payload.to_vec());
            }
        }
    }

    fn unique_name(&self, wanted: &Text) -> Text {
        let wanted_str = wanted.to_string_lossy();
        let taken = |candidate: &str| {
            let lower = candidate.to_lowercase();
            self.state
                .members
                .iter()
                .any(|m| m.name.to_string_lossy().to_lowercase() == lower)
        };
        let mut name = wanted_str.clone();
        let mut number = 2u32;
        while taken(&name) {
            name = format!("{wanted_str} {number}");
            number += 1;
        }
        Text::from(name.as_str())
    }
}

fn random_bounded(bound: usize) -> usize {
    if bound <= 1 {
        return 0;
    }
    let bound_u64 = bound as u64;
    let limit = (u64::MAX / bound_u64) * bound_u64;
    loop {
        let mut bytes = [0u8; 8];
        if getrandom::fill(&mut bytes).is_err() {
            return 0;
        }
        let value = u64::from_le_bytes(bytes);
        if value < limit {
            return (value % bound_u64) as usize;
        }
    }
}
