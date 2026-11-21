//! `OfflinePinsModel`, the list of the pins of the offline cache, as a list model. It is the Rust port of the C++ class `OfflinePinsModel`
//! (`src/ui/glue/offlinepinsmodel.h`). The model is the child of the object `OfflineController`, which lives in this file too.
//!
//! The rules are in `araeplay_desktop_logic::offline_pins`. The rules keep the rows, and they give the operations that the model runs in
//! order. The model keeps a copy of the rows, and it changes the copy one operation at a time, with the Qt calls around each
//! operation: `beginInsertRows`, `beginRemoveRows`, and `dataChanged` with the roles that changed. The model never resets, because a
//! reset moves the scroll position and the keyboard focus of the popup.
//!
//! NAMES. The C++ class `OfflinePinsModel` is still in the program until the cutover ends, so this class is in the namespace
//! `Araeplay::Rust`. The QML pages see the list as an anonymous type (the property `pins` of the object).

use std::pin::Pin;

use araeplay_desktop_logic::offline::StateTip;
use araeplay_desktop_logic::offline_pins::{DetailPart, Op, ROLES, Role, Row};
use araeplay_desktop_logic::offline_text;
use araeplay_offline::OfflineError;
use cxx_qt::CxxQtType;
use cxx_qt_lib::{
    QByteArray, QHash, QHashPair_i32_QByteArray, QList, QModelIndex, QString, QVariant,
};

use ffi::{
    offline_format_bytes, offline_text_of, pin_failed_text, pin_kind_text, pin_missing_text,
    pin_ready_of_text, pin_song_count_text, state_tip_text,
};

/// The separator of the parts of the detail text.
const DETAIL_SEPARATOR: &str = " · ";

#[cxx_qt::bridge]
pub(crate) mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qbytearray.h");
        type QByteArray = cxx_qt_lib::QByteArray;
        include!("cxx-qt-lib/qhash_i32_QByteArray.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
        include!("cxx-qt-lib/core/qlist/qlist_i32.h");
        type QList_i32 = cxx_qt_lib::QList<i32>;
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!(<QtCore/QAbstractListModel>);
        type QAbstractListModel;
    }

    // The texts and the size format (src/ui/shim/offlinecontrollerparts.h and src/ui/shim/offlinetexts.h).
    #[namespace = "Araeplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/offlinecontrollerparts.h");
        #[rust_name = "offline_format_bytes"]
        fn formatBytes(bytes: i64) -> QString;
        #[rust_name = "pin_kind_text"]
        fn kindText(kind: u8) -> QString;
        #[rust_name = "pin_song_count_text"]
        fn songCountText(songs: i32) -> QString;
        #[rust_name = "pin_ready_of_text"]
        fn readyOfText(playable: i32, all: i32) -> QString;
        #[rust_name = "pin_failed_text"]
        fn failedText(count: i32) -> QString;
        #[rust_name = "pin_missing_text"]
        fn missingText(count: i32) -> QString;
        #[rust_name = "state_tip_text"]
        fn stateTipText(state: u8, reason: &QString) -> QString;
        include!("ui/shim/offlinetexts.h");
        #[rust_name = "offline_text_of"]
        fn offlineText(id: u8, number: i32) -> QString;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[base = QAbstractListModel]
        #[namespace = "Araeplay::Rust"]
        type OfflinePinsModel = super::OfflinePinsModelRust;

        #[cxx_override]
        fn data(self: &OfflinePinsModel, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        fn row_count(self: &OfflinePinsModel, parent: &QModelIndex) -> i32;
        #[cxx_override]
        fn role_names(self: &OfflinePinsModel) -> QHash_i32_QByteArray;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[inherit]
        unsafe fn begin_insert_rows(
            self: Pin<&mut OfflinePinsModel>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );
        #[inherit]
        unsafe fn end_insert_rows(self: Pin<&mut OfflinePinsModel>);
        #[inherit]
        unsafe fn begin_remove_rows(
            self: Pin<&mut OfflinePinsModel>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );
        #[inherit]
        unsafe fn end_remove_rows(self: Pin<&mut OfflinePinsModel>);
        #[inherit]
        fn index(
            self: &OfflinePinsModel,
            row: i32,
            column: i32,
            parent: &QModelIndex,
        ) -> QModelIndex;
        #[inherit]
        #[qsignal]
        fn data_changed(
            self: Pin<&mut OfflinePinsModel>,
            top_left: &QModelIndex,
            bottom_right: &QModelIndex,
            roles: &QList_i32,
        );
    }
}

pub use ffi::OfflinePinsModel;

/// The rows of the model. The model changes them with the operations of the rules.
#[derive(Default)]
pub struct OfflinePinsModelRust {
    rows: Vec<Row>,
}

/// The translated text of the reason of a failed file. Empty when the reason is no error.
pub fn reason_text(reason: OfflineError) -> QString {
    match offline_text::file_error(reason.code(), reason.status()) {
        Some(text) => offline_text_of(text as u8, reason.status()),
        None => QString::default(),
    }
}

