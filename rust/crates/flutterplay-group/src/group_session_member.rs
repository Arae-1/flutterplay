// SPDX-License-Identifier: GPL-3.0-or-later
//! Member session state machine (`groupsessionmember.*` of the C++ code).

use std::sync::Arc;

use flutterplay_group_wire::Text;
use flutterplay_group_wire::frames::MessageType;

use crate::session_messages::{
    Command, CommandKind, CommandMessage, CommandResult, Hello, Members, Notice, Snapshot,
    SuggestionEnd, SuggestionRemoved, decode_logged, decode_members, decode_mode_changed,
    decode_notice, decode_playback, decode_probe, decode_queue_clear, decode_queue_insert,
    decode_queue_move, decode_queue_remove, decode_result, decode_snapshot,
    decode_suggestion_added, decode_suggestion_removed, encode_command, encode_hello,
};
use crate::session_state::{
    GroupMode, GroupState, GroupStateExt, ProbeSample, Suggestion, sanitize_member_name,
};

/// Transport sink used by [`GroupSessionMember`] to send control messages to the host.
pub trait MemberSender: Send + Sync {
    fn send(&self, msg_type: u8, payload: Vec<u8>) -> bool;
}

/// Events emitted by [`GroupSessionMember`] after handling host messages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MemberSessionEvent {
    Joined,
    CommandFinished {
        request_id: u32,
        result: CommandResult,
        winner_name: Text,
    },
    QueueChanged,
    PlaybackChanged,
    CurrentItemChanged(u64),
    ModeChanged(GroupMode),
    MembersChanged,
    SuggestionsChanged,
    Notice(Notice),
    MemberJoined(Text),
    MemberLeft(Text),
    SuggestionAdded(Suggestion),
    SuggestionResolved {
        suggestion: Suggestion,
        end: SuggestionEnd,
    },
    Desynced,
    ProbeReceived(Vec<ProbeSample>),
}

/// Member session mirror for the queue, modes, suggestions, and notices.
pub struct GroupSessionMember {
    sender: Arc<dyn MemberSender>,
    wanted_name: Text,
    state: GroupState,
    joined: bool,
    waiting_for_snapshot: bool,
    self_id: u32,
    self_name: Text,
    next_request_id: u32,
    events: Vec<MemberSessionEvent>,
}

impl GroupSessionMember {
    pub fn new(sender: Arc<dyn MemberSender>, wanted_name: &str) -> Self {
        Self {
            sender,
            wanted_name: sanitize_member_name(&Text::from(wanted_name), "Member"),
            state: GroupState::default(),
            joined: false,
            waiting_for_snapshot: false,
            self_id: 0,
            self_name: Text::null(),
            next_request_id: 1,
            events: Vec::new(),
        }
    }

    pub fn state(&self) -> &GroupState {
        &self.state
    }

    pub fn is_joined(&self) -> bool {
        self.joined
    }

    pub fn self_id(&self) -> u32 {
        self.self_id
    }

    pub fn self_name(&self) -> &Text {
        &self.self_name
    }

    /// Take all events emitted since the last call.
    pub fn take_events(&mut self) -> Vec<MemberSessionEvent> {
        std::mem::take(&mut self.events)
    }

    /// Send the initial `Hello` message with the wanted name.
    pub fn start(&self) {
        self.sender.send(
            MessageType::Hello as u8,
            encode_hello(&Hello {
                name: self.wanted_name.clone(),
            }),
        );
    }

    /// Send one command to the host. Return the assigned request id, or `0` on failure.
    pub fn send_command(&mut self, command: &Command) -> u32 {
        let mut sent = command.clone();
        if self.joined && !sent.state_seen && sent.kind.is_transport_command() {
            sent.state_seen = true;
            sent.seen_item_id = self.state.current_item_id;
            sent.seen_playing = self.state.playing;
        }
        let request_id = self.next_request_id;
        self.next_request_id += 1;
        if self.sender.send(
            MessageType::Command as u8,
            encode_command(&CommandMessage {
                request_id,
                command: sent,
            }),
        ) {
            request_id
        } else {
            0
        }
    }

