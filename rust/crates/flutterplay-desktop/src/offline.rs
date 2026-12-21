//! `OfflineController` (QML name `Offline`), the offline cache for the user interface, and its list `OfflinePinsModel`. They are the Rust
//! port of the C++ classes `OfflineController` and `OfflinePinsModel` (`src/ui/glue/offlinecontroller.h`, `offlinepinsmodel.h`). The list
//! is a child of the controller, so both are in this file.
//!
//! The controller. The rules are in `flutterplay_desktop_logic::offline`. The core runs the downloads and the sync, and it sends its state
//! (`Update::Downloads`). The controller keeps the state of the pins in memory, so a row of a list asks for its state without a read of the
//! database. A thread reads the pins and the needed songs with `Core::offline_snapshot` at the start, at a change of the server, and when the
//! revision of the pins or the counts of the files change. The invokables send commands to the core. The stored settings (the folder, the
//! quality, and the choice flag) pass through the interface `OfflineSettingsStore` of the shim: the controller reads them once, when the
//! store is set, and it writes them after its own commands and after a change that the core reports.
//!
//! The differences to the C++ object: there is no throttle of 250 ms for the revision and the progress, because the core joins the states;
//! an unpin makes no check of the library, because the core does it; the controller reads the stored settings at the start and after its
//! own commands only.
//!
//! The list.
//! The rules are in `flutterplay_desktop_logic::offline_pins`. The rules keep the rows, and they give the operations that the model runs in
//! order. The model keeps a copy of the rows, and it changes the copy one operation at a time, with the Qt calls around each
//! operation: `beginInsertRows`, `beginRemoveRows`, and `dataChanged` with the roles that changed. The model never resets, because a
//! reset moves the scroll position and the keyboard focus of the popup.
//!
//! NAMES. The C++ class `OfflinePinsModel` is still in the program until the cutover ends, so this class is in the namespace
//! `Flutterplay::Rust`. The QML pages see the list as an anonymous type (the property `pins` of the object).

use std::pin::Pin;

use cxx_qt::Threading;
use flutterplay_core::{
    Command, DownloadsState, ExportOutcome, NoticeCode, PinFailure, SessionPhase,
    StoredOfflineSettings, Update,
};
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_desktop_logic::offline::{
    Changes, Controller, FolderEffect, ItemState, PinEffect, Problem,
};
use flutterplay_offline::offline_store::PinKind;
use flutterplay_offline::{
    OfflineQuality, OfflineSettings, OfflineSnapshot, OfflineStorage, RootProblem, StorageMoveError,
};

use cxx_qt::CxxQtType;
use cxx_qt_lib::{
    QByteArray, QHash, QHashPair_i32_QByteArray, QList, QModelIndex, QString, QStringList, QUrl,
    QVariant,
};
use flutterplay_desktop_logic::offline::StateTip;
use flutterplay_desktop_logic::offline_pins::{DetailPart, Op, PinList, ROLES, Role, Row};
use flutterplay_desktop_logic::offline_text::{self, OfflineText};
use flutterplay_offline::OfflineError;

use crate::qt_support::dispatcher::subscribe;
use crate::runtime;
use crate::search::block_on_core;

