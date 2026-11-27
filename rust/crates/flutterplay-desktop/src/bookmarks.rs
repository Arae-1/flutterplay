//! `Bookmarks`, the bookmarks of the user on the server, as a list model. It is the Rust port of the C++ class `Bookmarks`
//! (`src/ui/glue/bookmarks.h`).
//!
//! The model loads the bookmarks when the session is ready, clears them when the session is not ready, and reads them again on
//! `refresh` and on `Update::BookmarksChanged`. A write goes to the core, except a write that the rules refuse
//! (`flutterplay_desktop_logic::bookmarks::write_refusal`): an offline write shows the text of the offline mode, as the C++ class does.
//!
//! The object follows the state of the player (`Update::Player`) to know the current song. The core gives the position.
//!
//! NAMES. The C++ class `Bookmarks` is still in the program until the cutover ends, so this class is in the namespace `Flutterplay::Rust`.
//! Its group rule (the host controls the queue) comes with the group objects (S23). The core checks it too.

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QByteArray, QHash, QHashPair_i32_QByteArray, QModelIndex, QString, QVariant};
use flutterplay_core::{Command, CoreError, NoticeCode, SessionPhase, Update};
use flutterplay_desktop_logic::backend::message_of;
use flutterplay_desktop_logic::bookmarks::{
    BookmarkValue, WriteRefusal, bookmark_value, can_bookmark_current, role_names, rows_of_song,
    song_at, write_refusal,
};
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_types::{Bookmark, Song};

use ffi::{
    bookmark_deleted_text, bookmark_host_controls_text, bookmark_offline_text, bookmark_saved_text,
};

