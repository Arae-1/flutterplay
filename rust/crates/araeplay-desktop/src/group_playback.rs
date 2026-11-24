//! `GroupPlayback`, the object of the group for the UI. It is the Rust port of the C++ class `GroupPlayback` (`src/group/groupplayback.h`)
//! as the QML pages see it. The group itself lives in the core: this object shows its state and sends the commands. The rules are in
//! `araeplay_desktop_logic::group_playback`.
//!
//! The object takes the state (`Update::Group`) and the events (`Update::GroupEvent`) of the core through the dispatcher. A property changes
//! when the state changes, and its notify signal follows. The events become the signals of the C++ class: the member that joined or left,
//! the notice of a member, the suggestions, the refusal of a command, the song that cannot play here, the end of the group, and the
//! failed join. The three models and the browser are children of the object: they take the state of the core by themselves.
//!
//! A command goes to the core, which answers with a new state or with an event. So `host` returns true when the object sent the command:
//! the C++ class returned the result of the start of the transport. A start that fails gives the event `HostFailed` in the core (no signal
//! in the C++ class either).
//!
//! NAMES. The C++ class `GroupPlayback` is still in the program until the cutover ends, so this class is in the namespace `Araeplay::Rust`.
//! The enums are `GroupPlaybackRole`, `GroupPlaybackGroupMode`, and `GroupPlaybackRepeatMode`; QML sees `Role` through the shim
//! `GroupPlaybackEnums`, and the contract gives the bare names.

use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};

use araeplay_core::{Command, GroupEvent, GroupMode, GroupRole, GroupState, Update};
use araeplay_desktop_logic::dispatcher::{Delta, Registration};
use araeplay_desktop_logic::group_playback::{
    Change, MAX_LATENCY_OFFSET_MS, MIN_LATENCY_OFFSET_MS, changes, clamp_latency_offset,
    is_valid_join_key, mute_changed, suggests_other_server,
};
use araeplay_queue::RepeatMode;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;

use ffi::{
    GroupBrowser, GroupPlaybackGroupMode, GroupPlaybackRepeatMode, GroupPlaybackRole,
    QAbstractItemModel, make_command_result, make_group_browser, make_group_members_model,
    make_group_queue_model, make_group_suggestions_model, make_guest_error, make_notice,
    make_suggestion, make_suggestion_end,
};

use crate::qt_support::dispatcher::subscribe;
use crate::runtime;

/// True when the queue may change at once (clear, next, previous): no group, or a group where this device may control the queue.
/// A member that may not control gets the change from the group, so the queue keeps its state until the group answers.
pub(crate) static CONTROLS_AT_ONCE: AtomicBool = AtomicBool::new(true);

