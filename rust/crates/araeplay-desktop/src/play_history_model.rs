//! The list of the plays of the user for the page "History". It is the Rust port of the C++ class `PlayHistoryModel`.
//!
//! One row for each play. The roles are the property names of the C++ class `Song` and three more: "playedAt" (the time of the play in
//! milliseconds since 1 January 1970), "dayKey" (the local date of the play as "yyyy-MM-dd", for the day headings), and "entryId".
//! A row shows the song of the library cache when the cache has it, and else the copy that the history made at the play.
//!
//! The model reads the history on its own read-only connection to the database file of the library (WAL mode). It reads again
//! when the C++ glue calls `reload()`. The glue calls it when the session or the library changes (see `playhistorylink.h`).
//! The read runs on a thread of its own. The answer of an older read is dropped.

use std::path::Path;
use std::pin::Pin;

use araeplay_core::ListDiff;
use araeplay_desktop_logic::history::{
    RowValue, effective, is_grouped, read_entries, role_names, row_value,
};
use araeplay_desktop_logic::rows::{RowsModel, apply_diff, refresh_all};
use araeplay_store::{PlayHistoryEntry, SortSpec as StoreSortSpec, StoreResult, same_plays};
use araeplay_types::Song;
use cxx::{ExternType, type_id};
use cxx_qt::casting::Upcast;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{
    QByteArray, QHash, QHashPair_i32_QByteArray, QList, QModelIndex, QString, QVariant,
};

use crate::qt_support::rows::rows_host;
use crate::qt_support::variant::{field_variant, song_map};

/// The C++ struct `Araeplay::SortSpec` (see `sortspec.h`): the field name and the direction of an order.
/// The layout is the layout of the C++ struct. A `static_assert` in `playhistorylink.h` checks the size.
#[repr(C)]
#[derive(Default)]
pub struct SortSpec {
    field: QString,
    descending: bool,
}

// SAFETY: the C++ struct holds a QString and a bool, and C++ can move it by a copy of the bytes (QString is trivially relocatable).
unsafe impl ExternType for SortSpec {
    type Id = type_id!("Araeplay::SortSpec");
    type Kind = cxx::kind::Trivial;
}

impl SortSpec {
    fn to_store(&self) -> StoreSortSpec {
        StoreSortSpec::new(self.field.to_string(), self.descending)
    }
}

#[cxx_qt::bridge(namespace = "Araeplay")]
mod ffi {
    #[namespace = ""]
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

    unsafe extern "C++" {
        include!("core/library/sortspec.h");
        type SortSpec = super::SortSpec;
        include!("ui/glue/session.h");
        type Session;
    }

