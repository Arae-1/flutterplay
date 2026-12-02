// SPDX-License-Identifier: GPL-3.0-or-later
//! High-level group playback coordinator (`groupplayback.*` of the C++ code).

use std::collections::HashSet;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use flutterplay_group_crypto::cpace::ID_SIZE;
use flutterplay_group_crypto::join_key;
use flutterplay_group_discovery::{AdvertiserConfig, GroupAdvertiser, GroupBrowser};
use flutterplay_group_sync::peerwatchdog::PeerWatchdogConfig;
use flutterplay_group_sync::syncguest::{SyncGuest, SyncGuestConfig};
use flutterplay_group_sync::synchost::{SyncHost, SyncHostConfig};
use flutterplay_group_sync::{Clock, Text};
use flutterplay_platform::{DiscoveryBrowser, DiscoveryPublisher};
use flutterplay_queue::RepeatMode as QueueRepeatMode;
use flutterplay_types::Song;
use tokio::runtime::Handle;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::controller_sync_player::{
    ControllerEvent, ControllerSyncPlayer, PlaybackControl, TransportDelegate,
};
use crate::group_session_host::{GroupSessionHostConfig, HostSessionEvent, SongSampler};
use crate::group_session_member::MemberSessionEvent;
use crate::guest_transport::{
    GroupGuestTransport, GuestTransportConfig, GuestTransportError, GuestTransportEvent,
};
use crate::host_transport::{
    GroupHostTransport, HostTransportConfig, HostTransportEvent, random_bytes,
};
use crate::log::sync_debug;
use crate::session_messages::{
    Command, CommandKind, CommandResult, Notice, Placement, SuggestionEnd,
};
use crate::session_state::{
    GroupMode, GroupState, GroupStateExt, HOST_MEMBER_ID, ProbeSample, RepeatMode, SongInfo,
    Suggestion, limits,
};
use crate::session_transport_link::{SessionHostLink, SessionMemberLink};
use crate::sync_transport_link::sync_wire::StateMessage;
use crate::sync_transport_link::{SyncGuestLink, SyncHostLink};

/// Role of the local device in a group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupPlaybackRole {
    None,
    Host,
    Member,
}

/// Result of checking one probe song against the local server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SongCheck {
    Match,
    NoMatch,
    Unknown,
}

pub type SongResolver = Arc<dyn Fn(&SongInfo) -> Song + Send + Sync>;
pub type SongChecker =
    Arc<dyn Fn(&str, &str, &str, Box<dyn FnOnce(SongCheck) + Send>) + Send + Sync>;

/// Configuration for [`GroupPlayback`].
pub struct GroupPlaybackConfig<C: Clock + Clone + Send + Sync + 'static> {
    pub song_resolver: Option<SongResolver>,
    pub sample_songs: Option<SongSampler>,
    pub check_song: Option<SongChecker>,
    pub probe_timeout_ms: u64,
    pub clock: C,
    pub publisher: Option<Arc<dyn DiscoveryPublisher>>,
    pub browser_backend: Option<Arc<dyn DiscoveryBrowser>>,
    pub start_lead_ns: i64,
    pub advance_timeout_ms: u64,
    pub liveness: PeerWatchdogConfig,
    pub reconnect_first_delay_ms: u64,
    pub reconnect_max_delay_ms: u64,
    pub reconnect_budget_ms: u64,
}

impl<C: Clock + Clone + Send + Sync + 'static> GroupPlaybackConfig<C> {
    pub fn with_clock(clock: C) -> Self {
        Self {
            song_resolver: None,
            sample_songs: None,
            check_song: None,
            probe_timeout_ms: 10_000,
            clock,
            publisher: None,
            browser_backend: None,
            start_lead_ns: 500_000_000,
            advance_timeout_ms: 3_000,
            liveness: PeerWatchdogConfig::default(),
            reconnect_first_delay_ms: 500,
            reconnect_max_delay_ms: 8_000,
            reconnect_budget_ms: 60_000,
        }
    }
}

/// Events emitted by [`GroupPlayback`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GroupPlaybackEvent {
    AvailableChanged(bool),
    Unavailable,
    InGroupChanged(bool),
    JoiningChanged(bool),
    ReconnectingChanged(bool),
    Reconnected,
    RoleChanged(GroupPlaybackRole),
    ModeChanged(GroupMode),
    CanControlChanged(bool),
    GroupNameChanged(Text),
    JoinKeyChanged(String),
    PlaybackStateChanged,
    MuteChanged(bool),
    MembersChanged,
    SuggestionsChanged,
    LatencyOffsetMsChanged(i32),
    OtherServerSuspectedChanged(bool),
    Notice(Notice),
    MemberJoined(Text),
    MemberLeft(Text),
    SuggestionAdded(Suggestion),
    Suggested(usize),
    SuggestionResolved {
        suggestion: Suggestion,
        end: SuggestionEnd,
    },
    CommandRefused {
        reason: CommandResult,
        winner_name: Text,
    },
    SongSkippedLocally {
        song_id: String,
        title: String,
        reason: String,
    },
    SessionEnded(GuestTransportError),
    JoinFailed(GuestTransportError),
    JoinKeyRotated(String),
    ServerProbeFinished {
        matched: usize,
        checked: usize,
    },
}

#[derive(Default)]
struct OwnQueue {
    songs: Vec<Song>,
    row: Option<usize>,
    position_ms: i64,
}

#[derive(Clone, Default)]
struct Rejoin {
    address: String,
    port: u16,
    key: String,
    name: String,
    guest_id: Vec<u8>,
}

#[derive(Default)]
struct Shown {
    mode: GroupMode,
    shuffle: bool,
    repeat: RepeatMode,
    group_name: Text,
    can_control: bool,
    member_count: usize,
    suggestion_count: usize,
}

#[derive(Default)]
struct ProbeState {
    serial: u64,
    pending: usize,
    matched: usize,
    checked: usize,
    running: bool,
    timer: Option<JoinHandle<()>>,
}

struct HostRig<C: Clock + Send + Sync + 'static> {
    rig_id: u64,
    transport: GroupHostTransport,
    session_link: SessionHostLink<C>,
    sync_link: SyncHostLink<C, ControllerSyncPlayer>,
    advertiser: Option<GroupAdvertiser>,
    tasks: Vec<JoinHandle<()>>,
}

impl<C: Clock + Send + Sync + 'static> HostRig<C> {
    fn shutdown(&mut self) {
        for task in self.tasks.drain(..) {
            task.abort();
        }
        self.advertiser = None;
        self.session_link.close();
        self.sync_link.close();
        self.transport.close();
    }
}

impl<C: Clock + Send + Sync + 'static> Drop for HostRig<C> {
    fn drop(&mut self) {
        self.shutdown();
    }
}

struct MemberRig<C: Clock + Send + Sync + 'static> {
    rig_id: u64,
    transport: GroupGuestTransport,
    session_link: SessionMemberLink,
    sync_link: SyncGuestLink<C, ControllerSyncPlayer>,
    tasks: Vec<JoinHandle<()>>,
}

impl<C: Clock + Send + Sync + 'static> MemberRig<C> {
    fn shutdown(&mut self) {
        for task in self.tasks.drain(..) {
            task.abort();
        }
        self.session_link.close();
        self.sync_link.close();
        self.transport.disconnect_from_host();
    }
}

impl<C: Clock + Send + Sync + 'static> Drop for MemberRig<C> {
    fn drop(&mut self) {
        self.shutdown();
    }
}

