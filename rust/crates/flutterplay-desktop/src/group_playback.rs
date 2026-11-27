//! `GroupPlayback`, the object of the group for the UI. It is the Rust port of the C++ class `GroupPlayback` (`src/group/groupplayback.h`)
//! as the QML pages see it. The group itself lives in the core: this object shows its state and sends the commands. The rules are in
//! `flutterplay_desktop_logic::group_playback`.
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
//! NAMES. The C++ class `GroupPlayback` is still in the program until the cutover ends, so this class is in the namespace `Flutterplay::Rust`.
//! The enums are `GroupPlaybackRole`, `GroupPlaybackGroupMode`, and `GroupPlaybackRepeatMode`; QML sees `Role` through the shim
//! `GroupPlaybackEnums`, and the contract gives the bare names.

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QString, QVariant};
use flutterplay_core::{Command, CommandId, GroupEvent, GroupMode, GroupRole, GroupState, Update};
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_desktop_logic::group_playback::{
    Change, MAX_LATENCY_OFFSET_MS, MIN_LATENCY_OFFSET_MS, changes, clamp_latency_offset,
    display_address, is_valid_join_key, mute_changed, suggests_other_server,
};
use flutterplay_desktop_logic::sent::{SentCommand, ack_sent, apply_core_value};
use flutterplay_queue::RepeatMode;

use ffi::{
    GroupBrowser, GroupMembersModel, GroupNotifier, GroupPlaybackGroupMode,
    GroupPlaybackRepeatMode, GroupPlaybackRole, OfflineMode, QAbstractItemModel,
    group_members_model_of, make_command_result, make_group_browser, make_group_members_model,
    make_group_queue_model, make_group_suggestions_model, make_guest_error, make_notice,
    make_suggestion, make_suggestion_end,
};

use crate::backend::OfflineMode as OfflineModeRust;
use crate::group_members_model::GroupMembersModel as GroupMembersModelRust;
use crate::group_notifier::GroupNotifier as GroupNotifierRust;
use crate::qt_support::dispatcher::subscribe;
use crate::runtime;