#[cxx_qt::bridge]
pub(crate) mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!(<QtCore/QAbstractItemModel>);
        type QAbstractItemModel;
    }

    // The browser of the groups on the network (a Rust list model).
    unsafe extern "C++" {
        include!("araeplay_desktop/src/group_browser.cxxqt.h");
        #[namespace = "Araeplay::Rust"]
        type GroupBrowser;
    }

    // The types of the signals that come from the group headers (src/ui/shim/groupmeta.h).
    unsafe extern "C++" {
        include!("ui/shim/groupmeta.h");
        #[namespace = "Araeplay"]
        type Notice;
        #[namespace = "Araeplay"]
        type Suggestion;
        #[namespace = "Araeplay"]
        type CommandResult;
        #[namespace = "Araeplay"]
        type SuggestionEnd;
        #[namespace = "Araeplay::Shim"]
        type GuestError;
    }

    #[namespace = "Araeplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/groupmeta.h");
        #[rust_name = "make_notice"]
        fn makeNotice(member_name: &QString, action: i32) -> UniquePtr<Notice>;
        #[rust_name = "make_suggestion"]
        fn makeSuggestion(
            suggestion_id: u64,
            member_id: u32,
            member_name: &QString,
            song_id: &QString,
            title: &QString,
            artist: &QString,
            album: &QString,
        ) -> UniquePtr<Suggestion>;
        #[rust_name = "make_command_result"]
        fn makeCommandResult(value: i32) -> UniquePtr<CommandResult>;
        #[rust_name = "make_suggestion_end"]
        fn makeSuggestionEnd(value: i32) -> UniquePtr<SuggestionEnd>;
        #[rust_name = "make_guest_error"]
        fn makeGuestError(value: i32) -> UniquePtr<GuestError>;
    }

    // The children (src/ui/shim/groupparts.h).
    #[namespace = "Araeplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/groupparts.h");
        #[rust_name = "make_group_members_model"]
        unsafe fn makeGroupMembersModel(parent: *mut GroupPlayback) -> *mut QAbstractItemModel;
        #[rust_name = "make_group_queue_model"]
        unsafe fn makeGroupQueueModel(parent: *mut GroupPlayback) -> *mut QAbstractItemModel;
        #[rust_name = "make_group_suggestions_model"]
        unsafe fn makeGroupSuggestionsModel(parent: *mut GroupPlayback) -> *mut QAbstractItemModel;
        #[rust_name = "make_group_browser"]
        unsafe fn makeGroupBrowser(parent: *mut GroupPlayback) -> *mut GroupBrowser;
    }

    /// The role of this device in the group. The values are those of the C++ enum `Role`.
    #[qenum(GroupPlayback)]
    enum GroupPlaybackRole {
        None,
        Host,
        Member,
    }

    /// The mode of the group. The values are those of the C++ enum `GroupMode` (Equal 1, HostControl 2). A cxx-qt enum cannot have
    /// explicit values, so the first value is a placeholder that no state has.
    #[qenum(GroupPlayback)]
    enum GroupPlaybackGroupMode {
        NoMode,
        Equal,
        HostControl,
    }

    /// The repeat mode of the group. The values are those of the C++ enum `RepeatMode`.
    #[qenum(GroupPlayback)]
    enum GroupPlaybackRepeatMode {
        Off,
        All,
        One,
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Araeplay::Rust"]
        #[qproperty(bool, in_group, READ = in_group_value, NOTIFY = in_group_changed)]
        #[qproperty(bool, joining, READ = joining_value, NOTIFY = joining_changed)]
        #[qproperty(bool, available, READ = available_value, NOTIFY = available_changed)]
        #[qproperty(bool, reconnecting, READ = reconnecting_value, NOTIFY = reconnecting_changed)]
        #[qproperty(GroupPlaybackRole, role, READ = role_value, NOTIFY = role_changed)]
        #[qproperty(GroupPlaybackGroupMode, mode, READ = mode_value, NOTIFY = mode_changed)]
        #[qproperty(bool, can_control, READ = can_control_value, NOTIFY = can_control_changed)]
        #[qproperty(QString, group_name, READ = group_name_value, NOTIFY = group_name_changed)]
        #[qproperty(QString, join_key, READ = join_key_value, NOTIFY = join_key_changed)]
        #[qproperty(bool, shuffle, READ = shuffle_value, NOTIFY = playback_state_changed)]
        #[qproperty(GroupPlaybackRepeatMode, repeat, READ = repeat_value, NOTIFY = playback_state_changed)]
        #[qproperty(bool, mute, READ = mute_value, WRITE = set_mute, NOTIFY = mute_changed)]
        #[qproperty(i32, member_count, READ = member_count_value, NOTIFY = members_changed)]
        #[qproperty(i32, suggestion_count, READ = suggestion_count_value, NOTIFY = suggestions_changed)]
        #[qproperty(i32, latency_offset_ms, READ = latency_offset_ms_value, WRITE = set_latency_offset_ms, NOTIFY = latency_offset_ms_changed)]
        #[qproperty(bool, other_server_suspected, READ = other_server_suspected_value, NOTIFY = other_server_suspected_changed)]
        #[qproperty(i32, min_latency_offset_ms, READ = min_latency_offset_ms_value, CONSTANT)]
        #[qproperty(i32, max_latency_offset_ms, READ = max_latency_offset_ms_value, CONSTANT)]
        #[qproperty(*mut QAbstractItemModel, members, READ)]
        #[qproperty(*mut QAbstractItemModel, queue, READ)]
        #[qproperty(*mut QAbstractItemModel, suggestions, READ)]
        #[qproperty(*mut GroupBrowser, browser, READ)]
        type GroupPlayback = super::GroupPlaybackRust;

        #[qsignal]
        fn in_group_changed(self: Pin<&mut GroupPlayback>);
        #[qsignal]
        fn joining_changed(self: Pin<&mut GroupPlayback>);
        #[qsignal]
        fn available_changed(self: Pin<&mut GroupPlayback>);
        #[qsignal]
        fn reconnecting_changed(self: Pin<&mut GroupPlayback>);
        #[qsignal]
        fn can_control_changed(self: Pin<&mut GroupPlayback>);
        #[qsignal]
        fn other_server_suspected_changed(self: Pin<&mut GroupPlayback>);
        #[qsignal]
        fn role_changed(self: Pin<&mut GroupPlayback>);
        #[qsignal]
        fn mode_changed(self: Pin<&mut GroupPlayback>);
        #[qsignal]
        fn group_name_changed(self: Pin<&mut GroupPlayback>);
        #[qsignal]
        fn join_key_changed(self: Pin<&mut GroupPlayback>);
        #[qsignal]
        fn playback_state_changed(self: Pin<&mut GroupPlayback>);
        #[qsignal]
        fn mute_changed(self: Pin<&mut GroupPlayback>);
        #[qsignal]
        fn members_changed(self: Pin<&mut GroupPlayback>);
        #[qsignal]
        fn suggestions_changed(self: Pin<&mut GroupPlayback>);
        #[qsignal]
        fn latency_offset_ms_changed(self: Pin<&mut GroupPlayback>);
        #[qsignal]
        fn unavailable(self: Pin<&mut GroupPlayback>);
        #[qsignal]
        fn reconnected(self: Pin<&mut GroupPlayback>);
        #[qsignal]
        fn notice(self: Pin<&mut GroupPlayback>, notice: &Notice);
        #[qsignal]
        fn member_joined(self: Pin<&mut GroupPlayback>, name: &QString);
        #[qsignal]
        fn member_left(self: Pin<&mut GroupPlayback>, name: &QString);
        #[qsignal]
        fn suggestion_added(self: Pin<&mut GroupPlayback>, suggestion: &Suggestion);
        #[qsignal]
        fn suggested(self: Pin<&mut GroupPlayback>, count: i32);
        #[qsignal]
        fn suggestion_resolved(
            self: Pin<&mut GroupPlayback>,
            suggestion: &Suggestion,
            end: &SuggestionEnd,
        );
        #[qsignal]
        fn command_refused(
            self: Pin<&mut GroupPlayback>,
            reason: &CommandResult,
            winner_name: &QString,
        );
        #[qsignal]
        fn song_skipped_locally(
            self: Pin<&mut GroupPlayback>,
            song_id: &QString,
            title: &QString,
            reason: &QString,
        );
        #[qsignal]
        fn session_ended(self: Pin<&mut GroupPlayback>, reason: &GuestError);
        #[qsignal]
        fn join_failed(self: Pin<&mut GroupPlayback>, reason: &GuestError);
        #[qsignal]
        fn join_key_rotated(self: Pin<&mut GroupPlayback>, new_key: &QString);
        #[qsignal]
        fn server_probe_finished(self: Pin<&mut GroupPlayback>, matched: i32, checked: i32);

        fn in_group_value(self: &GroupPlayback) -> bool;
        fn joining_value(self: &GroupPlayback) -> bool;
        fn available_value(self: &GroupPlayback) -> bool;
        fn reconnecting_value(self: &GroupPlayback) -> bool;
        fn can_control_value(self: &GroupPlayback) -> bool;
        fn other_server_suspected_value(self: &GroupPlayback) -> bool;
        fn role_value(self: &GroupPlayback) -> GroupPlaybackRole;
        fn mode_value(self: &GroupPlayback) -> GroupPlaybackGroupMode;
        fn group_name_value(self: &GroupPlayback) -> QString;
        fn join_key_value(self: &GroupPlayback) -> QString;
        fn shuffle_value(self: &GroupPlayback) -> bool;
        fn repeat_value(self: &GroupPlayback) -> GroupPlaybackRepeatMode;
        fn mute_value(self: &GroupPlayback) -> bool;
        fn set_mute(self: Pin<&mut GroupPlayback>, muted: bool);
        fn member_count_value(self: &GroupPlayback) -> i32;
        fn suggestion_count_value(self: &GroupPlayback) -> i32;
        fn latency_offset_ms_value(self: &GroupPlayback) -> i32;
        fn set_latency_offset_ms(self: Pin<&mut GroupPlayback>, offset_ms: i32);
        fn min_latency_offset_ms_value(self: &GroupPlayback) -> i32;
        fn max_latency_offset_ms_value(self: &GroupPlayback) -> i32;

        /// True when this device hosts the group. Not a property: the playback object asks it for the confirmation of the quit.
        fn is_host(self: &GroupPlayback) -> bool;
        /// The port of the host, 0 for a device that does not host. Not a property: a test and the C++ glue use it.
        fn port(self: &GroupPlayback) -> u16;
        /// Search for groups on the network. The groups come to the model `browser`.
        #[qinvokable]
        fn start_browsing(self: Pin<&mut GroupPlayback>) -> bool;
        #[qinvokable]
        fn stop_browsing(self: Pin<&mut GroupPlayback>);
        /// Host a group. Returns false when the device is in a group, joins one, or cannot host.
        #[qinvokable]
        #[cxx_name = "host"]
        fn host_group(
            self: Pin<&mut GroupPlayback>,
            group_name: &QString,
            display_name: &QString,
            mode: GroupPlaybackGroupMode,
        ) -> bool;
        #[qinvokable]
        #[cxx_name = "host"]
        fn host_group_at_port(
            self: Pin<&mut GroupPlayback>,
            group_name: &QString,
            display_name: &QString,
            mode: GroupPlaybackGroupMode,
            port: u16,
        ) -> bool;
        #[qinvokable]
        fn join(
            self: Pin<&mut GroupPlayback>,
            address: &QString,
            port: u16,
            key: &QString,
            name: &QString,
        );
        #[qinvokable]
        fn is_valid_join_key(self: &GroupPlayback, text: &QString) -> bool;
        #[qinvokable]
        fn leave(self: Pin<&mut GroupPlayback>);
        #[qinvokable]
        fn set_mode(self: Pin<&mut GroupPlayback>, mode: GroupPlaybackGroupMode);
        #[qinvokable]
        fn kick(self: Pin<&mut GroupPlayback>, member_id: u32);
        #[qinvokable]
        fn remove(self: Pin<&mut GroupPlayback>, item_id: u64);
        #[qinvokable]
        #[cxx_name = "move"]
        fn move_item(self: Pin<&mut GroupPlayback>, item_id: u64, after_item_id: u64);
        #[qinvokable]
        fn play_item(self: Pin<&mut GroupPlayback>, item_id: u64);
        #[qinvokable]
        fn next(self: Pin<&mut GroupPlayback>);
        #[qinvokable]
        fn previous(self: Pin<&mut GroupPlayback>);
        #[qinvokable]
        fn clear(self: Pin<&mut GroupPlayback>);
        #[qinvokable]
        fn accept(self: Pin<&mut GroupPlayback>, suggestion_id: u64, at_end: bool);
        #[qinvokable]
        fn reject(self: Pin<&mut GroupPlayback>, suggestion_id: u64);
        #[qinvokable]
        fn withdraw(self: Pin<&mut GroupPlayback>, suggestion_id: u64);
        #[qinvokable]
        fn suggests_other_server(self: &GroupPlayback, matched: i32, checked: i32) -> bool;
    }

    impl cxx_qt::Threading for GroupPlayback {}
    impl cxx_qt::Initialize for GroupPlayback {}
}