struct PlaybackInner<C: Clock + Clone + Send + Sync + 'static> {
    runtime: Handle,
    controller: Arc<dyn PlaybackControl>,
    config: GroupPlaybackConfig<C>,
    song_resolver: SongResolver,
    browser: Option<Arc<GroupBrowser>>,
    delegate: Option<Arc<dyn TransportDelegate>>,
    available: bool,
    shown: Shown,
    role: GroupPlaybackRole,
    in_group: bool,
    joining: bool,
    reconnecting: bool,
    muted: bool,
    latency_offset_ms: i32,
    other_server_suspected: bool,
    next_rig_id: u64,
    host_rig: Option<HostRig<C>>,
    member_rig: Option<MemberRig<C>>,
    empty_state: GroupState,
    own: OwnQueue,
    group_id: Vec<u8>,
    row_items: Vec<u64>,
    upcoming_given: u64,
    track_serial: u64,
    follow_item: u64,
    reconcile_pending: bool,
    reconciling: bool,
    host_restart: bool,
    host_seek: Option<i64>,
    host_has_track: bool,
    host_playing: bool,
    host_failures: usize,
    rejoin: Rejoin,
    frozen_state: GroupState,
    reconnect_timer: Option<JoinHandle<()>>,
    reconnect_budget_timer: Option<JoinHandle<()>>,
    reconnect_tries: u32,
    pending_sync: Option<StateMessage>,
    advance_timer: Option<JoinHandle<()>>,
    advance_generation: u64,
    probe: ProbeState,
    advance_expired: bool,
    ahead_item: u64,
    play_request: u32,
    play_row: usize,
    subscribers: Vec<mpsc::UnboundedSender<GroupPlaybackEvent>>,
    reconcile_tx: mpsc::UnboundedSender<()>,
}

