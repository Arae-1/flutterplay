//! `Backend`, the connection of the application to one Navidrome server, and its parts `LibraryService`, `OfflineMode`, and `WriteQueue`.
//! It is the Rust port of the C++ classes `Session`, `LibraryService`, `OfflineMode`, and `WriteQueue`.
//!
//! The core does the work (login, profile, library cache, sync, offline mode, write queue). The objects show the state that the core sends as
//! `Update::Session` and `Update::Offline`, and they send commands. The rules are in `flutterplay_desktop_logic::backend`. This file holds
//! the four bridge types in one cxx-qt bridge, because `Backend` has properties that point at the other three. The Rust structs of the parts
//! are in `library_handle.rs`, `offline_mode.rs`, and `write_queue.rs`.
//!
//! NAMES. The C++ classes of the same names are still in the program until the cutover ends, so the three parts have the namespace
//! `Flutterplay::Rust`. The test `tst_backend` and the contract test normalise `Flutterplay::Rust::` to `Flutterplay::`. The enums have unique
//! names in C++ (`BackendState`, `OfflineModeState`). The shim `src/ui/shim/enums.h` gives QML the bare name `State`.

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QDateTime, QString, QTimeZone};
use flutterplay_core::{Command, SessionState, Update};
use flutterplay_desktop_logic::backend::{
    Changes, SessionDelta, SessionView, Text, changes, format_duration, sync_text,
};
use flutterplay_store::artist_initials;

use crate::library_handle::LibraryServiceRust;
use crate::offline_mode::OfflineModeRust;
use crate::qt_support::dispatcher::subscribe;
use crate::runtime;
use crate::write_queue::WriteQueueRust;

