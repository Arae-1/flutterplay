//! `QueueSharing`, the sharing of the play queue as a text code: the export of the queue, and the import of a code or a file. It is the
//! Rust port of the C++ class `QueueSharing` (`src/ui/glue/queuesharing.h`). The rules are in `flutterplay_desktop_logic::queue_sharing`;
//! the codes are in `flutterplay_queue::QueueCode`; the texts are in `src/ui/shim/queuesharing.cpp` and `src/ui/shim/playlists.cpp`.
//!
//! The import asks the core (`Core::share_lookup`) for the songs of the ids. The answer comes back on the Qt thread. A new load, a
//! reset, or a change of the server ends a running lookup: its answer is dropped by the serial number.
//!
//! NAMES. The C++ class `QueueSharing` is still in the program, so this class is in the namespace `Flutterplay::Rust`. The class is
//! anonymous in QML (owned by the playback object as `sharing`).
//!
//! GROUP. `canReplace` is true outside of a group, and in a group for a device that can control it. A member in the mode "host controls"
//! sends the songs of an import as suggestions: `apply` gives an empty message then, because the group shows its own message.

use std::collections::HashMap;
use std::path::Path;
use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QString, QStringList, QUrl};
use flutterplay_core::{CoreError, ErrorCode, ListDiff, ShareLookup, Update};
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_desktop_logic::playlists::queue_code_error_number;
use flutterplay_desktop_logic::queue_schedule::format_long;
use flutterplay_desktop_logic::queue_sharing::{
    ShareMode, ShareState, command_for, distinct_ids, songs_in_order,
};
use flutterplay_desktop_logic::search::server_changed;
use flutterplay_queue::{DecodedQueueCode, QueueCode, QueueCodeError, QueueEntry};
use flutterplay_types::Song;