impl<C: Clock + Clone + Send + Sync + 'static> PlaybackInner<C> {
    fn emit(&mut self, event: GroupPlaybackEvent) {
        self.subscribers.retain(|tx| tx.send(event.clone()).is_ok());
    }

    fn current_state(&self) -> GroupState {
        if self.reconnecting {
            return self.frozen_state.clone();
        }
        if let Some(rig) = &self.host_rig {
            return rig.session_link.with_session(|s| s.state().clone());
        }
        if let Some(rig) = &self.member_rig
            && self.in_group
        {
            return rig.session_link.with_session(|s| s.state().clone());
        }
        self.empty_state.clone()
    }

    fn self_id(&self) -> u32 {
        self.member_rig.as_ref().map_or(HOST_MEMBER_ID, |rig| {
            rig.session_link.with_session(|s| s.self_id())
        })
    }

    fn can_control_state(&self, state: &GroupState) -> bool {
        self.role != GroupPlaybackRole::Member || state.mode == GroupMode::Equal
    }

    fn allowed(&self, command: &Command, state: &GroupState) -> bool {
        if self.role != GroupPlaybackRole::Member || state.mode == GroupMode::Equal {
            return true;
        }
        command.kind == CommandKind::Suggest || command.kind == CommandKind::Withdraw
    }

    fn enter_group(&mut self, role: GroupPlaybackRole) {
        self.own.songs = self.controller.queue_songs();
        self.own.row = self.controller.queue_current_index();
        self.own.position_ms = self.controller.position_ms();
        self.controller.local_pause();
        self.controller
            .set_transport_delegate(self.delegate.clone());
        self.controller.set_external_sequencing(true);
        self.controller.local_stop();
        self.controller.queue_clear();
        self.row_items.clear();
        self.upcoming_given = 0;
        self.follow_item = 0;
        self.pending_sync = None;
        self.host_restart = false;
        self.host_seek = None;
        self.host_has_track = false;
        self.host_playing = false;
        self.host_failures = 0;
        self.in_group = true;
        self.role = role;
        self.emit(GroupPlaybackEvent::RoleChanged(role));
        self.emit(GroupPlaybackEvent::InGroupChanged(true));
        let key = self
            .host_rig
            .as_ref()
            .map_or_else(String::new, |rig| rig.transport.join_key());
        self.emit(GroupPlaybackEvent::JoinKeyChanged(key));
    }

    fn leave_group(&mut self) {
        self.drop_rigs();
        self.rejoin = Rejoin::default();
        if let Some(handle) = self.reconnect_timer.take() {
            handle.abort();
        }
        if let Some(handle) = self.reconnect_budget_timer.take() {
            handle.abort();
        }
        self.frozen_state = GroupState::default();
        let was_reconnecting = std::mem::replace(&mut self.reconnecting, false);
        self.stop_advance_timer();
        self.advance_expired = false;
        self.ahead_item = 0;
        self.controller.local_stop();
        self.controller.set_transport_delegate(None);
        self.controller.set_external_sequencing(false);
        if self.muted {
            self.muted = false;
            self.controller.set_muted(false);
            self.emit(GroupPlaybackEvent::MuteChanged(false));
        }
        let own = std::mem::take(&mut self.own);
        self.controller.restore(own.songs, own.row, own.position_ms);
        self.row_items.clear();
        self.pending_sync = None;
        self.play_request = 0;
        self.in_group = false;
        self.role = GroupPlaybackRole::None;
        self.refresh_shown();
        self.emit(GroupPlaybackEvent::RoleChanged(GroupPlaybackRole::None));
        self.emit(GroupPlaybackEvent::InGroupChanged(false));
        self.emit(GroupPlaybackEvent::JoinKeyChanged(String::new()));
        if was_reconnecting {
            self.emit(GroupPlaybackEvent::ReconnectingChanged(false));
        }
    }

    fn drop_rigs(&mut self) {
        self.cancel_probe();
        self.set_other_server_suspected(false);
        if let Some(mut rig) = self.host_rig.take() {
            rig.shutdown();
        }
        if let Some(mut rig) = self.member_rig.take() {
            rig.shutdown();
        }
    }

    fn cancel_probe(&mut self) {
        self.probe.running = false;
        if let Some(timer) = self.probe.timer.take() {
            timer.abort();
        }
    }

    fn set_other_server_suspected(&mut self, suspected: bool) {
        if self.other_server_suspected != suspected {
            self.other_server_suspected = suspected;
            self.emit(GroupPlaybackEvent::OtherServerSuspectedChanged(suspected));
        }
    }

    fn finish_probe(&mut self) {
        if !self.probe.running {
            return;
        }
        let matched = self.probe.matched;
        let checked = self.probe.checked;
        self.cancel_probe();
        let suspected = GroupPlayback::<C>::suggests_other_server(matched, checked);
        self.set_other_server_suspected(suspected);
        self.emit(GroupPlaybackEvent::ServerProbeFinished { matched, checked });
    }

    fn fail_join(&mut self, reason: GuestTransportError) {
        self.drop_rigs();
        self.rejoin = Rejoin::default();
        self.joining = false;
        self.emit(GroupPlaybackEvent::JoiningChanged(false));
        self.emit(GroupPlaybackEvent::JoinFailed(reason));
    }

    fn stop_advance_timer(&mut self) {
        self.advance_generation += 1;
        if let Some(handle) = self.advance_timer.take() {
            handle.abort();
        }
    }

    fn start_advance_timer(&mut self, inner_ref: &Arc<Mutex<Self>>) {
        if self.advance_timer.is_some() {
            return;
        }
        self.advance_generation += 1;
        let generation = self.advance_generation;
        let delay_ms = self.config.advance_timeout_ms;
        let weak = Arc::downgrade(inner_ref);
        self.advance_timer = Some(self.runtime.spawn(async move {
            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
            let Some(arc) = weak.upgrade() else {
                return;
            };
            let mut guard = arc.lock().unwrap_or_else(|e| e.into_inner());
            if guard.advance_generation != generation {
                return;
            }
            guard.advance_timer = None;
            guard.advance_expired = true;
            guard.reconcile(&arc);
        }));
    }

    fn player_item_id(&self) -> u64 {
        let Some(row) = self.controller.queue_current_index() else {
            return 0;
        };
        self.row_items.get(row).copied().unwrap_or(0)
    }

    fn row_of(&self, item_id: u64) -> Option<usize> {
        if item_id == 0 {
            return None;
        }
        self.row_items.iter().position(|&id| id == item_id)
    }

    fn track_key(&mut self, item_id: u64) -> Text {
        self.track_serial += 1;
        Text::from(format!("{item_id}.{}", self.track_serial).as_str())
    }

    fn item_of_track(track_id: &Text) -> u64 {
        let s = track_id.to_string_lossy();
        s.split('.')
            .next()
            .and_then(|part| part.parse().ok())
            .unwrap_or(0)
    }

    fn song_for(&self, item_id: u64, state: &GroupState) -> Song {
        state
            .find_item(item_id)
            .map_or_else(Song::default, |item| (self.song_resolver)(&item.song))
    }

    fn upcoming_song(&self, item_id: u64, state: &GroupState) -> Song {
        if let Some(row) = self.row_of(item_id)
            && let Some(song) = self.controller.queue_song_at(row)
        {
            return song;
        }
        self.song_for(item_id, state)
    }

    fn refresh_shown(&mut self) {
        let current = self.current_state();
        let can_control = self.can_control_state(&current);
        let group_name = current.group_name.clone();
        let member_count = current.members.len();
        let suggestion_count = current.suggestions.len();
        if member_count != self.shown.member_count {
            self.shown.member_count = member_count;
            self.emit(GroupPlaybackEvent::MembersChanged);
        }
        if suggestion_count != self.shown.suggestion_count {
            self.shown.suggestion_count = suggestion_count;
            self.emit(GroupPlaybackEvent::SuggestionsChanged);
        }
        if current.shuffle != self.shown.shuffle || current.repeat != self.shown.repeat {
            self.shown.shuffle = current.shuffle;
            self.shown.repeat = current.repeat;
            self.emit(GroupPlaybackEvent::PlaybackStateChanged);
        }
        if current.mode != self.shown.mode {
            self.shown.mode = current.mode;
            self.emit(GroupPlaybackEvent::ModeChanged(current.mode));
        }
        if can_control != self.shown.can_control {
            self.shown.can_control = can_control;
            self.emit(GroupPlaybackEvent::CanControlChanged(can_control));
        }
        if group_name != self.shown.group_name {
            self.shown.group_name = group_name.clone();
            self.emit(GroupPlaybackEvent::GroupNameChanged(group_name));
        }
    }

    fn schedule_reconcile(&mut self) {
        if !self.reconcile_pending {
            self.reconcile_pending = true;
            let _ = self.reconcile_tx.send(());
        }
    }

    fn reconcile(&mut self, inner_ref: &Arc<Mutex<Self>>) {
        if !self.in_group || self.reconnecting {
            return;
        }
        if self.reconciling {
            self.schedule_reconcile();
            return;
        }
        self.reconciling = true;
        let state = self.current_state();
        if self.host_rig.is_some() {
            self.reconcile_host(&state);
        } else if self.member_rig.is_some() {
            self.reconcile_member(&state, inner_ref);
        }
        self.refresh_shown();
        self.reconciling = false;
    }

    fn mirror_queue(&mut self, state: &GroupState, stop_player: bool) {
        if stop_player && self.controller.is_active() {
            self.controller.local_stop();
        }
        let wanted: HashSet<u64> = state.queue.iter().map(|item| item.item_id).collect();
        for row in (0..self.row_items.len()).rev() {
            if !wanted.contains(&self.row_items[row]) {
                self.controller.queue_remove_at(row);
                self.row_items.remove(row);
            }
        }
        let present: HashSet<u64> = self.row_items.iter().copied().collect();
        let mut added = Vec::new();
        for item in &state.queue {
            if !present.contains(&item.item_id) {
                added.push((self.song_resolver)(&item.song));
                self.row_items.push(item.item_id);
            }
        }
        if !added.is_empty() {
            self.controller.queue_append(added);
        }
        for (row, item) in state.queue.iter().enumerate() {
            if self.row_items[row] != item.item_id
                && let Some(offset) = self.row_items[row..]
                    .iter()
                    .position(|&id| id == item.item_id)
            {
                let from = row + offset;
                self.controller.queue_move(from, row);
                let moved = self.row_items.remove(from);
                self.row_items.insert(row, moved);
            }
        }
    }

    fn set_player_current(&self, item_id: u64) {
        if let Some(row) = self.row_of(item_id)
            && self.controller.queue_current_index() != Some(row)
        {
            self.controller.queue_set_current_index(Some(row));
        }
    }

    fn update_upcoming(&mut self, state: &GroupState) {
        let player_item = self.player_item_id();
        let wanted = if player_item != 0 && player_item == state.current_item_id {
            state.upcoming_item_id
        } else if self.waits_for_own_end(state) {
            state.current_item_id
        } else {
            0
        };
        if wanted == self.upcoming_given {
            return;
        }
        self.upcoming_given = wanted;
        let next = (wanted != 0).then(|| self.upcoming_song(wanted, state));
        self.controller.set_upcoming(next);
    }

    fn waits_for_own_end(&self, state: &GroupState) -> bool {
        let player_item = self.player_item_id();
        self.role == GroupPlaybackRole::Member
            && state.advanced
            && !self.advance_expired
            && state.current_item_id != 0
            && player_item != 0
            && player_item != state.current_item_id
            && state.current_item_id == self.upcoming_given
            && self.controller.is_active()
    }

    fn is_ahead_of_session(&self, state: &GroupState) -> bool {
        let player_item = self.player_item_id();
        if self.ahead_item == 0
            || player_item != self.ahead_item
            || state.current_item_id == player_item
            || state.upcoming_item_id != player_item
            || self.advance_expired
        {
            return false;
        }
        match &self.pending_sync {
            None => true,
            Some(sync) => {
                sync.track_id.is_empty() || Self::item_of_track(&sync.track_id) == player_item
            }
        }
    }

    fn reconcile_host(&mut self, state: &GroupState) {
        let target = state.current_item_id;
        let restart = std::mem::take(&mut self.host_restart);
        let seek = self.host_seek.take();
        let follow = restart && target != 0 && target == std::mem::take(&mut self.follow_item);
        let jump = !follow
            && (restart
                || (target != 0 && self.player_item_id() != target)
                || (target == 0 && self.controller.is_active()));

        self.mirror_queue(state, jump);
        if target == 0 {
            if self.host_has_track {
                if let Some(rig) = &self.host_rig {
                    rig.sync_link.stop_track();
                }
                self.host_has_track = false;
            }
        } else if follow {
            self.set_player_current(target);
            let key = self.track_key(target);
            if let Some(rig) = &self.host_rig {
                rig.sync_link.adopt_track(&key);
            }
            self.host_has_track = true;
        } else if jump {
            self.set_player_current(target);
            let key = self.track_key(target);
            let lead = self.config.start_lead_ns;
            if let Some(rig) = &self.host_rig {
                rig.sync_link.start_track(&key, "", lead, state.playing);
            }
            self.host_has_track = true;
        } else {
            if state.playing != self.host_playing
                && let Some(rig) = &self.host_rig
            {
                rig.sync_link.set_paused(!state.playing);
            }
            if let Some(pos) = seek {
                if self.controller.is_active() {
                    if let Some(rig) = &self.host_rig {
                        rig.sync_link.seek_to(pos);
                    }
                } else {
                    let key = self.track_key(target);
                    let lead = self.config.start_lead_ns;
                    if let Some(rig) = &self.host_rig {
                        rig.sync_link.start_track(&key, "", lead, false);
                    }
                }
            }
        }
        self.host_playing = state.playing;
        self.update_upcoming(state);
    }

    fn reconcile_member(&mut self, state: &GroupState, inner_ref: &Arc<Mutex<Self>>) {
        let target = state.current_item_id;
        let waiting = self.waits_for_own_end(state) || self.is_ahead_of_session(state);
        if waiting {
            self.start_advance_timer(inner_ref);
        } else {
            self.stop_advance_timer();
        }
        let player_item = self.player_item_id();
        let jump = !waiting
            && ((target != 0 && player_item != target)
                || (target == 0 && self.controller.is_active()));
        if !waiting && player_item == target {
            self.advance_expired = false;
            self.ahead_item = 0;
        }
        self.mirror_queue(state, jump);
        if jump {
            if let Some(rig) = &self.member_rig {
                rig.sync_link.stop();
            }
            self.set_player_current(target);
        }
        self.update_upcoming(state);
        self.deliver_sync_state();
    }

    fn follow_player(&mut self, item_id: u64) {
        self.ahead_item = item_id;
        self.set_player_current(item_id);
        if let Some(rig) = &self.member_rig {
            rig.sync_link.expect_advance();
        }
    }

    fn deliver_sync_state(&mut self) {
        if self.member_rig.is_none() || !self.in_group || self.reconnecting {
            return;
        }
        let Some(pending) = &self.pending_sync else {
            return;
        };
        if !pending.track_id.is_empty()
            && Self::item_of_track(&pending.track_id) != self.player_item_id()
        {
            return;
        }
        let state = self.pending_sync.take().expect("checked above");
        if let Some(rig) = &self.member_rig {
            rig.sync_link.handle_state(&state);
        }
    }

    fn submit(&mut self, command: &Command, inner_ref: &Arc<Mutex<Self>>) -> (CommandResult, u32) {
        if self.host_rig.is_some() {
            let (result, winner, events) = {
                let rig = self.host_rig.as_ref().expect("checked");
                rig.session_link.update(|session| {
                    let (res, winner) = session.apply_command(HOST_MEMBER_ID, command);
                    let events = session.take_events();
                    (res, winner, events)
                })
            };
            self.handle_host_events(&events, inner_ref);
            if result != CommandResult::Ok {
                self.emit(GroupPlaybackEvent::CommandRefused {
                    reason: result,
                    winner_name: winner,
                });
            }
            return (result, 0);
        }
        if self.member_rig.is_none() || !self.in_group || self.reconnecting {
            return (CommandResult::NotMember, 0);
        }
        let state = self.current_state();
        if !self.allowed(command, &state) {
            self.emit(GroupPlaybackEvent::CommandRefused {
                reason: CommandResult::NotAllowed,
                winner_name: Text::null(),
            });
            return (CommandResult::NotAllowed, 0);
        }
        let id = self
            .member_rig
            .as_ref()
            .expect("checked")
            .session_link
            .update(|session| session.send_command(command));
        if id != 0 {
            if command.kind == CommandKind::PlayItem {
                sync_debug(&format!("play-item sent id {} request {id}", command.id));
            }
            (CommandResult::Ok, id)
        } else {
            (CommandResult::NotMember, 0)
        }
    }

    fn handle_host_events(&mut self, events: &[HostSessionEvent], inner_ref: &Arc<Mutex<Self>>) {
        let mut need_reconcile = false;
        for event in events {
            match event {
                HostSessionEvent::CurrentItemChanged(_) => {
                    self.host_restart = true;
                }
                HostSessionEvent::SeekRequested(pos) => {
                    self.host_seek = Some(*pos);
                }
                HostSessionEvent::ModeChanged(_)
                | HostSessionEvent::QueueChanged
                | HostSessionEvent::PlaybackChanged
                | HostSessionEvent::SuggestionsChanged => {
                    need_reconcile = true;
                }
                HostSessionEvent::MembersChanged => {
                    let count = self.current_state().members.len() as i32;
                    if let Some(rig) = &self.host_rig
                        && let Some(adv) = &rig.advertiser
                    {
                        adv.set_member_count(count);
                    }
                    need_reconcile = true;
                }
                HostSessionEvent::Notice(n) => {
                    self.emit(GroupPlaybackEvent::Notice(n.clone()));
                }
                HostSessionEvent::MemberJoined(name) => {
                    self.emit(GroupPlaybackEvent::MemberJoined(name.clone()));
                }
                HostSessionEvent::MemberLeft(name) => {
                    self.emit(GroupPlaybackEvent::MemberLeft(name.clone()));
                }
                HostSessionEvent::SuggestionAdded(s) => {
                    self.emit(GroupPlaybackEvent::SuggestionAdded(s.clone()));
                }
                HostSessionEvent::PlayingChanged(_) => {}
            }
        }
        if need_reconcile {
            self.reconcile(inner_ref);
        }
    }

    fn begin_reconnect(&mut self, inner_ref: &Arc<Mutex<Self>>) {
        if let Some(rig) = &self.member_rig {
            rig.sync_link.stop();
        }
        self.frozen_state = self.current_state();
        self.reconnecting = true;
        self.reconnect_tries = 0;
        self.stop_advance_timer();
        self.pending_sync = None;
        self.controller.local_pause();
        if let Some(handle) = self.reconnect_budget_timer.take() {
            handle.abort();
        }
        let budget_ms = self.config.reconnect_budget_ms;
        let weak = Arc::downgrade(inner_ref);
        self.reconnect_budget_timer = Some(self.runtime.spawn(async move {
            tokio::time::sleep(Duration::from_millis(budget_ms)).await;
            let Some(arc) = weak.upgrade() else {
                return;
            };
            let mut guard = arc.lock().unwrap_or_else(|e| e.into_inner());
            if guard.reconnecting {
                guard.leave_group();
                guard.emit(GroupPlaybackEvent::SessionEnded(
                    GuestTransportError::ConnectionLost,
                ));
            }
        }));
        self.emit(GroupPlaybackEvent::ReconnectingChanged(true));
    }

    fn schedule_reconnect(&mut self, inner_ref: &Arc<Mutex<Self>>) {
        if let Some(handle) = self.reconnect_timer.take() {
            handle.abort();
        }
        let shift = self.reconnect_tries.min(20);
        let delay = self
            .config
            .reconnect_first_delay_ms
            .saturating_mul(1u64 << shift)
            .min(self.config.reconnect_max_delay_ms);
        self.reconnect_tries += 1;
        let weak = Arc::downgrade(inner_ref);
        self.reconnect_timer = Some(self.runtime.spawn(async move {
            tokio::time::sleep(Duration::from_millis(delay)).await;
            let Some(arc) = weak.upgrade() else {
                return;
            };
            let mut guard = arc.lock().unwrap_or_else(|e| e.into_inner());
            if guard.reconnecting {
                guard.connect_member(&arc);
            }
        }));
    }

    fn end_reconnect(&mut self, inner_ref: &Arc<Mutex<Self>>) {
        self.reconnecting = false;
        if let Some(handle) = self.reconnect_timer.take() {
            handle.abort();
        }
        if let Some(handle) = self.reconnect_budget_timer.take() {
            handle.abort();
        }
        self.frozen_state = GroupState::default();
        self.emit(GroupPlaybackEvent::ReconnectingChanged(false));
        self.emit(GroupPlaybackEvent::Reconnected);
        self.reconcile(inner_ref);
    }

    fn connect_member(&mut self, inner_ref: &Arc<Mutex<Self>>) {
        self.drop_rigs();
        self.next_rig_id += 1;
        let rig_id = self.next_rig_id;

        let transport_config = GuestTransportConfig {
            guest_id: self.rejoin.guest_id.clone(),
            handshake_timeout_ms: 5000,
            liveness: self.config.liveness,
        };
        let Ok(transport) =
            GroupGuestTransport::with_runtime(transport_config, self.runtime.clone())
        else {
            self.fail_join(GuestTransportError::HandshakeFailed);
            return;
        };

        let session_link = SessionMemberLink::with_runtime(
            transport.clone(),
            &self.rejoin.name,
            self.runtime.clone(),
        );
        let sync_player = ControllerSyncPlayer::new(Arc::clone(&self.controller));
        let mut sync_guest = SyncGuest::new(
            self.config.clock.clone(),
            sync_player,
            SyncGuestConfig::default(),
        );
        sync_guest.set_latency_offset_ns(i64::from(self.latency_offset_ms) * 1_000_000);

        let weak_sync = Arc::downgrade(inner_ref);
        let state_handler = Arc::new(move |state: StateMessage| {
            let Some(arc) = weak_sync.upgrade() else {
                return;
            };
            let mut guard = arc.lock().unwrap_or_else(|e| e.into_inner());
            if guard.member_rig.as_ref().is_none_or(|r| r.rig_id != rig_id) {
                return;
            }
            guard.pending_sync = Some(state);
            guard.deliver_sync_state();
            if guard.pending_sync.is_some() && guard.ahead_item != 0 {
                guard.schedule_reconcile();
            }
        });
        let sync_link = SyncGuestLink::with_runtime(
            sync_guest,
            transport.clone(),
            Some(state_handler),
            self.runtime.clone(),
        );

        let mut transport_rx = transport.subscribe();
        let mut session_rx = session_link.subscribe();

        let weak_t = Arc::downgrade(inner_ref);
        let t_task = self.runtime.spawn(async move {
            while let Some(event) = transport_rx.recv().await {
                let Some(arc) = weak_t.upgrade() else {
                    break;
                };
                match event {
                    GuestTransportEvent::Connected => {
                        let guard = arc.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(rig) = &guard.member_rig
                            && rig.rig_id == rig_id
                        {
                            rig.sync_link.start();
                        }
                    }
                    GuestTransportEvent::Disconnected(reason) => {
                        let mut guard = arc.lock().unwrap_or_else(|e| e.into_inner());
                        if guard.member_rig.as_ref().is_none_or(|r| r.rig_id != rig_id) {
                            continue;
                        }
                        if !guard.in_group {
                            guard.fail_join(reason);
                        } else if !can_reconnect_after(reason) {
                            guard.leave_group();
                            guard.emit(GroupPlaybackEvent::SessionEnded(reason));
                        } else {
                            if !guard.reconnecting {
                                guard.begin_reconnect(&arc);
                            }
                            guard.drop_rigs();
                            guard.schedule_reconnect(&arc);
                        }
                    }
                    GuestTransportEvent::MessageReceived { .. } => {}
                }
            }
        });

        let weak_s = Arc::downgrade(inner_ref);
        let s_task = self.runtime.spawn(async move {
            while let Some(event) = session_rx.recv().await {
                let Some(arc) = weak_s.upgrade() else {
                    break;
                };
                let probe_samples = {
                    let mut guard = arc.lock().unwrap_or_else(|e| e.into_inner());
                    if guard.member_rig.as_ref().is_none_or(|r| r.rig_id != rig_id) {
                        continue;
                    }
                    let mut samples_to_probe = None;
                    match event {
                        MemberSessionEvent::Notice(n) => {
                            guard.emit(GroupPlaybackEvent::Notice(n));
                        }
                        MemberSessionEvent::MemberJoined(name) => {
                            guard.emit(GroupPlaybackEvent::MemberJoined(name));
                        }
                        MemberSessionEvent::MemberLeft(name) => {
                            guard.emit(GroupPlaybackEvent::MemberLeft(name));
                        }
                        MemberSessionEvent::SuggestionAdded(s) => {
                            guard.emit(GroupPlaybackEvent::SuggestionAdded(s));
                        }
                        MemberSessionEvent::SuggestionResolved { suggestion, end } => {
                            guard.emit(GroupPlaybackEvent::SuggestionResolved { suggestion, end });
                        }
                        MemberSessionEvent::CommandFinished {
                            request_id,
                            result,
                            winner_name,
                        } => {
                            sync_debug(&format!(
                                "command finished request {request_id} result {result:?}"
                            ));
                            if result != CommandResult::Ok {
                                guard.emit(GroupPlaybackEvent::CommandRefused {
                                    reason: result,
                                    winner_name,
                                });
                            }
                            if request_id == guard.play_request && guard.play_request != 0 {
                                guard.play_request = 0;
                                let current = guard.current_state();
                                if result == CommandResult::Ok
                                    && let Some(item) = current.queue.get(guard.play_row)
                                {
                                    sync_debug(&format!(
                                        "play-item after request {request_id} row {} id {}",
                                        guard.play_row, item.item_id
                                    ));
                                    let cmd = Command {
                                        kind: CommandKind::PlayItem,
                                        id: item.item_id,
                                        ..Command::default()
                                    };
                                    guard.submit(&cmd, &arc);
                                } else if result == CommandResult::Ok {
                                    sync_debug(&format!(
                                        "play-item skipped request {request_id} row {} queue items {:?}",
                                        guard.play_row,
                                        current.queue.iter().map(|item| item.item_id).collect::<Vec<_>>()
                                    ));
                                }
                            }
                        }
                        MemberSessionEvent::ProbeReceived(samples) => {
                            samples_to_probe = Some(samples);
                        }
                        MemberSessionEvent::Joined => {
                            if guard.reconnecting {
                                guard.end_reconnect(&arc);
                            } else {
                                guard.joining = false;
                                guard.emit(GroupPlaybackEvent::JoiningChanged(false));
                                guard.enter_group(GroupPlaybackRole::Member);
                                guard.reconcile(&arc);
                            }
                        }
                        MemberSessionEvent::ModeChanged(_)
                        | MemberSessionEvent::QueueChanged
                        | MemberSessionEvent::PlaybackChanged
                        | MemberSessionEvent::MembersChanged
                        | MemberSessionEvent::SuggestionsChanged => {
                            guard.schedule_reconcile();
                        }
                        MemberSessionEvent::CurrentItemChanged(_)
                        | MemberSessionEvent::Desynced => {}
                    }
                    samples_to_probe
                };
                if let Some(samples) = probe_samples {
                    start_probe(&arc, samples);
                }
            }
        });

        let address = self.rejoin.address.clone();
        let port = self.rejoin.port;
        let key = self.rejoin.key.clone();
        self.member_rig = Some(MemberRig {
            rig_id,
            transport: transport.clone(),
            session_link,
            sync_link,
            tasks: vec![t_task, s_task],
        });
        transport.connect_to_host(&address, port, &key);
    }
}