use ffi::{
    export_failed_text, export_saved_text, make_offline_pins_model, offline_format_bytes,
    offline_guard_text, offline_store_chosen, offline_store_directory, offline_store_quality,
    offline_store_values, offline_text_of, pin_failed_text, pin_failure_text, pin_kind_text,
    pin_missing_text, pin_ready_of_text, pin_song_count_text, redownload_failed_text,
    redownload_nothing_text, redownload_queued_text, state_tip_text,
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
        include!("cxx-qt-lib/core/qlist/qlist_QString.h");
        type QList_QString = cxx_qt_lib::QList<cxx_qt_lib::QString>;
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
        include!("cxx-qt-lib/qurl.h");
        type QUrl = cxx_qt_lib::QUrl;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!(<QtCore/QAbstractListModel>);
        type QAbstractListModel;
    }

    // The texts and the size format (src/ui/shim/offlinecontrollerparts.h and src/ui/shim/offlinetexts.h).
    #[namespace = "Flutterplay::Shim"]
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
        #[namespace = "Flutterplay::Rust"]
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

    // The shim of the object: the store of the stored settings, the make of the list, and the texts of the messages.
    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/offlinesettingsstore.h");
        type OfflineSettingsStore;
        #[rust_name = "offline_store_directory"]
        fn storedOfflineDirectory(store: &OfflineSettingsStore) -> QString;
        #[rust_name = "offline_store_quality"]
        fn storedOfflineQuality(store: &OfflineSettingsStore) -> QString;
        #[rust_name = "offline_store_chosen"]
        fn storedOfflineChosen(store: &OfflineSettingsStore) -> bool;
        #[rust_name = "offline_store_values"]
        fn storeOfflineValues(
            store: Pin<&mut OfflineSettingsStore>,
            storage_directory: &QString,
            quality_key: &QString,
            storage_chosen: bool,
        );

        include!("ui/shim/offlineparts.h");
        /// Make the list as a child of `parent`. `parent` shall point at a live `OfflineController`.
        #[allow(clippy::missing_safety_doc)]
        #[rust_name = "make_offline_pins_model"]
        unsafe fn makeOfflinePinsModel(parent: *mut OfflineController) -> *mut OfflinePinsModel;

        #[rust_name = "pin_failure_text"]
        fn pinFailedText(name: &QString, reason: &QString) -> QString;
        #[rust_name = "offline_guard_text"]
        fn offlineGuardText() -> QString;
        #[rust_name = "redownload_queued_text"]
        fn redownloadQueuedText(count: i32) -> QString;
        #[rust_name = "redownload_nothing_text"]
        fn redownloadNothingText() -> QString;
        #[rust_name = "redownload_failed_text"]
        fn redownloadFailedText() -> QString;
        #[rust_name = "export_saved_text"]
        fn exportSavedText(saved: i32, failed: i32) -> QString;
        #[rust_name = "export_failed_text"]
        fn exportFailedText(reason: &QString) -> QString;
    }

    /// The kinds of item. The values are the values of `PinKind`. QML sees the name `Kind` through the shim `OfflineControllerEnums`.
    #[qenum(OfflineController)]
    enum OfflineControllerKind {
        Song,
        Album,
        Playlist,
    }

    /// The state of an item. QML sees the name `ItemState` through the shim.
    #[qenum(OfflineController)]
    enum OfflineControllerItemState {
        NotPinned,
        Waiting,
        Downloading,
        Ready,
        Failed,
    }

    /// A problem that stops all downloads and needs the user. QML sees the name `Problem` through the shim.
    #[qenum(OfflineController)]
    enum OfflineControllerProblem {
        NoProblem,
        FolderMissing,
        DiskFull,
        WriteError,
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(i32, revision, READ = revision_value, NOTIFY = revision_changed)]
        #[qproperty(bool, has_pins, READ = has_pins_value, NOTIFY = has_pins_changed)]
        #[qproperty(*mut OfflinePinsModel, pins, READ)]
        #[qproperty(bool, storage_chosen, READ = storage_chosen_value, NOTIFY = storage_changed)]
        #[qproperty(QString, storage_directory, READ = storage_directory_value, NOTIFY = storage_changed)]
        #[qproperty(QString, default_directory, READ = default_directory_value)]
        #[qproperty(QStringList, formats, READ = formats_value, CONSTANT)]
        #[qproperty(QList_i32, bit_rates, READ = bit_rates_value, CONSTANT)]
        #[qproperty(QString, format, READ = format_value, NOTIFY = quality_changed)]
        #[qproperty(i32, bit_rate, READ = bit_rate_value, NOTIFY = quality_changed)]
        #[qproperty(i32, waiting_count, READ = waiting_count_value, NOTIFY = overview_changed)]
        #[qproperty(i32, failed_count, READ = failed_count_value, NOTIFY = overview_changed)]
        #[qproperty(i32, ready_count, READ = ready_count_value, NOTIFY = overview_changed)]
        #[qproperty(f64, used_bytes, READ = used_bytes_value, NOTIFY = overview_changed)]
        #[qproperty(QString, used_text, READ = used_text_value, NOTIFY = overview_changed)]
        #[qproperty(QString, free_text, READ = free_text_value, NOTIFY = free_text_changed)]
        #[qproperty(bool, downloading, READ = downloading_value, NOTIFY = downloading_changed)]
        #[qproperty(bool, paused, READ = paused_value, NOTIFY = paused_changed)]
        #[qproperty(i32, batch_done, READ = batch_done_value, NOTIFY = batch_changed)]
        #[qproperty(i32, batch_total, READ = batch_total_value, NOTIFY = batch_changed)]
        #[qproperty(f64, progress, READ = progress_value, NOTIFY = batch_changed)]
        #[qproperty(OfflineControllerProblem, problem, READ = problem_value, NOTIFY = problem_changed)]
        #[qproperty(QString, problem_text, READ = problem_text_value, NOTIFY = problem_changed)]
        #[qproperty(bool, moving, READ = moving_value, NOTIFY = move_changed)]
        #[qproperty(f64, move_progress, READ = move_progress_value, NOTIFY = move_changed)]
        #[qproperty(i32, move_files_done, READ = move_files_done_value, NOTIFY = move_changed)]
        #[qproperty(i32, move_files_total, READ = move_files_total_value, NOTIFY = move_changed)]
        #[qproperty(bool, button_visible, READ = button_visible_value, NOTIFY = button_visible_changed)]
        type OfflineController = super::OfflineControllerRust;

        #[qsignal]
        fn revision_changed(self: Pin<&mut OfflineController>);
        #[qsignal]
        fn has_pins_changed(self: Pin<&mut OfflineController>);
        #[qsignal]
        fn storage_changed(self: Pin<&mut OfflineController>);
        #[qsignal]
        fn quality_changed(self: Pin<&mut OfflineController>);
        #[qsignal]
        fn overview_changed(self: Pin<&mut OfflineController>);
        #[qsignal]
        fn free_text_changed(self: Pin<&mut OfflineController>);
        #[qsignal]
        fn downloading_changed(self: Pin<&mut OfflineController>);
        #[qsignal]
        fn paused_changed(self: Pin<&mut OfflineController>);
        #[qsignal]
        fn batch_changed(self: Pin<&mut OfflineController>);
        #[qsignal]
        fn problem_changed(self: Pin<&mut OfflineController>);
        #[qsignal]
        fn move_changed(self: Pin<&mut OfflineController>);
        #[qsignal]
        fn button_visible_changed(self: Pin<&mut OfflineController>);
        /// A short translated text for a passive notification.
        #[qsignal]
        fn message(self: Pin<&mut OfflineController>, text: &QString);
        /// The user pinned something and has not chosen a folder. The folder dialog shall open.
        #[qsignal]
        fn folder_choice_needed(self: Pin<&mut OfflineController>);
        /// A move ended. `text` is empty for a clean success.
        #[qsignal]
        fn move_finished(
            self: Pin<&mut OfflineController>,
            ok: bool,
            cancelled: bool,
            text: &QString,
        );

        fn revision_value(self: &OfflineController) -> i32;
        fn has_pins_value(self: &OfflineController) -> bool;
        fn storage_chosen_value(self: &OfflineController) -> bool;
        fn storage_directory_value(self: &OfflineController) -> QString;
        fn default_directory_value(self: &OfflineController) -> QString;
        fn formats_value(self: &OfflineController) -> QStringList;
        fn bit_rates_value(self: &OfflineController) -> QList_i32;
        fn format_value(self: &OfflineController) -> QString;
        fn bit_rate_value(self: &OfflineController) -> i32;
        fn waiting_count_value(self: &OfflineController) -> i32;
        fn failed_count_value(self: &OfflineController) -> i32;
        fn ready_count_value(self: &OfflineController) -> i32;
        fn used_bytes_value(self: &OfflineController) -> f64;
        fn used_text_value(self: &OfflineController) -> QString;
        fn free_text_value(self: &OfflineController) -> QString;
        fn downloading_value(self: &OfflineController) -> bool;
        fn paused_value(self: &OfflineController) -> bool;
        fn batch_done_value(self: &OfflineController) -> i32;
        fn batch_total_value(self: &OfflineController) -> i32;
        fn progress_value(self: &OfflineController) -> f64;
        fn problem_value(self: &OfflineController) -> OfflineControllerProblem;
        fn problem_text_value(self: &OfflineController) -> QString;
        fn moving_value(self: &OfflineController) -> bool;
        fn move_progress_value(self: &OfflineController) -> f64;
        fn move_files_done_value(self: &OfflineController) -> i32;
        fn move_files_total_value(self: &OfflineController) -> i32;
        fn button_visible_value(self: &OfflineController) -> bool;

        /// Set the store of the stored settings. The object reads the values at once and gives them to the core. The caller keeps the
        /// store alive as long as the object.
        unsafe fn set_settings_store(
            self: Pin<&mut OfflineController>,
            store: *mut OfflineSettingsStore,
        );

        /// Whether the item has a pin. The answer is true at once after `setPinned`, and false at once after an unpin.
        #[qinvokable]
        fn is_pinned(
            self: &OfflineController,
            kind: OfflineControllerKind,
            item_id: &QString,
        ) -> bool;
        #[qinvokable]
        fn song_state(self: &OfflineController, song_id: &QString) -> OfflineControllerItemState;
        #[qinvokable]
        fn album_state(self: &OfflineController, album_id: &QString) -> OfflineControllerItemState;
        #[qinvokable]
        fn playlist_state(
            self: &OfflineController,
            playlist_id: &QString,
        ) -> OfflineControllerItemState;
        /// The translated text of a state, for a tooltip.
        #[qinvokable]
        #[cxx_name = "stateText"]
        fn state_text(self: &OfflineController, state: OfflineControllerItemState) -> QString;
        /// The same for a song: a failed state gives the reason of the failure.
        #[qinvokable]
        #[cxx_name = "stateText"]
        fn state_text_of_song(
            self: &OfflineController,
            state: OfflineControllerItemState,
            song_id: &QString,
        ) -> QString;
        /// Pin or unpin. `name` is for the messages.
        #[qinvokable]
        fn set_pinned(
            self: Pin<&mut OfflineController>,
            kind: OfflineControllerKind,
            item_id: &QString,
            name: &QString,
            pinned: bool,
        );
        #[qinvokable]
        fn set_pinned_many(
            self: Pin<&mut OfflineController>,
            kind: OfflineControllerKind,
            item_ids: &QList_QString,
            names: &QList_QString,
            pinned: bool,
        );
        /// The first choice of the folder. A pin that waits for the choice starts after the user sets the folder.
        #[qinvokable]
        fn confirm_folder(self: Pin<&mut OfflineController>, directory: &QString);
        /// Drop the pin that waits for the choice of the folder.
        #[qinvokable]
        fn cancel_folder_choice(self: Pin<&mut OfflineController>);
        /// The translated reason that a folder cannot be used. Empty when it can be used. It does not create the folder.
        #[qinvokable]
        fn folder_problem(self: &OfflineController, directory: &QString) -> QString;
        /// The local path of the URL that a folder dialog gives.
        #[qinvokable]
        fn path_from_url(self: &OfflineController, url: &QUrl) -> QString;
        /// Move the files to another folder. Before the first choice it works as `confirmFolder`.
        #[qinvokable]
        fn change_folder(self: Pin<&mut OfflineController>, directory: &QString);
        #[qinvokable]
        fn cancel_move(self: Pin<&mut OfflineController>);
        /// Set the quality of the next downloads. `original` with any bit rate is the original file. A value that is not allowed does nothing.
        #[qinvokable]
        fn set_quality(self: Pin<&mut OfflineController>, format: &QString, bit_rate: i32);
        #[qinvokable]
        fn redownload_all(self: Pin<&mut OfflineController>);
        #[qinvokable]
        fn retry_failed(self: Pin<&mut OfflineController>);
        #[qinvokable]
        fn pause(self: Pin<&mut OfflineController>);
        /// Also the "Try again" of a problem: the downloader clears a full disk and a write error.
        #[qinvokable]
        fn resume(self: Pin<&mut OfflineController>);
        /// Read the free space of the folder once. The call asks the file system, so a binding shall not call it.
        #[qinvokable]
        fn refresh_free_space(self: Pin<&mut OfflineController>);
        /// Export a song, album, or playlist to the Downloads folder. `kind` is `Offline.Song`, `Offline.Album`, or `Offline.Playlist`.
        #[qinvokable]
        fn export_to_downloads(self: Pin<&mut OfflineController>, kind: i32, item_id: &QString);
    }

    impl cxx_qt::Threading for OfflineController {}
    impl cxx_qt::Initialize for OfflineController {}
}