#[cxx_qt::bridge]
pub mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qdatetime.h");
        type QDateTime = cxx_qt_lib::QDateTime;
    }

    // The types of the shim that the signals of the parts name. The signals keep the signatures of the C++ classes.
    #[namespace = "Flutterplay"]
    unsafe extern "C++" {
        include!("ui/shim/apierror.h");
        type ApiError;
        include!("ui/shim/writekind.h");
        type WriteKind;
    }

    // The make of an ApiError from the Rust error (src/ui/shim/backendparts.cpp). The signals of the parts take the C++ ApiError.
    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/backendparts.h");
        /// `kind` is a value of `ApiError::Kind`. Zero is `None`.
        #[rust_name = "make_api_error"]
        fn makeApiError(kind: i32, detail: &QString, code: i32) -> UniquePtr<ApiError>;
    }

    // The enums have unique names in C++. See the comment at the top of the file.
    #[qenum(Backend)]
    enum BackendState {
        NoServer,
        Connecting,
        Ready,
    }

    #[qenum(OfflineMode)]
    enum OfflineModeState {
        Online,
        OfflineManual,
        OfflineAutomatic,
    }

    // The functions of the C++ shim: the translated texts, and the make of the parts (cxx-qt cannot make a QObject from Rust).
    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/texts.h");
        #[rust_name = "translated_text"]
        fn text(id: u8, detail: &QString, number: i32) -> QString;
    }

    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/backendparts.h");
        /// Make the part as a child of `parent`. `parent` shall point at a live `Backend`.
        #[allow(clippy::missing_safety_doc)]
        #[rust_name = "make_library_service"]
        unsafe fn makeLibraryService(parent: *mut Backend) -> *mut LibraryService;
        /// Make the part as a child of `parent`. `parent` shall point at a live `Backend`.
        #[allow(clippy::missing_safety_doc)]
        #[rust_name = "make_offline_mode"]
        unsafe fn makeOfflineMode(parent: *mut Backend) -> *mut OfflineMode;
        /// Make the part as a child of `parent`. `parent` shall point at a live `Backend`.
        #[allow(clippy::missing_safety_doc)]
        #[rust_name = "make_write_queue"]
        unsafe fn makeWriteQueue(parent: *mut Backend) -> *mut WriteQueue;
        /// Process queued Qt events on the main thread when a QCoreApplication exists.
        #[rust_name = "flush_queued_events"]
        fn flushQueuedEvents();
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay"]
        #[qproperty(BackendState, state, READ, NOTIFY = state_changed)]
        #[qproperty(QString, server_url, READ, NOTIFY = profile_changed)]
        #[qproperty(QString, profile_name, READ, NOTIFY = profile_changed)]
        #[qproperty(QString, server_name, READ, NOTIFY = profile_changed)]
        #[qproperty(QString, user_name, READ, NOTIFY = profile_changed)]
        #[qproperty(bool, uses_plain_http, READ, NOTIFY = profile_changed)]
        #[qproperty(bool, awaiting_plain_http_confirmation, READ, NOTIFY = plain_http_confirmation_changed)]
        #[qproperty(QString, error_message, READ, NOTIFY = error_changed)]
        #[qproperty(bool, syncing, READ, NOTIFY = syncing_changed)]
        #[qproperty(QString, sync_status, READ, NOTIFY = sync_status_changed)]
        #[qproperty(f64, sync_progress, READ, NOTIFY = sync_status_changed)]
        #[qproperty(QString, sync_error, READ, NOTIFY = sync_error_changed)]
        #[qproperty(bool, sync_needs_sign_in, READ, NOTIFY = sync_error_changed)]
        #[qproperty(QDateTime, last_sync_time, READ, NOTIFY = last_sync_time_changed)]
        #[qproperty(*mut LibraryService, library, READ = library_of, NOTIFY = library_changed)]
        #[qproperty(*mut OfflineMode, offline_mode, READ = offline_mode_of, CONSTANT)]
        #[qproperty(*mut WriteQueue, write_queue, READ = write_queue_of, NOTIFY = library_changed)]
        type Backend = super::BackendRust;

        /// The library cache of the server. Null until a server is set up.
        fn library_of(self: &Backend) -> *mut LibraryService;
        fn offline_mode_of(self: &Backend) -> *mut OfflineMode;
        /// The queue of the writes. Null when no server is set up.
        fn write_queue_of(self: &Backend) -> *mut WriteQueue;

        #[qsignal]
        fn state_changed(self: Pin<&mut Backend>);
        #[qsignal]
        fn profile_changed(self: Pin<&mut Backend>);
        #[qsignal]
        fn error_changed(self: Pin<&mut Backend>);
        #[qsignal]
        fn plain_http_confirmation_changed(self: Pin<&mut Backend>);
        #[qsignal]
        fn syncing_changed(self: Pin<&mut Backend>);
        #[qsignal]
        fn sync_status_changed(self: Pin<&mut Backend>);
        #[qsignal]
        fn sync_error_changed(self: Pin<&mut Backend>);
        #[qsignal]
        fn library_changed(self: Pin<&mut Backend>);
        /// A sync of the library ended without an error.
        #[qsignal]
        fn sync_finished(self: Pin<&mut Backend>);
        #[qsignal]
        fn last_sync_time_changed(self: Pin<&mut Backend>);

        /// Load the saved profile. The application calls this once after the make of the object. It starts the core.
        #[qinvokable]
        fn start(self: Pin<&mut Backend>);
        /// Test the login and save the profile and the password. The name may be empty. The address may omit the scheme. Then "https" is used.
        #[qinvokable]
        fn connect_to_server(
            self: Pin<&mut Backend>,
            name: &QString,
            url: &QString,
            user_name: &QString,
            password: &QString,
        );
        /// Connect with the waiting attempt and save the confirmation with the profile.
        #[qinvokable]
        fn confirm_plain_http(self: Pin<&mut Backend>);
        /// Drop the waiting attempt.
        #[qinvokable]
        fn cancel_plain_http(self: Pin<&mut Backend>);
        /// True when the address (as typed) leads to a connection without TLS.
        #[qinvokable]
        fn is_plain_http(self: &Backend, url: &QString) -> bool;
        /// Read the library from the server again. Nothing happens in offline mode.
        #[qinvokable]
        fn refresh(self: Pin<&mut Backend>);
        /// The same with the flag: with "force" the sync also reads the albums and songs when the server reports no change.
        #[qinvokable]
        #[cxx_name = "refresh"]
        fn refresh_with(self: Pin<&mut Backend>, force: bool);
        /// Go back to the setup form with the address and user name of the saved profile. The profile and the cache stay.
        #[qinvokable]
        fn sign_in_again(self: Pin<&mut Backend>);
        /// Delete the profile, the saved password, and the cache.
        #[qinvokable]
        fn forget_server(self: Pin<&mut Backend>);
        /// Format a duration as "m:ss" or "h:mm:ss".
        #[qinvokable]
        fn format_duration(self: &Backend, duration_ms: i64) -> QString;
        /// The initials of an artist name for the placeholder of an artist image.
        #[qinvokable]
        fn artist_initials(self: &Backend, name: &QString) -> QString;
    }

    impl cxx_qt::Threading for Backend {}
    impl cxx_qt::Initialize for Backend {}

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        type LibraryService = super::LibraryServiceRust;

        /// The library cache has changed. The models read their lists again.
        #[qsignal]
        fn library_changed(self: Pin<&mut LibraryService>);
    }

    impl cxx_qt::Threading for LibraryService {}
    impl cxx_qt::Initialize for LibraryService {}

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(OfflineModeState, state, READ, NOTIFY = state_changed)]
        #[qproperty(bool, offline, READ, NOTIFY = state_changed)]
        #[qproperty(bool, manual_offline, READ, NOTIFY = state_changed)]
        #[qproperty(bool, group_available, READ, NOTIFY = state_changed)]
        #[qproperty(bool, probing, READ, NOTIFY = probing_changed)]
        type OfflineMode = super::OfflineModeRust;

        #[qsignal]
        fn state_changed(self: Pin<&mut OfflineMode>);
        #[qsignal]
        fn probing_changed(self: Pin<&mut OfflineMode>);
        /// The user chose offline mode, or left it.
        #[qsignal]
        fn manual_offline_changed(self: Pin<&mut OfflineMode>, manual: bool);
        /// The state is Online after the server answered.
        #[qsignal]
        fn went_online(self: Pin<&mut OfflineMode>);
        /// The state switched to OfflineAutomatic because of failed requests.
        #[qsignal]
        fn went_offline(self: Pin<&mut OfflineMode>);
        /// The start found no server. The core gives no event for this: the object never sends it.
        #[qsignal]
        fn started_offline(self: Pin<&mut OfflineMode>);
        /// A probe that `goOnline` started got no answer. The core gives no event for this: the object never sends it.
        #[qsignal]
        fn go_online_failed(self: Pin<&mut OfflineMode>, error: &ApiError);

        /// Choose offline mode (true) or leave it (false).
        #[qinvokable]
        fn set_manual_offline(self: Pin<&mut OfflineMode>, manual: bool) -> bool;
        /// Leave an offline state: probe the server at once.
        #[qinvokable]
        fn go_online(self: Pin<&mut OfflineMode>);
    }

    impl cxx_qt::Threading for OfflineMode {}
    impl cxx_qt::Initialize for OfflineMode {}

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(i32, pending_count, READ, NOTIFY = pending_changed)]
        type WriteQueue = super::WriteQueueRust;

        #[qsignal]
        fn pending_changed(self: Pin<&mut WriteQueue>);
        /// The signals below keep the signature of the C++ class. The core gives no event for them: the object never sends them.
        #[qsignal]
        fn scrobble_submitted(self: Pin<&mut WriteQueue>, song_id: &QString, played_at_ms: i64);
        #[qsignal]
        fn scrobbles_settled(self: Pin<&mut WriteQueue>);
        #[qsignal]
        fn scrobbles_dropped(self: Pin<&mut WriteQueue>, count: i32);
        #[qsignal]
        fn flush_finished(self: Pin<&mut WriteQueue>);
        #[qsignal]
        fn row_dropped(self: Pin<&mut WriteQueue>, kind: &WriteKind, error: &ApiError);
        #[qsignal]
        fn storage_failed(self: Pin<&mut WriteQueue>, message: &QString);
    }

    impl cxx_qt::Threading for WriteQueue {}
    impl cxx_qt::Initialize for WriteQueue {}
}