pub use ffi::GroupPlayback;

/// What the object takes from the core, in order.
pub enum Feed {
    State(Box<GroupState>),
    Event(GroupEvent),
}

pub struct Feeds(Vec<Feed>);

impl Delta for Feeds {
    fn merge(&mut self, newer: Self) {
        self.0.extend(newer.0);
    }
}

/// The state of the object.
pub struct GroupPlaybackRust {
    /// What the properties show. It changes with the state of the core, and with a mute or an offset that the user sets.
    state: GroupState,
    members: *mut QAbstractItemModel,
    queue: *mut QAbstractItemModel,
    suggestions: *mut QAbstractItemModel,
    browser: *mut GroupBrowser,
    registration: Option<Registration>,
}

impl Default for GroupPlaybackRust {
    fn default() -> Self {
        Self {
            state: GroupState::default(),
            members: std::ptr::null_mut(),
            queue: std::ptr::null_mut(),
            suggestions: std::ptr::null_mut(),
            browser: std::ptr::null_mut(),
            registration: None,
        }
    }
}

impl cxx_qt::Initialize for GroupPlayback {
    fn initialize(mut self: Pin<&mut Self>) {
        let this: *mut GroupPlayback = {
            // SAFETY: the pointer is only used as the parent of the children. The object does not move.
            unsafe { self.as_mut().get_unchecked_mut() as *mut GroupPlayback }
        };
        // SAFETY: `this` is the object in its constructor. The children are made as its children, as the C++ class makes its objects.
        let (members, queue, suggestions, browser) = unsafe {
            (
                make_group_members_model(this),
                make_group_queue_model(this),
                make_group_suggestions_model(this),
                make_group_browser(this),
            )
        };
        let registration = subscribe(
            self.qt_thread(),
            |update| match update {
                Update::Group(state) => Some(Feeds(vec![Feed::State(Box::new(state.clone()))])),
                Update::GroupEvent(event) => Some(Feeds(vec![Feed::Event(event.clone())])),
                _ => None,
            },
            Self::apply_feeds,
        );
        let state = self.as_mut().rust_mut().get_mut();
        state.members = members;
        state.queue = queue;
        state.suggestions = suggestions;
        state.browser = browser;
        state.registration = Some(registration);
    }
}