use crate::backend::{OfflineMode as OfflineModeRust, translate};
use crate::play_history_core::song_variant_of;
use crate::qt_support::dispatcher::subscribe;
use crate::qt_support::variant::field_variant;
use crate::runtime;
use crate::search::block_on_core;

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        // The C++ parameter of `createBookmark` is qint64, as the parameter of `seek` (see playback_controller.rs).
        include!("cxx-qt-lib/qtypes.h");
        type qint64 = cxx_qt_lib::qint64;
        include!(<QtCore/QAbstractListModel>);
        type QAbstractListModel;
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qhash.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
        include!("cxx-qt-lib/core/qlist/qlist_QVariant.h");
        type QList_QVariant = cxx_qt_lib::QList<cxx_qt_lib::QVariant>;
    }

    unsafe extern "C++" {
        include!("flutterplay_desktop/src/backend.cxxqt.h");
        #[namespace = "Flutterplay::Rust"]
        type OfflineMode;
    }

    // The texts (src/ui/shim/bookmarks.h).
    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/bookmarks.h");
        #[rust_name = "bookmark_offline_text"]
        fn bookmarkOfflineText() -> QString;
        #[rust_name = "bookmark_host_controls_text"]
        fn bookmarkHostControlsText() -> QString;
        #[rust_name = "bookmark_saved_text"]
        fn bookmarkSavedText() -> QString;
        #[rust_name = "bookmark_deleted_text"]
        fn bookmarkDeletedText() -> QString;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[base = QAbstractListModel]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(i32, count, READ, NOTIFY = count_changed)]
        #[qproperty(bool, loading, READ, NOTIFY = loading_changed)]
        #[qproperty(bool, loaded, READ, NOTIFY = loaded_changed)]
        #[qproperty(QString, error_message, READ, NOTIFY = error_changed)]
        type Bookmarks = super::BookmarksRust;

        #[qsignal]
        fn count_changed(self: Pin<&mut Bookmarks>);
        #[qsignal]
        fn loading_changed(self: Pin<&mut Bookmarks>);
        #[qsignal]
        fn loaded_changed(self: Pin<&mut Bookmarks>);
        #[qsignal]
        fn error_changed(self: Pin<&mut Bookmarks>);
        #[qsignal]
        fn bookmark_created(self: Pin<&mut Bookmarks>, song_id: &QString);
        #[qsignal]
        fn bookmark_deleted(self: Pin<&mut Bookmarks>, song_id: &QString);
        #[qsignal]
        fn message(self: Pin<&mut Bookmarks>, text: &QString);
        #[qsignal]
        fn error_occurred(self: Pin<&mut Bookmarks>, text: &QString);

        /// Link the offline mode of the backend. Writes and refreshes read the offline state at once from it. Plain, not an
        /// invokable. The owner calls it once after both objects exist.
        ///
        /// # Safety
        /// `offline` must be null or point at a live `OfflineMode` until this object is destroyed.
        unsafe fn link_offline_mode(self: Pin<&mut Bookmarks>, offline: *mut OfflineMode);

        /// Reload the bookmarks from the server.
        #[qinvokable]
        fn refresh(self: Pin<&mut Bookmarks>);
        /// Create or update a bookmark on the server (C++ `createBookmark(QString,qlonglong)`).
        #[qinvokable]
        #[cxx_name = "createBookmark"]
        fn create_bookmark(self: Pin<&mut Bookmarks>, song_id: &QString, position_ms: qint64);
        /// Create or update a bookmark with a comment (C++ `createBookmark(QString,qlonglong,QString)`).
        #[qinvokable]
        #[cxx_name = "createBookmark"]
        fn create_bookmark_with_comment(
            self: Pin<&mut Bookmarks>,
            song_id: &QString,
            position_ms: qint64,
            comment: &QString,
        );
        /// Create or update a bookmark for the current song and position (C++ `bookmarkCurrent()`).
        #[qinvokable]
        #[cxx_name = "bookmarkCurrent"]
        fn bookmark_current(self: Pin<&mut Bookmarks>);
        /// Create or update a bookmark for the current song and position, with a comment (C++ `bookmarkCurrent(QString)`).
        #[qinvokable]
        #[cxx_name = "bookmarkCurrent"]
        fn bookmark_current_with_comment(self: Pin<&mut Bookmarks>, comment: &QString);
        #[qinvokable]
        fn delete_bookmark(self: Pin<&mut Bookmarks>, song_id: &QString);
        /// Play the song of a row and seek to its saved position.
        #[qinvokable]
        fn play_bookmark(self: Pin<&mut Bookmarks>, row: i32);
        /// The song of a row as a Song value, or an invalid value for a wrong row.
        #[qinvokable]
        fn item(self: &Bookmarks, row: i32) -> QVariant;

        #[cxx_override]
        fn data(self: &Bookmarks, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        fn row_count(self: &Bookmarks, parent: &QModelIndex) -> i32;
        #[cxx_override]
        fn role_names(self: &Bookmarks) -> QHash_i32_QByteArray;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[inherit]
        fn begin_reset_model(self: Pin<&mut Bookmarks>);
        #[inherit]
        fn end_reset_model(self: Pin<&mut Bookmarks>);
        #[inherit]
        unsafe fn begin_remove_rows(
            self: Pin<&mut Bookmarks>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );
        #[inherit]
        unsafe fn end_remove_rows(self: Pin<&mut Bookmarks>);
    }

    impl cxx_qt::Threading for Bookmarks {}
    impl cxx_qt::Initialize for Bookmarks {}
}

pub use ffi::Bookmarks;

/// What the object takes from the core.
pub enum Feed {
    Session {
        ready: bool,
        epoch: u64,
    },
    Offline(bool),
    /// The current song of the player: its id, and whether it is a radio station.
    Player {
        song: Option<Box<Song>>,
    },
    BookmarksChanged,
    Refused(CoreError),
    /// The core saved (`BookmarkSaved`) or deleted (`BookmarkDeleted`) a bookmark. The detail is the song id.
    Notice {
        code: NoticeCode,
        song_id: String,
    },
}

pub struct Feeds(Vec<Feed>);

impl Delta for Feeds {
    fn merge(&mut self, newer: Self) {
        self.0.extend(newer.0);
    }
}

/// The state of the model.
pub struct BookmarksRust {
    entries: Vec<Bookmark>,
    count: i32,
    loading: bool,
    loaded: bool,
    error_message: QString,
    ready: bool,
    epoch: Option<u64>,
    offline: bool,
    offline_mode: *mut ffi::OfflineMode,
    current_song: Option<Box<Song>>,
    /// Changes with each read and each clear. The object drops an answer of an older read.
    serial: u64,
    registration: Option<Registration>,
}