#[cxx_qt::bridge]
pub(crate) mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!(<QtCore/QAbstractItemModel>);
        type QAbstractItemModel;
    }

    // The browser of the groups on the network (a Rust list model).
    unsafe extern "C++" {
        include!("flutterplay_desktop/src/group_browser.cxxqt.h");
        #[namespace = "Flutterplay::Rust"]
        type GroupBrowser;
    }

    // The objects that the group shows at once, as the C++ class does: the members model, the notifier, and the offline mode of the
    // backend. The group keeps a pointer to each one.
    unsafe extern "C++" {
        include!("flutterplay_desktop/src/group_members_model.cxxqt.h");
        #[namespace = "Flutterplay::Rust"]
        type GroupMembersModel;
        include!("flutterplay_desktop/src/group_notifier.cxxqt.h");
        #[namespace = "Flutterplay::Rust"]
        type GroupNotifier;
        include!("flutterplay_desktop/src/backend.cxxqt.h");
        #[namespace = "Flutterplay::Rust"]
        type OfflineMode;
    }

    // The types of the signals that come from the group headers (src/ui/shim/groupmeta.h).
    unsafe extern "C++" {
        include!("ui/shim/groupmeta.h");
        #[namespace = "Flutterplay"]
        type Notice;
        #[namespace = "Flutterplay"]
        type Suggestion;
        #[namespace = "Flutterplay"]
        type CommandResult;
        #[namespace = "Flutterplay"]
        type SuggestionEnd;
        #[namespace = "Flutterplay::Shim"]
        type GuestError;
    }

    #[namespace = "Flutterplay::Shim"]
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
    #[namespace = "Flutterplay::Shim"]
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
        #[rust_name = "group_members_model_of"]
        unsafe fn groupMembersModelOf(model: *mut QAbstractItemModel) -> *mut GroupMembersModel;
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
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(bool, in_group, READ = in_group_value, NOTIFY = in_group_changed)]
        #[qproperty(bool, joining, READ = joining_value, NOTIFY = joining_changed)]
        #[qproperty(bool, available, READ = available_value, NOTIFY = available_changed)]
        #[qproperty(bool, reconnecting, READ = reconnecting_value, NOTIFY = reconnecting_changed)]
        #[qproperty(GroupPlaybackRole, role, READ = role_value, NOTIFY = role_changed)]
        #[qproperty(GroupPlaybackGroupMode, mode, READ = mode_value, NOTIFY = mode_changed)]
        #[qproperty(bool, can_control, READ = can_control_value, NOTIFY = can_control_changed)]
        #[qproperty(QString, group_name, READ = group_name_value, NOTIFY = group_name_changed)]
        #[qproperty(QString, join_key, READ = join_key_value, NOTIFY = join_key_changed)]
        #[qproperty(u16, port, READ = port, NOTIFY = port_changed)]
        #[qproperty(QString, host_address, READ = host_address_value, NOTIFY = host_address_changed)]
        #[qproperty(QString, display_address, READ = display_address_value, NOTIFY = display_address_changed)]
        #[qproperty(bool, shuffle, READ = shuffle_value, NOTIFY = playback_state_changed)]
        #[qproperty(GroupPlaybackRepeatMode, repeat, READ = repeat_value, NOTIFY = playback_state_changed)]
        #[qproperty(bool, mute, READ = mute_value, WRITE = set_mute, NOTIFY = mute_changed)]
        #[qproperty(i32, member_count, READ = member_count_value, NOTIFY = members_changed)]
        #[qproperty(i32, suggestion_count, READ = suggestion_count_value, NOTIFY = suggestions_changed)]
        #[qproperty(i32, latency_offset_ms, READ = latency_offset_ms_value, WRITE = set_latency_offset_ms, NOTIFY = latency_offset_ms_changed)]
        #[qproperty(bool, other_server_suspected, READ = other_server_suspected_value, NOTIFY = other_server_suspected_changed)]
        #[qproperty(i32, min_latency_offset_ms, READ = min_latency_offset_ms_value, CONSTANT)]
        #[qproperty(i32, max_latency_offset_ms, READ = max_latency_offset_ms_value, CONSTANT)]
        #[qproperty(*mut QAbstractItemModel, members, READ, CONSTANT)]
        #[qproperty(*mut QAbstractItemModel, queue, READ, CONSTANT)]
        #[qproperty(*mut QAbstractItemModel, suggestions, READ, CONSTANT)]
        #[qproperty(*mut GroupBrowser, browser, READ, CONSTANT)]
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
        fn port_changed(self: Pin<&mut GroupPlayback>);
        #[qsignal]
        fn host_address_changed(self: Pin<&mut GroupPlayback>);
        #[qsignal]
        fn display_address_changed(self: Pin<&mut GroupPlayback>);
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
        fn host_address_value(self: &GroupPlayback) -> QString;
        fn display_address_value(self: &GroupPlayback) -> QString;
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
        /// The name of the first member of the group, or empty. The members model follows the state a turn later, so the test reads this.
        fn first_member_name(self: &GroupPlayback) -> QString;
        /// Put a song at the end of the queue of the group. A member in mode 2 makes a suggestion of it. Plain, not an invokable: the C++
        /// contract has `add` as a plain method, and the C++ glue and the tests call it.
        fn add(self: Pin<&mut GroupPlayback>, song: &QVariant);
        /// Suggest a song (mode 2). Plain, not an invokable, as the C++ contract has it.
        fn suggest(self: Pin<&mut GroupPlayback>, song: &QVariant);
        /// Link the offline mode of the backend. The group tells it at once when the device enters or leaves a group, so the offline
        /// mode refuses at once. Plain, not an invokable. The owner calls it once after both objects exist.
        ///
        /// # Safety
        /// `offline` must be null or point at a live `OfflineMode` until the group is destroyed.
        unsafe fn link_offline_mode(self: Pin<&mut GroupPlayback>, offline: *mut OfflineMode);
        /// Link the notifier. A local refusal shows its message at once, as the C++ class emits its signal. Plain, not an invokable.
        ///
        /// # Safety
        /// `notifier` must be null or point at a live `GroupNotifier` until the group is destroyed.
        unsafe fn link_group_notifier(self: Pin<&mut GroupPlayback>, notifier: *mut GroupNotifier);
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
    CommandDone(CommandId),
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
    core_muted: bool,
    core_latency_offset_ms: i32,
    core_mode: GroupMode,
    mute_sent: Vec<SentCommand<bool>>,
    offset_sent: Vec<SentCommand<i32>>,
    mode_sent: Vec<SentCommand<GroupMode>>,
    members: *mut QAbstractItemModel,
    queue: *mut QAbstractItemModel,
    suggestions: *mut QAbstractItemModel,
    browser: *mut GroupBrowser,
    /// The members model as its own type. It shows the members when this object shows them.
    members_model: *mut GroupMembersModel,
    /// The offline mode of the backend. Null until it is linked.
    offline: *mut OfflineMode,
    /// The notifier of the group. Null until it is linked.
    notifier: *mut GroupNotifier,
    registration: Option<Registration>,
}