fn send(command: Command) {
    if let Some(core) = runtime::core() {
        core.send(command);
    }
}

fn core_mode(mode: GroupPlaybackGroupMode) -> GroupMode {
    match mode {
        GroupPlaybackGroupMode::HostControl => GroupMode::HostControl,
        _ => GroupMode::Equal,
    }
}

fn shown_mode(mode: GroupMode) -> GroupPlaybackGroupMode {
    match mode {
        GroupMode::HostControl => GroupPlaybackGroupMode::HostControl,
        GroupMode::Equal => GroupPlaybackGroupMode::Equal,
        // No state has another mode. The placeholder of the enum is the answer for a mode that is not known.
        #[allow(unreachable_patterns)]
        _ => GroupPlaybackGroupMode::NoMode,
    }
}

impl GroupPlayback {
    fn apply_feeds(mut self: Pin<&mut Self>, feeds: Feeds) {
        for feed in feeds.0 {
            match feed {
                Feed::State(state) => self.as_mut().apply_state(*state),
                Feed::Event(event) => self.as_mut().apply_event(event),
            }
        }
    }

    /// Show the new state and emit the notify signals of the properties that changed.
    fn apply_state(mut self: Pin<&mut Self>, new: GroupState) {
        let changed = changes(&self.rust().state, &new);
        CONTROLS_AT_ONCE.store(!new.in_group || new.can_control, Ordering::Relaxed);
        self.as_mut().rust_mut().get_mut().state = new;
        for change in changed {
            match change {
                Change::InGroup => self.as_mut().in_group_changed(),
                Change::Joining => self.as_mut().joining_changed(),
                Change::Available => self.as_mut().available_changed(),
                Change::Reconnecting => self.as_mut().reconnecting_changed(),
                Change::Role => self.as_mut().role_changed(),
                Change::Mode => self.as_mut().mode_changed(),
                Change::CanControl => self.as_mut().can_control_changed(),
                Change::GroupName => self.as_mut().group_name_changed(),
                Change::JoinKey => self.as_mut().join_key_changed(),
                Change::PlaybackState => self.as_mut().playback_state_changed(),
                Change::Mute => self.as_mut().mute_changed(),
                Change::Members => self.as_mut().members_changed(),
                Change::Suggestions => self.as_mut().suggestions_changed(),
                Change::LatencyOffset => self.as_mut().latency_offset_ms_changed(),
                Change::OtherServerSuspected => self.as_mut().other_server_suspected_changed(),
            }
        }
    }