impl Default for BookmarksRust {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            count: 0,
            loading: false,
            loaded: false,
            error_message: QString::default(),
            ready: false,
            epoch: None,
            offline: false,
            offline_mode: std::ptr::null_mut(),
            current_song: None,
            serial: 0,
            registration: None,
        }
    }
}

impl cxx_qt::Initialize for Bookmarks {
    fn initialize(mut self: Pin<&mut Self>) {
        let registration = subscribe(
            self.qt_thread(),
            |update| {
                let feed = match update {
                    Update::Session(state) => Feed::Session {
                        ready: state.phase == SessionPhase::Ready,
                        epoch: state.server_epoch,
                    },
                    Update::Offline(state) => Feed::Offline(state.is_offline()),
                    Update::Player(state) => Feed::Player {
                        song: state.song.clone().map(Box::new),
                    },
                    Update::BookmarksChanged => Feed::BookmarksChanged,
                    Update::BookmarkFailed(error) => Feed::Refused(error.clone()),
                    Update::Notice(notice)
                        if matches!(
                            notice.code,
                            NoticeCode::BookmarkSaved
                                | NoticeCode::BookmarkDeleted
                                | NoticeCode::HostControlsGroup
                        ) =>
                    {
                        Feed::Notice {
                            code: notice.code,
                            song_id: notice.detail.clone(),
                        }
                    }
                    _ => return None,
                };
                Some(Feeds(vec![feed]))
            },
            Self::apply_feeds,
        );
        self.as_mut().rust_mut().get_mut().registration = Some(registration);
    }
}

impl Bookmarks {
    fn apply_feeds(mut self: Pin<&mut Self>, feeds: Feeds) {
        for feed in feeds.0 {
            match feed {
                Feed::Session { ready, epoch } => self.as_mut().apply_session(ready, epoch),
                Feed::Offline(offline) => {
                    let (was, ready, loaded, loading) = {
                        let state = self.as_mut().rust_mut().get_mut();
                        let was = state.offline;
                        state.offline = offline;
                        (was, state.ready, state.loaded, state.loading)
                    };
                    if was && !offline && ready && !loaded && !loading {
                        self.as_mut().refresh();
                    }
                }
                Feed::Player { song } => {
                    self.as_mut().rust_mut().get_mut().current_song = song;
                }
                Feed::BookmarksChanged => self.as_mut().refresh(),
                Feed::Refused(error) => {
                    let message = message_of(&error);
                    let text = translate(message.text, &message.detail, message.number);
                    self.as_mut().error_occurred(&text);
                }
                Feed::Notice { code, song_id } => match code {
                    NoticeCode::BookmarkSaved => {
                        let id = QString::from(song_id.as_str());
                        self.as_mut().bookmark_created(&id);
                        let text = bookmark_saved_text();
                        self.as_mut().message(&text);
                    }
                    NoticeCode::HostControlsGroup => {
                        // The core refuses to play a bookmark in a group that the device cannot control.
                        let text = bookmark_host_controls_text();
                        self.as_mut().error_occurred(&text);
                    }
                    _ => self.as_mut().apply_deleted(&song_id),
                },
            }
        }
    }

    /// The server changed or the session ended. A new server clears the model and reads the bookmarks.
    fn apply_session(mut self: Pin<&mut Self>, ready: bool, epoch: u64) {
        let changed = {
            let state = self.as_mut().rust_mut().get_mut();
            state.ready = ready;
            let changed = state.epoch != Some(epoch);
            state.epoch = Some(epoch);
            changed
        };
        if !ready {
            self.as_mut().clear();
        } else if changed {
            self.as_mut().clear();
            self.as_mut().refresh();
        }
    }

    fn clear(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().get_mut().serial += 1;
        self.as_mut().set_loading(false);
        self.as_mut().set_loaded(false);
        self.as_mut().set_error(QString::default());
        self.as_mut().set_entries(Vec::new());
    }

