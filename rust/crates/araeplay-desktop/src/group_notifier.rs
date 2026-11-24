//! `GroupNotifier`, the object that shows the events of a group to the user. It is the Rust port of the C++ class `GroupNotifier`
//! (`src/ui/glue/groupnotifier.h`). The rules are in `araeplay_desktop_logic::group_notifier`, where the table of the ways is.
//!
//! The object takes the updates of the core (`Update::Group` and `Update::GroupEvent`). When a window of the application is active, a
//! message is a short message in the window (the signal `message`). When no window is active, it is a desktop notification, which the
//! C++ sender shows (`NotificationSender`). The texts are in the shim `ui/shim/grouptexts.cpp`.
//!
//! The option "Notify about group events" comes through `set_notify_group_events`. The window state comes as a pointer to the C++
//! interface `WindowState`, which the object asks when a message goes out. The object does not own the sender and the window state.
//!
//! NAMES. The C++ class `GroupNotifier` is still in the program until the cutover ends, so this class is in the namespace
//! `Araeplay::Rust`.

use std::pin::Pin;
use std::time::Duration;

use araeplay_core::{GroupEvent, GroupState, Update};
use araeplay_desktop_logic::dispatcher::{Delta, Registration};
use araeplay_desktop_logic::group_notifier::{
    Action, Expired, Kind, Limiter, Reported, Rules, Text,
};
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;

use ffi::{
    NotificationSender, WindowState, group_cannot_play_here_text, group_error_text,
    group_member_joined_text, group_member_left_text, group_mode_switched_text,
    group_more_events_text, group_notice_text, group_notification_send, group_notification_title,
    group_reconnected_text, group_refusal_text, group_suggested_text,
    group_suggestion_accepted_text, group_suggestion_added_text, group_suggestion_rejected_text,
    group_unavailable_text, group_window_is_active,
};

use crate::qt_support::dispatcher::subscribe;

#[cxx_qt::bridge]
pub(crate) mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    // The C++ interfaces of the glue. The application and the tests own the objects.
    #[namespace = "Araeplay"]
    unsafe extern "C++" {
        include!("ui/glue/notificationsender.h");
        type NotificationSender;
        include!("ui/glue/windowstate.h");
        type WindowState;
    }

    // The texts and the sender call (src/ui/shim/grouptexts.h).
    #[namespace = "Araeplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/grouptexts.h");
        #[rust_name = "group_member_joined_text"]
        fn groupMemberJoinedText(name: &QString) -> QString;
        #[rust_name = "group_member_left_text"]
        fn groupMemberLeftText(name: &QString) -> QString;
        #[rust_name = "group_suggestion_added_text"]
        fn groupSuggestionAddedText(member_name: &QString, title: &QString) -> QString;
        #[rust_name = "group_suggestion_accepted_text"]
        fn groupSuggestionAcceptedText(title: &QString) -> QString;
        #[rust_name = "group_suggestion_rejected_text"]
        fn groupSuggestionRejectedText(title: &QString) -> QString;
        #[rust_name = "group_notice_text"]
        fn groupNoticeText(action: i32, member_name: &QString) -> QString;
        #[rust_name = "group_mode_switched_text"]
        fn groupModeSwitchedText(mode: i32) -> QString;
        #[rust_name = "group_cannot_play_here_text"]
        fn groupCannotPlayHereText(title: &QString) -> QString;
        #[rust_name = "group_more_events_text"]
        fn groupMoreEventsText(count: i32) -> QString;
        #[rust_name = "group_notification_title"]
        fn groupNotificationTitle() -> QString;
        #[rust_name = "group_reconnected_text"]
        fn groupReconnectedText() -> QString;
        #[rust_name = "group_suggested_text"]
        fn groupSuggestedToGroupText() -> QString;
        #[rust_name = "group_unavailable_text"]
        fn groupUnavailableText() -> QString;
        #[rust_name = "group_error_text"]
        fn groupErrorText(reason: i32) -> QString;
        #[rust_name = "group_refusal_text"]
        fn groupRefusalText(result: i32, winner_name: &QString) -> QString;
        /// Send a notification. `kind` is a value of `NotificationSender::Kind`.
        #[rust_name = "group_notification_send"]
        unsafe fn groupNotificationSend(
            sender: *mut NotificationSender,
            kind: i32,
            title: &QString,
            text: &QString,
        );
        /// The answer of `WindowState::isActive`.
        #[rust_name = "group_window_is_active"]
        unsafe fn groupWindowIsActive(window: *const WindowState) -> bool;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Araeplay::Rust"]
        #[qproperty(bool, join_dialog_open, READ = join_dialog_open_value, WRITE = set_join_dialog_open, NOTIFY = join_dialog_open_changed)]
        type GroupNotifier = super::GroupNotifierRust;

        /// A short message for the window.
        #[qsignal]
        fn message(self: Pin<&mut GroupNotifier>, text: &QString);
        #[qsignal]
        fn join_dialog_open_changed(self: Pin<&mut GroupNotifier>);

        fn join_dialog_open_value(self: &GroupNotifier) -> bool;
        fn set_join_dialog_open(self: Pin<&mut GroupNotifier>, open: bool);

        /// Set the sender of the desktop notifications. The notifier does not own it. Call it once, before the first event.
        unsafe fn set_sender(self: Pin<&mut GroupNotifier>, sender: *mut NotificationSender);
        /// Set the state of the windows. The notifier does not own it. Call it once, before the first event.
        unsafe fn set_window_state(self: Pin<&mut GroupNotifier>, window: *const WindowState);
        /// Turn the events of the option "Notify about group events" on or off.
        fn set_notify_group_events(self: Pin<&mut GroupNotifier>, enabled: bool);
        /// Replace the interval of the rate limit, in milliseconds. A test uses this.
        fn set_interval(self: Pin<&mut GroupNotifier>, milliseconds: i32);
        /// Show a message in the window, whether a window is active or not.
        fn show_in_window(self: Pin<&mut GroupNotifier>, text: &QString);
    }

    impl cxx_qt::Threading for GroupNotifier {}
    impl cxx_qt::Initialize for GroupNotifier {}
}

