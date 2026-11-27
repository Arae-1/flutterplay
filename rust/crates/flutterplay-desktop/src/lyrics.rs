//! `LyricsController`, the lyrics of the song that plays, as a QObject. It is the Rust port of the C++ class `LyricsController`
//! (`src/ui/glue/lyricscontroller.h`). The QML name is "Lyrics".
//!
//! The rules are in `flutterplay_desktop_logic::lyrics`. This file gives the events to the rules, emits the signals of the changes, runs
//! the lookup on a thread (`Core::lyrics`), and gives the answer back on the GUI thread with its token.
//!
//! The lines are a model of this file (`LyricsModel`). The controller owns the model as a child, made by the C++ maker of
//! `ui/shim/lyricsparts.cpp`, as the Playback object makes its children.
//!
//! NAMES. The C++ class `LyricsController` is still in the program until the cutover ends, so this class is in the namespace
//! `Flutterplay::Rust`.

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QColor, QList, QString, QVariant};
use flutterplay_core::{Command, CoreError, LyricsResult, Update};
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_desktop_logic::lyrics::{
    Changes, Colour, CurrentSong, Lookup, LyricsState, rich_text_for_line,
};
use flutterplay_types::LyricLine;

use crate::qt_support::dispatcher::subscribe;
use crate::runtime;
use crate::search::block_on_core;

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/qcolor.h");
        type QColor = cxx_qt_lib::QColor;
        include!(<QtCore/QAbstractListModel>);
        type QAbstractListModel;
        include!(<QtCore/QAbstractItemModel>);
        type QAbstractItemModel;
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qhash.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
    }

    // The makers of the children and the cast of the model (ui/shim/lyricsparts.cpp, compiled with this crate).
    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/lyrics.h");
        unsafe fn makeLyricsModel(parent: *mut LyricsController) -> *mut LyricsModel;
        #[rust_name = "as_item_model"]
        unsafe fn asItemModel(model: *mut LyricsModel) -> *mut QAbstractItemModel;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(bool, active, READ = active_value, WRITE = set_active, NOTIFY = active_changed)]
        #[qproperty(bool, loading, READ = loading_value, NOTIFY = loading_changed)]
        #[qproperty(bool, has_lyrics, READ = has_lyrics_value, NOTIFY = lines_changed)]
        #[qproperty(bool, synced, READ = synced_value, NOTIFY = lines_changed)]
        #[qproperty(bool, has_word_timing, READ = has_word_timing_value, NOTIFY = lines_changed)]
        #[qproperty(*mut QAbstractItemModel, lines, READ = lines_model, CONSTANT)]
        #[qproperty(i32, current_index, READ = current_index_value, NOTIFY = current_index_changed)]
        #[qproperty(i64, position_ms, READ = position_ms_value, NOTIFY = position_ms_changed)]
        #[qproperty(bool, can_seek, READ = can_seek_value, NOTIFY = can_seek_changed)]
        #[qproperty(bool, lookup_on_lrclib, READ = lookup_on_lrclib_value, WRITE = set_lookup_on_lrclib, NOTIFY = lookup_on_lrclib_changed)]
        type LyricsController = super::LyricsControllerRust;

        fn active_value(self: &LyricsController) -> bool;
        fn loading_value(self: &LyricsController) -> bool;
        fn has_lyrics_value(self: &LyricsController) -> bool;
        fn synced_value(self: &LyricsController) -> bool;
        fn has_word_timing_value(self: &LyricsController) -> bool;
        fn lines_model(self: &LyricsController) -> *mut QAbstractItemModel;
        fn current_index_value(self: &LyricsController) -> i32;
        fn position_ms_value(self: &LyricsController) -> i64;
        fn can_seek_value(self: &LyricsController) -> bool;
        fn lookup_on_lrclib_value(self: &LyricsController) -> bool;
        /// Set the module state (the property "active"). The lookup starts while the module is on.
        fn set_active(self: Pin<&mut LyricsController>, active: bool);
        /// Set the lrclib.net setting (the property "lookupOnLrclib").
        fn set_lookup_on_lrclib(self: Pin<&mut LyricsController>, enabled: bool);

        #[qsignal]
        fn active_changed(self: Pin<&mut LyricsController>);
        #[qsignal]
        fn loading_changed(self: Pin<&mut LyricsController>);
        #[qsignal]
        fn lines_changed(self: Pin<&mut LyricsController>);
        #[qsignal]
        fn current_index_changed(self: Pin<&mut LyricsController>);
        #[qsignal]
        fn position_ms_changed(self: Pin<&mut LyricsController>);
        #[qsignal]
        fn can_seek_changed(self: Pin<&mut LyricsController>);
        #[qsignal]
        fn lookup_on_lrclib_changed(self: Pin<&mut LyricsController>);

        /// Seek to the start of a line of synced lyrics. Nothing happens for unsynced lyrics or when the seek is not allowed.
        #[qinvokable]
        fn seek_to_line(self: Pin<&mut LyricsController>, row: i32);
        /// The rich text of one line. A spoken cue has the active colour, and an unspoken cue has the inactive colour.
        #[qinvokable]
        fn rich_text_for_line(
            self: &LyricsController,
            row: i32,
            position_ms: i64,
            active_color: &QColor,
            inactive_color: &QColor,
        ) -> QString;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        /// The model of the lines (C++ `LyricsModel`). Each role has a number: the text 257, the start 258, the cues 259, and
        /// hasCues 260 (Qt::UserRole + 1 for each role).
        #[qobject]
        #[base = QAbstractListModel]
        #[namespace = "Flutterplay::Rust"]
        type LyricsModel = super::LyricsModelRust;

        #[cxx_override]
        fn data(self: &LyricsModel, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        fn row_count(self: &LyricsModel, parent: &QModelIndex) -> i32;
        #[cxx_override]
        fn role_names(self: &LyricsModel) -> QHash_i32_QByteArray;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[inherit]
        fn begin_reset_model(self: Pin<&mut LyricsModel>);
        #[inherit]
        fn end_reset_model(self: Pin<&mut LyricsModel>);
    }

    impl cxx_qt::Threading for LyricsController {}
    impl cxx_qt::Initialize for LyricsController {}
}