    fn set_loading(mut self: Pin<&mut Self>, loading: bool) {
        if self.rust().loading != loading {
            self.as_mut().rust_mut().get_mut().loading = loading;
            self.as_mut().loading_changed();
        }
    }

    fn set_loaded(mut self: Pin<&mut Self>, loaded: bool) {
        if self.rust().loaded != loaded {
            self.as_mut().rust_mut().get_mut().loaded = loaded;
            self.as_mut().loaded_changed();
        }
    }

    fn set_error(mut self: Pin<&mut Self>, text: QString) {
        if self.rust().error_message != text {
            self.as_mut().rust_mut().get_mut().error_message = text;
            self.as_mut().error_changed();
        }
    }

    fn set_entries(mut self: Pin<&mut Self>, entries: Vec<Bookmark>) {
        let before = self.rust().count;
        self.as_mut().begin_reset_model();
        let count = i32::try_from(entries.len()).unwrap_or(i32::MAX);
        {
            let state = self.as_mut().rust_mut().get_mut();
            state.entries = entries;
            state.count = count;
        }
        self.as_mut().end_reset_model();
        if before != count {
            self.as_mut().count_changed();
        }
    }

    /// Set the link to the offline mode of the backend.
    ///
    /// # Safety
    /// See the declaration in the bridge.
    unsafe fn link_offline_mode(mut self: Pin<&mut Self>, offline: *mut ffi::OfflineMode) {
        self.as_mut().rust_mut().get_mut().offline_mode = offline;
    }

    /// True while the offline state is offline: from the linked offline mode if linked, else from the core update.
    fn is_offline(&self) -> bool {
        let offline = self.rust().offline_mode;
        if offline.is_null() {
            return self.rust().offline;
        }
        // SAFETY: the owner of the offline mode keeps it alive until this object is destroyed (see `link_offline_mode`).
        let offline = unsafe { &*(offline as *const OfflineModeRust) };
        offline.is_shown_offline()
    }