    /// Handle one decoded control message from the host.
    pub fn handle_message(&mut self, msg_type: u8, payload: &[u8]) {
        let Some(kind) = MessageType::from_u8(msg_type) else {
            return;
        };
        match kind {
            MessageType::Snapshot => {
                if let Some(message) = decode_logged("Snapshot", payload, decode_snapshot) {
                    self.apply_snapshot(message);
                }
                return;
            }
            MessageType::CommandResult => {
                if let Some(message) = decode_logged("Result", payload, decode_result) {
                    self.events.push(MemberSessionEvent::CommandFinished {
                        request_id: message.request_id,
                        result: message.result,
                        winner_name: message.winner_name,
                    });
                }
                return;
            }
            MessageType::Probe => {
                if let Some(message) = decode_logged("Probe", payload, decode_probe)
                    && self.joined
                    && !message.samples.is_empty()
                {
                    self.events
                        .push(MemberSessionEvent::ProbeReceived(message.samples));
                }
                return;
            }
            MessageType::Notice => {
                if let Some(message) = decode_logged("Notice", payload, decode_notice)
                    && self.joined
                {
                    self.events.push(MemberSessionEvent::Notice(message));
                }
                return;
            }
            _ => {}
        }

        if !self.joined {
            return;
        }

        match kind {
            MessageType::QueueInsert => {
                if let Some(message) = decode_logged("QueueInsert", payload, decode_queue_insert)
                    && self.accept_version(message.version)
                {
                    if !self.state.insert_after(message.after_item_id, message.item) {
                        self.request_snapshot();
                        return;
                    }
                    self.events.push(MemberSessionEvent::QueueChanged);
                }
            }
            MessageType::QueueRemove => {
                if let Some(message) = decode_logged("QueueRemove", payload, decode_queue_remove)
                    && self.accept_version(message.version)
                {
                    if !self.state.remove_item(message.item_id) {
                        self.request_snapshot();
                        return;
                    }
                    self.events.push(MemberSessionEvent::QueueChanged);
                }
            }
            MessageType::QueueMove => {
                if let Some(message) = decode_logged("QueueMove", payload, decode_queue_move)
                    && self.accept_version(message.version)
                {
                    if !self
                        .state
                        .move_after(message.item_id, message.after_item_id)
                    {
                        self.request_snapshot();
                        return;
                    }
                    self.events.push(MemberSessionEvent::QueueChanged);
                }
            }
            MessageType::QueueClear => {
                if let Some(message) = decode_logged("QueueClear", payload, decode_queue_clear)
                    && self.accept_version(message.version)
                {
                    self.state.queue.clear();
                    self.state.current_item_id = 0;
                    self.state.upcoming_item_id = 0;
                    self.state.advanced = false;
                    self.state.playing = false;
                    self.state.position_ns = 0;
                    self.events.push(MemberSessionEvent::QueueChanged);
                    self.events.push(MemberSessionEvent::CurrentItemChanged(0));
                    self.events.push(MemberSessionEvent::PlaybackChanged);
                }
            }
            MessageType::Playback => {
                if let Some(message) = decode_logged("Playback", payload, decode_playback)
                    && self.accept_version(message.version)
                {
                    let item_changed = self.state.current_item_id != message.current_item_id;
                    self.state.current_item_id = message.current_item_id;
                    self.state.playing = message.playing;
                    self.state.position_ns = message.position_ns;
                    self.state.shuffle = message.shuffle;
                    self.state.repeat = message.repeat;
                    self.state.upcoming_item_id = message.upcoming_item_id;
                    self.state.advanced = message.advanced;
                    if item_changed {
                        self.events.push(MemberSessionEvent::CurrentItemChanged(
                            self.state.current_item_id,
                        ));
                    }
                    self.events.push(MemberSessionEvent::PlaybackChanged);
                }
            }
            MessageType::ModeChanged => {
                if let Some(message) = decode_logged("ModeChanged", payload, decode_mode_changed)
                    && self.accept_version(message.version)
                {
                    self.state.mode = message.mode;
                    self.events
                        .push(MemberSessionEvent::ModeChanged(self.state.mode));
                    if self.state.mode == GroupMode::Equal && !self.state.suggestions.is_empty() {
                        self.state.suggestions.clear();
                        self.events.push(MemberSessionEvent::SuggestionsChanged);
                    }
                }
            }
            MessageType::Members => {
                if let Some(message) = decode_logged("Members", payload, decode_members)
                    && self.accept_version(message.version)
                {
                    self.apply_members(message);
                }
            }
            MessageType::SuggestionAdded => {
                if let Some(message) =
                    decode_logged("SuggestionAdded", payload, decode_suggestion_added)
                    && self.accept_version(message.version)
                {
                    self.state.suggestions.push(message.suggestion.clone());
                    self.events.push(MemberSessionEvent::SuggestionsChanged);
                    self.events
                        .push(MemberSessionEvent::SuggestionAdded(message.suggestion));
                }
            }
            MessageType::SuggestionRemoved => {
                if let Some(message) =
                    decode_logged("SuggestionRemoved", payload, decode_suggestion_removed)
                    && self.accept_version(message.version)
                {
                    self.apply_suggestion_removed(message);
                }
            }
            _ => {}
        }
    }