pub use ffi::{
    OfflineController, OfflineControllerItemState, OfflineControllerKind, OfflineControllerProblem,
    OfflinePinsModel, OfflineSettingsStore,
};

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

/// What the object takes from the core.
enum Feed {
    Session {
        epoch: u64,
        ready: bool,
    },
    Offline(bool),
    Downloads(Box<DownloadsState>),
    PinFailed(PinFailure),
    Settings(StoredOfflineSettings),
    MoveFinished {
        ok: bool,
        cancelled: bool,
        error: StorageMoveError,
    },
    Notice {
        code: NoticeCode,
        detail: String,
    },
    ExportDone(ExportOutcome),
}

pub struct Feeds(Vec<Feed>);

impl Delta for Feeds {
    fn merge(&mut self, newer: Self) {
        for feed in newer.0 {
            // A state of the downloads replaces the state before it: the object compares each state with the state it applied last.
            match (&feed, self.0.last_mut()) {
                (Feed::Downloads(_), Some(last @ Feed::Downloads(_))) => *last = feed,
                _ => self.0.push(feed),
            }
        }
    }
}

/// The filter of the subscription. It runs on the pump thread.
fn feed_of(update: &Update) -> Option<Feeds> {
    let feed = match update {
        Update::Session(state) => Feed::Session {
            epoch: state.server_epoch,
            ready: state.phase == SessionPhase::Ready,
        },
        Update::Offline(state) => Feed::Offline(state.is_offline()),
        Update::Downloads(state) => Feed::Downloads(Box::new(state.clone())),
        Update::PinFailed(failure) => Feed::PinFailed(failure.clone()),
        Update::OfflineSettings(settings) => Feed::Settings(settings.clone()),
        Update::StorageMoveFinished {
            ok,
            cancelled,
            error,
        } => Feed::MoveFinished {
            ok: *ok,
            cancelled: *cancelled,
            error: *error,
        },
        Update::Notice(notice)
            if matches!(
                notice.code,
                NoticeCode::FolderChoiceNeeded
                    | NoticeCode::RedownloadQueued
                    | NoticeCode::RedownloadNothingToDo
                    | NoticeCode::RedownloadFailed
            ) =>
        {
            Feed::Notice {
                code: notice.code,
                detail: notice.detail.clone(),
            }
        }
        Update::ExportDone(outcome) => Feed::ExportDone(outcome.clone()),
        _ => return None,
    };
    Some(Feeds(vec![feed]))
}

