//! `PlayHistoryCoreModel` for the page "History", fed by the core (`Core::play_history`).
//! The rows, the roles, the day labels, and the reading rules live in `flutterplay_desktop_logic::history`.
//!
//! The model reads again when the core raises `Update::LibraryChanged` (a play, a star, the clear), when the server changes, and when
//! the library becomes ready. `clear` sends the command `ClearPlays`. An answer of an older read is dropped.
//!
//! NAMES. The C++ class `PlayHistoryCoreModel` is still in the program, so this class is in the namespace `Flutterplay::Rust`. The session
//! property names the Rust `Backend` (see `home_album_list.rs`).

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{
    QByteArray, QHash, QHashPair_i32_QByteArray, QList, QModelIndex, QString, QVariant,
};
use flutterplay_core::{Command, CoreError, ErrorCode, ListDiff, Update};
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_desktop_logic::history::{RowValue, effective, is_grouped, role_names, row_value};
use flutterplay_desktop_logic::rows::{RowsModel, apply_diff, refresh_all};
use flutterplay_store::{PlayHistoryEntry, SortSpec as StoreSortSpec, same_plays};
use flutterplay_types::Song;

use crate::qt_support::dispatcher::subscribe;
use crate::qt_support::rows::rows_host;
use crate::qt_support::session_watch::{Observed, SessionWatch, observe, seed_from_backend};
use crate::qt_support::variant::{field_variant, song_map};
use crate::runtime;
use crate::search::block_on_core;
use crate::sort_spec::SortSpec;

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qbytearray.h");
        type QByteArray = cxx_qt_lib::QByteArray;
        include!("cxx-qt-lib/qhash_i32_QByteArray.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
        include!("cxx-qt-lib/core/qlist/qlist_i32.h");
        type QList_i32 = cxx_qt_lib::QList<i32>;
        include!("cxx-qt-lib/core/qlist/qlist_QVariant.h");
        type QList_QVariant = cxx_qt_lib::QList<cxx_qt_lib::QVariant>;
        include!("cxx-qt-lib/core/qmap/qmap_QString_QVariant.h");
        type QMap_QString_QVariant = cxx_qt_lib::QMap<cxx_qt_lib::QMapPair_QString_QVariant>;
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!(<QtCore/QAbstractListModel>);
        type QAbstractListModel;
    }

    // The value type of the sort (src/ui/shim/sortspec.h).
    #[namespace = "Flutterplay"]
    unsafe extern "C++" {
        include!("ui/shim/sortspec.h");
        type SortSpec = super::SortSpec;
    }

    // The shim helpers for history dates and Song gadgets (src/ui/shim/records.h).
    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/records.h");

        #[rust_name = "shim_day_key"]
        fn dayKey(played_at_ms: i64) -> QString;
        #[rust_name = "shim_day_label"]
        fn dayLabel(day_key: &QString) -> QString;
        #[rust_name = "shim_song_variant"]
        fn songVariant(fields: &QMap_QString_QVariant) -> QVariant;
    }

    // The session of the QML pages. It is the Rust object of the backend (its C++ name is Flutterplay::Backend).
    unsafe extern "C++" {
        include!("flutterplay_desktop/src/backend.cxxqt.h");
        #[namespace = "Flutterplay"]
        type Backend;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[base = QAbstractListModel]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(*mut Backend, session, READ, WRITE = set_session, NOTIFY = session_changed)]
        #[qproperty(SortSpec, sort, READ, WRITE = set_sort, NOTIFY = sort_changed)]
        #[qproperty(i32, count, READ, NOTIFY = count_changed)]
        #[qproperty(bool, loaded, READ, NOTIFY = loaded_changed)]
        #[qproperty(bool, grouped, READ, NOTIFY = sort_changed)]
        type PlayHistoryCoreModel = super::PlayHistoryCoreModelRust;

        #[qsignal]
        fn session_changed(self: Pin<&mut PlayHistoryCoreModel>);
        #[qsignal]
        fn sort_changed(self: Pin<&mut PlayHistoryCoreModel>);
        #[qsignal]
        fn count_changed(self: Pin<&mut PlayHistoryCoreModel>);
        #[qsignal]
        fn loaded_changed(self: Pin<&mut PlayHistoryCoreModel>);

        /// Link the model to a session. The model reads the history of the library of the session.
        unsafe fn set_session(self: Pin<&mut PlayHistoryCoreModel>, session: *mut Backend);
        /// The order of the rows. An empty field gives the default: the newest play first.
        fn set_sort(self: Pin<&mut PlayHistoryCoreModel>, sort: &SortSpec);

        /// Read the rows again and show them when they differ.
        #[qinvokable]
        fn reload(self: Pin<&mut PlayHistoryCoreModel>);
        /// The song of a row as a Song value. Invalid for a wrong row.
        #[qinvokable]
        fn item(self: &PlayHistoryCoreModel, row: i32) -> QVariant;
        /// The songs of all rows, in the order of the rows. For Player.playSongList().
        #[qinvokable]
        fn songs(self: &PlayHistoryCoreModel) -> QList_QVariant;
        /// Remove all plays (the command ClearPlays of the core).
        #[qinvokable]
        fn clear(self: Pin<&mut PlayHistoryCoreModel>);
        /// The text of a day heading: "Today", "Yesterday", or the date.
        #[qinvokable]
        fn day_label(self: &PlayHistoryCoreModel, day_key: &QString) -> QString;

        #[cxx_override]
        fn data(self: &PlayHistoryCoreModel, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        fn row_count(self: &PlayHistoryCoreModel, parent: &QModelIndex) -> i32;
        #[cxx_override]
        fn role_names(self: &PlayHistoryCoreModel) -> QHash_i32_QByteArray;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[inherit]
        fn begin_reset_model(self: Pin<&mut PlayHistoryCoreModel>);
        #[inherit]
        fn end_reset_model(self: Pin<&mut PlayHistoryCoreModel>);
        #[inherit]
        unsafe fn begin_insert_rows(
            self: Pin<&mut PlayHistoryCoreModel>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );
        #[inherit]
        unsafe fn end_insert_rows(self: Pin<&mut PlayHistoryCoreModel>);
        #[inherit]
        unsafe fn begin_remove_rows(
            self: Pin<&mut PlayHistoryCoreModel>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );
        #[inherit]
        unsafe fn end_remove_rows(self: Pin<&mut PlayHistoryCoreModel>);
        #[inherit]
        unsafe fn begin_move_rows(
            self: Pin<&mut PlayHistoryCoreModel>,
            source_parent: &QModelIndex,
            source_first: i32,
            source_last: i32,
            destination_parent: &QModelIndex,
            destination_child: i32,
        ) -> bool;
        #[inherit]
        unsafe fn end_move_rows(self: Pin<&mut PlayHistoryCoreModel>);
        #[inherit]
        fn index(
            self: &PlayHistoryCoreModel,
            row: i32,
            column: i32,
            parent: &QModelIndex,
        ) -> QModelIndex;
        #[inherit]
        #[qsignal]
        fn data_changed(
            self: Pin<&mut PlayHistoryCoreModel>,
            top_left: &QModelIndex,
            bottom_right: &QModelIndex,
            roles: &QList_i32,
        );
    }

    impl cxx_qt::Threading for PlayHistoryCoreModel {}
}