use crate::playlists::{local_path_of, queue_code_error_text};
use crate::qt_support::dispatcher::subscribe;
use crate::qt_support::session_watch::{Observed, observe};
use crate::runtime;
use crate::search::block_on_core;

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
        include!("cxx-qt-lib/qurl.h");
        type QUrl = cxx_qt_lib::QUrl;
    }

    // The texts of the object (src/ui/shim/queuesharing.h and playlists.h), and the path of a file URL.
    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/queuesharing.h");
        #[rust_name = "summary_text"]
        fn queueSharingSummaryText(songs: i32, duration: &QString) -> QString;
        #[rust_name = "missing_text"]
        fn queueSharingMissingText(count: i32) -> QString;
        #[rust_name = "added_text"]
        fn queueSharingAddedText(added: i32, not_available: i32) -> QString;
        #[rust_name = "too_many_text"]
        fn queueSharingTooManyText() -> QString;
        #[rust_name = "cannot_share_text"]
        fn queueSharingCannotShareText() -> QString;
        #[rust_name = "file_write_text"]
        fn queueSharingFileWriteText() -> QString;
        #[rust_name = "no_server_text"]
        fn queueSharingNoServerText() -> QString;
        #[rust_name = "server_failed_text"]
        fn queueSharingServerFailedText() -> QString;
    }

    /// The state of an import (the QML enum `QueueSharing.State`).
    #[qenum(QueueSharing)]
    enum State {
        Idle,
        Resolving,
        Ready,
        Failed,
    }

    /// What an import does with the songs (the QML enum `QueueSharing.Mode`).
    #[qenum(QueueSharing)]
    enum Mode {
        Replace,
        AddNext,
        AddToEnd,
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(State, state, READ = state_value, NOTIFY = changed)]
        #[qproperty(QString, error_text, READ = error_text_value, NOTIFY = changed)]
        #[qproperty(i32, total, READ = total_value, NOTIFY = changed)]
        #[qproperty(i32, resolved, READ = resolved_value, NOTIFY = changed)]
        #[qproperty(i32, found, READ = found_value, NOTIFY = changed)]
        #[qproperty(i32, missing, READ = missing_value, NOTIFY = changed)]
        #[qproperty(QString, summary_text, READ = summary_text_value, NOTIFY = changed)]
        #[qproperty(QString, missing_text, READ = missing_text_value, NOTIFY = changed)]
        #[qproperty(bool, can_replace, READ = can_replace_value, NOTIFY = changed)]
        #[qproperty(QString, imported_name, READ = imported_name_value, NOTIFY = changed)]
        type QueueSharing = super::QueueSharingRust;

        #[qsignal]
        fn changed(self: Pin<&mut QueueSharing>);
        /// An export did not work. The UI translates the text.
        #[qsignal]
        fn failed(self: Pin<&mut QueueSharing>, text: &QString);

        fn state_value(self: &QueueSharing) -> State;
        fn error_text_value(self: &QueueSharing) -> QString;
        fn total_value(self: &QueueSharing) -> i32;
        fn resolved_value(self: &QueueSharing) -> i32;
        fn found_value(self: &QueueSharing) -> i32;
        fn missing_value(self: &QueueSharing) -> i32;
        fn summary_text_value(self: &QueueSharing) -> QString;
        fn missing_text_value(self: &QueueSharing) -> QString;
        fn can_replace_value(self: &QueueSharing) -> bool;
        fn imported_name_value(self: &QueueSharing) -> QString;

        /// The song ids in order when the state is Ready. Empty otherwise.
        #[qinvokable]
        fn resolved_song_ids(self: &QueueSharing) -> QStringList;
        /// The code of the queue. Return an empty text and emit failed() when the queue is empty or cannot be coded.
        #[qinvokable]
        fn queue_code(self: Pin<&mut QueueSharing>) -> QString;
        /// Write the code of the queue to a local file. Return false and emit failed() on failure.
        #[qinvokable]
        fn save_to_file(self: Pin<&mut QueueSharing>, file: &QUrl) -> bool;
        /// Read a code, and look up the songs. Return false when the code is not valid. The state is then Failed.
        #[qinvokable]
        fn load(self: Pin<&mut QueueSharing>, text: &QString) -> bool;
        #[qinvokable]
        fn load_file(self: Pin<&mut QueueSharing>, file: &QUrl) -> bool;
        /// End a running lookup, and forget the code.
        #[qinvokable]
        fn reset(self: Pin<&mut QueueSharing>);
        /// Put the songs in the queue. Return the message for the user. The state is Idle after the call.
        #[qinvokable]
        fn apply(self: Pin<&mut QueueSharing>, mode: Mode) -> QString;
    }

    impl cxx_qt::Threading for QueueSharing {}
    impl cxx_qt::Initialize for QueueSharing {}
}

pub use ffi::QueueSharing;

use ffi::{Mode, State};

/// The updates that the object takes: the queue (its songs) and the server (a change ends the import).
enum ShareFeed {
    Queue(Box<ListDiff<QueueEntry>>),
    Session(Observed),
    /// The state of the group: whether the device is in a group, whether it can control, and whether its songs become suggestions.
    Group {
        in_group: bool,
        can_control: bool,
        suggests: bool,
    },
}

#[derive(Default)]
struct ShareDelta(Vec<ShareFeed>);

impl Delta for ShareDelta {
    fn merge(&mut self, newer: Self) {
        self.0.extend(newer.0);
    }
}

fn share_delta(update: &Update) -> Option<ShareDelta> {
    match update {
        Update::Queue(diff) => Some(ShareDelta(vec![ShareFeed::Queue(Box::new(diff.clone()))])),
        Update::Session(_) => {
            observe(update).map(|seen| ShareDelta(vec![ShareFeed::Session(seen)]))
        }
        Update::Group(group) => Some(ShareDelta(vec![ShareFeed::Group {
            in_group: group.in_group,
            can_control: group.can_control,
            // A member in the mode "host controls" suggests the songs.
            suggests: group.in_group
                && group.role == flutterplay_core::GroupRole::Member
                && group.mode != flutterplay_core::GroupMode::Equal,
        }])),
        _ => None,
    }
}