fn start_probe<C: Clock + Clone + Send + Sync + 'static>(
    inner_ref: &Arc<Mutex<PlaybackInner<C>>>,
    samples: Vec<ProbeSample>,
) {
    let (check_song, serial, runtime, timeout_ms) = {
        let mut guard = inner_ref.lock().unwrap_or_else(|e| e.into_inner());
        let Some(checker) = guard.config.check_song.clone() else {
            return;
        };
        if samples.is_empty() {
            return;
        }
        guard.cancel_probe();
        guard.probe.serial += 1;
        let serial = guard.probe.serial;
        guard.probe.pending = samples.len();
        guard.probe.matched = 0;
        guard.probe.checked = 0;
        guard.probe.running = true;
        let timeout_ms = guard.config.probe_timeout_ms;
        let weak = Arc::downgrade(inner_ref);
        guard.probe.timer = Some(guard.runtime.spawn(async move {
            tokio::time::sleep(Duration::from_millis(timeout_ms)).await;
            let Some(arc) = weak.upgrade() else {
                return;
            };
            let mut guard = arc.lock().unwrap_or_else(|e| e.into_inner());
            if guard.probe.running && guard.probe.serial == serial {
                guard.finish_probe();
            }
        }));
        (checker, serial, guard.runtime.clone(), timeout_ms)
    };
    let _ = (runtime, timeout_ms);

    for sample in samples {
        let still_running = {
            let guard = inner_ref.lock().unwrap_or_else(|e| e.into_inner());
            guard.probe.running && guard.probe.serial == serial
        };
        if !still_running {
            return;
        }
        let weak = Arc::downgrade(inner_ref);
        let song_id = sample.song_id.to_string_lossy();
        let title = sample.title.to_string_lossy();
        let artist = sample.artist.to_string_lossy();
        check_song(
            &song_id,
            &title,
            &artist,
            Box::new(move |check| {
                let Some(arc) = weak.upgrade() else {
                    return;
                };
                let mut guard = arc.lock().unwrap_or_else(|e| e.into_inner());
                if !guard.probe.running || guard.probe.serial != serial {
                    return;
                }
                guard.probe.pending -= 1;
                if check != SongCheck::Unknown {
                    guard.probe.checked += 1;
                    if check == SongCheck::Match {
                        guard.probe.matched += 1;
                    }
                }
                if guard.probe.pending == 0 {
                    guard.finish_probe();
                }
            }),
        );
    }
}