pub use ffi::{Backend, BackendState, LibraryService, OfflineMode, OfflineModeState, WriteQueue};

impl Default for BackendState {
    fn default() -> Self {
        Self::NoServer
    }
}

impl Default for OfflineModeState {
    fn default() -> Self {
        Self::Online
    }
}

/// The three parts of `Backend`. They are children of `Backend`. Qt ends them with it.
struct Parts {
    library: *mut LibraryService,
    offline: *mut OfflineMode,
    writes: *mut WriteQueue,
}

// SAFETY: the pointers go only to QObjects that are children of the owner object. The owner and its children live in one thread, and
// only code in that thread dereferences the pointers.
unsafe impl Send for Parts {}

impl Default for Parts {
    fn default() -> Self {
        Self {
            library: std::ptr::null_mut(),
            offline: std::ptr::null_mut(),
            writes: std::ptr::null_mut(),
        }
    }
}

/// The state of `Backend`.
pub struct BackendRust {
    state: BackendState,
    server_url: QString,
    profile_name: QString,
    server_name: QString,
    user_name: QString,
    uses_plain_http: bool,
    awaiting_plain_http_confirmation: bool,
    error_message: QString,
    syncing: bool,
    sync_status: QString,
    sync_progress: f64,
    sync_error: QString,
    sync_needs_sign_in: bool,
    last_sync_time: QDateTime,
    /// The last view that the object showed. The next state of the core is compared with it.
    view: SessionView,
    /// The epoch of the server of the last state. A new number means a new library object in the C++ class.
    epoch: u64,
    parts: Parts,
    registration: Option<flutterplay_desktop_logic::dispatcher::Registration>,
}