    /// The events of the core are the signals of the C++ class.
    fn apply_event(mut self: Pin<&mut Self>, event: GroupEvent) {
        match event {
            // The notifier shows the text of this event from `Update::GroupEvent`. The signal `unavailable` is the local refusal
            // (`may_start`), which the notifier connects to. Emitting it here too would show the text twice.
            GroupEvent::Unavailable => {}
            GroupEvent::Reconnected => self.as_mut().reconnected(),
            GroupEvent::MemberJoined(name) => self.as_mut().member_joined(&QString::from(name)),
            GroupEvent::MemberLeft(name) => self.as_mut().member_left(&QString::from(name)),
            GroupEvent::MemberAction {
                member_name,
                action,
            } => {
                let notice = make_notice(&QString::from(member_name), i32::from(action as u8));
                if let Some(notice) = notice.as_ref() {
                    self.as_mut().notice(notice);
                }
            }
            GroupEvent::SuggestionAdded(suggestion) => {
                let value = suggestion_value(&suggestion);
                if let Some(value) = value.as_ref() {
                    self.as_mut().suggestion_added(value);
                }
            }
            GroupEvent::Suggested(count) => {
                self.as_mut()
                    .suggested(i32::try_from(count).unwrap_or(i32::MAX));
            }
            GroupEvent::SuggestionResolved { suggestion, end } => {
                let value = suggestion_value(&suggestion);
                let end = make_suggestion_end(i32::from(end as u8));
                if let (Some(value), Some(end)) = (value.as_ref(), end.as_ref()) {
                    self.as_mut().suggestion_resolved(value, end);
                }
            }
            GroupEvent::CommandRefused {
                reason,
                winner_name,
            } => {
                let reason = make_command_result(i32::from(reason as u8));
                if let Some(reason) = reason.as_ref() {
                    self.as_mut()
                        .command_refused(reason, &QString::from(winner_name));
                }
            }
            GroupEvent::SongSkippedLocally {
                song_id,
                title,
                reason,
            } => self.as_mut().song_skipped_locally(
                &QString::from(song_id),
                &QString::from(title),
                &QString::from(reason),
            ),
            GroupEvent::SessionEnded(reason) => {
                let reason = make_guest_error(error_number(reason));
                if let Some(reason) = reason.as_ref() {
                    self.as_mut().session_ended(reason);
                }
            }
            GroupEvent::JoinFailed(reason) => {
                let reason = make_guest_error(error_number(reason));
                if let Some(reason) = reason.as_ref() {
                    self.as_mut().join_failed(reason);
                }
            }
            GroupEvent::JoinKeyRotated(key) => {
                self.as_mut().join_key_rotated(&QString::from(key));
            }
            GroupEvent::ServerProbeFinished { matched, checked } => {
                self.as_mut().server_probe_finished(
                    i32::try_from(matched).unwrap_or(i32::MAX),
                    i32::try_from(checked).unwrap_or(i32::MAX),
                );
            }
            // The C++ class had no signal for these two events: `host` and `startBrowsing` returned false.
            GroupEvent::HostFailed | GroupEvent::BrowsingUnavailable => {}
        }
    }