pub use ffi::{LyricsController, LyricsModel};

/// The roles of the lines. The numbers are those of the C++ model (`Qt::UserRole + 1` and the next ones).
const TEXT_ROLE: i32 = 257;
const START_MS_ROLE: i32 = 258;
const CUES_ROLE: i32 = 259;
const HAS_CUES_ROLE: i32 = 260;

/// The lines of the model.
#[derive(Default)]
pub struct LyricsModelRust {
    lines: Vec<LyricLine>,
}

impl ffi::LyricsModel {
    /// Replace the lines. The model resets, as the C++ model does on each apply.
    fn set_model_lines(mut self: Pin<&mut Self>, lines: Vec<LyricLine>) {
        self.as_mut().begin_reset_model();
        CxxQtType::rust_mut(self.as_mut()).get_mut().lines = lines;
        self.as_mut().end_reset_model();
    }

    fn data(&self, index: &ffi::QModelIndex, role: i32) -> QVariant {
        let Some(line) = usize::try_from(index.row())
            .ok()
            .filter(|_| index.is_valid())
            .and_then(|row| self.rust().lines.get(row))
        else {
            return QVariant::default();
        };
        match role {
            TEXT_ROLE => QVariant::from(&QString::from(line.text.as_str())),
            START_MS_ROLE => QVariant::from(&line.start_ms),
            CUES_ROLE => {
                let mut cues = QList::<QVariant>::default();
                for cue in &line.cues {
                    cues.append(cue_variant(cue.start_ms, cue.end_ms, &cue.text));
                }
                QVariant::from(&cues)
            }
            HAS_CUES_ROLE => QVariant::from(&!line.cues.is_empty()),
            _ => QVariant::default(),
        }
    }

    fn row_count(&self, parent: &ffi::QModelIndex) -> i32 {
        if parent.is_valid() {
            return 0;
        }
        i32::try_from(self.rust().lines.len()).unwrap_or(i32::MAX)
    }

    fn role_names(&self) -> cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray> {
        let mut names = cxx_qt_lib::QHash::<cxx_qt_lib::QHashPair_i32_QByteArray>::default();
        for (number, name) in [
            (TEXT_ROLE, "text"),
            (START_MS_ROLE, "startMs"),
            (CUES_ROLE, "cues"),
            (HAS_CUES_ROLE, "hasCues"),
        ] {
            names.insert(number, cxx_qt_lib::QByteArray::from(name));
        }
        names
    }
}