    /// Read the bookmarks of the server on a thread. A write refusal of the rules does nothing here.
    fn refresh(mut self: Pin<&mut Self>) {
        let (ready, offline) = (self.rust().ready, self.is_offline());
        if write_refusal(ready, offline).is_some() {
            return;
        }
        let serial = {
            let state = self.as_mut().rust_mut().get_mut();
            state.serial += 1;
            state.serial
        };
        self.as_mut().set_loading(true);
        self.as_mut().set_error(QString::default());
        let Some(core) = runtime::core() else {
            self.as_mut().set_loading(false);
            return;
        };
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let answer = block_on_core(core.bookmarks());
            let _ = thread.queue(move |object| object.apply_read(serial, answer));
        });
    }

    fn apply_read(mut self: Pin<&mut Self>, serial: u64, answer: Result<Vec<Bookmark>, CoreError>) {
        if serial != self.rust().serial {
            return;
        }
        self.as_mut().set_loading(false);
        match answer {
            Ok(list) => {
                self.as_mut().set_entries(list);
                self.as_mut().set_loaded(true);
            }
            Err(error) => {
                let message = message_of(&error);
                let text = translate(message.text, &message.detail, message.number);
                self.as_mut().set_error(text.clone());
                self.as_mut().error_occurred(&text);
            }
        }
    }

    /// The core deleted a bookmark: the rows of the song go at once, and the signal and the message follow.
    fn apply_deleted(mut self: Pin<&mut Self>, song_id: &str) {
        let rows = rows_of_song(&self.rust().entries, song_id);
        for row in rows {
            let index = QModelIndex::default();
            let position = i32::try_from(row).unwrap_or(i32::MAX);
            // SAFETY: the row is a row of the list that the model holds, and the model removes it at once.
            unsafe { self.as_mut().begin_remove_rows(&index, position, position) };
            {
                let state = self.as_mut().rust_mut().get_mut();
                state.entries.remove(row);
                state.count = i32::try_from(state.entries.len()).unwrap_or(i32::MAX);
            }
            // SAFETY: this ends the removal that began above.
            unsafe { self.as_mut().end_remove_rows() };
            self.as_mut().count_changed();
        }
        let id = QString::from(song_id);
        self.as_mut().bookmark_deleted(&id);
        let text = bookmark_deleted_text();
        self.as_mut().message(&text);
    }

    /// The refusal of a write: the offline text is shown, the other refusal is silent.
    fn refused_write(mut self: Pin<&mut Self>) -> bool {
        match write_refusal(self.rust().ready, self.is_offline()) {
            None => false,
            Some(WriteRefusal::NoServer) => true,
            Some(WriteRefusal::Offline) => {
                let text = bookmark_offline_text();
                self.as_mut().error_occurred(&text);
                true
            }
        }
    }

    fn send(&self, command: Command) {
        if let Some(core) = runtime::core() {
            core.send(command);
        }
    }

    fn create_bookmark(self: Pin<&mut Self>, song_id: &QString, position_ms: cxx_qt_lib::qint64) {
        self.create(song_id, i64::from(position_ms), &QString::default());
    }

    fn create_bookmark_with_comment(
        self: Pin<&mut Self>,
        song_id: &QString,
        position_ms: cxx_qt_lib::qint64,
        comment: &QString,
    ) {
        self.create(song_id, i64::from(position_ms), comment);
    }

    fn create(mut self: Pin<&mut Self>, song_id: &QString, position_ms: i64, comment: &QString) {
        let song_id = song_id.to_string();
        if song_id.is_empty() {
            return;
        }
        if self.as_mut().refused_write() {
            return;
        }
        self.send(Command::CreateBookmark {
            song_id,
            position_ms,
            comment: comment.to_string(),
        });
    }

    fn bookmark_current(self: Pin<&mut Self>) {
        self.current(&QString::default());
    }

    fn bookmark_current_with_comment(self: Pin<&mut Self>, comment: &QString) {
        self.current(comment);
    }

    fn current(mut self: Pin<&mut Self>, comment: &QString) {
        let (has_song, song_id, is_radio) = match self.rust().current_song.as_ref() {
            Some(song) => (true, song.id.clone(), song.is_radio()),
            None => (false, String::new(), false),
        };
        if !can_bookmark_current(has_song, &song_id, is_radio) {
            return;
        }
        if self.as_mut().refused_write() {
            return;
        }
        self.send(Command::BookmarkCurrent {
            comment: comment.to_string(),
        });
    }

    fn delete_bookmark(mut self: Pin<&mut Self>, song_id: &QString) {
        let song_id = song_id.to_string();
        if song_id.is_empty() {
            return;
        }
        if self.as_mut().refused_write() {
            return;
        }
        self.send(Command::DeleteBookmark { song_id });
    }

    fn play_bookmark(self: Pin<&mut Self>, row: i32) {
        let Some(song) = song_at(&self.rust().entries, row) else {
            return;
        };
        if song.id.is_empty() {
            return;
        }
        let position_ms = self.rust().entries[usize::try_from(row).unwrap_or(0)].position_ms;
        self.send(Command::PlayBookmark {
            song: Box::new(song.clone()),
            position_ms,
        });
    }

    fn item(&self, row: i32) -> QVariant {
        match song_at(&self.rust().entries, row) {
            Some(song) => song_variant_of(song),
            None => QVariant::default(),
        }
    }

    fn row_count(&self, parent: &QModelIndex) -> i32 {
        if parent.is_valid() {
            0
        } else {
            self.rust().count
        }
    }

    fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        let Some(bookmark) = (index.is_valid() && !index.parent().is_valid())
            .then(|| usize::try_from(index.row()).ok())
            .flatten()
            .and_then(|row| self.rust().entries.get(row))
        else {
            return QVariant::default();
        };
        match bookmark_value(bookmark, role) {
            Some(BookmarkValue::Entry) => song_variant_of(&bookmark.entry),
            Some(BookmarkValue::Field(value)) => field_variant(value),
            Some(BookmarkValue::Position(position)) => QVariant::from(&position),
            Some(BookmarkValue::Text(text)) => QVariant::from(&QString::from(text)),
            None => QVariant::default(),
        }
    }

    fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        let mut names = QHash::<QHashPair_i32_QByteArray>::default();
        for (number, name) in role_names() {
            names.insert(number, QByteArray::from(name));
        }
        names
    }
}
