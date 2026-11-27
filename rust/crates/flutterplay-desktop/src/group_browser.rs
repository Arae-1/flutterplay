//! `GroupBrowser`, the list of the groups on the local network. It is the Rust port of the C++ class `GroupBrowser`
//! (`src/group/groupbrowser.h`). The rules are in `flutterplay_desktop_logic::group_browser`.
//!
//! The core finds the groups and sends the list as `Update::GroupsFound`. The model keeps its rows in place: a new group is an insert,
//! a group that went away is a removal, and a group with new data is a change of its row, as in the C++ class. The model does not start or
//! stop the search. `GroupPlayback` sends the commands `GroupStartBrowsing` and `GroupStopBrowsing`. A stop gives an empty list, which
//! removes the rows.
//!
//! NAMES. The C++ class `GroupBrowser` is still in the program until the cutover ends, so this class is in the namespace
//! `Flutterplay::Rust`. The enum is `GroupBrowserAvailability`; QML sees `Availability` through the shim `GroupBrowserEnums`.

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{
    QByteArray, QHash, QHashPair_i32_QByteArray, QModelIndex, QString, QStringList, QVariant,
};
use flutterplay_core::{FoundGroup, FoundGroupStatus, Update};
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_desktop_logic::group_browser::{GroupValue, diff_groups, group_value, role_names};
use flutterplay_desktop_logic::rows::{RowsModel, apply_diff};

use crate::qt_support::dispatcher::subscribe;
use crate::qt_support::rows::rows_host;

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
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!(<QtCore/QAbstractListModel>);
        type QAbstractListModel;
    }

    /// Why a group can or cannot be joined. The values are those of the C++ enum `Availability`.
    #[qenum(GroupBrowser)]
    enum GroupBrowserAvailability {
        Joinable,
        VersionMismatch,
        Locked,
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[base = QAbstractListModel]
        #[namespace = "Flutterplay::Rust"]
        type GroupBrowser = super::GroupBrowserRust;

        #[cxx_override]
        fn data(self: &GroupBrowser, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        fn row_count(self: &GroupBrowser, parent: &QModelIndex) -> i32;
        #[cxx_override]
        fn role_names(self: &GroupBrowser) -> QHash_i32_QByteArray;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[inherit]
        fn begin_reset_model(self: Pin<&mut GroupBrowser>);
        #[inherit]
        fn end_reset_model(self: Pin<&mut GroupBrowser>);
        #[inherit]
        unsafe fn begin_insert_rows(
            self: Pin<&mut GroupBrowser>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );
        #[inherit]
        unsafe fn end_insert_rows(self: Pin<&mut GroupBrowser>);
        #[inherit]
        unsafe fn begin_remove_rows(
            self: Pin<&mut GroupBrowser>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );
        #[inherit]
        unsafe fn end_remove_rows(self: Pin<&mut GroupBrowser>);
        #[inherit]
        unsafe fn begin_move_rows(
            self: Pin<&mut GroupBrowser>,
            source_parent: &QModelIndex,
            source_first: i32,
            source_last: i32,
            destination_parent: &QModelIndex,
            destination_child: i32,
        ) -> bool;
        #[inherit]
        unsafe fn end_move_rows(self: Pin<&mut GroupBrowser>);
        #[inherit]
        fn index(self: &GroupBrowser, row: i32, column: i32, parent: &QModelIndex) -> QModelIndex;
        #[inherit]
        #[qsignal]
        fn data_changed(
            self: Pin<&mut GroupBrowser>,
            top_left: &QModelIndex,
            bottom_right: &QModelIndex,
            roles: &QList_i32,
        );
    }

    impl cxx_qt::Threading for GroupBrowser {}
    impl cxx_qt::Initialize for GroupBrowser {}
}

pub use ffi::GroupBrowser;

rows_host!(GroupRows, GroupBrowser, FoundGroup, rows);

/// The value of the enum for the status of a group. The numbers are those of the C++ enum `Availability`.
fn availability_of(status: FoundGroupStatus) -> ffi::GroupBrowserAvailability {
    match status {
        FoundGroupStatus::Joinable => ffi::GroupBrowserAvailability::Joinable,
        FoundGroupStatus::VersionMismatch => ffi::GroupBrowserAvailability::VersionMismatch,
        FoundGroupStatus::Locked => ffi::GroupBrowserAvailability::Locked,
    }
}

/// The newest list of the groups. The list that came last replaces the earlier one.
pub struct Found(Vec<FoundGroup>);

impl Delta for Found {
    fn merge(&mut self, newer: Self) {
        self.0 = newer.0;
    }
}

/// The state of the model.
#[derive(Default)]
pub struct GroupBrowserRust {
    rows: RowsModel<FoundGroup>,
    registration: Option<Registration>,
}

impl cxx_qt::Initialize for GroupBrowser {
    fn initialize(mut self: Pin<&mut Self>) {
        let registration = subscribe(
            self.qt_thread(),
            |update| match update {
                Update::GroupsFound(groups) => Some(Found(groups.clone())),
                _ => None,
            },
            Self::apply_found,
        );
        self.as_mut().rust_mut().get_mut().registration = Some(registration);
    }
}

impl GroupBrowser {
    /// Change the rows to the new list, one small change at a time.
    fn apply_found(mut self: Pin<&mut Self>, found: Found) {
        let changes = diff_groups(self.rust().rows.as_slice(), &found.0);
        for change in changes {
            apply_diff(&mut GroupRows(self.as_mut()), change);
        }
    }

    fn row_count(&self, parent: &QModelIndex) -> i32 {
        if parent.is_valid() {
            0
        } else {
            i32::try_from(self.rust().rows.len()).unwrap_or(i32::MAX)
        }
    }

    fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        let Some(group) = (index.is_valid() && !index.parent().is_valid())
            .then(|| self.rust().rows.get_signed(index.row()))
            .flatten()
        else {
            return QVariant::default();
        };
        match group_value(group, role) {
            Some(GroupValue::Text(text)) => QVariant::from(&QString::from(text)),
            Some(GroupValue::Texts(texts)) => {
                let list: QStringList = texts.iter().map(QString::from).collect();
                QVariant::from(&list)
            }
            Some(GroupValue::Int(number)) => QVariant::from(&number),
            Some(GroupValue::Bool(flag)) => QVariant::from(&flag),
            Some(GroupValue::Availability(status)) => QVariant::from(&availability_of(status).repr),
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