    fn in_group_value(&self) -> bool {
        self.rust().state.in_group
    }

    fn joining_value(&self) -> bool {
        self.rust().state.joining
    }

    fn available_value(&self) -> bool {
        self.rust().state.available
    }

    fn reconnecting_value(&self) -> bool {
        self.rust().state.reconnecting
    }

    fn can_control_value(&self) -> bool {
        self.rust().state.can_control
    }

    fn other_server_suspected_value(&self) -> bool {
        self.rust().state.other_server_suspected
    }

    fn role_value(&self) -> GroupPlaybackRole {
        match self.rust().state.role {
            GroupRole::Host => GroupPlaybackRole::Host,
            GroupRole::Member => GroupPlaybackRole::Member,
            GroupRole::None => GroupPlaybackRole::None,
        }
    }

    fn mode_value(&self) -> GroupPlaybackGroupMode {
        shown_mode(self.rust().state.mode)
    }

    fn group_name_value(&self) -> QString {
        QString::from(self.rust().state.group_name.as_str())
    }

    fn join_key_value(&self) -> QString {
        QString::from(self.rust().state.join_key.as_str())
    }

    fn shuffle_value(&self) -> bool {
        self.rust().state.shuffle
    }

    fn repeat_value(&self) -> GroupPlaybackRepeatMode {
        match self.rust().state.repeat {
            RepeatMode::All => GroupPlaybackRepeatMode::All,
            RepeatMode::One => GroupPlaybackRepeatMode::One,
            RepeatMode::Off => GroupPlaybackRepeatMode::Off,
        }
    }