/// One cue as a `QVariantMap` with the keys startMs, endMs, and text.
fn cue_variant(start_ms: i64, end_ms: i64, text: &str) -> QVariant {
    let mut map = crate::qt_support::variant::VariantMap::default();
    map.insert(QString::from("startMs"), QVariant::from(&start_ms));
    map.insert(QString::from("endMs"), QVariant::from(&end_ms));
    map.insert(QString::from("text"), QVariant::from(&QString::from(text)));
    QVariant::from(&map)
}

/// What the object takes from the core.
enum Feed {
    Player(CurrentSong, i64),
    Server(u64),
    CanControl(bool),
}

struct Feeds(Vec<Feed>);

impl Delta for Feeds {
    fn merge(&mut self, newer: Self) {
        self.0.extend(newer.0);
    }
}

fn lyrics_delta(update: &Update) -> Option<Feeds> {
    match update {
        Update::Player(state) => Some(Feeds(vec![Feed::Player(
            CurrentSong::of(state.song.as_ref()),
            state.position_ms,
        )])),
        Update::Session(session) => Some(Feeds(vec![Feed::Server(session.server_epoch)])),
        Update::Group(group) => Some(Feeds(vec![Feed::CanControl(group.can_control)])),
        _ => None,
    }
}

/// The state of the object: the rules, the model, and the feed.
pub struct LyricsControllerRust {
    state: LyricsState,
    lines_model: *mut LyricsModel,
    server_epoch: u64,
    registration: Option<Registration>,
}

impl Default for LyricsControllerRust {
    fn default() -> Self {
        Self {
            state: LyricsState::default(),
            lines_model: std::ptr::null_mut(),
            server_epoch: 0,
            registration: None,
        }
    }
}

impl cxx_qt::Initialize for LyricsController {
    fn initialize(mut self: Pin<&mut Self>) {
        let this: *mut LyricsController = {
            // SAFETY: the pointer is only used as the parent of the model. The object does not move.
            unsafe { self.as_mut().get_unchecked_mut() as *mut LyricsController }
        };
        // SAFETY: `this` is the object in its constructor. The model is made as its child, as the C++ class owns its model.
        let model = unsafe { ffi::makeLyricsModel(this) };
        let registration = subscribe(self.qt_thread(), lyrics_delta, Self::apply_feeds);
        let state = CxxQtType::rust_mut(self.as_mut()).get_mut();
        state.lines_model = model;
        state.registration = Some(registration);
    }
}

impl LyricsController {
    /// The getters of the properties. They read the rules and the model.
    fn active_value(&self) -> bool {
        self.rust().state.active()
    }

    fn loading_value(&self) -> bool {
        self.rust().state.loading()
    }

    fn has_lyrics_value(&self) -> bool {
        self.rust().state.has_lyrics()
    }

    fn synced_value(&self) -> bool {
        self.rust().state.synced()
    }

    fn has_word_timing_value(&self) -> bool {
        self.rust().state.has_word_timing()
    }

    fn current_index_value(&self) -> i32 {
        self.rust().state.current_index()
    }

    fn position_ms_value(&self) -> i64 {
        self.rust().state.position_ms()
    }

    fn can_seek_value(&self) -> bool {
        self.rust().state.can_seek()
    }

    fn lookup_on_lrclib_value(&self) -> bool {
        self.rust().state.lookup_on_lrclib()
    }

    /// The model of the lines. The property is read-only and constant.
    fn lines_model(&self) -> *mut ffi::QAbstractItemModel {
        let model = self.rust().lines_model;
        if model.is_null() {
            return std::ptr::null_mut();
        }
        // SAFETY: the model is the child of this object. The pointer stays valid while the object lives.
        unsafe { ffi::as_item_model(model) }
    }

    fn set_active(mut self: Pin<&mut Self>, active: bool) {
        let (changes, lookup) = self.as_mut().update_state(|state| state.set_active(active));
        self.as_mut().emit_changes(changes);
        if let Some(lookup) = lookup {
            self.start_lookup(lookup);
        }
    }

    pub(crate) fn set_lookup_on_lrclib(mut self: Pin<&mut Self>, enabled: bool) {
        let (changes, lookup) = self
            .as_mut()
            .update_state(|state| state.set_lookup_on_lrclib(enabled));
        // The core gets the setting before the lookup starts, so the lookup uses it.
        if changes.lookup_on_lrclib {
            send(Command::SetLookupOnLrclib(enabled));
        }
        self.as_mut().emit_changes(changes);
        if let Some(lookup) = lookup {
            self.start_lookup(lookup);
        }
    }