/// The translated tooltip of a state.
pub fn tip_text(tip: &StateTip) -> QString {
    let (state, reason) = match tip {
        StateTip::None => (0, QString::default()),
        StateTip::Waiting => (1, QString::default()),
        StateTip::Downloading => (2, QString::default()),
        StateTip::Ready => (3, QString::default()),
        StateTip::Failed { reason } => (4, reason.map(reason_text).unwrap_or_default()),
    };
    state_tip_text(state, &reason)
}

/// The text of one part of the detail of a row.
fn part_text(part: &DetailPart) -> QString {
    match part {
        DetailPart::Kind(kind) => pin_kind_text(*kind as u8),
        DetailPart::SongSize(bytes) | DetailPart::Size(bytes) => offline_format_bytes(*bytes),
        DetailPart::SongState(tip) => tip_text(tip),
        DetailPart::Songs(songs) => pin_song_count_text(*songs),
        DetailPart::ReadyOf { playable, all } => pin_ready_of_text(*playable, *all),
        DetailPart::Failed(count) => pin_failed_text(*count),
        DetailPart::Missing(count) => pin_missing_text(*count),
    }
}

/// The detail text of a row: the texts of its parts, with the separator between them.
fn detail_text(row: &Row) -> QString {
    let parts: Vec<String> = row
        .detail
        .iter()
        .map(|part| part_text(part).to_string())
        .collect();
    QString::from(parts.join(DETAIL_SEPARATOR).as_str())
}

/// The value of a role of a row.
fn role_value(row: &Row, role: Role) -> QVariant {
    let pin = &row.pin;
    match role {
        Role::Kind => QVariant::from(&(pin.kind as i32)),
        Role::ItemId => QVariant::from(&QString::from(pin.item_id.as_str())),
        Role::Name => QVariant::from(&QString::from(pin.name.as_str())),
        Role::CoverArtId => QVariant::from(&QString::from(pin.cover_art_id.as_str())),
        Role::SongCount => QVariant::from(&pin.song_count),
        Role::PlayableCount => QVariant::from(&pin.playable_count),
        Role::PendingCount => QVariant::from(&pin.pending_count),
        Role::FailedCount => QVariant::from(&pin.failed_count),
        Role::MissingCount => QVariant::from(&pin.missing_count),
        Role::ChangedCount => QVariant::from(&pin.changed_count),
        // The C++ model gives the size as a double, so a size above 2 GiB keeps its value in QML.
        Role::Bytes => QVariant::from(&(pin.bytes as f64)),
        Role::SizeText => QVariant::from(&offline_format_bytes(pin.bytes)),
        Role::ItemState => QVariant::from(&(row.state as i32)),
        Role::Detail => QVariant::from(&detail_text(row)),
    }
}

impl OfflinePinsModel {
    /// Run the operations of the rules in order. Each operation has its Qt calls: a row that leaves, a row that comes, or a row
    /// that changes the roles that the operation names.
    pub fn apply_ops(mut self: Pin<&mut Self>, ops: Vec<Op>) {
        for op in ops {
            match op {
                Op::Remove { row } => {
                    let position = row_number(row);
                    // SAFETY: the row is a row of the copy that the model holds. The copy loses it between the two calls.
                    unsafe {
                        self.as_mut().begin_remove_rows(
                            &QModelIndex::default(),
                            position,
                            position,
                        );
                    }
                    self.as_mut().rust_mut().get_mut().rows.remove(row);
                    // SAFETY: this ends the removal that began above.
                    unsafe { self.as_mut().end_remove_rows() };
                }
                Op::Insert { row, data } => {
                    let position = row_number(row);
                    // SAFETY: the row is at most the number of rows. The copy gets the row between the two calls.
                    unsafe {
                        self.as_mut().begin_insert_rows(
                            &QModelIndex::default(),
                            position,
                            position,
                        );
                    }
                    self.as_mut().rust_mut().get_mut().rows.insert(row, data);
                    // SAFETY: this ends the insertion that began above.
                    unsafe { self.as_mut().end_insert_rows() };
                }
                Op::Change { row, roles, data } => {
                    self.as_mut().rust_mut().get_mut().rows[row] = data;
                    let index = self.index(row_number(row), 0, &QModelIndex::default());
                    let mut list = QList::<i32>::default();
                    for role in roles {
                        list.append(role as i32);
                    }
                    self.as_mut().data_changed(&index, &index, &list);
                }
            }
        }
    }

    fn row_count(&self, parent: &QModelIndex) -> i32 {
        if parent.is_valid() {
            0
        } else {
            row_number(self.rust().rows.len())
        }
    }

    fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        let Some(row) = (index.is_valid() && !index.parent().is_valid())
            .then(|| usize::try_from(index.row()).ok())
            .flatten()
            .and_then(|row| self.rust().rows.get(row))
        else {
            return QVariant::default();
        };
        match Role::from_number(role) {
            Some(role) => role_value(row, role),
            None => QVariant::default(),
        }
    }

    fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        let mut names = QHash::<QHashPair_i32_QByteArray>::default();
        for (role, name) in ROLES {
            names.insert(role as i32, QByteArray::from(name));
        }
        names
    }
}

/// A row number for Qt. A list never has more rows than an `i32` holds.
fn row_number(row: usize) -> i32 {
    i32::try_from(row).unwrap_or(i32::MAX)
}