pub use ffi::GroupNotifier;

/// The length of the interval of the rate limit, in milliseconds (the C++ constant `kIntervalMs`).
pub const INTERVAL_MS: i32 = 1000;

/// What the object takes from the core.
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
pub struct GroupNotifierRust {
    join_dialog_open: bool,
    rules: Rules,
    limiter: Limiter,
    notify_group_events: bool,
    interval_ms: i32,
    sender: *mut NotificationSender,
    window: *const WindowState,
    registration: Option<Registration>,
}

impl Default for GroupNotifierRust {
    fn default() -> Self {
        Self {
            join_dialog_open: false,
            rules: Rules::default(),
            limiter: Limiter::default(),
            notify_group_events: true,
            interval_ms: INTERVAL_MS,
            sender: std::ptr::null_mut(),
            window: std::ptr::null(),
            registration: None,
        }
    }
}

impl cxx_qt::Initialize for GroupNotifier {
    fn initialize(mut self: Pin<&mut Self>) {
        let registration = subscribe(
            self.qt_thread(),
            |update| match update {
                Update::Group(state) => Some(Feeds(vec![Feed::State(Box::new(state.clone()))])),
                Update::GroupEvent(event) => Some(Feeds(vec![Feed::Event(event.clone())])),
                _ => None,
            },
            Self::apply_feeds,
        );
        self.as_mut().rust_mut().get_mut().registration = Some(registration);
    }
}

/// The translated text of a text of the group. Empty for a text that has none.
fn text_of(text: &Text) -> QString {
    match text {
        Text::MemberJoined(name) => group_member_joined_text(&QString::from(name.as_str())),
        Text::MemberLeft(name) => group_member_left_text(&QString::from(name.as_str())),
        Text::SuggestionAdded { member, title } => group_suggestion_added_text(
            &QString::from(member.as_str()),
            &QString::from(title.as_str()),
        ),
        Text::SuggestionAccepted(title) => {
            group_suggestion_accepted_text(&QString::from(title.as_str()))
        }
        Text::SuggestionRejected(title) => {
            group_suggestion_rejected_text(&QString::from(title.as_str()))
        }
        Text::Notice { action, member } => {
            group_notice_text(*action, &QString::from(member.as_str()))
        }
        Text::ModeSwitched(mode) => group_mode_switched_text(*mode),
        Text::CannotPlayHere(title) => group_cannot_play_here_text(&QString::from(title.as_str())),
        Text::Refusal { result, winner } => {
            group_refusal_text(*result, &QString::from(winner.as_str()))
        }
        Text::Unavailable => group_unavailable_text(),
        Text::SuggestedToGroup => group_suggested_text(),
        Text::Reconnected => group_reconnected_text(),
        Text::Error(reason) => group_error_text(*reason),
    }
}

