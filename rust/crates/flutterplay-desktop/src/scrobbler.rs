//! `Scrobbler`, the scrobbling switch and the private mode of the user, as a QObject. It is the Rust port of the C++ class
//! `Scrobbler` (`src/ui/glue/scrobbler.h`).
//!
//! The core keeps the plays: it sends the state (`Update::Scrobble`). The setters change the state of the object at once, so the
//! checks that follow a setter see the new value, and they send the command to the core. The rules are in
//! `flutterplay_desktop_logic::scrobbler`.
//!
//! NAMES. The C++ class `Scrobbler` is still in the program until the cutover ends, so this class is in the namespace `Flutterplay::Rust`.

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use flutterplay_core::{Command, CommandId, CoreError, ScrobbleState, Update};
use flutterplay_desktop_logic::backend::message_of;
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_desktop_logic::scrobbler::is_recording;
use flutterplay_desktop_logic::sent::{SentCommand, ack_sent, apply_core_value};

use ffi::{process_events_briefly, scrobble_storage_text};

use crate::backend::translate;
use crate::qt_support::dispatcher::subscribe;
use crate::runtime;

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    // The text of a storage failure (src/ui/shim/scrobbler.h).
    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/scrobbler.h");
        #[rust_name = "scrobble_storage_text"]
        fn scrobbleStorageText(reason: &QString) -> QString;
        #[rust_name = "process_events_briefly"]
        fn processEventsBriefly();
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(bool, enabled, READ, WRITE = set_enabled, NOTIFY = enabled_changed)]
        #[qproperty(bool, private_mode, READ, WRITE = set_private_mode, NOTIFY = private_mode_changed)]
        #[qproperty(bool, recording, READ, NOTIFY = recording_changed)]
        #[qproperty(i32, pending_count, READ, NOTIFY = pending_count_changed)]
        #[qproperty(QString, error_message, READ, NOTIFY = error_changed)]
        type Scrobbler = super::ScrobblerRust;

        #[qsignal]
        fn enabled_changed(self: Pin<&mut Scrobbler>);
        #[qsignal]
        fn private_mode_changed(self: Pin<&mut Scrobbler>);
        #[qsignal]
        fn recording_changed(self: Pin<&mut Scrobbler>);
        #[qsignal]
        fn pending_count_changed(self: Pin<&mut Scrobbler>);
        #[qsignal]
        fn error_changed(self: Pin<&mut Scrobbler>);
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        /// Scrobble plays. On by default. The change goes to the core.
        #[cxx_name = "setEnabled"]
        fn set_enabled(self: Pin<&mut Scrobbler>, enabled: bool);
        /// No scrobbles while this is on. The change goes to the core.
        #[cxx_name = "setPrivateMode"]
        fn set_private_mode(self: Pin<&mut Scrobbler>, private_mode: bool);
    }

    unsafe extern "RustQt" {
        /// The end of the program: stop the sends of the queue, and wait for the answers of the plays in flight, at most 2 seconds.
        /// The call blocks. The core keeps running. It is a C++ method only, not an invokable: the C++ class has no invokable
        /// shutdown either, so the contract stays the same.
        fn shutdown(self: Pin<&mut Scrobbler>);
    }

    impl cxx_qt::Threading for Scrobbler {}
    impl cxx_qt::Initialize for Scrobbler {}
}

pub use ffi::Scrobbler;

/// Let the Qt event loop of this thread run for a short time. A thread that waits for the core calls this in a loop, so the answers
/// of a server on this thread come in.
#[cfg(any(test, feature = "test-hooks"))]
pub(crate) fn run_event_loop_briefly() {
    ffi::process_events_briefly();
}

/// What the object takes from the core.
enum Feed {
    State(ScrobbleState),
    CommandDone(CommandId),
}

struct Feeds(Vec<Feed>);

impl Delta for Feeds {
    fn merge(&mut self, newer: Self) {
        self.0.extend(newer.0);
    }
}

/// The state of the object.
pub struct ScrobblerRust {
    enabled: bool,
    private_mode: bool,
    /// The values that the core reported last. A state of the core applies only when it changes these.
    core_enabled: bool,
    core_private_mode: bool,
    enabled_sent: Vec<SentCommand<bool>>,
    private_mode_sent: Vec<SentCommand<bool>>,
    recording: bool,
    pending_count: i32,
    error_message: QString,
    registration: Option<Registration>,
}

impl Default for ScrobblerRust {
    fn default() -> Self {
        // The defaults of the C++ class: plays are scrobbled, and the private mode is off.
        Self {
            enabled: true,
            private_mode: false,
            core_enabled: true,
            core_private_mode: false,
            enabled_sent: Vec::new(),
            private_mode_sent: Vec::new(),
            recording: true,
            pending_count: 0,
            error_message: QString::default(),
            registration: None,
        }
    }
}

impl cxx_qt::Initialize for Scrobbler {
    fn initialize(mut self: Pin<&mut Self>) {
        let registration = subscribe(
            self.qt_thread(),
            |update| match update {
                Update::Scrobble(state) => Some(Feeds(vec![Feed::State(state.clone())])),
                Update::CommandDone(id) => Some(Feeds(vec![Feed::CommandDone(*id)])),
                _ => None,
            },
            Self::apply_feeds,
        );
        self.as_mut().rust_mut().get_mut().registration = Some(registration);
    }
}