    fn mute_value(&self) -> bool {
        self.rust().state.muted
    }

    /// Mute the output of this device. The object shows the new value at once, and the core gets the command.
    fn set_mute(mut self: Pin<&mut Self>, muted: bool) {
        if mute_changed(self.rust().state.muted, muted) {
            self.as_mut().rust_mut().get_mut().state.muted = muted;
            send(Command::GroupSetMute(muted));
            self.mute_changed();
        }
    }

    fn member_count_value(&self) -> i32 {
        i32::try_from(self.rust().state.members.len()).unwrap_or(i32::MAX)
    }

    fn suggestion_count_value(&self) -> i32 {
        i32::try_from(self.rust().state.suggestions.len()).unwrap_or(i32::MAX)
    }

    fn latency_offset_ms_value(&self) -> i32 {
        self.rust().state.latency_offset_ms
    }

    /// Set the offset of the audio device. A value out of range gives the nearest limit.
    fn set_latency_offset_ms(mut self: Pin<&mut Self>, offset_ms: i32) {
        let offset_ms = clamp_latency_offset(offset_ms);
        if offset_ms != self.rust().state.latency_offset_ms {
            self.as_mut().rust_mut().get_mut().state.latency_offset_ms = offset_ms;
            send(Command::GroupSetLatencyOffset(offset_ms));
            self.latency_offset_ms_changed();
        }
    }

    fn min_latency_offset_ms_value(&self) -> i32 {
        MIN_LATENCY_OFFSET_MS
    }

    fn max_latency_offset_ms_value(&self) -> i32 {
        MAX_LATENCY_OFFSET_MS
    }

    fn is_host(&self) -> bool {
        self.rust().state.role == GroupRole::Host
    }

    fn port(&self) -> u16 {
        self.rust().state.port
    }

    fn start_browsing(self: Pin<&mut Self>) -> bool {
        send(Command::GroupStartBrowsing);
        true
    }

    fn stop_browsing(self: Pin<&mut Self>) {
        send(Command::GroupStopBrowsing);
    }

    fn host_group(
        self: Pin<&mut Self>,
        group_name: &QString,
        display_name: &QString,
        mode: GroupPlaybackGroupMode,
    ) -> bool {
        self.host_group_at_port(group_name, display_name, mode, 0)
    }