pub use ffi::PlayHistoryCoreModel;

/// A change that the model reads for: the library changed, or the session or the offline mode changed.
#[derive(Default)]
struct Change {
    observed: Observed,
    library: bool,
}

impl Delta for Change {
    fn merge(&mut self, newer: Self) {
        self.observed.merge(newer.observed);
        self.library |= newer.library;
    }
}

/// The state of the model.
pub struct PlayHistoryCoreModelRust {
    session: *mut ffi::Backend,
    sort: SortSpec,
    count: i32,
    loaded: bool,
    grouped: bool,
    entries: RowsModel<PlayHistoryEntry>,
    /// Changes with each reload. The object drops the answer of an older read.
    generation: u64,
    /// True while a read runs. A reload during a read does not start a second read.
    reading: bool,
    watch: SessionWatch,
    registration: Option<Registration>,
}

impl Default for PlayHistoryCoreModelRust {
    fn default() -> Self {
        Self {
            session: std::ptr::null_mut(),
            sort: SortSpec::default(),
            count: 0,
            loaded: false,
            grouped: is_grouped(&StoreSortSpec::default()),
            entries: RowsModel::default(),
            generation: 0,
            reading: false,
            watch: SessionWatch::default(),
            registration: None,
        }
    }
}

rows_host!(RowsAccess, PlayHistoryCoreModel, PlayHistoryEntry, entries);

impl PlayHistoryCoreModel {
    unsafe fn set_session(mut self: Pin<&mut Self>, session: *mut ffi::Backend) {
        if self.rust().session == session {
            return;
        }
        self.as_mut().rust_mut().get_mut().session = session;
        if !session.is_null() {
            // SAFETY: `session` is a live `Flutterplay::Backend` on the Qt thread.
            unsafe {
                seed_from_backend(
                    &mut self.as_mut().rust_mut().get_mut().watch,
                    session.cast(),
                );
            }
            if self.rust().registration.is_none() {
                let registration = subscribe(
                    self.qt_thread(),
                    |update| match update {
                        Update::LibraryChanged { .. } => Some(Change {
                            observed: Observed::default(),
                            library: true,
                        }),
                        other => observe(other).map(|observed| Change {
                            observed,
                            library: false,
                        }),
                    },
                    Self::apply_change,
                );
                self.as_mut().rust_mut().get_mut().registration = Some(registration);
            }
        }
        self.as_mut().session_changed();
        self.reload();
    }

    fn apply_change(mut self: Pin<&mut Self>, change: Change) {
        let reload = {
            let state = self.as_mut().rust_mut().get_mut();
            state.watch.changed_by(&change.observed) | change.library
        };
        if reload {
            self.reload();
        }
    }