impl Scrobbler {
    fn apply_feeds(mut self: Pin<&mut Self>, feeds: Feeds) {
        for feed in feeds.0 {
            match feed {
                Feed::State(state) => self.as_mut().apply_state(state),
                Feed::CommandDone(done_id) => self.as_mut().apply_command_done(done_id),
            }
        }
    }

    fn apply_state(mut self: Pin<&mut Self>, state: ScrobbleState) {
        let (target_enabled, target_private) = {
            let rust = self.as_mut().rust_mut().get_mut();
            let mut shown_enabled = rust.enabled;
            let mut shown_private = rust.private_mode;
            apply_core_value(
                &mut rust.enabled_sent,
                &mut shown_enabled,
                &mut rust.core_enabled,
                state.enabled,
            );
            apply_core_value(
                &mut rust.private_mode_sent,
                &mut shown_private,
                &mut rust.core_private_mode,
                state.private_mode,
            );
            (shown_enabled, shown_private)
        };
        self.as_mut().set_enabled_value(target_enabled);
        self.as_mut().set_private_mode_value(target_private);
        if self.rust().pending_count != state.pending_count {
            self.as_mut().rust_mut().get_mut().pending_count = state.pending_count;
            self.as_mut().pending_count_changed();
        }
        let text = match state.error {
            Some(error) => storage_error_text(&error),
            None => QString::default(),
        };
        self.as_mut().set_error_text(text);
    }

    fn apply_command_done(mut self: Pin<&mut Self>, done_id: CommandId) {
        let (target_enabled, target_private) = {
            let rust = self.as_mut().rust_mut().get_mut();
            let mut shown_enabled = rust.enabled;
            let mut shown_private = rust.private_mode;
            ack_sent(
                &mut rust.enabled_sent,
                &mut shown_enabled,
                rust.core_enabled,
                done_id,
            );
            ack_sent(
                &mut rust.private_mode_sent,
                &mut shown_private,
                rust.core_private_mode,
                done_id,
            );
            (shown_enabled, shown_private)
        };
        self.as_mut().set_enabled_value(target_enabled);
        self.as_mut().set_private_mode_value(target_private);
    }

    fn set_enabled_value(mut self: Pin<&mut Self>, enabled: bool) {
        if self.rust().enabled != enabled {
            self.as_mut().rust_mut().get_mut().enabled = enabled;
            self.as_mut().enabled_changed();
            self.as_mut().update_recording();
        }
    }

    fn set_private_mode_value(mut self: Pin<&mut Self>, private_mode: bool) {
        if self.rust().private_mode != private_mode {
            self.as_mut().rust_mut().get_mut().private_mode = private_mode;
            self.as_mut().private_mode_changed();
            self.as_mut().update_recording();
        }
    }

    fn update_recording(mut self: Pin<&mut Self>) {
        let state = self.rust();
        let recording = is_recording(state.enabled, state.private_mode);
        if state.recording != recording {
            self.as_mut().rust_mut().get_mut().recording = recording;
            self.as_mut().recording_changed();
        }
    }

    fn set_error_text(mut self: Pin<&mut Self>, text: QString) {
        if self.rust().error_message != text {
            self.as_mut().rust_mut().get_mut().error_message = text;
            self.as_mut().error_changed();
        }
    }

    /// The end of the program. The core waits for the plays in flight, as the C++ class does before it quits. The wait runs on
    /// its own thread, and this thread runs the event loop meanwhile: the answers of a test server come on this thread.
    fn shutdown(self: Pin<&mut Self>) {
        let Some(core) = runtime::core() else {
            return;
        };
        let (finished, done) = std::sync::mpsc::channel::<()>();
        std::thread::spawn(move || {
            match tokio::runtime::Builder::new_current_thread().build() {
                Ok(runtime) => runtime.block_on(core.wait_for_scrobbles()),
                Err(error) => eprintln!("flutterplay: cannot wait for the scrobbles: {error}"),
            }
            let _ = finished.send(());
        });
        while matches!(done.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty)) {
            process_events_briefly();
        }
    }

    pub(crate) fn set_enabled(mut self: Pin<&mut Self>, enabled: bool) {
        if self.rust().enabled == enabled {
            return;
        }
        let id = send(Command::SetScrobbleEnabled(enabled));
        self.as_mut()
            .rust_mut()
            .get_mut()
            .enabled_sent
            .push(SentCommand::new(id, enabled));
        self.as_mut().set_enabled_value(enabled);
    }

    pub(crate) fn set_private_mode(mut self: Pin<&mut Self>, private_mode: bool) {
        if self.rust().private_mode == private_mode {
            return;
        }
        let id = send(Command::SetPrivateMode(private_mode));
        self.as_mut()
            .rust_mut()
            .get_mut()
            .private_mode_sent
            .push(SentCommand::new(id, private_mode));
        self.as_mut().set_private_mode_value(private_mode);
    }
}

/// The text of a storage failure, as the C++ class shows it.
fn storage_error_text(error: &CoreError) -> QString {
    let message = message_of(error);
    let reason = translate(message.text, &message.detail, message.number);
    scrobble_storage_text(&reason)
}

fn send(command: Command) -> Option<CommandId> {
    runtime::core().map(|core| core.send(command))
}