    fn seek_to_line(self: Pin<&mut Self>, row: i32) {
        let Some(position_ms) = self.rust().state.seek_target(row) else {
            return;
        };
        send(Command::Seek { position_ms });
    }

    fn rich_text_for_line(
        &self,
        row: i32,
        position_ms: i64,
        active_color: &QColor,
        inactive_color: &QColor,
    ) -> QString {
        let text = rich_text_for_line(
            self.rust().state.lines(),
            row,
            position_ms,
            colour_of(active_color),
            colour_of(inactive_color),
        );
        QString::from(text.as_str())
    }

    /// Apply a change to the rules. The closure gets the state of the rules only.
    fn update_state<R>(mut self: Pin<&mut Self>, change: impl FnOnce(&mut LyricsState) -> R) -> R {
        change(&mut CxxQtType::rust_mut(self.as_mut()).get_mut().state)
    }

    /// Give the events of the core to the rules, and emit what changed.
    fn apply_feeds(mut self: Pin<&mut Self>, feeds: Feeds) {
        for feed in feeds.0 {
            let (changes, lookup) = match feed {
                Feed::Player(song, position_ms) => self
                    .as_mut()
                    .update_state(|state| state.player(song, position_ms)),
                Feed::Server(epoch) => {
                    let changed = self.rust().server_epoch != epoch;
                    CxxQtType::rust_mut(self.as_mut()).get_mut().server_epoch = epoch;
                    if changed {
                        self.as_mut().update_state(|state| state.server_changed())
                    } else {
                        (Changes::default(), None)
                    }
                }
                Feed::CanControl(can_control) => (
                    self.as_mut()
                        .update_state(|state| state.set_can_control(can_control)),
                    None,
                ),
            };
            self.as_mut().emit_changes(changes);
            if let Some(lookup) = lookup {
                self.as_mut().start_lookup(lookup);
            }
        }
    }

    /// Emit the signals of the changes. The model resets before the signal of the lines, so QML reads the new rows.
    fn emit_changes(mut self: Pin<&mut Self>, changes: Changes) {
        if changes.active {
            self.as_mut().active_changed();
        }
        if changes.loading {
            self.as_mut().loading_changed();
        }
        if changes.lines {
            let model = self.rust().lines_model;
            let lines = self.rust().state.lines().to_vec();
            if !model.is_null() {
                // SAFETY: the model is the child of this object. The object owns it for its whole life, and the GUI thread uses it.
                unsafe { Pin::new_unchecked(&mut *model) }.set_model_lines(lines);
            }
            self.as_mut().lines_changed();
        }
        if changes.current_index {
            self.as_mut().current_index_changed();
        }
        if changes.position {
            self.as_mut().position_ms_changed();
        }
        if changes.can_seek {
            self.as_mut().can_seek_changed();
        }
        if changes.lookup_on_lrclib {
            self.as_mut().lookup_on_lrclib_changed();
        }
    }

    /// Run the lookup on a thread. The answer comes back to the GUI thread with its token.
    fn start_lookup(self: Pin<&mut Self>, lookup: Lookup) {
        let thread = self.qt_thread();
        let Lookup { token, request } = lookup;
        std::thread::spawn(move || {
            let answer: Result<LyricsResult, CoreError> = match runtime::core() {
                Some(core) => block_on_core(core.lyrics(request)),
                None => Ok(LyricsResult::Failed),
            };
            let _ = thread.queue(move |object| object.finish_lookup(token, answer));
        });
    }

    /// The answer of a lookup. A lookup that failed gives no lines, as the C++ class gives none.
    fn finish_lookup(
        mut self: Pin<&mut Self>,
        token: u64,
        answer: Result<LyricsResult, CoreError>,
    ) {
        let result = answer.unwrap_or(LyricsResult::Failed);
        let changes = self
            .as_mut()
            .update_state(|state| state.lookup_finished(token, &result));
        self.emit_changes(changes);
    }
}

/// The colour of a Qt colour, with its channels from 0 to 255.
fn colour_of(colour: &QColor) -> Colour {
    Colour {
        red: colour.red(),
        green: colour.green(),
        blue: colour.blue(),
        alpha: colour.alpha(),
    }
}

/// Send a command to the core. Without a core (no application), the object drops the command.
fn send(command: Command) {
    if let Some(core) = runtime::core() {
        core.send(command);
    }
}