/// The state of the object.
pub struct QueueSharingRust {
    /// The songs of the queue, in the order of the rows. The code of the queue holds their ids.
    queue: Vec<QueueEntry>,
    state: ShareState,
    error_text: QString,
    imported_name: QString,
    /// The ids of the code in order (with the doubles).
    entries: Vec<String>,
    /// The different ids of the code, in the order of their first use.
    ids: Vec<String>,
    /// The songs of the code that the server or the cache has, in the order of the code (with the doubles).
    songs: Vec<Song>,
    /// The number of ids that are done (`resolved` of the C++ class).
    resolved: i32,
    duration_ms: i64,
    /// A new value for each lookup and each reset. The object drops the answers of an old lookup.
    serial: u64,
    /// The server that the lookup belongs to (the epoch of the session). None before the first state of the session.
    epoch: Option<u64>,
    in_group: bool,
    group_can_control: bool,
    suggests: bool,
    registration: Option<Registration>,
}

impl Default for QueueSharingRust {
    fn default() -> Self {
        Self {
            queue: Vec::new(),
            state: ShareState::Idle,
            error_text: QString::default(),
            imported_name: QString::default(),
            entries: Vec::new(),
            ids: Vec::new(),
            songs: Vec::new(),
            resolved: 0,
            duration_ms: 0,
            serial: 0,
            epoch: None,
            in_group: false,
            group_can_control: true,
            suggests: false,
            registration: None,
        }
    }
}

/// The answer of a lookup in the form of the bridge. The core answers `ShareLookup`; the bridge carries it as a value of this type.
pub struct ShareLookupAnswer {
    lookup: ShareLookup,
}

/// The error of a lookup in the form of the bridge.
pub struct CoreErrorAnswer {
    error: CoreError,
}

/// The reason of a failed lookup, as a text: a missing server has its own text.
fn lookup_failure_text(error: &CoreError) -> QString {
    match error.code {
        ErrorCode::NoServer => ffi::no_server_text(),
        _ => ffi::server_failed_text(),
    }
}

/// The text of a code that cannot be read (C++ `QueueSharing::errorText`).
fn code_error_text(error: &QueueCodeError) -> QString {
    queue_code_error_text(queue_code_error_number(*error))
}

fn decode_text(text: &QString) -> Result<DecodedQueueCode, QueueCodeError> {
    QueueCode::decode(text.to_string().as_str())
}

impl cxx_qt::Initialize for QueueSharing {
    fn initialize(mut self: Pin<&mut Self>) {
        let registration = subscribe(self.qt_thread(), share_delta, Self::apply_feeds);
        self.as_mut().rust_mut().get_mut().registration = Some(registration);
    }
}

impl QueueSharing {
    /// Apply the updates of the core. A change of the server ends the import; the queue keeps its songs for the code.
    fn apply_feeds(mut self: Pin<&mut Self>, delta: ShareDelta) {
        let mut server_moved = false;
        let could_replace = self.can_replace_value();
        for feed in delta.0 {
            match feed {
                ShareFeed::Queue(diff) => {
                    let state = self.as_mut().rust_mut().get_mut();
                    diff.apply(&mut state.queue);
                }
                ShareFeed::Session(seen) => {
                    let Some((epoch, _)) = seen.session else {
                        continue;
                    };
                    let state = self.as_mut().rust_mut().get_mut();
                    server_moved |= server_changed(state.epoch, epoch);
                    state.epoch = Some(epoch);
                }
                ShareFeed::Group {
                    in_group,
                    can_control,
                    suggests,
                } => {
                    let state = self.as_mut().rust_mut().get_mut();
                    state.in_group = in_group;
                    state.group_can_control = can_control;
                    state.suggests = suggests;
                }
            }
        }
        if server_moved {
            self.as_mut().reset();
        }
        if could_replace != self.can_replace_value() {
            self.changed();
        }
    }