    fn apply_snapshot(&mut self, snapshot: Snapshot) {
        let first = !self.joined;
        self.state = snapshot.state;
        self.self_id = snapshot.self_id;
        self.self_name = snapshot.self_name;
        self.joined = true;
        self.waiting_for_snapshot = false;
        if first {
            self.events.push(MemberSessionEvent::Joined);
            return;
        }
        self.events
            .push(MemberSessionEvent::ModeChanged(self.state.mode));
        self.events.push(MemberSessionEvent::QueueChanged);
        self.events.push(MemberSessionEvent::CurrentItemChanged(
            self.state.current_item_id,
        ));
        self.events.push(MemberSessionEvent::PlaybackChanged);
        self.events.push(MemberSessionEvent::MembersChanged);
        self.events.push(MemberSessionEvent::SuggestionsChanged);
    }

    fn apply_members(&mut self, message: Members) {
        let before = std::mem::replace(&mut self.state.members, message.members);
        self.events.push(MemberSessionEvent::MembersChanged);
        for member in &self.state.members {
            if member.member_id != self.self_id
                && !before.iter().any(|old| old.member_id == member.member_id)
            {
                self.events
                    .push(MemberSessionEvent::MemberJoined(member.name.clone()));
            }
        }
        for old in before {
            if self.state.find_member(old.member_id).is_none() {
                self.events.push(MemberSessionEvent::MemberLeft(old.name));
            }
        }
    }

    fn apply_suggestion_removed(&mut self, message: SuggestionRemoved) {
        let Some(index) = self
            .state
            .suggestions
            .iter()
            .position(|s| s.suggestion_id == message.suggestion_id)
        else {
            self.request_snapshot();
            return;
        };
        let suggestion = self.state.suggestions.remove(index);
        self.events.push(MemberSessionEvent::SuggestionsChanged);
        if suggestion.member_id == self.self_id && message.end != SuggestionEnd::Withdrawn {
            self.events.push(MemberSessionEvent::SuggestionResolved {
                suggestion,
                end: message.end,
            });
        }
    }

    fn accept_version(&mut self, version: u64) -> bool {
        if self.waiting_for_snapshot {
            return false;
        }
        if version != self.state.version + 1 {
            self.request_snapshot();
            return false;
        }
        self.state.version = version;
        true
    }

    fn request_snapshot(&mut self) {
        if self.waiting_for_snapshot {
            return;
        }
        self.waiting_for_snapshot = true;
        let command = Command {
            kind: CommandKind::Resync,
            ..Command::default()
        };
        self.send_command(&command);
        self.events.push(MemberSessionEvent::Desynced);
    }
}