/// The state of the object: the rules, the rows of the pin list, and what the object keeps for its calls.
pub struct OfflineControllerRust {
    controller: Controller,
    list: PinList,
    /// The list of the pins, a child of the object.
    pins: *mut OfflinePinsModel,
    /// The stored settings. The caller owns the store and keeps it alive as long as the object.
    store: *mut OfflineSettingsStore,
    free_text: QString,
    epoch: Option<u64>,
    ready: bool,
    /// Changes with each server. The answer of an older read does nothing.
    generation: u64,
    reloading: bool,
    reload_again: bool,
    /// The stored settings went to the core. They go again with the first update when the core was not there at the first try.
    settings_sent: bool,
    /// The number of notices "folder choice needed" that answer a pin of this object. The object has shown the dialog already.
    expected_notices: u32,
    registration: Option<Registration>,
}

impl Default for OfflineControllerRust {
    fn default() -> Self {
        let data_directory = runtime::data_dir().unwrap_or_default();
        Self {
            controller: Controller::new(&OfflineSettings::default_directory(&data_directory)),
            list: PinList::default(),
            pins: std::ptr::null_mut(),
            store: std::ptr::null_mut(),
            free_text: QString::default(),
            epoch: None,
            ready: false,
            generation: 0,
            reloading: false,
            reload_again: false,
            settings_sent: false,
            expected_notices: 0,
            registration: None,
        }
    }
}

impl Default for OfflineControllerKind {
    fn default() -> Self {
        Self::Song
    }
}

impl Default for OfflineControllerItemState {
    fn default() -> Self {
        Self::NotPinned
    }
}

impl Default for OfflineControllerProblem {
    fn default() -> Self {
        Self::NoProblem
    }
}

impl From<ItemState> for OfflineControllerItemState {
    fn from(state: ItemState) -> Self {
        match state {
            ItemState::NotPinned => Self::NotPinned,
            ItemState::Waiting => Self::Waiting,
            ItemState::Downloading => Self::Downloading,
            ItemState::Ready => Self::Ready,
            ItemState::Failed => Self::Failed,
        }
    }
}

impl From<OfflineControllerItemState> for ItemState {
    fn from(state: OfflineControllerItemState) -> Self {
        match state {
            OfflineControllerItemState::Waiting => Self::Waiting,
            OfflineControllerItemState::Downloading => Self::Downloading,
            OfflineControllerItemState::Ready => Self::Ready,
            OfflineControllerItemState::Failed => Self::Failed,
            _ => Self::NotPinned,
        }
    }
}

impl From<Problem> for OfflineControllerProblem {
    fn from(problem: Problem) -> Self {
        match problem {
            Problem::NoProblem => Self::NoProblem,
            Problem::FolderMissing => Self::FolderMissing,
            Problem::DiskFull => Self::DiskFull,
            Problem::WriteError => Self::WriteError,
        }
    }
}