    fn state_value(&self) -> State {
        match self.rust().state {
            ShareState::Idle => State::Idle,
            ShareState::Resolving => State::Resolving,
            ShareState::Ready => State::Ready,
            ShareState::Failed => State::Failed,
        }
    }

    fn error_text_value(&self) -> QString {
        self.rust().error_text.clone()
    }

    fn total_value(&self) -> i32 {
        i32::try_from(self.rust().ids.len()).unwrap_or(i32::MAX)
    }

    fn resolved_value(&self) -> i32 {
        self.rust().resolved
    }

    fn found_value(&self) -> i32 {
        i32::try_from(self.rust().songs.len()).unwrap_or(i32::MAX)
    }

    fn missing_value(&self) -> i32 {
        let state = self.rust();
        i32::try_from(state.entries.len().saturating_sub(state.songs.len())).unwrap_or(i32::MAX)
    }

    fn summary_text_value(&self) -> QString {
        let state = self.rust();
        ffi::summary_text(
            self.found_value(),
            &QString::from(format_long(state.duration_ms).as_str()),
        )
    }

    fn missing_text_value(&self) -> QString {
        ffi::missing_text(self.missing_value())
    }

    fn can_replace_value(&self) -> bool {
        // Outside of a group the queue can be replaced. In a group, only a device that can control it replaces it.
        !self.rust().in_group || self.rust().group_can_control
    }

    fn imported_name_value(&self) -> QString {
        self.rust().imported_name.clone()
    }

    fn resolved_song_ids(&self) -> QStringList {
        let mut list = QStringList::default();
        if self.rust().state == ShareState::Ready {
            for song in &self.rust().songs {
                list.append(QString::from(song.id.as_str()));
            }
        }
        list
    }

    /// The code of the queue. Empty, with the failed signal, when the queue is empty or cannot be coded.
    fn queue_code(mut self: Pin<&mut Self>) -> QString {
        let ids: Vec<String> = self
            .rust()
            .queue
            .iter()
            .map(|entry| entry.song.id.clone())
            .collect();
        match QueueCode::encode(&ids) {
            Ok(code) => QString::from(code.as_str()),
            Err(error) => {
                let text = if error == QueueCodeError::TooLarge {
                    ffi::too_many_text()
                } else {
                    ffi::cannot_share_text()
                };
                self.as_mut().failed(&text);
                QString::default()
            }
        }
    }

    fn save_to_file(mut self: Pin<&mut Self>, file: &QUrl) -> bool {
        let code = self.as_mut().queue_code().to_string();
        if code.is_empty() {
            return false;
        }
        let path = local_path(file);
        let written = match path {
            Some(path) => QueueCode::write_file(Path::new(&path), &code).is_ok(),
            None => false,
        };
        if !written {
            let text = ffi::file_write_text();
            self.as_mut().failed(&text);
        }
        written
    }

    fn load(mut self: Pin<&mut Self>, text: &QString) -> bool {
        match decode_text(text) {
            Ok(decoded) => {
                self.start(decoded);
                true
            }
            Err(error) => {
                self.as_mut().reset();
                self.fail(&code_error_text(&error));
                false
            }
        }
    }

    fn load_file(mut self: Pin<&mut Self>, file: &QUrl) -> bool {
        let Some(path) = local_path(file) else {
            self.as_mut().reset();
            self.fail(&code_error_text(&QueueCodeError::Unreadable));
            return false;
        };
        match QueueCode::decode_file(Path::new(&path)) {
            Ok(decoded) => {
                self.start(decoded);
                true
            }
            Err(error) => {
                self.as_mut().reset();
                self.fail(&code_error_text(&error));
                false
            }
        }
    }

    fn fail(mut self: Pin<&mut Self>, text: &QString) {
        {
            let state = self.as_mut().rust_mut().get_mut();
            state.state = ShareState::Failed;
            state.error_text = text.clone();
        }
        self.as_mut().changed();
    }

