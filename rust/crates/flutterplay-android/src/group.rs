// SPDX-License-Identifier: GPL-3.0-or-later
//! Group listening types, monotonic clock, and NsdManager discovery bridges for UniFFI.

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};

use flutterplay_core::{
    FoundGroup, FoundGroupStatus, GroupCommandResult, GroupError, GroupEvent, GroupMember,
    GroupMemberAction, GroupMode, GroupQueueItem, GroupRole, GroupSong, GroupState,
    GroupSuggestion, SuggestionEnd,
};
use flutterplay_group_sync::Clock;
use flutterplay_platform::{
    DiscoveredService, DiscoveryBrowser, DiscoveryEvent, DiscoveryPublisher,
};
use flutterplay_types::Song;

use crate::playback::RepeatView;

/// Monotonic group clock reading `CLOCK_MONOTONIC_RAW` in nanoseconds.
#[derive(Debug, Clone, Copy, Default)]
pub struct MonotonicRawClock;

impl Clock for MonotonicRawClock {
    fn now_ns(&self) -> i64 {
        let mut time = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: `time` is a valid timespec that lives for the duration of the syscall.
        let status = unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC_RAW, &raw mut time) };
        if status != 0 {
            return 0;
        }
        (time.tv_sec as i64) * 1_000_000_000 + (time.tv_nsec as i64)
    }
}

/// One TXT record entry for mDNS/NSD discovery.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TxtEntry {
    pub key: String,
    pub value: Vec<u8>,
}

/// Service record found on the local network by Android NsdManager.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DiscoveredServiceSpec {
    pub key: String,
    pub host_name: String,
    pub addresses: Vec<String>,
    pub port: u16,
    pub txt: Vec<TxtEntry>,
}

/// Sink for Kotlin to report publish status updates to the Rust discovery publisher.
#[derive(uniffi::Object)]
pub struct DiscoveryPublishSink {
    listener: Mutex<Option<Arc<dyn Fn(bool) + Send + Sync>>>,
}

impl DiscoveryPublishSink {
    fn new() -> Self {
        Self {
            listener: Mutex::new(None),
        }
    }

    fn set_listener(&self, listener: Option<Arc<dyn Fn(bool) + Send + Sync>>) {
        *self.listener.lock().unwrap_or_else(|p| p.into_inner()) = listener;
    }
}

#[uniffi::export]
impl DiscoveryPublishSink {
    pub fn on_published(&self, published: bool) {
        let listener = self.listener.lock().unwrap_or_else(|p| p.into_inner()).clone();
        if let Some(cb) = listener {
            cb(published);
        }
    }
}

/// Kotlin implements this trait using `NsdManager` to publish `_flutterplay._tcp`.
#[uniffi::export(with_foreign)]
pub trait ForeignDiscoveryPublisher: Send + Sync {
    fn attach(&self, sink: Arc<DiscoveryPublishSink>);
    fn publish(&self, instance_name: String, port: u16, txt: Vec<TxtEntry>);
    fn set_text(&self, txt: Vec<TxtEntry>);
    fn stop(&self);
}

/// Bridges `ForeignDiscoveryPublisher` into `flutterplay_platform::DiscoveryPublisher`.
pub(crate) struct PublisherBridge {
    foreign: Arc<dyn ForeignDiscoveryPublisher>,
    sink: Arc<DiscoveryPublishSink>,
}

impl PublisherBridge {
    pub(crate) fn attach(foreign: Arc<dyn ForeignDiscoveryPublisher>) -> Arc<dyn DiscoveryPublisher> {
        let sink = Arc::new(DiscoveryPublishSink::new());
        foreign.attach(Arc::clone(&sink));
        Arc::new(Self { foreign, sink })
    }
}

impl DiscoveryPublisher for PublisherBridge {
    fn publish(&self, instance_name: &str, port: u16, txt: &BTreeMap<String, Vec<u8>>) {
        self.foreign
            .publish(instance_name.to_owned(), port, txt_to_vec(txt));
    }

    fn set_text(&self, txt: &BTreeMap<String, Vec<u8>>) {
        self.foreign.set_text(txt_to_vec(txt));
    }

    fn stop(&self) {
        self.foreign.stop();
    }

    fn set_listener(&self, listener: Option<Arc<dyn Fn(bool) + Send + Sync>>) {
        self.sink.set_listener(listener);
    }
}