    fn set_sort(mut self: Pin<&mut Self>, sort: &SortSpec) {
        if self.rust().sort.field == sort.field && self.rust().sort.descending == sort.descending {
            return;
        }
        let grouped = is_grouped(&sort.to_store());
        {
            let state = self.as_mut().rust_mut().get_mut();
            state.sort = SortSpec {
                field: sort.field.clone(),
                descending: sort.descending,
            };
            state.grouped = grouped;
        }
        self.as_mut().sort_changed();
        self.reload();
    }

    fn reload(mut self: Pin<&mut Self>) {
        let reading = {
            let state = self.as_mut().rust_mut().get_mut();
            state.generation += 1;
            state.reading
        };
        // A read runs now. When it ends, it sees the new generation, drops its answer, and starts a new read.
        if !reading {
            self.start_read();
        }
    }

    /// Read the plays on a thread of its own. Without a session the list is empty and not loaded.
    fn start_read(mut self: Pin<&mut Self>) {
        if self.rust().session.is_null() {
            self.as_mut().set_entries(Vec::new());
            if self.rust().loaded {
                self.as_mut().rust_mut().get_mut().loaded = false;
                self.loaded_changed();
            }
            return;
        }
        let generation = {
            let state = self.as_mut().rust_mut().get_mut();
            state.reading = true;
            state.generation
        };
        let sort = effective(&self.rust().sort.to_store());
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let answer = match runtime::core() {
                Some(core) => block_on_core(core.play_history(sort)),
                None => Err(CoreError::new(ErrorCode::NoServer, "No server is set up.")),
            };
            let _ = thread.queue(move |model| model.finish_read(generation, answer));
        });
    }

    fn finish_read(
        mut self: Pin<&mut Self>,
        generation: u64,
        answer: Result<Vec<PlayHistoryEntry>, CoreError>,
    ) {
        self.as_mut().rust_mut().get_mut().reading = false;
        if generation != self.rust().generation {
            self.start_read();
            return;
        }
        match answer {
            Ok(entries) => {
                self.as_mut().set_entries(entries);
                if !self.rust().loaded {
                    self.as_mut().rust_mut().get_mut().loaded = true;
                    self.loaded_changed();
                }
            }
            // A page without a server has no history: the list is empty and not loaded.
            Err(error) if error.code == ErrorCode::NoServer => {
                self.as_mut().set_entries(Vec::new());
                if self.rust().loaded {
                    self.as_mut().rust_mut().get_mut().loaded = false;
                    self.loaded_changed();
                }
            }
            // The rows stay as they are. The next change of the library reads again.
            Err(error) => {
                eprintln!("flutterplay_desktop: the play history cannot be read: {error}")
            }
        }
    }

    fn set_entries(mut self: Pin<&mut Self>, entries: Vec<PlayHistoryEntry>) {
        let before = self.rust().count;
        if same_plays(self.rust().entries.as_slice(), &entries) {
            // The same plays in the same order. Only the data of a song changed, for example a star.
            refresh_all(&mut RowsAccess(self.as_mut()), entries);
        } else {
            apply_diff(&mut RowsAccess(self.as_mut()), ListDiff::Reset(entries));
        }
        let after = self.rust().entries.len() as i32;
        if before != after {
            self.as_mut().rust_mut().get_mut().count = after;
            self.count_changed();
        }
    }

    /// Remove all plays through the core. The core then raises LibraryChanged, and the model reads again.
    fn clear(self: Pin<&mut Self>) {
        if let Some(core) = runtime::core() {
            core.send(Command::ClearPlays);
        }
    }

    fn day_label(&self, day_key: &QString) -> QString {
        day_label_of(day_key)
    }

    fn item(&self, row: i32) -> QVariant {
        match self.rust().entries.get_signed(row) {
            Some(entry) => song_variant_of(&entry.song),
            None => QVariant::default(),
        }
    }

    fn songs(&self) -> QList<QVariant> {
        let mut songs = QList::<QVariant>::default();
        songs.reserve(self.rust().entries.len() as isize);
        for entry in self.rust().entries.iter() {
            songs.append(song_variant_of(&entry.song));
        }
        songs
    }

    fn row_count(&self, parent: &QModelIndex) -> i32 {
        if parent.is_valid() {
            0
        } else {
            self.rust().entries.len() as i32
        }
    }

    fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        let Some(entry) = (index.is_valid() && !index.parent().is_valid())
            .then(|| self.rust().entries.get_signed(index.row()))
            .flatten()
        else {
            return QVariant::default();
        };
        match row_value(entry, role) {
            Some(RowValue::Field(value)) => field_variant(value),
            Some(RowValue::PlayedAt(time)) => QVariant::from(&time),
            Some(RowValue::DayOf(time)) => QVariant::from(&day_key_of(time)),
            Some(RowValue::EntryId(id)) => QVariant::from(&id),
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

/// The day key of a time, from the shim.
pub(crate) fn day_key_of(played_at_ms: i64) -> QString {
    ffi::shim_day_key(played_at_ms)
}

/// The text of a day heading, from the shim.
pub(crate) fn day_label_of(day_key: &QString) -> QString {
    ffi::shim_day_label(day_key)
}

/// A song as a `Song` value in a QVariant, from the shim.
pub(crate) fn song_variant_of(song: &Song) -> QVariant {
    ffi::shim_song_variant(&song_map(song))
}