    fn reset(mut self: Pin<&mut Self>) {
        {
            let state = self.as_mut().rust_mut().get_mut();
            state.serial += 1;
            state.state = ShareState::Idle;
            state.error_text = QString::default();
            state.imported_name = QString::default();
            state.entries.clear();
            state.ids.clear();
            state.songs.clear();
            state.resolved = 0;
            state.duration_ms = 0;
        }
        self.as_mut().changed();
    }

    /// Start a lookup of the code. The state is Resolving until the answer of the core comes.
    fn start(mut self: Pin<&mut Self>, decoded: DecodedQueueCode) {
        self.as_mut().reset();
        let serial = {
            let state = self.as_mut().rust_mut().get_mut();
            state.imported_name = QString::from(decoded.name.as_str());
            state.ids = distinct_ids(&decoded.ids);
            state.entries = decoded.ids;
            state.state = ShareState::Resolving;
            state.serial
        };
        let ids = self.rust().ids.clone();
        self.as_mut().changed();
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let answer = match runtime::core() {
                Some(core) => block_on_core(core.share_lookup(ids))
                    .map(|lookup| ShareLookupAnswer { lookup })
                    .map_err(|error| CoreErrorAnswer { error }),
                None => Err(CoreErrorAnswer {
                    error: CoreError::new(ErrorCode::NoServer, "No server is set up."),
                }),
            };
            let _ = thread.queue(move |object| object.finish_lookup(serial, answer));
        });
    }

    /// The answer of the core. The songs keep the order of the code. The serial number drops the answer of an old lookup.
    fn finish_lookup(
        mut self: Pin<&mut Self>,
        serial: u64,
        answer: Result<ShareLookupAnswer, CoreErrorAnswer>,
    ) {
        if serial != self.rust().serial {
            return;
        }
        match answer {
            Ok(ShareLookupAnswer { lookup }) => {
                let known: HashMap<String, Song> = lookup
                    .found
                    .into_iter()
                    .map(|song| (song.id.clone(), song))
                    .collect();
                let songs = songs_in_order(&self.rust().entries, &known);
                let duration_ms = songs.iter().map(|song| song.duration_ms.max(0)).sum();
                let state = self.as_mut().rust_mut().get_mut();
                state.songs = songs;
                state.duration_ms = duration_ms;
                state.resolved = i32::try_from(lookup.resolved).unwrap_or(i32::MAX);
                state.state = ShareState::Ready;
                self.as_mut().changed();
            }
            Err(CoreErrorAnswer { error }) => {
                let text = lookup_failure_text(&error);
                self.as_mut().fail(&text);
            }
        }
    }

    /// Put the songs in the queue, with the command of the mode. Return the message for the user, or an empty text when nothing was done.
    fn apply(mut self: Pin<&mut Self>, mode: Mode) -> QString {
        let mode = match mode {
            Mode::Replace => ShareMode::Replace,
            Mode::AddNext => ShareMode::AddNext,
            Mode::AddToEnd => ShareMode::AddToEnd,
            _ => return QString::default(),
        };
        let (ids, added, not_available) = {
            let state = self.rust();
            if state.state != ShareState::Ready || state.songs.is_empty() {
                return QString::default();
            }
            // The queue of a group that the device cannot control stays. The import stays too.
            if mode == ShareMode::Replace && !self.can_replace_value() {
                return QString::default();
            }
            let ids: Vec<String> = state.songs.iter().map(|song| song.id.clone()).collect();
            let added = i32::try_from(ids.len()).unwrap_or(i32::MAX);
            (ids, added, self.missing_value())
        };
        if let Some(core) = runtime::core() {
            core.send(command_for(mode, ids));
        }
        let suggests = self.rust().suggests;
        let message = ffi::added_text(added, not_available);
        self.as_mut().reset();
        // A member that suggests gets the message of the group, not this one.
        if suggests {
            QString::default()
        } else {
            message
        }
    }
}

/// The local path of a file URL, or `None` for another URL.
fn local_path(url: &QUrl) -> Option<String> {
    let path = local_path_of(url).to_string();
    (!path.is_empty()).then_some(path)
}