struct GroupTransportDelegate<C: Clock + Clone + Send + Sync + 'static> {
    inner: Weak<Mutex<PlaybackInner<C>>>,
}

impl<C: Clock + Clone + Send + Sync + 'static> GroupTransportDelegate<C> {
    fn with_inner(&self, f: impl FnOnce(&mut PlaybackInner<C>, &Arc<Mutex<PlaybackInner<C>>>)) {
        let Some(inner) = self.inner.upgrade() else {
            return;
        };
        let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut guard, &inner);
    }

    fn submit_command(&self, command: Command) {
        self.with_inner(|guard, inner| {
            guard.submit(&command, inner);
        });
    }
}

impl<C: Clock + Clone + Send + Sync + 'static> TransportDelegate for GroupTransportDelegate<C> {
    fn play(&self) {
        self.submit_command(command_of(CommandKind::Play));
    }

    fn pause(&self) {
        self.submit_command(command_of(CommandKind::Pause));
    }

    fn next(&self) {
        self.submit_command(command_of(CommandKind::Next));
    }

    fn previous(&self) {
        self.submit_command(command_of(CommandKind::Previous));
    }

    fn seek(&self, position_ms: i64) {
        let mut cmd = command_of(CommandKind::Seek);
        cmd.position_ns = position_ms * 1_000_000;
        self.submit_command(cmd);
    }

    fn play_index(&self, row: usize) {
        self.with_inner(|guard, inner| {
            let item_id = guard.row_items.get(row).copied().unwrap_or(0);
            let mut cmd = command_of(CommandKind::PlayItem);
            cmd.id = item_id;
            guard.submit(&cmd, inner);
        });
    }

    fn stop(&self) {
        self.submit_command(command_of(CommandKind::Pause));
    }

    fn play_songs(&self, songs: Vec<Song>, start_row: usize) {
        self.with_inner(|guard, inner| {
            let state = guard.current_state();
            if songs.is_empty() || !guard.allowed(&command_of(CommandKind::Clear), &state) {
                guard.submit(&command_of(CommandKind::Clear), inner);
                return;
            }
            guard.submit(&command_of(CommandKind::Clear), inner);
            let mut last_request = 0;
            for song in &songs {
                let mut cmd = command_of(CommandKind::Add);
                cmd.song = to_song_info(song);
                let (_, req) = guard.submit(&cmd, inner);
                last_request = req;
            }
            if guard.host_rig.is_some() {
                let current = guard.current_state();
                if let Some(item) = current.queue.get(start_row) {
                    let mut cmd = command_of(CommandKind::PlayItem);
                    cmd.id = item.item_id;
                    guard.submit(&cmd, inner);
                }
            } else {
                guard.play_request = last_request;
                guard.play_row = start_row;
            }
        });
    }

    fn set_shuffle(&self, shuffle: bool) {
        let mut cmd = command_of(CommandKind::SetShuffle);
        cmd.flag = shuffle;
        self.submit_command(cmd);
    }

    fn set_repeat(&self, repeat: QueueRepeatMode) {
        let mut cmd = command_of(CommandKind::SetRepeat);
        cmd.repeat = from_queue_repeat(repeat);
        self.submit_command(cmd);
    }
}