/// The kind of pin of a value of QML.
fn pin_kind_of(kind: OfflineControllerKind) -> PinKind {
    match kind {
        OfflineControllerKind::Album => PinKind::Album,
        OfflineControllerKind::Playlist => PinKind::Playlist,
        _ => PinKind::Song,
    }
}

fn send(command: Command) {
    if let Some(core) = runtime::core() {
        core.send(command);
    }
}

/// The translated text of a number of the offline texts. Empty for no text.
fn text_of(text: Option<OfflineText>, number: i32) -> QString {
    text.map(|text| offline_text_of(text as u8, number))
        .unwrap_or_default()
}

impl cxx_qt::Initialize for OfflineController {
    fn initialize(mut self: Pin<&mut Self>) {
        let this: *mut OfflineController = {
            // SAFETY: the pointer is only used as the parent of the list. The object does not move.
            unsafe { self.as_mut().get_unchecked_mut() as *mut OfflineController }
        };
        // SAFETY: `this` is the object that is in its constructor now. The list is a child of it.
        let pins = unsafe { make_offline_pins_model(this) };
        let registration = subscribe(self.qt_thread(), feed_of, Self::apply_feeds);
        let state = self.as_mut().rust_mut().get_mut();
        state.pins = pins;
        state.registration = Some(registration);
        // The core can have a server already. A core that starts later sends its state, and the object reads the pins then.
        self.reload();
    }
}

impl OfflineController {
    fn apply_feeds(mut self: Pin<&mut Self>, feeds: Feeds) {
        for feed in feeds.0 {
            match feed {
                Feed::Session { epoch, ready } => self.as_mut().apply_session(epoch, ready),
                Feed::Offline(offline) => {
                    self.as_mut().rust_mut().get_mut().controller.offline = offline;
                }
                Feed::Downloads(state) => {
                    let changes = self
                        .as_mut()
                        .rust_mut()
                        .get_mut()
                        .controller
                        .apply_downloads(&state);
                    self.as_mut().emit(changes);
                    if changes.reload {
                        self.as_mut().reload();
                    }
                }
                Feed::PinFailed(failure) => self.as_mut().apply_pin_failed(failure),
                Feed::Settings(settings) => self.as_mut().apply_settings(&settings),
                Feed::MoveFinished {
                    ok,
                    cancelled,
                    error,
                } => self.as_mut().apply_move_finished(ok, cancelled, error),
                Feed::Notice { code, detail } => self.as_mut().apply_notice(code, &detail),
                Feed::ExportDone(outcome) => self.as_mut().apply_export_done(outcome),
            }
        }
    }

    /// The server changed, or the library is ready. A new server clears the state and reads the pins of the new server.
    fn apply_session(mut self: Pin<&mut Self>, epoch: u64, ready: bool) {
        let (changed, first, became_ready, settings_sent) = {
            let state = self.as_mut().rust_mut().get_mut();
            let changed = state.epoch != Some(epoch);
            let first = state.epoch.is_none();
            let became_ready = ready && !state.ready;
            state.epoch = Some(epoch);
            state.ready = ready;
            (changed, first, became_ready, state.settings_sent)
        };
        if !settings_sent {
            self.as_mut().send_settings();
        }
        if changed && !first {
            let changes = {
                let state = self.as_mut().rust_mut().get_mut();
                state.generation += 1;
                state.reloading = false;
                state.reload_again = false;
                state.controller.reset_for_server()
            };
            self.as_mut().show_pins();
            self.as_mut().emit(changes);
        }
        if changed || became_ready {
            self.reload();
        }
    }

