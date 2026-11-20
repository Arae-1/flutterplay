//! Spike of slice S1 (RUST_PLAN.md, section 34.2). It answers six questions about cxx-qt 0.10.0. The module is temporary: the commit after
//! the spike removes it. The test that uses it is `tst_s1spike` in `rust/autotests/spike`.

use std::pin::Pin;

use cxx_qt::CxxQtType;
use cxx_qt_lib::{QByteArray, QModelIndex, QString};

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qbytearray.h");
        type QByteArray = cxx_qt_lib::QByteArray;
        include!("cxx-qt-lib/qhash_i32_QByteArray.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!(<QtCore/QAbstractListModel>);
        type QAbstractListModel;
        include!(<QtQuick/QQuickItem>);
        type QQuickItem;
        include!(<QtQuick/QSGNode>);
        type QSGNode;
        // A cxx name cannot hold "::", so the header quickitemtypes.h gives the nested types of QQuickItem plain names.
        include!("ui/shim/quickitemtypes.h");
        type QQuickItemUpdatePaintNodeData;
        type QQuickItemFlag = super::QQuickItemFlag;
    }

    // Question 4: a Q_ENUM of a Rust object.
    #[qenum(SpikeSingleton)]
    enum SpikeState {
        Idle,
        Running,
    }

    // Question 1: a singleton with a C++ create(). Question 4: the enum and a property of the enum type.
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Araeplay"]
        #[qproperty(i32, value)]
        #[qproperty(SpikeState, state)]
        type SpikeSingleton = super::SpikeSingletonRust;

        #[qinvokable]
        fn bump(self: Pin<&mut SpikeSingleton>, by: i32) -> i32;
    }

    // Question 6: a type that the engine makes (no create(), the pattern of StreamFormat).
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Araeplay"]
        type SpikeTexts = super::SpikeTextsRust;

        #[qinvokable]
        fn label(self: &SpikeTexts, number: i32) -> QString;
    }

    // Question 6: a type with only values, never made in QML (the pattern of GroupMode and PlayQueue).
    #[qenum(SpikeMode)]
    enum SpikeModeValue {
        Equal,
        HostControl,
    }

    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Araeplay"]
        type SpikeMode = super::SpikeModeRust;
    }

    // Question 2: a list model with begin_insert_rows, begin_remove_rows, and begin_move_rows.
    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Araeplay"]
        #[base = QAbstractListModel]
        #[qproperty(i32, count, READ, NOTIFY = count_changed)]
        type SpikeRows = super::SpikeRowsRust;

        #[qsignal]
        fn count_changed(self: Pin<&mut SpikeRows>);

        #[qinvokable]
        fn insert_row(self: Pin<&mut SpikeRows>, at: i32, value: i32);
        #[qinvokable]
        fn remove_row(self: Pin<&mut SpikeRows>, at: i32);
        #[qinvokable]
        fn move_row(self: Pin<&mut SpikeRows>, from: i32, to: i32);

        #[cxx_override]
        fn data(self: &SpikeRows, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        fn row_count(self: &SpikeRows, parent: &QModelIndex) -> i32;
        #[cxx_override]
        fn role_names(self: &SpikeRows) -> QHash_i32_QByteArray;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[inherit]
        unsafe fn begin_insert_rows(
            self: Pin<&mut SpikeRows>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );
        #[inherit]
        unsafe fn end_insert_rows(self: Pin<&mut SpikeRows>);
        #[inherit]
        unsafe fn begin_remove_rows(
            self: Pin<&mut SpikeRows>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );
        #[inherit]
        unsafe fn end_remove_rows(self: Pin<&mut SpikeRows>);
        #[inherit]
        unsafe fn begin_move_rows(
            self: Pin<&mut SpikeRows>,
            source_parent: &QModelIndex,
            source_first: i32,
            source_last: i32,
            destination_parent: &QModelIndex,
            destination_child: i32,
        ) -> bool;
        #[inherit]
        unsafe fn end_move_rows(self: Pin<&mut SpikeRows>);
    }

    // Question 3: a QQuickItem subclass. The item counts the calls of updatePaintNode.
    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Araeplay"]
        #[base = QQuickItem]
        #[qproperty(f64, level)]
        #[qproperty(i32, paint_count, READ, NOTIFY = paint_count_changed)]
        type SpikeItem = super::SpikeItemRust;

        #[qsignal]
        fn paint_count_changed(self: Pin<&mut SpikeItem>);

        /// Qt calls this on the render thread. The item has to set ItemHasContents first.
        #[cxx_override]
        #[cxx_name = "updatePaintNode"]
        unsafe fn update_paint_node(
            self: Pin<&mut SpikeItem>,
            old_node: *mut QSGNode,
            data: *mut QQuickItemUpdatePaintNodeData,
        ) -> *mut QSGNode;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[inherit]
        fn set_flag(self: Pin<&mut SpikeItem>, flag: QQuickItemFlag, enabled: bool);
        #[inherit]
        fn update(self: Pin<&mut SpikeItem>);
    }

    // The QML engine makes an item with the default constructor. The generated constructor takes a QObject, but QQuickItem needs a QQuickItem.
    impl cxx_qt::Initialize for SpikeItem {}

    // Question 5: the data of a cover. A C++ provider calls this function (see the test).
    #[namespace = "Araeplay::Spike"]
    extern "Rust" {
        fn spike_cover_bytes(id: &QString) -> QByteArray;
    }
}

/// `QQuickItem::Flag` as a plain value. The C++ enum has the size of an int.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct QQuickItemFlag(i32);

// SAFETY: the C++ enum is a trivially relocatable int.
unsafe impl cxx::ExternType for QQuickItemFlag {
    type Id = cxx::type_id!("QQuickItemFlag");
    type Kind = cxx::kind::Trivial;
}