impl Default for GroupPlaybackRust {
    fn default() -> Self {
        let initial = GroupState::default();
        Self {
            core_muted: initial.muted,
            core_latency_offset_ms: initial.latency_offset_ms,
            core_mode: initial.mode,
            state: initial,
            mute_sent: Vec::new(),
            offset_sent: Vec::new(),
            mode_sent: Vec::new(),
            members: std::ptr::null_mut(),
            queue: std::ptr::null_mut(),
            suggestions: std::ptr::null_mut(),
            browser: std::ptr::null_mut(),
            members_model: std::ptr::null_mut(),
            offline: std::ptr::null_mut(),
            notifier: std::ptr::null_mut(),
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
                Update::CommandDone(id) => Some(Feeds(vec![Feed::CommandDone(*id)])),
                _ => None,
            },
            Self::apply_feeds,
        );
        // SAFETY: `members` is the model that the shim made above. The shim returns null when it is not a members model.
        let members_model = unsafe { group_members_model_of(members) };
        let state = self.as_mut().rust_mut().get_mut();
        state.members = members;
        state.members_model = members_model;
        state.queue = queue;
        state.suggestions = suggestions;
        state.browser = browser;
        state.registration = Some(registration);
        // The state of the group may be known to the core already, so ask for it again.
        send(Command::GroupResend);
    }
}