    fn host_group_at_port(
        mut self: Pin<&mut Self>,
        group_name: &QString,
        display_name: &QString,
        mode: GroupPlaybackGroupMode,
        port: u16,
    ) -> bool {
        if !self.as_mut().may_start() {
            return false;
        }
        send(Command::GroupHost {
            group_name: group_name.to_string(),
            display_name: display_name.to_string(),
            mode: core_mode(mode),
            port,
        });
        true
    }

    fn join(mut self: Pin<&mut Self>, address: &QString, port: u16, key: &QString, name: &QString) {
        if self.as_mut().may_start() {
            send(Command::GroupJoin {
                address: address.to_string(),
                port,
                key: key.to_string(),
                name: name.to_string(),
            });
        }
    }

    /// A start or a join is possible when the device is in no group and joins none. Without the group (offline mode) the object tells it.
    fn may_start(mut self: Pin<&mut Self>) -> bool {
        let state = &self.rust().state;
        if state.in_group || state.joining {
            return false;
        }
        if !state.available {
            self.as_mut().unavailable();
            return false;
        }
        true
    }

    fn is_valid_join_key(&self, text: &QString) -> bool {
        is_valid_join_key(&text.to_string())
    }

    fn leave(self: Pin<&mut Self>) {
        send(Command::GroupLeave);
    }

    fn set_mode(self: Pin<&mut Self>, mode: GroupPlaybackGroupMode) {
        send(Command::GroupSetMode(core_mode(mode)));
    }

    /// Remove a member. Only the host can, and not itself.
    fn kick(self: Pin<&mut Self>, member_id: u32) {
        if self.rust().state.role == GroupRole::Host && member_id != 0 {
            send(Command::GroupKick { member_id });
        }
    }

    fn remove(self: Pin<&mut Self>, item_id: u64) {
        send(Command::GroupRemove { item_id });
    }

    fn move_item(self: Pin<&mut Self>, item_id: u64, after_item_id: u64) {
        send(Command::GroupMove {
            item_id,
            after_item_id,
        });
    }

    fn play_item(self: Pin<&mut Self>, item_id: u64) {
        send(Command::GroupPlayItem { item_id });
    }

    fn next(self: Pin<&mut Self>) {
        send(Command::Next);
    }

    fn previous(self: Pin<&mut Self>) {
        send(Command::Previous);
    }

    fn clear(self: Pin<&mut Self>) {
        send(Command::GroupClear);
    }

    fn accept(self: Pin<&mut Self>, suggestion_id: u64, at_end: bool) {
        send(Command::GroupAccept {
            suggestion_id,
            at_end,
        });
    }

    fn reject(self: Pin<&mut Self>, suggestion_id: u64) {
        send(Command::GroupReject { suggestion_id });
    }

    fn withdraw(self: Pin<&mut Self>, suggestion_id: u64) {
        send(Command::GroupWithdraw { suggestion_id });
    }

    fn suggests_other_server(&self, matched: i32, checked: i32) -> bool {
        suggests_other_server(matched, checked)
    }
}

/// The C++ value of a suggestion of the core.
fn suggestion_value(
    suggestion: &araeplay_core::GroupSuggestion,
) -> cxx::UniquePtr<ffi::Suggestion> {
    make_suggestion(
        suggestion.suggestion_id,
        suggestion.member_id,
        &QString::from(suggestion.member_name.as_str()),
        &QString::from(suggestion.song.song_id.as_str()),
        &QString::from(suggestion.song.title.as_str()),
        &QString::from(suggestion.song.artist.as_str()),
        &QString::from(suggestion.song.album.as_str()),
    )
}

/// The number of a reason of the group, as the C++ enum `GroupGuestTransport::Error` has it.
fn error_number(reason: araeplay_core::GroupError) -> i32 {
    araeplay_desktop_logic::group_notifier::error_number(reason)
}