/// Sink for Kotlin to report resolved/removed services to the Rust discovery browser.
#[derive(uniffi::Object)]
pub struct DiscoveryBrowseSink {
    listener: Mutex<Option<Arc<dyn Fn(DiscoveryEvent) + Send + Sync>>>,
}

impl DiscoveryBrowseSink {
    fn new() -> Self {
        Self {
            listener: Mutex::new(None),
        }
    }

    fn set_listener(&self, listener: Option<Arc<dyn Fn(DiscoveryEvent) + Send + Sync>>) {
        *self.listener.lock().unwrap_or_else(|p| p.into_inner()) = listener;
    }
}

#[uniffi::export]
impl DiscoveryBrowseSink {
    pub fn on_resolved(&self, service: DiscoveredServiceSpec) {
        let listener = self.listener.lock().unwrap_or_else(|p| p.into_inner()).clone();
        if let Some(cb) = listener {
            let addresses: Vec<IpAddr> = service
                .addresses
                .iter()
                .filter_map(|addr| addr.parse::<IpAddr>().ok())
                .collect();
            let txt: BTreeMap<String, Vec<u8>> = service
                .txt
                .into_iter()
                .map(|entry| (entry.key, entry.value))
                .collect();
            cb(DiscoveryEvent::ServiceResolved(DiscoveredService {
                key: service.key,
                host_name: service.host_name,
                addresses,
                port: service.port,
                txt,
            }));
        }
    }

    pub fn on_removed(&self, key: String) {
        let listener = self.listener.lock().unwrap_or_else(|p| p.into_inner()).clone();
        if let Some(cb) = listener {
            cb(DiscoveryEvent::ServiceRemoved(key));
        }
    }
}

/// Kotlin implements this trait using `NsdManager` to browse `_flutterplay._tcp`.
#[uniffi::export(with_foreign)]
pub trait ForeignDiscoveryBrowser: Send + Sync {
    fn attach(&self, sink: Arc<DiscoveryBrowseSink>);
    fn start(&self) -> bool;
    fn stop(&self);
}

/// Bridges `ForeignDiscoveryBrowser` into `flutterplay_platform::DiscoveryBrowser`.
pub(crate) struct BrowserBridge {
    foreign: Arc<dyn ForeignDiscoveryBrowser>,
    sink: Arc<DiscoveryBrowseSink>,
}

impl BrowserBridge {
    pub(crate) fn attach(foreign: Arc<dyn ForeignDiscoveryBrowser>) -> Arc<dyn DiscoveryBrowser> {
        let sink = Arc::new(DiscoveryBrowseSink::new());
        foreign.attach(Arc::clone(&sink));
        Arc::new(Self { foreign, sink })
    }
}

impl DiscoveryBrowser for BrowserBridge {
    fn start(&self) -> bool {
        self.foreign.start()
    }

    fn stop(&self) {
        self.foreign.stop();
    }

    fn set_listener(&self, listener: Option<Arc<dyn Fn(DiscoveryEvent) + Send + Sync>>) {
        self.sink.set_listener(listener);
    }
}

fn txt_to_vec(txt: &BTreeMap<String, Vec<u8>>) -> Vec<TxtEntry> {
    txt.iter()
        .map(|(k, v)| TxtEntry {
            key: k.clone(),
            value: v.clone(),
        })
        .collect()
}

/// Who controls the group queue and transport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum GroupModeView {
    Equal,
    HostControl,
}

impl From<GroupMode> for GroupModeView {
    fn from(mode: GroupMode) -> Self {
        match mode {
            GroupMode::Equal => Self::Equal,
            GroupMode::HostControl => Self::HostControl,
        }
    }
}

impl From<GroupModeView> for GroupMode {
    fn from(mode: GroupModeView) -> Self {
        match mode {
            GroupModeView::Equal => Self::Equal,
            GroupModeView::HostControl => Self::HostControl,
        }
    }
}

/// Role of this device in a group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum GroupRoleView {
    None,
    Host,
    Member,
}

impl From<GroupRole> for GroupRoleView {
    fn from(role: GroupRole) -> Self {
        match role {
            GroupRole::None => Self::None,
            GroupRole::Host => Self::Host,
            GroupRole::Member => Self::Member,
        }
    }
}

/// A song in the group queue or suggestions list.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct GroupSongView {
    pub song_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: i64,
}

impl From<&GroupSong> for GroupSongView {
    fn from(song: &GroupSong) -> Self {
        Self {
            song_id: song.song_id.clone(),
            title: song.title.clone(),
            artist: song.artist.clone(),
            album: song.album.clone(),
            duration_ms: song.duration_ms,
        }
    }
}