/// Group playback facade that coordinates sessions, sync state machines, discovery,
/// and the local playback controller (`groupplayback.*`).
pub struct GroupPlayback<C: Clock + Clone + Send + Sync + 'static> {
    inner: Arc<Mutex<PlaybackInner<C>>>,
    bg_tasks: Vec<JoinHandle<()>>,
}

impl<C: Clock + Clone + Send + Sync + 'static> GroupPlayback<C> {
    pub fn new(controller: Arc<dyn PlaybackControl>, config: GroupPlaybackConfig<C>) -> Self {
        Self::with_runtime(controller, config, Handle::current())
    }

    pub fn with_runtime(
        controller: Arc<dyn PlaybackControl>,
        config: GroupPlaybackConfig<C>,
        runtime: Handle,
    ) -> Self {
        let song_resolver = config
            .song_resolver
            .clone()
            .unwrap_or_else(|| Arc::new(default_song));
        let browser = config
            .browser_backend
            .as_ref()
            .map(|backend| Arc::new(GroupBrowser::new(Arc::clone(backend))));

        let (reconcile_tx, mut reconcile_rx) = mpsc::unbounded_channel();
        let mut ctrl_rx = controller.subscribe();

        let inner = Arc::new(Mutex::new(PlaybackInner {
            runtime: runtime.clone(),
            controller,
            config,
            song_resolver,
            browser,
            delegate: None,
            available: true,
            shown: Shown {
                mode: GroupMode::Equal,
                shuffle: false,
                repeat: RepeatMode::Off,
                group_name: Text::null(),
                can_control: true,
                member_count: 0,
                suggestion_count: 0,
            },
            role: GroupPlaybackRole::None,
            in_group: false,
            joining: false,
            reconnecting: false,
            muted: false,
            latency_offset_ms: 0,
            other_server_suspected: false,
            next_rig_id: 1,
            host_rig: None,
            member_rig: None,
            empty_state: GroupState::default(),
            own: OwnQueue::default(),
            group_id: Vec::new(),
            row_items: Vec::new(),
            upcoming_given: 0,
            track_serial: 0,
            follow_item: 0,
            reconcile_pending: false,
            reconciling: false,
            host_restart: false,
            host_seek: None,
            host_has_track: false,
            host_playing: false,
            host_failures: 0,
            rejoin: Rejoin::default(),
            frozen_state: GroupState::default(),
            reconnect_timer: None,
            reconnect_budget_timer: None,
            reconnect_tries: 0,
            pending_sync: None,
            advance_timer: None,
            advance_generation: 0,
            probe: ProbeState::default(),
            advance_expired: false,
            ahead_item: 0,
            play_request: 0,
            play_row: 0,
            subscribers: Vec::new(),
            reconcile_tx,
        }));

        let delegate: Arc<dyn TransportDelegate> = Arc::new(GroupTransportDelegate {
            inner: Arc::downgrade(&inner),
        });
        {
            let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.delegate = Some(delegate);
        }

        let weak_reconcile = Arc::downgrade(&inner);
        let reconcile_task = runtime.spawn(async move {
            while reconcile_rx.recv().await.is_some() {
                let Some(arc) = weak_reconcile.upgrade() else {
                    break;
                };
                let mut guard = arc.lock().unwrap_or_else(|e| e.into_inner());
                guard.reconcile_pending = false;
                guard.reconcile(&arc);
            }
        });

        let weak_ctrl = Arc::downgrade(&inner);
        let ctrl_task = runtime.spawn(async move {
            while let Some(event) = ctrl_rx.recv().await {
                let Some(arc) = weak_ctrl.upgrade() else {
                    break;
                };
                let mut guard = arc.lock().unwrap_or_else(|e| e.into_inner());
                match event {
                    ControllerEvent::FileLoaded => {
                        guard.host_failures = 0;
                        if let Some(rig) = &guard.host_rig {
                            rig.sync_link.on_loaded();
                        }
                    }
                    ControllerEvent::PlaybackRestarted => {
                        if let Some(rig) = &guard.host_rig {
                            rig.sync_link.on_restarted();
                        }
                        if let Some(rig) = &guard.member_rig {
                            rig.sync_link.on_restarted();
                        }
                    }
                    ControllerEvent::PositionChanged(pos_ms) => {
                        if let Some(rig) = &guard.host_rig {
                            rig.session_link
                                .update(|s| s.report_position(pos_ms * 1_000_000));
                        }
                    }
                    ControllerEvent::QueueDataChanged => {
                        if guard.in_group
                            && guard.upcoming_given != 0
                            && let Some(row) = guard.row_of(guard.upcoming_given)
                            && let Some(song) = guard.controller.queue_song_at(row)
                        {
                            guard.controller.set_upcoming(Some(song));
                        }
                    }
                    ControllerEvent::SongFinished {
                        player_continues, ..
                    } => {
                        if !guard.in_group {
                            continue;
                        }
                        let upcoming = std::mem::take(&mut guard.upcoming_given);
                        if guard.host_rig.is_some() {
                            guard.follow_item = if player_continues { upcoming } else { 0 };
                            let events = {
                                let rig = guard.host_rig.as_ref().expect("checked");
                                rig.session_link.update(|session| {
                                    session.track_finished();
                                    session.take_events()
                                })
                            };
                            guard.handle_host_events(&events, &arc);
                            guard.follow_item = 0;
                        } else if player_continues && upcoming != 0 {
                            guard.follow_player(upcoming);
                        }
                        guard.reconcile(&arc);
                    }
                    ControllerEvent::SongFailed {
                        song,
                        reason,
                        player_continues,
                    } => {
                        if !guard.in_group {
                            continue;
                        }
                        guard.emit(GroupPlaybackEvent::SongSkippedLocally {
                            song_id: song.id.clone(),
                            title: song.title.clone(),
                            reason,
                        });
                        let upcoming = std::mem::take(&mut guard.upcoming_given);
                        if guard.host_rig.is_some() {
                            guard.host_failures += 1;
                            let queue_len = guard.current_state().queue.len().max(1);
                            if guard.host_failures >= queue_len {
                                guard.host_failures = 0;
                                if player_continues {
                                    guard.controller.local_stop();
                                }
                                guard.submit(&command_of(CommandKind::Pause), &arc);
                            } else {
                                guard.follow_item = if player_continues { upcoming } else { 0 };
                                let events = {
                                    let rig = guard.host_rig.as_ref().expect("checked");
                                    rig.session_link.update(|session| {
                                        session.track_finished();
                                        session.take_events()
                                    })
                                };
                                guard.handle_host_events(&events, &arc);
                                guard.follow_item = 0;
                            }
                        } else if player_continues {
                            let current = guard.current_state();
                            if upcoming != 0
                                && current.current_item_id == upcoming
                                && current.advanced
                            {
                                guard.follow_player(upcoming);
                            } else {
                                guard.controller.local_stop();
                            }
                        }
                        guard.reconcile(&arc);
                    }
                    ControllerEvent::QueueEvents(_) => {}
                }
            }
        });

        Self {
            inner,
            bg_tasks: vec![reconcile_task, ctrl_task],
        }
    }

    pub fn subscribe(&self) -> mpsc::UnboundedReceiver<GroupPlaybackEvent> {
        let (tx, rx) = mpsc::unbounded_channel();
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.subscribers.push(tx);
        rx
    }

    pub fn in_group(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .in_group
    }

    pub fn is_joining(&self) -> bool {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).joining
    }

    pub fn is_reconnecting(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .reconnecting
    }

    pub fn is_available(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .available
    }

    pub fn set_available(&self, available: bool) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.available != available {
            guard.available = available;
            guard.emit(GroupPlaybackEvent::AvailableChanged(available));
        }
    }

    pub fn role(&self) -> GroupPlaybackRole {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).role
    }

    pub fn state(&self) -> GroupState {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .current_state()
    }

    pub fn port(&self) -> u16 {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(rig) = &guard.host_rig {
            rig.transport.port()
        } else if guard.in_group {
            guard.rejoin.port
        } else {
            0
        }
    }

    pub fn host_address(&self) -> Option<String> {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.in_group
            && guard.role == GroupPlaybackRole::Member
            && !guard.rejoin.address.is_empty()
        {
            Some(guard.rejoin.address.clone())
        } else {
            None
        }
    }

    pub fn self_id(&self) -> u32 {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .self_id()
    }

    pub fn mode(&self) -> GroupMode {
        self.state().mode
    }

    pub fn can_control(&self) -> bool {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let state = guard.current_state();
        guard.can_control_state(&state)
    }

    pub fn group_name(&self) -> Text {
        self.state().group_name
    }

    pub fn join_key(&self) -> String {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .host_rig
            .as_ref()
            .map_or_else(String::new, |rig| rig.transport.join_key())
    }

    pub fn shuffle(&self) -> bool {
        self.state().shuffle
    }

    pub fn repeat(&self) -> RepeatMode {
        self.state().repeat
    }

    pub fn is_muted(&self) -> bool {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).muted
    }

    pub fn set_mute(&self, muted: bool) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.muted != muted {
            guard.muted = muted;
            guard.controller.set_muted(muted);
            guard.emit(GroupPlaybackEvent::MuteChanged(muted));
        }
    }

    pub fn min_latency_offset_ms() -> i32 {
        -2000
    }

    pub fn max_latency_offset_ms() -> i32 {
        2000
    }

    pub fn latency_offset_ms(&self) -> i32 {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .latency_offset_ms
    }

    pub fn set_latency_offset_ms(&self, offset_ms: i32) {
        let offset_ms =
            offset_ms.clamp(Self::min_latency_offset_ms(), Self::max_latency_offset_ms());
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.latency_offset_ms == offset_ms {
            return;
        }
        guard.latency_offset_ms = offset_ms;
        if let Some(rig) = &guard.member_rig {
            rig.sync_link
                .set_latency_offset_ns(i64::from(offset_ms) * 1_000_000);
        }
        guard.emit(GroupPlaybackEvent::LatencyOffsetMsChanged(offset_ms));
    }

    pub fn other_server_suspected(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .other_server_suspected
    }

    pub fn member_count(&self) -> usize {
        self.state().members.len()
    }

    pub fn suggestion_count(&self) -> usize {
        self.state().suggestions.len()
    }

    pub fn browser(&self) -> Option<Arc<GroupBrowser>> {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .browser
            .clone()
    }

    pub fn start_browsing(&self) -> bool {
        self.browser().is_some_and(|b| b.start())
    }

    pub fn stop_browsing(&self) {
        if let Some(browser) = self.browser() {
            browser.stop();
        }
    }

    pub const fn suggests_other_server(matched: usize, checked: usize) -> bool {
        checked > 0 && 2 * matched < checked
    }

    pub fn is_valid_join_key(text: &str) -> bool {
        join_key::is_valid(text)
    }

    /// Host a new group. Return `false` if already in a group, unavailable, or listen fails.
    pub fn host(&self, group_name: &str, display_name: &str, mode: GroupMode, port: u16) -> bool {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.role != GroupPlaybackRole::None || guard.joining {
            return false;
        }
        if !guard.available {
            guard.emit(GroupPlaybackEvent::Unavailable);
            return false;
        }
        let Some(group_id) = random_bytes(ID_SIZE) else {
            return false;
        };
        let Some(host_id) = random_bytes(ID_SIZE) else {
            return false;
        };
        guard.group_id = group_id.clone();

        let transport_config = HostTransportConfig {
            host_id,
            group_id: group_id.clone(),
            liveness: guard.config.liveness,
            ..HostTransportConfig::default()
        };
        let Ok(transport) =
            GroupHostTransport::with_runtime(transport_config, guard.runtime.clone())
        else {
            return false;
        };
        if transport.listen_dual_stack(port).is_err() {
            return false;
        }

        guard.next_rig_id += 1;
        let rig_id = guard.next_rig_id;

        let session_config = GroupSessionHostConfig {
            mode,
            host_name: display_name.to_owned(),
            clock: guard.config.clock.clone(),
            sample_songs: guard.config.sample_songs.clone(),
            group_name: group_name.to_owned(),
        };
        let session_link =
            SessionHostLink::with_runtime(transport.clone(), session_config, guard.runtime.clone());
        let sync_player = ControllerSyncPlayer::new(Arc::clone(&guard.controller));
        let sync_host = SyncHost::new(
            guard.config.clock.clone(),
            sync_player,
            SyncHostConfig::default(),
        );
        let sync_link =
            SyncHostLink::with_runtime(sync_host, transport.clone(), guard.runtime.clone());

        let advertiser = guard.config.publisher.as_ref().map(|publisher| {
            let adv = GroupAdvertiser::new(Arc::clone(publisher));
            adv.start(
                AdvertiserConfig {
                    group_id: group_id.clone(),
                    group_name: group_name.to_owned(),
                },
                transport.port(),
            );
            adv
        });
        if let Some(browser) = &guard.browser {
            browser.set_own_group_id(group_id);
        }

        let mut transport_rx = transport.subscribe();
        let mut session_rx = session_link.subscribe();

        let weak_t = Arc::downgrade(&self.inner);
        let t_task = guard.runtime.spawn(async move {
            while let Some(event) = transport_rx.recv().await {
                if let HostTransportEvent::JoinKeyRotated(key) = event {
                    let Some(arc) = weak_t.upgrade() else {
                        break;
                    };
                    let mut guard = arc.lock().unwrap_or_else(|e| e.into_inner());
                    if guard.host_rig.as_ref().is_some_and(|r| r.rig_id == rig_id) {
                        guard.emit(GroupPlaybackEvent::JoinKeyChanged(key.clone()));
                        guard.emit(GroupPlaybackEvent::JoinKeyRotated(key));
                    }
                }
            }
        });

        let weak_s = Arc::downgrade(&self.inner);
        let s_task = guard.runtime.spawn(async move {
            while let Some(event) = session_rx.recv().await {
                let Some(arc) = weak_s.upgrade() else {
                    break;
                };
                let mut guard = arc.lock().unwrap_or_else(|e| e.into_inner());
                if guard.host_rig.as_ref().is_some_and(|r| r.rig_id == rig_id) {
                    guard.handle_host_events(&[event], &arc);
                }
            }
        });

        guard.host_rig = Some(HostRig {
            rig_id,
            transport,
            session_link,
            sync_link,
            advertiser,
            tasks: vec![t_task, s_task],
        });
        guard.enter_group(GroupPlaybackRole::Host);
        guard.reconcile(&self.inner);
        true
    }

    /// Join an existing group at `address:port`.
    pub fn join(&self, address: &str, port: u16, key: &str, name: &str) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.role != GroupPlaybackRole::None || guard.joining {
            return;
        }
        if !guard.available {
            guard.emit(GroupPlaybackEvent::Unavailable);
            return;
        }
        let Some(guest_id) = random_bytes(ID_SIZE) else {
            return;
        };
        guard.rejoin = Rejoin {
            address: address.to_owned(),
            port,
            key: key.to_owned(),
            name: name.to_owned(),
            guest_id,
        };
        guard.joining = true;
        guard.emit(GroupPlaybackEvent::JoiningChanged(true));
        guard.connect_member(&self.inner);
    }

    /// Leave the group or cancel an in-progress join.
    pub fn leave(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.in_group {
            guard.leave_group();
        } else if guard.joining {
            guard.drop_rigs();
            guard.rejoin = Rejoin::default();
            guard.joining = false;
            guard.emit(GroupPlaybackEvent::JoiningChanged(false));
        }
    }

    pub fn set_mode(&self, mode: GroupMode) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut cmd = command_of(CommandKind::SetMode);
        cmd.mode = mode;
        guard.submit(&cmd, &self.inner);
    }

    pub fn kick(&self, member_id: u32) {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(rig) = &guard.host_rig
            && member_id != HOST_MEMBER_ID
        {
            rig.transport.kick(member_id);
        }
    }

    pub fn add(&self, song: &Song, placement: Placement) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut cmd = command_of(CommandKind::Add);
        cmd.song = to_song_info(song);
        cmd.placement = placement;
        guard.submit(&cmd, &self.inner);
    }

    pub fn remove(&self, item_id: u64) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut cmd = command_of(CommandKind::Remove);
        cmd.id = item_id;
        guard.submit(&cmd, &self.inner);
    }

    pub fn move_item(&self, item_id: u64, after_item_id: u64) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut cmd = command_of(CommandKind::Move);
        cmd.id = item_id;
        cmd.placement = if after_item_id == 0 {
            Placement::Front
        } else {
            Placement::AfterItem
        };
        cmd.target_id = after_item_id;
        guard.submit(&cmd, &self.inner);
    }

    pub fn play_item(&self, item_id: u64) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut cmd = command_of(CommandKind::PlayItem);
        cmd.id = item_id;
        guard.submit(&cmd, &self.inner);
    }

    pub fn next(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.submit(&command_of(CommandKind::Next), &self.inner);
    }

    pub fn previous(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.submit(&command_of(CommandKind::Previous), &self.inner);
    }

    pub fn seek(&self, position_ms: i64) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut cmd = command_of(CommandKind::Seek);
        cmd.position_ns = position_ms * 1_000_000;
        guard.submit(&cmd, &self.inner);
    }

    pub fn play(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.submit(&command_of(CommandKind::Play), &self.inner);
    }

    pub fn pause(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.submit(&command_of(CommandKind::Pause), &self.inner);
    }

    pub fn clear(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.submit(&command_of(CommandKind::Clear), &self.inner);
    }

    pub fn set_shuffle(&self, shuffle: bool) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut cmd = command_of(CommandKind::SetShuffle);
        cmd.flag = shuffle;
        guard.submit(&cmd, &self.inner);
    }

    pub fn set_repeat(&self, repeat: RepeatMode) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut cmd = command_of(CommandKind::SetRepeat);
        cmd.repeat = repeat;
        guard.submit(&cmd, &self.inner);
    }

    pub fn enqueue(&self, songs: &[Song], placement: Placement) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.role == GroupPlaybackRole::Member && guard.current_state().mode != GroupMode::Equal
        {
            for song in songs {
                let mut cmd = command_of(CommandKind::Suggest);
                cmd.song = to_song_info(song);
                guard.submit(&cmd, &self.inner);
            }
            guard.emit(GroupPlaybackEvent::Suggested(songs.len()));
            return;
        }
        if matches!(placement, Placement::AfterCurrent | Placement::Front) {
            for song in songs.iter().rev() {
                let mut cmd = command_of(CommandKind::Add);
                cmd.song = to_song_info(song);
                cmd.placement = placement;
                guard.submit(&cmd, &self.inner);
            }
            return;
        }
        for song in songs {
            let mut cmd = command_of(CommandKind::Add);
            cmd.song = to_song_info(song);
            cmd.placement = placement;
            guard.submit(&cmd, &self.inner);
        }
    }

    pub fn suggest(&self, song: &Song) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut cmd = command_of(CommandKind::Suggest);
        cmd.song = to_song_info(song);
        guard.submit(&cmd, &self.inner);
    }

    pub fn accept(&self, suggestion_id: u64, at_end: bool) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut cmd = command_of(CommandKind::Accept);
        cmd.id = suggestion_id;
        cmd.placement = if at_end {
            Placement::End
        } else {
            Placement::AfterCurrent
        };
        guard.submit(&cmd, &self.inner);
    }

    pub fn reject(&self, suggestion_id: u64) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut cmd = command_of(CommandKind::Reject);
        cmd.id = suggestion_id;
        guard.submit(&cmd, &self.inner);
    }

    pub fn withdraw(&self, suggestion_id: u64) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut cmd = command_of(CommandKind::Withdraw);
        cmd.id = suggestion_id;
        guard.submit(&cmd, &self.inner);
    }
}