    /// Read the pins and the needed songs on a thread. A read that runs already runs once more when it ends.
    fn reload(mut self: Pin<&mut Self>) {
        let Some(core) = runtime::core() else {
            return;
        };
        let generation = {
            let state = self.as_mut().rust_mut().get_mut();
            if state.reloading {
                state.reload_again = true;
                return;
            }
            state.reloading = true;
            state.generation
        };
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let answer = block_on_core(async { Ok(core.offline_snapshot().await) });
            let _ = thread.queue(move |object| object.apply_snapshot(generation, answer.ok()));
        });
    }

    fn apply_snapshot(
        mut self: Pin<&mut Self>,
        generation: u64,
        snapshot: Option<OfflineSnapshot>,
    ) {
        if generation != self.rust().generation {
            return;
        }
        let again = {
            let state = self.as_mut().rust_mut().get_mut();
            state.reloading = false;
            std::mem::take(&mut state.reload_again)
        };
        if let Some(snapshot) = snapshot {
            let changes = self
                .as_mut()
                .rust_mut()
                .get_mut()
                .controller
                .apply_snapshot(snapshot.pins, snapshot.songs);
            self.as_mut().show_pins();
            self.as_mut().emit(changes);
        }
        if again {
            self.reload();
        }
    }

    /// Give the list of the pins the pins of the controller. The rows that stay do not change.
    fn show_pins(mut self: Pin<&mut Self>) {
        let (ops, model) = {
            let state = self.as_mut().rust_mut().get_mut();
            (
                state
                    .list
                    .set_pins(&state.controller.pins, &state.controller),
                state.pins,
            )
        };
        Self::run_ops(model, ops);
    }

    /// Read the state and the texts of the rows again. The pins stay.
    fn refresh_rows(mut self: Pin<&mut Self>) {
        let (ops, model) = {
            let state = self.as_mut().rust_mut().get_mut();
            (state.list.refresh(&state.controller), state.pins)
        };
        Self::run_ops(model, ops);
    }

    fn run_ops(model: *mut OfflinePinsModel, ops: Vec<Op>) {
        if model.is_null() || ops.is_empty() {
            return;
        }
        // SAFETY: the model is a child of the object. It lives as long as the object does.
        unsafe { Pin::new_unchecked(&mut *model) }.apply_ops(ops);
    }

    /// Send the signal of each value that changed. The rows of the list follow the state.
    fn emit(mut self: Pin<&mut Self>, changes: Changes) {
        if changes.revision {
            self.as_mut().revision_changed();
        }
        if changes.has_pins {
            self.as_mut().has_pins_changed();
        }
        if changes.storage {
            self.as_mut().storage_changed();
        }
        if changes.quality {
            self.as_mut().quality_changed();
        }
        if changes.overview {
            self.as_mut().overview_changed();
        }
        if changes.downloading {
            self.as_mut().downloading_changed();
        }
        if changes.paused {
            self.as_mut().paused_changed();
        }
        if changes.batch {
            self.as_mut().batch_changed();
        }
        if changes.problem {
            self.as_mut().problem_changed();
        }
        if changes.moving {
            self.as_mut().move_changed();
        }
        if changes.button_visible {
            self.as_mut().button_visible_changed();
        }
        if changes.rows {
            self.refresh_rows();
        }
    }

    // The stored settings.

    /// The stored values: the folder as stored, the quality key, and the flag of the choice.
    fn stored_values(&self) -> (String, String, bool) {
        let controller = &self.rust().controller;
        (
            controller.stored_directory.clone(),
            controller.quality_key.clone(),
            controller.storage_chosen,
        )
    }

    /// Give the stored values to the core.
    fn send_settings(mut self: Pin<&mut Self>) {
        let (storage_directory, quality_key, storage_chosen) = self.stored_values();
        if runtime::core().is_none() {
            return;
        }
        send(Command::SetOfflineSettings {
            storage_directory,
            quality_key,
            storage_chosen,
        });
        self.as_mut().rust_mut().get_mut().settings_sent = true;
    }

    /// Write the values of the controller to the store.
    fn persist(mut self: Pin<&mut Self>) {
        let (directory, quality, chosen) = self.stored_values();
        let store = self.as_mut().rust_mut().get_mut().store;
        if store.is_null() {
            return;
        }
        // SAFETY: the caller of `set_settings_store` keeps the store alive as long as the object.
        let store = unsafe { Pin::new_unchecked(&mut *store) };
        offline_store_values(
            store,
            &QString::from(directory.as_str()),
            &QString::from(quality.as_str()),
            chosen,
        );
    }

    /// Set the store, read the stored values, and give them to the core. The caller keeps the store alive as long as the object.
    ///
    /// # Safety
    /// `store` shall be null, or point at a store that lives as long as the object.
    pub unsafe fn set_settings_store(mut self: Pin<&mut Self>, store: *mut OfflineSettingsStore) {
        self.as_mut().rust_mut().get_mut().store = store;
        if store.is_null() {
            return;
        }
        // SAFETY: the caller promises that the store is alive.
        let (directory, quality, chosen) = {
            let store = unsafe { &*store };
            (
                offline_store_directory(store).to_string(),
                offline_store_quality(store).to_string(),
                offline_store_chosen(store),
            )
        };
        let changes = self
            .as_mut()
            .rust_mut()
            .get_mut()
            .controller
            .apply_stored(&directory, &quality, chosen);
        self.as_mut().send_settings();
        self.emit(changes);
    }

    /// The core stored a new folder (the first choice, or a move): the store and the values of the object follow.
    fn apply_settings(mut self: Pin<&mut Self>, settings: &StoredOfflineSettings) {
        let changes = self.as_mut().rust_mut().get_mut().controller.apply_stored(
            &settings.storage_directory,
            &settings.quality_key,
            settings.storage_chosen,
        );
        self.as_mut().persist();
        self.emit(changes);
    }

    // The reading of the state.

    fn is_pinned(&self, kind: OfflineControllerKind, item_id: &QString) -> bool {
        self.rust()
            .controller
            .is_pinned(pin_kind_of(kind), &item_id.to_string())
    }

    fn song_state(&self, song_id: &QString) -> OfflineControllerItemState {
        self.rust()
            .controller
            .song_state(&song_id.to_string())
            .into()
    }

    fn album_state(&self, album_id: &QString) -> OfflineControllerItemState {
        self.rust()
            .controller
            .container_state(PinKind::Album, &album_id.to_string())
            .into()
    }

    fn playlist_state(&self, playlist_id: &QString) -> OfflineControllerItemState {
        self.rust()
            .controller
            .container_state(PinKind::Playlist, &playlist_id.to_string())
            .into()
    }

    fn state_text(&self, state: OfflineControllerItemState) -> QString {
        self.state_text_of_song(state, &QString::default())
    }

    fn state_text_of_song(&self, state: OfflineControllerItemState, song_id: &QString) -> QString {
        let tip = self
            .rust()
            .controller
            .state_tip(state.into(), &song_id.to_string());
        tip_text(&tip)
    }

    // The values of the properties.

    fn revision_value(&self) -> i32 {
        self.rust().controller.revision
    }

    fn has_pins_value(&self) -> bool {
        self.rust().controller.has_pins()
    }

    fn storage_chosen_value(&self) -> bool {
        self.rust().controller.storage_chosen
    }

    fn storage_directory_value(&self) -> QString {
        QString::from(self.rust().controller.effective_directory().as_str())
    }

    fn default_directory_value(&self) -> QString {
        QString::from(self.rust().controller.default_directory.as_str())
    }

    fn formats_value(&self) -> QStringList {
        let mut formats = QStringList::default();
        formats.append(QString::from("original"));
        for format in OfflineQuality::allowed_formats() {
            formats.append(QString::from(*format));
        }
        formats
    }

    fn bit_rates_value(&self) -> QList<i32> {
        let mut rates = QList::<i32>::default();
        for rate in OfflineQuality::allowed_bit_rates() {
            rates.append(*rate);
        }
        rates
    }

    /// The quality of the settings. The original file for a key that is not valid.
    fn quality(&self) -> OfflineQuality {
        OfflineQuality::from_key(&self.rust().controller.quality_key).unwrap_or_default()
    }

    fn format_value(&self) -> QString {
        let quality = self.quality();
        if quality.is_original() {
            QString::from("original")
        } else {
            QString::from(quality.format())
        }
    }

    fn bit_rate_value(&self) -> i32 {
        self.quality().bit_rate_kbps()
    }

    fn waiting_count_value(&self) -> i32 {
        self.rust().controller.waiting_count()
    }

    fn failed_count_value(&self) -> i32 {
        self.rust().controller.failed_count()
    }

    fn ready_count_value(&self) -> i32 {
        self.rust().controller.ready_count()
    }

    fn used_bytes_value(&self) -> f64 {
        self.rust().controller.used_bytes() as f64
    }

    fn used_text_value(&self) -> QString {
        offline_format_bytes(self.rust().controller.used_bytes())
    }

    fn free_text_value(&self) -> QString {
        self.rust().free_text.clone()
    }

    fn downloading_value(&self) -> bool {
        self.rust().controller.downloading
    }

    fn paused_value(&self) -> bool {
        self.rust().controller.paused
    }

    fn batch_done_value(&self) -> i32 {
        self.rust().controller.batch.done
    }

    fn batch_total_value(&self) -> i32 {
        self.rust().controller.batch.total
    }

    fn progress_value(&self) -> f64 {
        self.rust().controller.batch.progress
    }

    fn problem_value(&self) -> OfflineControllerProblem {
        self.rust().controller.problem.into()
    }

    fn problem_text_value(&self) -> QString {
        let controller = &self.rust().controller;
        if controller.problem == Problem::NoProblem {
            return QString::default();
        }
        text_of(offline_text::stop_reason(controller.stop_reason), 0)
    }

    fn moving_value(&self) -> bool {
        self.rust().controller.moving
    }

    fn move_progress_value(&self) -> f64 {
        self.rust().controller.move_progress
    }

    fn move_files_done_value(&self) -> i32 {
        self.rust().controller.move_files_done
    }

    fn move_files_total_value(&self) -> i32 {
        self.rust().controller.move_files_total
    }

    fn button_visible_value(&self) -> bool {
        self.rust().controller.button_visible
    }

    // The pins.

    fn set_pinned(
        mut self: Pin<&mut Self>,
        kind: OfflineControllerKind,
        item_id: &QString,
        name: &QString,
        pinned: bool,
    ) {
        let kind = pin_kind_of(kind);
        let item_id = item_id.to_string();
        let (changes, effect) = self.as_mut().rust_mut().get_mut().controller.set_pinned(
            kind,
            &item_id,
            &name.to_string(),
            pinned,
        );
        match effect {
            PinEffect::Nothing => {}
            PinEffect::OfflineGuard => {
                let text = offline_guard_text();
                self.as_mut().message(&text);
            }
            PinEffect::Unpin => send(Command::Unpin { kind, item_id }),
            PinEffect::Pin => send(Command::Pin { kind, item_id }),
            PinEffect::AskFolder { first_request } => {
                if first_request {
                    self.as_mut().folder_choice_needed();
                }
            }
        }
        self.emit(changes);
    }

    fn set_pinned_many(
        mut self: Pin<&mut Self>,
        kind: OfflineControllerKind,
        item_ids: &QList<QString>,
        names: &QList<QString>,
        pinned: bool,
    ) {
        let names_vec: Vec<QString> = names.iter().cloned().collect();
        for (idx, item_id) in item_ids.iter().enumerate() {
            let name = names_vec.get(idx).cloned().unwrap_or_default();
            self.as_mut().set_pinned(kind, item_id, &name, pinned);
        }
    }

    fn apply_pin_failed(mut self: Pin<&mut Self>, failure: PinFailure) {
        let (changes, shown) = self.as_mut().rust_mut().get_mut().controller.pin_failed(
            failure.kind,
            &failure.item_id,
            failure.error,
        );
        if let Some((name, error)) = shown {
            let reason = text_of(offline_text::pin_error(error), 0);
            let text = pin_failure_text(&QString::from(name.as_str()), &reason);
            self.as_mut().message(&text);
        }
        self.emit(changes);
    }

    fn apply_notice(mut self: Pin<&mut Self>, code: NoticeCode, detail: &str) {
        match code {
            NoticeCode::FolderChoiceNeeded => {
                let ask = {
                    let state = self.as_mut().rust_mut().get_mut();
                    if state.expected_notices > 0 {
                        state.expected_notices -= 1;
                        false
                    } else {
                        // A pin that this object holds has the dialog already.
                        state.controller.requests.is_empty()
                    }
                };
                if ask {
                    self.folder_choice_needed();
                }
            }
            NoticeCode::RedownloadQueued => {
                let text = redownload_queued_text(detail.parse().unwrap_or(0));
                self.message(&text);
            }
            NoticeCode::RedownloadNothingToDo => {
                let text = redownload_nothing_text();
                self.message(&text);
            }
            NoticeCode::RedownloadFailed => {
                let text = redownload_failed_text();
                self.message(&text);
            }
            _ => {}
        }
    }

    // The folder.

    fn folder_problem(&self, directory: &QString) -> QString {
        let clean = OfflineSettings::clean_directory(&directory.to_string());
        let problem = if clean.is_empty() {
            RootProblem::NotAbsolute
        } else {
            OfflineStorage::check_root(&clean, false)
        };
        text_of(offline_text::folder_problem(problem), 0)
    }

    fn path_from_url(&self, url: &QUrl) -> QString {
        if url.is_local_file() {
            url.to_local_file().unwrap_or_default()
        } else {
            QString::default()
        }
    }

    fn confirm_folder(mut self: Pin<&mut Self>, directory: &QString) {
        let (changes, effect) = self
            .as_mut()
            .rust_mut()
            .get_mut()
            .controller
            .confirm_folder(&directory.to_string(), |folder| {
                OfflineStorage::check_root(folder, true)
            });
        self.apply_folder_effect(changes, effect);
    }

    fn change_folder(mut self: Pin<&mut Self>, directory: &QString) {
        let (changes, effect) = self
            .as_mut()
            .rust_mut()
            .get_mut()
            .controller
            .change_folder(&directory.to_string(), |folder| {
                OfflineStorage::check_root(folder, true)
            });
        self.apply_folder_effect(changes, effect);
    }

    fn apply_folder_effect(mut self: Pin<&mut Self>, changes: Changes, effect: FolderEffect) {
        match effect {
            FolderEffect::Nothing => {}
            FolderEffect::Refused(problem) => {
                let text = text_of(offline_text::folder_problem(problem), 0);
                self.as_mut().message(&text);
            }
            FolderEffect::Confirm { directory, pins } => {
                // A folder that comes with the first choice is stored at once. The core stores it too, and it starts the sync.
                let first_choice = !directory.is_empty();
                if first_choice {
                    self.as_mut().persist();
                }
                send(Command::ConfirmFolder { directory });
                for pin in pins {
                    send(Command::Pin {
                        kind: pin.kind,
                        item_id: pin.item_id,
                    });
                }
                if first_choice {
                    self.as_mut().refresh_free_space();
                }
            }
            FolderEffect::Move { directory } => send(Command::ChangeStorageDirectory { directory }),
        }
        self.emit(changes);
    }

    fn cancel_folder_choice(mut self: Pin<&mut Self>) {
        let (changes, dropped) = self
            .as_mut()
            .rust_mut()
            .get_mut()
            .controller
            .cancel_folder_choice();
        if dropped {
            send(Command::CancelFolderChoice);
        }
        self.emit(changes);
    }

    fn cancel_move(self: Pin<&mut Self>) {
        send(Command::CancelStorageMove);
    }

    fn apply_move_finished(
        mut self: Pin<&mut Self>,
        ok: bool,
        cancelled: bool,
        error: StorageMoveError,
    ) {
        let (changes, refresh) = self
            .as_mut()
            .rust_mut()
            .get_mut()
            .controller
            .move_finished(ok);
        self.as_mut().emit(changes);
        if refresh {
            self.as_mut().refresh_free_space();
        }
        let text = text_of(offline_text::move_error(error), 0);
        self.move_finished(ok, cancelled, &text);
    }

    /// Read the free space of the folder once. The call asks the file system.
    fn refresh_free_space(mut self: Pin<&mut Self>) {
        let directory = self.rust().controller.effective_directory();
        let free = OfflineStorage::free_bytes(&directory);
        let text = if free < 0 {
            QString::default()
        } else {
            offline_format_bytes(free)
        };
        if text != self.rust().free_text {
            self.as_mut().rust_mut().get_mut().free_text = text;
            self.free_text_changed();
        }
    }

    // The quality and the downloader.

    fn set_quality(mut self: Pin<&mut Self>, format: &QString, bit_rate: i32) {
        let Some(key) = Controller::quality_key_for(&format.to_string(), bit_rate) else {
            return;
        };
        let changes = self
            .as_mut()
            .rust_mut()
            .get_mut()
            .controller
            .apply_quality(&key);
        if changes.quality {
            self.as_mut().persist();
            self.as_mut().send_settings();
        }
        self.emit(changes);
    }

    fn redownload_all(self: Pin<&mut Self>) {
        send(Command::RedownloadAll);
    }

    fn retry_failed(self: Pin<&mut Self>) {
        send(Command::RetryFailedDownloads);
    }

    fn pause(self: Pin<&mut Self>) {
        send(Command::PauseDownloads);
    }

    fn resume(self: Pin<&mut Self>) {
        send(Command::ResumeDownloads);
    }

    fn export_to_downloads(mut self: Pin<&mut Self>, kind: i32, item_id: &QString) {
        if self.rust().controller.offline {
            let text = offline_guard_text();
            self.as_mut().message(&text);
            return;
        }
        let kind = match kind {
            1 => PinKind::Album,
            2 => PinKind::Playlist,
            _ => PinKind::Song,
        };
        let item_id = item_id.to_string();
        if item_id.is_empty() {
            return;
        }
        send(Command::ExportToDownloads { kind, item_id });
    }

    fn apply_export_done(mut self: Pin<&mut Self>, outcome: ExportOutcome) {
        let text = if outcome.saved == 0 {
            export_failed_text(&QString::from(outcome.first_error.as_str()))
        } else {
            let saved = i32::try_from(outcome.saved).unwrap_or(i32::MAX);
            let failed = i32::try_from(outcome.failed).unwrap_or(i32::MAX);
            export_saved_text(saved, failed)
        };
        self.as_mut().message(&text);
    }
}