impl Default for BackendRust {
    fn default() -> Self {
        let view = SessionView::default();
        Self {
            state: BackendState::NoServer,
            server_url: QString::default(),
            profile_name: QString::default(),
            server_name: QString::default(),
            user_name: QString::default(),
            uses_plain_http: false,
            awaiting_plain_http_confirmation: false,
            error_message: QString::default(),
            syncing: false,
            sync_status: QString::default(),
            sync_progress: view.sync_progress,
            sync_error: QString::default(),
            sync_needs_sign_in: false,
            last_sync_time: QDateTime::default(),
            view,
            epoch: 0,
            parts: Parts::default(),
            registration: None,
        }
    }
}

pub(crate) fn translate(text: Text, detail: &str, number: i32) -> QString {
    ffi::translated_text(text as u8, &QString::from(detail), number)
}

pub(crate) fn flush_queued_events() {
    ffi::flush_queued_events();
}

impl cxx_qt::Initialize for Backend {
    fn initialize(mut self: Pin<&mut Self>) {
        let this: *mut Backend = {
            // SAFETY: the pointer is only used as the parent of the parts. The object does not move.
            unsafe { self.as_mut().get_unchecked_mut() as *mut Backend }
        };
        // SAFETY: `this` is the object that is in its constructor now. The parts are children of it.
        let parts = unsafe {
            Parts {
                library: ffi::make_library_service(this),
                offline: ffi::make_offline_mode(this),
                writes: ffi::make_write_queue(this),
            }
        };
        let registration = subscribe(
            self.qt_thread(),
            |update| match update {
                Update::Session(state) => Some(SessionDelta {
                    state: state.clone(),
                }),
                _ => None,
            },
            Self::apply_session,
        );
        let state = self.as_mut().rust_mut().get_mut();
        state.parts = parts;
        state.registration = Some(registration);
    }
}

fn send(command: Command) {
    if let Some(core) = runtime::core() {
        core.send(command);
    }
}

impl Backend {
    /// The server epoch, readiness, and offline state currently shown by this backend.
    pub(crate) fn watch_snapshot(&self) -> (u64, bool, bool) {
        let offline = if self.rust().parts.offline.is_null() {
            false
        } else {
            // SAFETY: `parts.offline` is a child QObject owned by `self` on the Qt thread.
            unsafe { (&*self.rust().parts.offline).rust().offline }
        };
        (
            self.rust().epoch,
            self.rust().state == BackendState::Ready,
            offline,
        )
    }

    fn library_of(&self) -> *mut LibraryService {
        if self.rust().view.library_open {
            self.rust().parts.library
        } else {
            std::ptr::null_mut()
        }
    }

    fn offline_mode_of(&self) -> *mut OfflineMode {
        self.rust().parts.offline
    }

    fn write_queue_of(&self) -> *mut WriteQueue {
        if self.rust().view.library_open {
            self.rust().parts.writes
        } else {
            std::ptr::null_mut()
        }
    }