fn send(command: Command) -> Option<CommandId> {
    runtime::core().map(|core| core.send(command))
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
    /// True when this device is in a group.
    pub(crate) fn in_group(&self) -> bool {
        self.rust().state.in_group
    }

    /// True when the queue and the controller may change at once: outside a group, or in a group where this device may control.
    pub(crate) fn controls_at_once(&self) -> bool {
        let state = &self.rust().state;
        !state.in_group || state.can_control
    }

    fn apply_feeds(mut self: Pin<&mut Self>, feeds: Feeds) {
        for feed in feeds.0 {
            match feed {
                Feed::State(state) => self.as_mut().apply_state(*state),
                Feed::Event(event) => self.as_mut().apply_event(event),
                Feed::CommandDone(done_id) => self.as_mut().apply_command_done(done_id),
            }
        }
    }

    /// Show the new state and emit the notify signals of the properties that changed.
    fn apply_state(mut self: Pin<&mut Self>, mut new: GroupState) {
        {
            let rust = self.as_mut().rust_mut().get_mut();
            let mut shown_muted = rust.state.muted;
            let mut shown_offset = rust.state.latency_offset_ms;
            let mut shown_mode = rust.state.mode;
            apply_core_value(
                &mut rust.mute_sent,
                &mut shown_muted,
                &mut rust.core_muted,
                new.muted,
            );
            apply_core_value(
                &mut rust.offset_sent,
                &mut shown_offset,
                &mut rust.core_latency_offset_ms,
                new.latency_offset_ms,
            );
            apply_core_value(
                &mut rust.mode_sent,
                &mut shown_mode,
                &mut rust.core_mode,
                new.mode,
            );
            new.muted = shown_muted;
            new.latency_offset_ms = shown_offset;
            new.mode = shown_mode;
        }
        let changed = changes(&self.rust().state, &new);
        self.as_mut().rust_mut().get_mut().state = new;
        self.show_at_once();
        let mut address_changed = false;
        for change in changed {
            match change {
                Change::InGroup => {
                    address_changed = true;
                    self.as_mut().in_group_changed();
                }
                Change::Joining => self.as_mut().joining_changed(),
                Change::Available => self.as_mut().available_changed(),
                Change::Reconnecting => self.as_mut().reconnecting_changed(),
                Change::Role => {
                    address_changed = true;
                    self.as_mut().role_changed();
                }
                Change::Mode => self.as_mut().mode_changed(),
                Change::CanControl => self.as_mut().can_control_changed(),
                Change::GroupName => self.as_mut().group_name_changed(),
                Change::JoinKey => self.as_mut().join_key_changed(),
                Change::Port => {
                    address_changed = true;
                    self.as_mut().port_changed();
                }
                Change::HostAddress => {
                    address_changed = true;
                    self.as_mut().host_address_changed();
                }
                Change::PlaybackState => self.as_mut().playback_state_changed(),
                Change::Mute => self.as_mut().mute_changed(),
                Change::Members => self.as_mut().members_changed(),
                Change::Suggestions => self.as_mut().suggestions_changed(),
                Change::LatencyOffset => self.as_mut().latency_offset_ms_changed(),
                Change::OtherServerSuspected => self.as_mut().other_server_suspected_changed(),
            }
        }
        if address_changed {
            self.as_mut().display_address_changed();
        }
    }

    fn apply_command_done(mut self: Pin<&mut Self>, done_id: CommandId) {
        let (mute_changed, offset_changed, mode_changed) = {
            let rust = self.as_mut().rust_mut().get_mut();
            let before_muted = rust.state.muted;
            let before_offset = rust.state.latency_offset_ms;
            let before_mode = rust.state.mode;
            ack_sent(
                &mut rust.mute_sent,
                &mut rust.state.muted,
                rust.core_muted,
                done_id,
            );
            ack_sent(
                &mut rust.offset_sent,
                &mut rust.state.latency_offset_ms,
                rust.core_latency_offset_ms,
                done_id,
            );
            ack_sent(
                &mut rust.mode_sent,
                &mut rust.state.mode,
                rust.core_mode,
                done_id,
            );
            (
                rust.state.muted != before_muted,
                rust.state.latency_offset_ms != before_offset,
                rust.state.mode != before_mode,
            )
        };
        if mode_changed {
            self.as_mut().mode_changed();
        }
        if mute_changed {
            self.as_mut().mute_changed();
        }
        if offset_changed {
            self.as_mut().latency_offset_ms_changed();
        }
    }

    /// The events of the core are the signals of the C++ class.
    fn apply_event(mut self: Pin<&mut Self>, event: GroupEvent) {
        match event {
            GroupEvent::Unavailable => self.as_mut().unavailable(),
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

    fn host_address_value(&self) -> QString {
        QString::from(self.rust().state.host_address.as_deref().unwrap_or(""))
    }

    fn display_address_value(&self) -> QString {
        let state = &self.rust().state;
        let local_ip = if state.in_group && state.role == GroupRole::Host && state.port > 0 {
            local_ipv4_address()
        } else {
            None
        };
        QString::from(display_address(state, local_ip.as_deref()).as_str())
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
            let id = send(Command::GroupSetMute(muted));
            let rust = self.as_mut().rust_mut().get_mut();
            rust.state.muted = muted;
            rust.mute_sent.push(SentCommand::new(id, muted));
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
            let id = send(Command::GroupSetLatencyOffset(offset_ms));
            let rust = self.as_mut().rust_mut().get_mut();
            rust.state.latency_offset_ms = offset_ms;
            rust.offset_sent.push(SentCommand::new(id, offset_ms));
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

    fn first_member_name(&self) -> QString {
        self.rust()
            .state
            .members
            .first()
            .map_or_else(QString::default, |member| {
                QString::from(member.name.as_str())
            })
    }

    fn add(self: Pin<&mut Self>, song: &QVariant) {
        if crate::playback::ffi::is_song(song) {
            send(Command::QueueAppendSongs {
                songs: vec![crate::playback::song_of(song)],
            });
        }
    }

    fn suggest(self: Pin<&mut Self>, song: &QVariant) {
        if crate::playback::ffi::is_song(song) {
            send(Command::GroupSuggest {
                song: Box::new(crate::playback::song_of(song)),
            });
        }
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
        // The answer comes at once, as the C++ class gives it. The state of the new group comes with the answer.
        // Without a core (an object of a test), the start is only requested, as before. The state comes from the feed of the test.
        let Some(core) = runtime::core() else {
            return true;
        };
        let Some(state) = core.host_group_now(
            &group_name.to_string(),
            &display_name.to_string(),
            core_mode(mode),
            port,
        ) else {
            return false;
        };
        self.as_mut().apply_state(state);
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

    /// Give the state to the parts that must show it at once. The dispatcher delivers the same state a turn later, so the parts
    /// do not wait for it. The members model shows the members. The offline mode takes the group flag, so it refuses the offline
    /// choice at once.
    fn show_at_once(&self) {
        let state = &self.rust().state;
        let (members_model, offline) = (self.rust().members_model, self.rust().offline);
        if !members_model.is_null() {
            // SAFETY: the group owns the members model as its child, so the model lives as long as this object.
            let members_model =
                unsafe { Pin::new_unchecked(&mut *(members_model as *mut GroupMembersModelRust)) };
            members_model.show_state(state);
        }
        if !offline.is_null() {
            // SAFETY: the owner of the offline mode keeps it alive until this object is destroyed (see `link_offline_mode`).
            let offline = unsafe { Pin::new_unchecked(&mut *(offline as *mut OfflineModeRust)) };
            offline.set_group_active(state.in_group || state.joining);
        }
    }

    /// Set the link to the offline mode of the backend.
    ///
    /// # Safety
    /// See the declaration in the bridge.
    unsafe fn link_offline_mode(mut self: Pin<&mut Self>, offline: *mut OfflineMode) {
        self.as_mut().rust_mut().get_mut().offline = offline;
    }

    /// Set the link to the notifier of the group.
    ///
    /// # Safety
    /// See the declaration in the bridge.
    unsafe fn link_group_notifier(mut self: Pin<&mut Self>, notifier: *mut GroupNotifier) {
        self.as_mut().rust_mut().get_mut().notifier = notifier;
    }

    /// A start or a join is possible when the device is in no group and joins none. Without the group (offline mode) the object tells it,
    /// with the signal `unavailable` and the message of the notifier.
    fn may_start(mut self: Pin<&mut Self>) -> bool {
        let state = &self.rust().state;
        if state.in_group || state.joining {
            return false;
        }
        if !state.available {
            self.as_mut().unavailable();
            let notifier = self.rust().notifier;
            if !notifier.is_null() {
                // SAFETY: the owner of the notifier keeps it alive until this object is destroyed (see `link_group_notifier`).
                let notifier =
                    unsafe { Pin::new_unchecked(&mut *(notifier as *mut GroupNotifierRust)) };
                notifier.show_unavailable();
            }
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

    fn set_mode(mut self: Pin<&mut Self>, mode: GroupPlaybackGroupMode) {
        let mode = core_mode(mode);
        let id = send(Command::GroupSetMode(mode));
        if self.rust().state.role == GroupRole::Host && self.rust().state.mode != mode {
            let rust = self.as_mut().rust_mut().get_mut();
            rust.state.mode = mode;
            rust.mode_sent.push(SentCommand::new(id, mode));
            self.mode_changed();
        }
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
    suggestion: &flutterplay_core::GroupSuggestion,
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
fn error_number(reason: flutterplay_core::GroupError) -> i32 {
    flutterplay_desktop_logic::group_notifier::error_number(reason)
}

/// Resolve the local LAN IPv4 address via a non-loopback UDP route lookup.
fn local_ipv4_address() -> Option<String> {
    use std::net::{IpAddr, UdpSocket};
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    let ip = socket.local_addr().ok()?.ip();
    match ip {
        IpAddr::V4(v4) if !v4.is_loopback() && !v4.is_unspecified() => Some(v4.to_string()),
        _ => None,
    }
}
