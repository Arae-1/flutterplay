//! `GroupQueueModel`, the queue of a group as a list model. It is the Rust port of the C++ class `GroupQueueModel` (`src/group/groupmodels.h`). The rules are in
//! `flutterplay_desktop_logic::group_models`; what the three models share is in `group_models.rs`.
//!
//! The model takes the state of the group (`Update::Group`) from the dispatcher. Like the C++ class, it resets when what its roles show
//! changed. `GroupPlayback` owns the model, and QML reaches it through a property of `GroupPlayback`.
//!
//! NAMES. The C++ class is still in the program until the cutover ends, so this class is in the namespace `Flutterplay::Rust`.

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QHash, QHashPair_i32_QByteArray, QModelIndex, QVariant};
use flutterplay_desktop_logic::dispatcher::Registration;
use flutterplay_desktop_logic::group_models::{QUEUE_ROLES, QueueView, queue_value};

use crate::group_models::{Newest, count_of, names_of, state_of, variant_of};
use crate::qt_support::dispatcher::subscribe;

#[cxx_qt::bridge]
pub(crate) mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qbytearray.h");
        type QByteArray = cxx_qt_lib::QByteArray;
        include!("cxx-qt-lib/qhash_i32_QByteArray.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!(<QtCore/QAbstractListModel>);
        type QAbstractListModel;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[base = QAbstractListModel]
        #[namespace = "Flutterplay::Rust"]
        type GroupQueueModel = super::GroupQueueModelRust;

        /// The id of the item in a row. 0 for a row that does not exist.
        #[qinvokable]
        fn item_id_at(self: &GroupQueueModel, row: i32) -> u64;

        #[cxx_override]
        fn data(self: &GroupQueueModel, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        fn row_count(self: &GroupQueueModel, parent: &QModelIndex) -> i32;
        #[cxx_override]
        fn role_names(self: &GroupQueueModel) -> QHash_i32_QByteArray;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[inherit]
        fn begin_reset_model(self: Pin<&mut GroupQueueModel>);
        #[inherit]
        fn end_reset_model(self: Pin<&mut GroupQueueModel>);
    }

    impl cxx_qt::Threading for GroupQueueModel {}
    impl cxx_qt::Initialize for GroupQueueModel {}
}

pub use ffi::GroupQueueModel;

/// The state of the model.
#[derive(Default)]
pub struct GroupQueueModelRust {
    view: QueueView,
    registration: Option<Registration>,
}

impl cxx_qt::Initialize for GroupQueueModel {
    fn initialize(mut self: Pin<&mut Self>) {
        let registration = subscribe(self.qt_thread(), state_of, Self::apply_state);
        self.as_mut().rust_mut().get_mut().registration = Some(registration);
    }
}

impl GroupQueueModel {
    /// Show the new state. The model resets only when what the roles show changed.
    fn apply_state(mut self: Pin<&mut Self>, newest: Newest) {
        let view = QueueView::of(&newest.0);
        if view == self.rust().view {
            return;
        }
        self.as_mut().begin_reset_model();
        self.as_mut().rust_mut().get_mut().view = view;
        self.as_mut().end_reset_model();
    }

    fn item_id_at(&self, row: i32) -> u64 {
        self.rust().view.item_id_at(row)
    }

    fn row_count(&self, parent: &QModelIndex) -> i32 {
        if parent.is_valid() {
            0
        } else {
            count_of(self.rust().view.items.len())
        }
    }

    fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        let view = &self.rust().view;
        let row = (index.is_valid() && !index.parent().is_valid())
            .then(|| usize::try_from(index.row()).ok())
            .flatten();
        let Some(item) = row.and_then(|row| view.items.get(row)) else {
            return QVariant::default();
        };
        variant_of(queue_value(item, view.current, view.upcoming, role))
    }

    fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        names_of(&QUEUE_ROLES)
    }
}