    // The functions of the C++ glue that the model needs. See playhistorylink.h.
    #[namespace = "Araeplay::PlayHistoryLink"]
    unsafe extern "C++" {
        include!("ui/glue/playhistorylink.h");

        #[rust_name = "link_set_session"]
        unsafe fn setSession(model: Pin<&mut QAbstractListModel>, session: *mut Session);
        #[rust_name = "link_session"]
        fn session(model: &QAbstractListModel) -> *mut Session;
        #[rust_name = "link_database_path"]
        fn databasePath(model: &QAbstractListModel) -> QString;
        #[rust_name = "link_clear_plays"]
        fn clearPlays(model: Pin<&mut QAbstractListModel>);
        #[rust_name = "link_day_key"]
        fn dayKey(played_at_ms: i64) -> QString;
        #[rust_name = "link_day_label"]
        fn dayLabel(day_key: &QString) -> QString;
        #[rust_name = "link_song_variant"]
        fn songVariant(fields: &QMap_QString_QVariant) -> QVariant;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[base = QAbstractListModel]
        #[qproperty(*mut Session, session, READ = session_of, WRITE = set_session, NOTIFY = session_changed)]
        #[qproperty(SortSpec, sort, READ, WRITE = set_sort, NOTIFY = sort_changed)]
        #[qproperty(i32, count, READ, NOTIFY = count_changed)]
        #[qproperty(bool, loaded, READ, NOTIFY = loaded_changed)]
        #[qproperty(bool, grouped, READ, NOTIFY = sort_changed)]
        type PlayHistoryModel = super::PlayHistoryModelRust;

        /// The session of the link to the C++ glue.
        fn session_of(self: &PlayHistoryModel) -> *mut Session;
        /// Link the model to a session. The model reads the history of the library of the session.
        unsafe fn set_session(self: Pin<&mut PlayHistoryModel>, session: *mut Session);
        /// The order of the rows. An empty field gives the default: the newest play first.
        fn set_sort(self: Pin<&mut PlayHistoryModel>, sort: &SortSpec);

        #[qsignal]
        fn session_changed(self: Pin<&mut PlayHistoryModel>);
        #[qsignal]
        fn sort_changed(self: Pin<&mut PlayHistoryModel>);
        #[qsignal]
        fn count_changed(self: Pin<&mut PlayHistoryModel>);
        #[qsignal]
        fn loaded_changed(self: Pin<&mut PlayHistoryModel>);

        /// Read the rows again and show them when they differ. The C++ glue calls this when the library changes.
        #[qinvokable]
        fn reload(self: Pin<&mut PlayHistoryModel>);
        /// The song of a row as a Song value. Invalid for a wrong row.
        #[qinvokable]
        fn item(self: &PlayHistoryModel, row: i32) -> QVariant;
        /// The songs of all rows, in the order of the rows. For Player.playSongList().
        #[qinvokable]
        fn songs(self: &PlayHistoryModel) -> QList_QVariant;
        /// Remove all plays.
        #[qinvokable]
        fn clear(self: Pin<&mut PlayHistoryModel>);
        /// The text of a day heading: "Today", "Yesterday", or the date. "dayKey" is the role of the same name.
        #[qinvokable]
        fn day_label(self: &PlayHistoryModel, day_key: &QString) -> QString;

        #[cxx_override]
        fn data(self: &PlayHistoryModel, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        fn row_count(self: &PlayHistoryModel, parent: &QModelIndex) -> i32;
        #[cxx_override]
        fn role_names(self: &PlayHistoryModel) -> QHash_i32_QByteArray;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[inherit]
        fn begin_reset_model(self: Pin<&mut PlayHistoryModel>);
        #[inherit]
        fn end_reset_model(self: Pin<&mut PlayHistoryModel>);
        #[inherit]
        unsafe fn begin_insert_rows(
            self: Pin<&mut PlayHistoryModel>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );
        #[inherit]
        unsafe fn end_insert_rows(self: Pin<&mut PlayHistoryModel>);
        #[inherit]
        unsafe fn begin_remove_rows(
            self: Pin<&mut PlayHistoryModel>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );
        #[inherit]
        unsafe fn end_remove_rows(self: Pin<&mut PlayHistoryModel>);
        #[inherit]
        unsafe fn begin_move_rows(
            self: Pin<&mut PlayHistoryModel>,
            source_parent: &QModelIndex,
            source_first: i32,
            source_last: i32,
            destination_parent: &QModelIndex,
            destination_child: i32,
        ) -> bool;
        #[inherit]
        unsafe fn end_move_rows(self: Pin<&mut PlayHistoryModel>);
        #[inherit]
        fn index(
            self: &PlayHistoryModel,
            row: i32,
            column: i32,
            parent: &QModelIndex,
        ) -> QModelIndex;
        #[inherit]
        #[qsignal]
        fn data_changed(
            self: Pin<&mut PlayHistoryModel>,
            top_left: &QModelIndex,
            bottom_right: &QModelIndex,
            roles: &QList_i32,
        );
    }

    impl cxx_qt::Threading for PlayHistoryModel {}
}

pub use ffi::PlayHistoryModel;
use ffi::{
    Session, link_clear_plays, link_database_path, link_day_key, link_day_label, link_session,
    link_set_session, link_song_variant,
};

/// The state of the model.
pub struct PlayHistoryModelRust {
    sort: SortSpec,
    count: i32,
    loaded: bool,
    grouped: bool,
    entries: RowsModel<PlayHistoryEntry>,
    /// Changes with each reload. The answer of an older read is dropped.
    generation: u64,
    /// True while a read runs. A reload during a read does not start a second read.
    reading: bool,
}

impl Default for PlayHistoryModelRust {
    fn default() -> Self {
        Self {
            sort: SortSpec::default(),
            count: 0,
            loaded: false,
            grouped: is_grouped(&StoreSortSpec::default()),
            entries: RowsModel::default(),
            generation: 0,
            reading: false,
        }
    }
}

rows_host!(RowsAccess, PlayHistoryModel, PlayHistoryEntry, entries);

/// A song as a C++ `Song` value in a QVariant.
fn song_variant(song: &Song) -> QVariant {
    link_song_variant(&song_map(song))
}

impl PlayHistoryModel {
    fn session_of(&self) -> *mut Session {
        link_session(self.upcast())
    }

    unsafe fn set_session(mut self: Pin<&mut Self>, session: *mut Session) {
        if self.as_ref().session_of() == session {
            return;
        }
        // SAFETY: the caller gives a valid session or null.
        unsafe { link_set_session(self.as_mut().upcast_pin(), session) };
        self.as_mut().session_changed();
        self.reload();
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

    /// Read the plays on a thread of its own, or show an empty list when no library is open.
    fn start_read(mut self: Pin<&mut Self>) {
        let path = link_database_path(Upcast::upcast(&*self)).to_string();
        if path.is_empty() {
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
            let result = read_entries(Path::new(&path), &sort);
            let _ = thread.queue(move |model| model.finish_read(generation, result));
        });
    }

    fn finish_read(
        mut self: Pin<&mut Self>,
        generation: u64,
        result: StoreResult<Vec<PlayHistoryEntry>>,
    ) {
        self.as_mut().rust_mut().get_mut().reading = false;
        if generation != self.rust().generation {
            self.start_read();
            return;
        }
        let entries = match result {
            Ok(entries) => entries,
            Err(error) => {
                // The rows stay as they are. The next change of the library reads again.
                eprintln!("araeplay_desktop: the play history cannot be read: {error}");
                return;
            }
        };
        self.as_mut().set_entries(entries);
        if !self.rust().loaded {
            self.as_mut().rust_mut().get_mut().loaded = true;
            self.loaded_changed();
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

    fn clear(self: Pin<&mut Self>) {
        link_clear_plays(self.upcast_pin());
    }

    fn day_label(&self, day_key: &QString) -> QString {
        link_day_label(day_key)
    }

    fn item(&self, row: i32) -> QVariant {
        match self.rust().entries.get_signed(row) {
            Some(entry) => song_variant(&entry.song),
            None => QVariant::default(),
        }
    }

    fn songs(&self) -> QList<QVariant> {
        let mut songs = QList::<QVariant>::default();
        songs.reserve(self.rust().entries.len() as isize);
        for entry in self.rust().entries.iter() {
            songs.append(song_variant(&entry.song));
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
            Some(RowValue::DayOf(time)) => QVariant::from(&link_day_key(time)),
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