/// The value of `QQuickItem::ItemHasContents`.
const ITEM_HAS_CONTENTS: QQuickItemFlag = QQuickItemFlag(0x08);

pub use ffi::{
    SpikeItem, SpikeMode, SpikeModeValue, SpikeRows, SpikeSingleton, SpikeState, SpikeTexts,
};

impl Default for SpikeState {
    fn default() -> Self {
        Self::Idle
    }
}

#[derive(Default)]
pub struct SpikeSingletonRust {
    value: i32,
    state: SpikeState,
}

impl SpikeSingleton {
    fn bump(mut self: Pin<&mut Self>, by: i32) -> i32 {
        let next = *self.value() + by;
        self.as_mut().set_value(next);
        self.as_mut().set_state(SpikeState::Running);
        next
    }
}

#[derive(Default)]
pub struct SpikeTextsRust;

impl SpikeTexts {
    fn label(&self, number: i32) -> QString {
        QString::from(format!("Song {number}"))
    }
}

/// The values that QML reads as `SpikeMode.Equal` and `SpikeMode.HostControl`.
pub const SPIKE_MODES: [SpikeModeValue; 2] = [SpikeModeValue::Equal, SpikeModeValue::HostControl];

#[derive(Default)]
pub struct SpikeModeRust;

#[derive(Default)]
pub struct SpikeRowsRust {
    rows: Vec<i32>,
    count: i32,
}

impl SpikeRows {
    fn insert_row(mut self: Pin<&mut Self>, at: i32, value: i32) {
        let at = at.clamp(0, self.rows.len() as i32);
        // SAFETY: the rows change between begin_insert_rows and end_insert_rows, as Qt requires.
        unsafe {
            self.as_mut()
                .begin_insert_rows(&QModelIndex::default(), at, at);
            self.as_mut().rust_mut().rows.insert(at as usize, value);
            self.as_mut().end_insert_rows();
        }
        self.as_mut().update_count();
    }

    fn remove_row(mut self: Pin<&mut Self>, at: i32) {
        if at < 0 || at as usize >= self.rows.len() {
            return;
        }
        // SAFETY: the rows change between begin_remove_rows and end_remove_rows, as Qt requires.
        unsafe {
            self.as_mut()
                .begin_remove_rows(&QModelIndex::default(), at, at);
            self.as_mut().rust_mut().rows.remove(at as usize);
            self.as_mut().end_remove_rows();
        }
        self.as_mut().update_count();
    }

    /// Move one row. `to` is the index that the row has after the move.
    fn move_row(mut self: Pin<&mut Self>, from: i32, to: i32) {
        let len = self.rows.len() as i32;
        if from < 0 || from >= len || to < 0 || to >= len || from == to {
            return;
        }
        // Qt wants the index before the move for the destination: one more when the row moves down.
        let destination = if to > from { to + 1 } else { to };
        // SAFETY: the rows change between begin_move_rows and end_move_rows, as Qt requires.
        unsafe {
            let index = QModelIndex::default();
            if self
                .as_mut()
                .begin_move_rows(&index, from, from, &index, destination)
            {
                let row = self.as_mut().rust_mut().rows.remove(from as usize);
                self.as_mut().rust_mut().rows.insert(to as usize, row);
                self.as_mut().end_move_rows();
            }
        }
    }

    fn update_count(mut self: Pin<&mut Self>) {
        let count = self.rows.len() as i32;
        if self.count != count {
            self.as_mut().rust_mut().count = count;
            self.as_mut().count_changed();
        }
    }

    fn data(&self, index: &QModelIndex, role: i32) -> cxx_qt_lib::QVariant {
        // The role 0x0100 is "value".
        match (usize::try_from(index.row()), role) {
            (Ok(row), 0x0100) if row < self.rows.len() => {
                cxx_qt_lib::QVariant::from(&self.rows[row])
            }
            _ => cxx_qt_lib::QVariant::default(),
        }
    }

    fn row_count(&self, _parent: &QModelIndex) -> i32 {
        self.rows.len() as i32
    }

    fn role_names(&self) -> cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray> {
        let mut names = cxx_qt_lib::QHash::<cxx_qt_lib::QHashPair_i32_QByteArray>::default();
        names.insert(0x0100, QByteArray::from("value"));
        names
    }
}

#[derive(Default)]
pub struct SpikeItemRust {
    level: f64,
    paint_count: i32,
}

/// The bytes of an image of 4 by 4 pixels in the format PPM (P6), which Qt reads. The colour depends on the id.
fn spike_cover_bytes(id: &QString) -> QByteArray {
    let shade = (id.to_string().len() as u8).wrapping_mul(40);
    let mut data = b"P6\n4 4\n255\n".to_vec();
    for _ in 0..16 {
        data.extend_from_slice(&[shade, 100, 200]);
    }
    QByteArray::from(data.as_slice())
}

impl cxx_qt::Initialize for SpikeItem {
    fn initialize(mut self: Pin<&mut Self>) {
        self.as_mut().set_flag(ITEM_HAS_CONTENTS, true);
    }
}

impl SpikeItem {
    /// The node is the old node: the spike paints nothing. The call counts.
    unsafe fn update_paint_node(
        mut self: Pin<&mut Self>,
        old_node: *mut ffi::QSGNode,
        _data: *mut ffi::QQuickItemUpdatePaintNodeData,
    ) -> *mut ffi::QSGNode {
        self.as_mut().rust_mut().paint_count += 1;
        old_node
    }

    pub fn request_paint(self: Pin<&mut Self>) {
        self.update();
    }
}
