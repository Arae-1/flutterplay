//! `GroupNotifier`, the object that shows the events of a group to the user. It is the Rust port of the C++ class `GroupNotifier`
//! (`src/ui/glue/groupnotifier.h`). The rules are in `flutterplay_desktop_logic::group_notifier`, where the table of the ways is.
//!
//! The object takes the updates of the core (`Update::Group` and `Update::GroupEvent`). When a window of the application is active, a
//! message is a short message in the window (the signal `message`). When no window is active, it sends a desktop notification via
//! `FreedesktopNotifier` or a test `NotificationSender*`. The texts are in the shim `ui/shim/grouptexts.cpp`.
//!
//! The option "Notify about group events" comes through `set_notify_group_events`. By default the object checks window focus via
//! `SharedWindow`, and tests can inject a `WindowState` pointer with `set_window_state`.
//!
//! NAMES. The C++ class `GroupNotifier` is still in the program until the cutover ends, so this class is in the namespace
//! `Flutterplay::Rust`.

use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use flutterplay_core::{GroupEvent, GroupState, Update};
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_desktop_logic::group_notifier::{
    Action, Expired, Kind, Limiter, Reported, Rules, Text,
};
use flutterplay_platform::{Notification, NotificationKind, Notifier as PlatformNotifier};
use flutterplay_platform_linux::notify::WindowActivitySource;

use ffi::{
    NotificationSender, WindowState, group_cannot_play_here_text, group_error_text,
    group_member_joined_text, group_member_left_text, group_mode_switched_text,
    group_more_events_text, group_notice_text, group_notification_title, group_reconnected_text,
    group_refusal_text, group_suggested_text, group_suggestion_accepted_text,
    group_suggestion_added_text, group_suggestion_rejected_text, group_unavailable_text,
};

use crate::notifier::{SharedSender, SharedWindow, default_image_dir};
use crate::qt_support::dispatcher::subscribe;

#[cxx_qt::bridge]
pub(crate) mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    // Test interfaces of the C++ shim. The tests own the objects.
    #[namespace = "Flutterplay"]
    unsafe extern "C++" {
        include!("ui/shim/notificationsender.h");
        type NotificationSender;
        include!("ui/shim/windowstate.h");
        type WindowState;
    }

    // The texts (src/ui/shim/grouptexts.h).
    #[namespace = "Flutterplay::Shim"]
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
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(bool, join_dialog_open, READ = join_dialog_open_value, WRITE = set_join_dialog_open, NOTIFY = join_dialog_open_changed)]
        type GroupNotifier = super::GroupNotifierRust;

        /// A short message for the window.
        #[qsignal]
        fn message(self: Pin<&mut GroupNotifier>, text: &QString);
        #[qsignal]
        fn join_dialog_open_changed(self: Pin<&mut GroupNotifier>);

        fn join_dialog_open_value(self: &GroupNotifier) -> bool;
        fn set_join_dialog_open(self: Pin<&mut GroupNotifier>, open: bool);

        /// Connect to the session bus and start the D-Bus notifier. Return false on error.
        fn start(self: Pin<&mut GroupNotifier>) -> bool;
        /// Connect to a specific D-Bus address and start the D-Bus notifier. A test uses this.
        fn start_on_address(self: Pin<&mut GroupNotifier>, address: &QString) -> bool;
        /// Return the error text from the last failed `start` call, or an empty text on success.
        fn error_message(self: &GroupNotifier) -> QString;

        /// Set a test NotificationSender pointer. The caller owns the sender.
        unsafe fn set_sender(self: Pin<&mut GroupNotifier>, sender: *mut NotificationSender);
        /// Set a test WindowState pointer. The caller owns the window state.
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
    sender: Arc<SharedSender>,
    window: Arc<SharedWindow>,
    error_message: QString,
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
            sender: Arc::new(SharedSender::new()),
            window: Arc::new(SharedWindow::new()),
            error_message: QString::default(),
            registration: None,
        }
    }
}

fn notification_kind(kind: Kind) -> NotificationKind {
    match kind {
        Kind::Member => NotificationKind::GroupMember,
        Kind::Suggestion => NotificationKind::GroupSuggestion,
        Kind::Notice => NotificationKind::GroupNotice,
        Kind::Error => NotificationKind::GroupError,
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

    fn start(self: Pin<&mut Self>) -> bool {
        self.start_with_address(None)
    }

    fn start_on_address(self: Pin<&mut Self>, address: &QString) -> bool {
        let text = address.to_string();
        self.start_with_address(Some(&text))
    }

    fn start_with_address(mut self: Pin<&mut Self>, address: Option<&str>) -> bool {
        match self.rust().sender.start(address, default_image_dir()) {
            Ok(()) => {
                self.as_mut().rust_mut().get_mut().error_message = QString::default();
                true
            }
            Err(error) => {
                self.as_mut().rust_mut().get_mut().error_message = QString::from(error.as_str());
                false
            }
        }
    }

    fn error_message(&self) -> QString {
        self.rust().error_message.clone()
    }

    fn deliver(self: Pin<&mut Self>, kind: Kind, text: &QString) {
        if self.rust().window.is_active() {
            self.show_in_window(text);
        } else {
            self.send(kind, text);
        }
    }

    fn send(self: Pin<&mut Self>, kind: Kind, text: &QString) {
        self.rust().sender.notify(Notification {
            kind: notification_kind(kind),
            title: group_notification_title().to_string(),
            body: text.to_string(),
            image_bytes: None,
        });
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

    unsafe fn set_sender(self: Pin<&mut Self>, sender: *mut NotificationSender) {
        self.rust().sender.set_qt_sender(sender.cast());
    }

    unsafe fn set_window_state(self: Pin<&mut Self>, window: *const WindowState) {
        self.rust().window.set_window_state(window.cast());
    }

    fn set_notify_group_events(mut self: Pin<&mut Self>, enabled: bool) {
        self.as_mut().rust_mut().get_mut().notify_group_events = enabled;
    }

    fn set_interval(mut self: Pin<&mut Self>, milliseconds: i32) {
        self.as_mut().rust_mut().get_mut().interval_ms = milliseconds;
    }
}