impl GroupNotifier {
    fn apply_feeds(mut self: Pin<&mut Self>, feeds: Feeds) {
        for feed in feeds.0 {
            let join_dialog_open = self.rust().join_dialog_open;
            let actions = {
                let state = self.as_mut().rust_mut().get_mut();
                match feed {
                    Feed::State(group) => state.rules.state(&group),
                    Feed::Event(event) => state.rules.event(&event, join_dialog_open),
                }
            };
            for action in actions {
                self.as_mut().run(action);
            }
        }
    }

    fn run(self: Pin<&mut Self>, action: Action) {
        match action {
            Action::Report(kind, text) => self.report(kind, &text_of(&text)),
            Action::Window(text) => self.show_in_window(&text_of(&text)),
            Action::Error(text) => {
                let text = text_of(&text);
                if !text.is_empty() {
                    self.send(Kind::Error, &text);
                }
            }
        }
    }

    /// An event that the option can turn off. Applies the rate limit and the routing.
    fn report(mut self: Pin<&mut Self>, kind: Kind, text: &QString) {
        if !self.rust().notify_group_events || text.is_empty() {
            return;
        }
        let reported = self
            .as_mut()
            .rust_mut()
            .get_mut()
            .limiter
            .report(kind, &text.to_string());
        if reported == Reported::Deliver {
            self.as_mut().deliver(kind, text);
            self.start_timer(kind);
        }
    }

    /// The interval of a kind ended: the report that waited goes out.
    fn expire(mut self: Pin<&mut Self>, kind: Kind) {
        let expired = self.as_mut().rust_mut().get_mut().limiter.expire(kind);
        let text = match expired {
            Expired::Quiet => return,
            Expired::One(text) => QString::from(text.as_str()),
            Expired::More(count) => group_more_events_text(count),
        };
        self.as_mut().deliver(kind, &text);
        self.start_timer(kind);
    }

    /// Start the interval of a kind. The call `expire` runs on the thread of the object when it ends.
    fn start_timer(self: Pin<&mut Self>, kind: Kind) {
        let thread = self.qt_thread();
        let interval = Duration::from_millis(u64::try_from(self.rust().interval_ms).unwrap_or(0));
        std::thread::spawn(move || {
            std::thread::sleep(interval);
            let _ = thread.queue(move |object| object.expire(kind));
        });
    }

    fn deliver(self: Pin<&mut Self>, kind: Kind, text: &QString) {
        let window = self.rust().window;
        // SAFETY: the owner of the window state keeps it alive for the life of this object (see `set_window_state`).
        let active = !window.is_null() && unsafe { group_window_is_active(window) };
        if active {
            self.show_in_window(text);
        } else {
            self.send(kind, text);
        }
    }

    fn send(self: Pin<&mut Self>, kind: Kind, text: &QString) {
        let sender = self.rust().sender;
        if sender.is_null() {
            return;
        }
        // SAFETY: the owner of the sender keeps it alive for the life of this object (see `set_sender`).
        unsafe {
            group_notification_send(sender, kind.number(), &group_notification_title(), text)
        };
    }

    fn show_in_window(mut self: Pin<&mut Self>, text: &QString) {
        if !text.is_empty() {
            self.as_mut().message(text);
        }
    }

    /// Show the message of a local refusal at once. The group object calls it. A refusal of the core arrives as an event.
    pub(crate) fn show_unavailable(self: Pin<&mut Self>) {
        self.show_in_window(&text_of(&Text::Unavailable));
    }

    fn join_dialog_open_value(&self) -> bool {
        self.rust().join_dialog_open
    }

    fn set_join_dialog_open(mut self: Pin<&mut Self>, open: bool) {
        if self.rust().join_dialog_open != open {
            self.as_mut().rust_mut().get_mut().join_dialog_open = open;
            self.join_dialog_open_changed();
        }
    }

    unsafe fn set_sender(mut self: Pin<&mut Self>, sender: *mut NotificationSender) {
        self.as_mut().rust_mut().get_mut().sender = sender;
    }

    unsafe fn set_window_state(mut self: Pin<&mut Self>, window: *const WindowState) {
        self.as_mut().rust_mut().get_mut().window = window;
    }

    fn set_notify_group_events(mut self: Pin<&mut Self>, enabled: bool) {
        self.as_mut().rust_mut().get_mut().notify_group_events = enabled;
    }

    fn set_interval(mut self: Pin<&mut Self>, milliseconds: i32) {
        self.as_mut().rust_mut().get_mut().interval_ms = milliseconds;
    }
}