    /// Show a new state of the core.
    fn apply_session(mut self: Pin<&mut Self>, delta: SessionDelta) {
        let state: SessionState = delta.state;
        let new = SessionView::of(&state);
        let epoch_changed = state.server_epoch != self.rust().epoch;
        let found = changes(&self.rust().view, &new, epoch_changed);
        {
            let shown = self.as_mut().rust_mut().get_mut();
            shown.epoch = state.server_epoch;
            shown.state = match new.phase {
                flutterplay_core::SessionPhase::NoServer => BackendState::NoServer,
                flutterplay_core::SessionPhase::Connecting => BackendState::Connecting,
                flutterplay_core::SessionPhase::Ready => BackendState::Ready,
            };
            shown.server_url = QString::from(new.server_url.as_str());
            shown.profile_name = QString::from(new.profile_name.as_str());
            shown.server_name = QString::from(new.server_name.as_str());
            shown.user_name = QString::from(new.user_name.as_str());
            shown.uses_plain_http = new.uses_plain_http;
            shown.awaiting_plain_http_confirmation = new.awaiting_plain_http;
            shown.error_message = new
                .error
                .as_ref()
                .map(|message| translate(message.text, &message.detail, message.number))
                .unwrap_or_default();
            shown.syncing = new.syncing;
            shown.sync_status = sync_text(new.sync_phase)
                .map(|text| translate(text, "", 0))
                .unwrap_or_default();
            shown.sync_progress = new.sync_progress;
            shown.sync_error = new
                .sync_error
                .as_ref()
                .map(|message| translate(message.text, &message.detail, message.number))
                .unwrap_or_default();
            shown.sync_needs_sign_in = new.sync_needs_sign_in;
            shown.last_sync_time = new
                .last_sync_ms
                .map(|ms| QDateTime::from_msecs_since_epoch(ms, &QTimeZone::utc()))
                .unwrap_or_default();
            shown.view = new;
        }
        self.emit_changes(found);
    }

    fn emit_changes(mut self: Pin<&mut Self>, found: Changes) {
        if found.state {
            self.as_mut().state_changed();
        }
        if found.profile {
            self.as_mut().profile_changed();
        }
        if found.error {
            self.as_mut().error_changed();
        }
        if found.plain_http_confirmation {
            self.as_mut().plain_http_confirmation_changed();
        }
        if found.syncing {
            self.as_mut().syncing_changed();
        }
        if found.sync_status {
            self.as_mut().sync_status_changed();
        }
        if found.sync_error {
            self.as_mut().sync_error_changed();
        }
        if found.last_sync_time {
            self.as_mut().last_sync_time_changed();
        }
        if found.library {
            self.as_mut().library_changed();
        }
        if found.sync_finished {
            self.as_mut().sync_finished();
        }
    }

    fn start(self: Pin<&mut Self>) {
        runtime::start_pending();
    }

    fn connect_to_server(
        self: Pin<&mut Self>,
        name: &QString,
        url: &QString,
        user_name: &QString,
        password: &QString,
    ) {
        send(Command::Connect {
            name: name.to_string(),
            url: url.to_string(),
            user_name: user_name.to_string(),
            password: password.to_string(),
        });
    }

    fn confirm_plain_http(self: Pin<&mut Self>) {
        send(Command::ConfirmPlainHttp);
    }

    fn cancel_plain_http(self: Pin<&mut Self>) {
        send(Command::CancelPlainHttp);
    }

    fn is_plain_http(&self, url: &QString) -> bool {
        flutterplay_core::is_plain_http(&url.to_string())
    }

    fn refresh(self: Pin<&mut Self>) {
        self.refresh_with(false);
    }

    fn refresh_with(self: Pin<&mut Self>, force: bool) {
        send(Command::Refresh { force });
    }

    fn sign_in_again(self: Pin<&mut Self>) {
        send(Command::SignInAgain);
    }

    fn forget_server(self: Pin<&mut Self>) {
        send(Command::ForgetServer);
    }

    fn format_duration(&self, duration_ms: i64) -> QString {
        QString::from(format_duration(duration_ms))
    }

    fn artist_initials(&self, name: &QString) -> QString {
        QString::from(artist_initials(&name.to_string()))
    }
}