impl<C: Clock + Clone + Send + Sync + 'static> Drop for GroupPlayback<C> {
    fn drop(&mut self) {
        self.leave();
        for task in self.bg_tasks.drain(..) {
            task.abort();
        }
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.delegate = None;
        guard.subscribers.clear();
        guard.drop_rigs();
    }
}

fn can_reconnect_after(reason: GuestTransportError) -> bool {
    matches!(
        reason,
        GuestTransportError::ConnectionLost
            | GuestTransportError::HostUnreachable
            | GuestTransportError::HandshakeTimeout
            | GuestTransportError::HostBusy
            | GuestTransportError::HostFull
    )
}

fn from_queue_repeat(repeat: QueueRepeatMode) -> RepeatMode {
    match repeat {
        QueueRepeatMode::All => RepeatMode::All,
        QueueRepeatMode::One => RepeatMode::One,
        QueueRepeatMode::Off => RepeatMode::Off,
    }
}

fn truncate_text(text: &str, max_units: usize) -> Text {
    let mut units = Vec::new();
    for ch in text.chars() {
        let len = ch.len_utf16();
        if units.len() + len > max_units {
            break;
        }
        let mut buf = [0u16; 2];
        units.extend_from_slice(ch.encode_utf16(&mut buf));
    }
    Text::from_units(units)
}

fn to_song_info(song: &Song) -> SongInfo {
    SongInfo {
        song_id: Text::from(song.id.as_str()),
        title: truncate_text(&song.title, limits::MAX_TEXT_CHARS),
        artist: truncate_text(&song.artist_name, limits::MAX_TEXT_CHARS),
        album: truncate_text(&song.album_name, limits::MAX_TEXT_CHARS),
        duration_ms: song.duration_ms.clamp(0, limits::MAX_SONG_DURATION_MS),
    }
}

fn default_song(info: &SongInfo) -> Song {
    let id = info.song_id.to_string_lossy();
    Song {
        id: id.clone(),
        title: info.title.to_string_lossy(),
        artist_name: info.artist.to_string_lossy(),
        album_name: info.album.to_string_lossy(),
        duration_ms: info.duration_ms,
        cover_art_id: id,
        ..Song::default()
    }
}

fn command_of(kind: CommandKind) -> Command {
    Command {
        kind,
        ..Command::default()
    }
}