impl From<GroupSongView> for Song {
    fn from(song: GroupSongView) -> Self {
        Self {
            id: song.song_id,
            title: song.title,
            artist_name: song.artist,
            album_name: song.album,
            duration_ms: song.duration_ms,
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct GroupQueueItemView {
    pub item_id: u64,
    pub song: GroupSongView,
    pub added_by: String,
}

impl From<&GroupQueueItem> for GroupQueueItemView {
    fn from(item: &GroupQueueItem) -> Self {
        Self {
            item_id: item.item_id,
            song: GroupSongView::from(&item.song),
            added_by: item.added_by.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct GroupMemberView {
    pub member_id: u32,
    pub name: String,
}

impl From<&GroupMember> for GroupMemberView {
    fn from(member: &GroupMember) -> Self {
        Self {
            member_id: member.member_id,
            name: member.name.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct GroupSuggestionView {
    pub suggestion_id: u64,
    pub member_id: u32,
    pub member_name: String,
    pub song: GroupSongView,
}

impl From<&GroupSuggestion> for GroupSuggestionView {
    fn from(suggestion: &GroupSuggestion) -> Self {
        Self {
            suggestion_id: suggestion.suggestion_id,
            member_id: suggestion.member_id,
            member_name: suggestion.member_name.clone(),
            song: GroupSongView::from(&suggestion.song),
        }
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct GroupStateView {
    pub role: GroupRoleView,
    pub in_group: bool,
    pub joining: bool,
    pub reconnecting: bool,
    pub available: bool,
    pub mode: GroupModeView,
    pub can_control: bool,
    pub group_name: String,
    pub join_key: String,
    pub port: u16,
    pub host_address: Option<String>,
    pub self_id: u32,
    pub shuffle: bool,
    pub repeat: RepeatView,
    pub muted: bool,
    pub latency_offset_ms: i32,
    pub other_server_suspected: bool,
    pub current_item_id: u64,
    pub upcoming_item_id: u64,
    pub playing: bool,
    pub members: Vec<GroupMemberView>,
    pub queue: Vec<GroupQueueItemView>,
    pub suggestions: Vec<GroupSuggestionView>,
}

impl From<&GroupState> for GroupStateView {
    fn from(state: &GroupState) -> Self {
        Self {
            role: state.role.into(),
            in_group: state.in_group,
            joining: state.joining,
            reconnecting: state.reconnecting,
            available: state.available,
            mode: state.mode.into(),
            can_control: state.can_control,
            group_name: state.group_name.clone(),
            join_key: state.join_key.clone(),
            port: state.port,
            host_address: state.host_address.clone(),
            self_id: state.self_id,
            shuffle: state.shuffle,
            repeat: state.repeat.into(),
            muted: state.muted,
            latency_offset_ms: state.latency_offset_ms,
            other_server_suspected: state.other_server_suspected,
            current_item_id: state.current_item_id,
            upcoming_item_id: state.upcoming_item_id,
            playing: state.playing,
            members: state.members.iter().map(GroupMemberView::from).collect(),
            queue: state.queue.iter().map(GroupQueueItemView::from).collect(),
            suggestions: state
                .suggestions
                .iter()
                .map(GroupSuggestionView::from)
                .collect(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FoundGroupStatusView {
    Joinable,
    VersionMismatch,
    Locked,
}

impl From<FoundGroupStatus> for FoundGroupStatusView {
    fn from(status: FoundGroupStatus) -> Self {
        match status {
            FoundGroupStatus::Joinable => Self::Joinable,
            FoundGroupStatus::VersionMismatch => Self::VersionMismatch,
            FoundGroupStatus::Locked => Self::Locked,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FoundGroupView {
    pub key: String,
    pub name: String,
    pub addresses: Vec<String>,
    pub port: u16,
    pub member_count: i32,
    pub status: FoundGroupStatusView,
    pub host_name: String,
    pub protocol_version: i32,
}

impl From<&FoundGroup> for FoundGroupView {
    fn from(group: &FoundGroup) -> Self {
        Self {
            key: group.key.clone(),
            name: group.name.clone(),
            addresses: group.addresses.iter().map(ToString::to_string).collect(),
            port: group.port,
            member_count: group.member_count,
            status: group.status.into(),
            host_name: group.host_name.clone(),
            protocol_version: group.protocol_version,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum GroupErrorKind {
    None,
    WrongKey,
    HostFull,
    Kicked,
    SessionEnded,
    ConnectionLost,
    HandshakeTimeout,
    VersionMismatch,
    HostBusy,
    JoinClosed,
    HandshakeFailed,
    HostUnreachable,
}

impl From<GroupError> for GroupErrorKind {
    fn from(err: GroupError) -> Self {
        match err {
            GroupError::None => Self::None,
            GroupError::WrongKey => Self::WrongKey,
            GroupError::HostFull => Self::HostFull,
            GroupError::Kicked => Self::Kicked,
            GroupError::SessionEnded => Self::SessionEnded,
            GroupError::ConnectionLost => Self::ConnectionLost,
            GroupError::HandshakeTimeout => Self::HandshakeTimeout,
            GroupError::VersionMismatch => Self::VersionMismatch,
            GroupError::HostBusy => Self::HostBusy,
            GroupError::JoinClosed => Self::JoinClosed,
            GroupError::HandshakeFailed => Self::HandshakeFailed,
            GroupError::HostUnreachable => Self::HostUnreachable,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum GroupCommandResultKind {
    Ok,
    NotAllowed,
    ItemGone,
    SuggestionGone,
    NotOwner,
    Invalid,
    LimitReached,
    NothingToPlay,
    WrongMode,
    NotMember,
    Stale,
    PlayWins,
    SeekTaken,
}

impl From<GroupCommandResult> for GroupCommandResultKind {
    fn from(res: GroupCommandResult) -> Self {
        match res {
            GroupCommandResult::Ok => Self::Ok,
            GroupCommandResult::NotAllowed => Self::NotAllowed,
            GroupCommandResult::ItemGone => Self::ItemGone,
            GroupCommandResult::SuggestionGone => Self::SuggestionGone,
            GroupCommandResult::NotOwner => Self::NotOwner,
            GroupCommandResult::Invalid => Self::Invalid,
            GroupCommandResult::LimitReached => Self::LimitReached,
            GroupCommandResult::NothingToPlay => Self::NothingToPlay,
            GroupCommandResult::WrongMode => Self::WrongMode,
            GroupCommandResult::NotMember => Self::NotMember,
            GroupCommandResult::Stale => Self::Stale,
            GroupCommandResult::PlayWins => Self::PlayWins,
            GroupCommandResult::SeekTaken => Self::SeekTaken,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum GroupMemberActionView {
    Next,
    Previous,
    Seek,
    Pause,
    Resume,
    Clear,
}

impl From<GroupMemberAction> for GroupMemberActionView {
    fn from(action: GroupMemberAction) -> Self {
        match action {
            GroupMemberAction::Next => Self::Next,
            GroupMemberAction::Previous => Self::Previous,
            GroupMemberAction::Seek => Self::Seek,
            GroupMemberAction::Pause => Self::Pause,
            GroupMemberAction::Resume => Self::Resume,
            GroupMemberAction::Clear => Self::Clear,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SuggestionEndView {
    Accepted,
    Rejected,
    Withdrawn,
}

impl From<SuggestionEnd> for SuggestionEndView {
    fn from(end: SuggestionEnd) -> Self {
        match end {
            SuggestionEnd::Accepted => Self::Accepted,
            SuggestionEnd::Rejected => Self::Rejected,
            SuggestionEnd::Withdrawn => Self::Withdrawn,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum GroupEventView {
    Unavailable,
    HostFailed,
    BrowsingUnavailable,
    Reconnected,
    MemberAction {
        member_name: String,
        action: GroupMemberActionView,
    },
    MemberJoined {
        name: String,
    },
    MemberLeft {
        name: String,
    },
    SuggestionAdded {
        suggestion: GroupSuggestionView,
    },
    Suggested {
        count: u32,
    },
    SuggestionResolved {
        suggestion: GroupSuggestionView,
        end: SuggestionEndView,
    },
    CommandRefused {
        reason: GroupCommandResultKind,
        winner_name: String,
    },
    SongSkippedLocally {
        song_id: String,
        title: String,
        reason: String,
    },
    SessionEnded {
        error: GroupErrorKind,
    },
    JoinFailed {
        error: GroupErrorKind,
    },
    JoinKeyRotated {
        key: String,
    },
    ServerProbeFinished {
        matched: u32,
        checked: u32,
    },
}

impl From<&GroupEvent> for GroupEventView {
    fn from(event: &GroupEvent) -> Self {
        match event {
            GroupEvent::Unavailable => Self::Unavailable,
            GroupEvent::HostFailed => Self::HostFailed,
            GroupEvent::BrowsingUnavailable => Self::BrowsingUnavailable,
            GroupEvent::Reconnected => Self::Reconnected,
            GroupEvent::MemberAction {
                member_name,
                action,
            } => Self::MemberAction {
                member_name: member_name.clone(),
                action: (*action).into(),
            },
            GroupEvent::MemberJoined(name) => Self::MemberJoined { name: name.clone() },
            GroupEvent::MemberLeft(name) => Self::MemberLeft { name: name.clone() },
            GroupEvent::SuggestionAdded(suggestion) => Self::SuggestionAdded {
                suggestion: GroupSuggestionView::from(suggestion),
            },
            GroupEvent::Suggested(count) => Self::Suggested {
                count: u32::try_from(*count).unwrap_or(u32::MAX),
            },
            GroupEvent::SuggestionResolved { suggestion, end } => Self::SuggestionResolved {
                suggestion: GroupSuggestionView::from(suggestion),
                end: (*end).into(),
            },
            GroupEvent::CommandRefused {
                reason,
                winner_name,
            } => Self::CommandRefused {
                reason: (*reason).into(),
                winner_name: winner_name.clone(),
            },
            GroupEvent::SongSkippedLocally {
                song_id,
                title,
                reason,
            } => Self::SongSkippedLocally {
                song_id: song_id.clone(),
                title: title.clone(),
                reason: reason.clone(),
            },
            GroupEvent::SessionEnded(error) => Self::SessionEnded {
                error: (*error).into(),
            },
            GroupEvent::JoinFailed(error) => Self::JoinFailed {
                error: (*error).into(),
            },
            GroupEvent::JoinKeyRotated(key) => Self::JoinKeyRotated { key: key.clone() },
            GroupEvent::ServerProbeFinished { matched, checked } => Self::ServerProbeFinished {
                matched: u32::try_from(*matched).unwrap_or(u32::MAX),
                checked: u32::try_from(*checked).unwrap_or(u32::MAX),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monotonic_raw_clock_is_non_decreasing() {
        let clock = MonotonicRawClock;
        let t1 = clock.now_ns();
        std::thread::sleep(std::time::Duration::from_millis(2));
        let t2 = clock.now_ns();
        assert!(t1 > 0);
        assert!(t2 >= t1);
    }

    #[test]
    fn discovery_browser_bridge_forwards_resolved_and_removed_events() {
        struct FakeBrowser {
            sink: Mutex<Option<Arc<DiscoveryBrowseSink>>>,
        }
        impl ForeignDiscoveryBrowser for FakeBrowser {
            fn attach(&self, sink: Arc<DiscoveryBrowseSink>) {
                *self.sink.lock().unwrap() = Some(sink);
            }
            fn start(&self) -> bool {
                true
            }
            fn stop(&self) {}
        }

        let fake = Arc::new(FakeBrowser {
            sink: Mutex::new(None),
        });
        let bridge = BrowserBridge::attach(fake.clone());
        let events = Arc::new(Mutex::new(Vec::new()));
        let events_cb = Arc::clone(&events);
        bridge.set_listener(Some(Arc::new(move |ev| {
            events_cb.lock().unwrap().push(ev);
        })));

        assert!(bridge.start());
        let sink = fake.sink.lock().unwrap().clone().unwrap();
        sink.on_resolved(DiscoveredServiceSpec {
            key: "k1".into(),
            host_name: "phone".into(),
            addresses: vec!["192.168.1.20".into(), "invalid-ip".into()],
            port: 44444,
            txt: vec![TxtEntry {
                key: "ver".into(),
                value: b"1".to_vec(),
            }],
        });
        sink.on_removed("k1".into());

        let got = events.lock().unwrap();
        assert_eq!(got.len(), 2);
        match &got[0] {
            DiscoveryEvent::ServiceResolved(svc) => {
                assert_eq!(svc.key, "k1");
                assert_eq!(svc.addresses.len(), 1);
                assert_eq!(svc.addresses[0].to_string(), "192.168.1.20");
                assert_eq!(svc.port, 44444);
                assert_eq!(svc.txt.get("ver").map(Vec::as_slice), Some(&b"1"[..]));
            }
            other => panic!("unexpected event: {other:?}"),
        }
        assert_eq!(got[1], DiscoveryEvent::ServiceRemoved("k1".into()));
    }
}
