//! `VisualiserItem`, the drawing item of the visualiser: a `QQuickItem` of Rust. It is the Rust port of the C++ class `VisualiserItem`
//! (`src/ui/glue/visualiseritem.cpp`).
//!
//! The item has one geometry node with one vertex colour material: no texture, no shader of its own, and no work on the render thread
//! except the copy of the points. The triangles come from `flutterplay_desktop_logic::visualiser_geometry`. The node comes from the shim
//! `src/ui/shim/trianglenode.h` (cxx-qt-lib has no bindings for the scene graph). The data comes from a `VisualiserController`. The item
//! draws again when the controller sends `frameChanged`. The item has no data of its own, so it draws nothing without a source.
//!
//! The source is not owned. The item clears it when the controller ends (the controller sets a flag in its destructor), as the C++ item
//! does with a `QPointer`.
//!
//! NAMES. The C++ class `VisualiserItem` is still in the program until the cutover ends, so this class is in the namespace
//! `Flutterplay::Rust`.

use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use cxx_qt::{ConnectionType, CxxQtType, QMetaObjectConnectionGuard};
use cxx_qt_lib::{QColor, QList};
use flutterplay_desktop_logic::visualiser::{Style, WaveformColumn};
use flutterplay_desktop_logic::visualiser_geometry::{self as geometry, Colour, Colours};

use crate::visualiser::VisualiserController as Controller;

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qcolor.h");
        type QColor = cxx_qt_lib::QColor;
        include!("cxx-qt-lib/core/qlist/qlist_f32.h");
        type QList_f32 = cxx_qt_lib::QList<f32>;
        include!(<QtQuick/QQuickItem>);
        type QQuickItem;
        include!(<QtQuick/QSGNode>);
        type QSGNode;
        // A cxx name cannot hold "::", so the header quickitemtypes.h gives the nested types of QQuickItem plain names.
        include!("ui/shim/quickitemtypes.h");
        type QQuickItemUpdatePaintNodeData;
        type QQuickItemFlag = super::QQuickItemFlag;
    }

    // The controller is the Rust object of visualiser.rs. This bridge only needs its name for the type of the property.
    unsafe extern "C++" {
        include!("flutterplay_desktop/src/visualiser.cxxqt.h");
        #[namespace = "Flutterplay::Rust"]
        type VisualiserController;
    }

    // The node of the scene graph (src/ui/shim/trianglenode.h).
    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/trianglenode.h");

        #[rust_name = "update_triangle_node"]
        unsafe fn updateTriangleNode(
            old_node: *mut QSGNode,
            positions: *const f32,
            colours: *const u8,
            count: i32,
        ) -> *mut QSGNode;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        #[base = QQuickItem]
        #[qproperty(*mut VisualiserController, source, READ = source_value, WRITE = set_source, NOTIFY = source_changed)]
        #[qproperty(i32, style, READ = style_value, WRITE = set_style, NOTIFY = style_changed)]
        #[qproperty(QColor, color, READ = color_value, WRITE = set_color, NOTIFY = color_changed)]
        #[qproperty(QColor, tip_color, READ = tip_color_value, WRITE = set_tip_color, NOTIFY = color_changed)]
        type VisualiserItem = super::VisualiserItemRust;

        #[qsignal]
        fn source_changed(self: Pin<&mut VisualiserItem>);
        #[qsignal]
        fn style_changed(self: Pin<&mut VisualiserItem>);
        #[qsignal]
        fn color_changed(self: Pin<&mut VisualiserItem>);

        fn source_value(self: &VisualiserItem) -> *mut VisualiserController;
        fn style_value(self: &VisualiserItem) -> i32;
        fn color_value(self: &VisualiserItem) -> QColor;
        fn tip_color_value(self: &VisualiserItem) -> QColor;
        /// The points of the triangles of the picture now: the x and the y of each vertex, one after the other. Empty without a source. Not for QML.
        fn triangle_points(self: &VisualiserItem) -> QList_f32;

        /// The source of the data. The item does not own it. A null pointer gives an empty picture.
        unsafe fn set_source(self: Pin<&mut VisualiserItem>, source: *mut VisualiserController);
        /// A VisualiserStyle: 0 bars, 1 waveform, 2 mirrored bars. A number outside the styles is ignored.
        fn set_style(self: Pin<&mut VisualiserItem>, style: i32);
        /// The colour of the base of the shapes.
        fn set_color(self: Pin<&mut VisualiserItem>, color: &QColor);
        /// The colour of the tips of the shapes. The same as "color" for a picture without a gradient.
        fn set_tip_color(self: Pin<&mut VisualiserItem>, color: &QColor);

        /// Qt calls this on the render thread. The item has to set ItemHasContents first.
        #[cxx_override]
        #[cxx_name = "updatePaintNode"]
        unsafe fn update_paint_node(
            self: Pin<&mut VisualiserItem>,
            old_node: *mut QSGNode,
            data: *mut QQuickItemUpdatePaintNodeData,
        ) -> *mut QSGNode;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[inherit]
        fn set_flag(self: Pin<&mut VisualiserItem>, flag: QQuickItemFlag, enabled: bool);
        #[inherit]
        fn update(self: Pin<&mut VisualiserItem>);
        #[inherit]
        fn width(self: &VisualiserItem) -> f64;
        #[inherit]
        fn height(self: &VisualiserItem) -> f64;
    }

    // The QML engine makes an item with the default constructor. The generated constructor takes a QObject, but QQuickItem needs a QQuickItem.
    impl cxx_qt::Initialize for VisualiserItem {}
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

pub use ffi::VisualiserItem;
use ffi::{VisualiserController, update_triangle_node};

/// The source and its connection.
struct Source {
    pointer: *mut VisualiserController,
    /// False when the controller ended.
    alive: Arc<AtomicBool>,
    /// The connection of `frameChanged` to `update`. The guard ends the connection when the item drops it.
    _connection: QMetaObjectConnectionGuard,
}

/// The state of the item.
pub struct VisualiserItemRust {
    source: Option<Source>,
    style: Style,
    color: QColor,
    tip_color: QColor,
}

impl Default for VisualiserItemRust {
    fn default() -> Self {
        Self {
            source: None,
            style: Style::Bars,
            color: QColor::from_rgba(255, 255, 255, 255),
            tip_color: QColor::from_rgba(255, 255, 255, 255),
        }
    }
}

impl cxx_qt::Initialize for VisualiserItem {
    fn initialize(mut self: Pin<&mut Self>) {
        self.as_mut().set_flag(ITEM_HAS_CONTENTS, true);
    }
}

/// A pointer to the item for the closure of the connection.
struct ItemPointer(*mut VisualiserItem);

// SAFETY: the connection is direct, and the item and the controller live in the thread of the GUI. The item ends the connection
// before it ends (the guard is in its state).
unsafe impl Send for ItemPointer {}

/// The colour of Qt as a colour with 16 bits for each channel.
fn colour_of(colour: &QColor) -> Colour {
    Colour::from_bytes(
        colour.red() as u8,
        colour.green() as u8,
        colour.blue() as u8,
        colour.alpha() as u8,
    )
}

impl VisualiserItem {
    fn source_value(&self) -> *mut VisualiserController {
        match &self.rust().source {
            Some(source) if source.alive.load(Ordering::SeqCst) => source.pointer,
            _ => std::ptr::null_mut(),
        }
    }

    fn style_value(&self) -> i32 {
        self.rust().style.number()
    }

    fn color_value(&self) -> QColor {
        self.rust().color.clone()
    }

    fn tip_color_value(&self) -> QColor {
        self.rust().tip_color.clone()
    }

    unsafe fn set_source(mut self: Pin<&mut Self>, source: *mut VisualiserController) {
        if source == self.as_ref().source_value() {
            return;
        }
        // The old connection ends when the guard drops.
        self.as_mut().rust_mut().get_mut().source = None;
        if !source.is_null() {
            // SAFETY: a pointer from QML is a live controller. Both types are the one C++ class of visualiser.rs.
            let controller = unsafe { &mut *(source as *mut Controller) };
            let alive = controller.alive_flag();
            let item =
                ItemPointer(unsafe { self.as_mut().get_unchecked_mut() as *mut VisualiserItem });
            let connection = unsafe { Pin::new_unchecked(controller) }.connect_frame_changed(
                move |_| {
                    let item = &item;
                    // SAFETY: see ItemPointer.
                    unsafe { Pin::new_unchecked(&mut *item.0) }.update();
                },
                ConnectionType::DirectConnection,
            );
            self.as_mut().rust_mut().get_mut().source = Some(Source {
                pointer: source,
                alive,
                _connection: connection,
            });
        }
        self.as_mut().update();
        self.source_changed();
    }

    fn set_style(mut self: Pin<&mut Self>, style: i32) {
        let Some(style) = Style::from_number(style) else {
            return;
        };
        if style == self.rust().style {
            return;
        }
        self.as_mut().rust_mut().get_mut().style = style;
        self.as_mut().update();
        self.style_changed();
    }

    fn set_color(mut self: Pin<&mut Self>, color: &QColor) {
        if *color == self.rust().color {
            return;
        }
        self.as_mut().rust_mut().get_mut().color = color.clone();
        self.as_mut().update();
        self.color_changed();
    }

    fn set_tip_color(mut self: Pin<&mut Self>, color: &QColor) {
        if *color == self.rust().tip_color {
            return;
        }
        self.as_mut().rust_mut().get_mut().tip_color = color.clone();
        self.as_mut().update();
        self.color_changed();
    }

    /// The triangles of the picture now. Empty without a source.
    fn triangles(&self) -> Vec<geometry::Vertex> {
        let state = self.rust();
        let Some(source) = state
            .source
            .as_ref()
            .filter(|s| s.alive.load(Ordering::SeqCst))
        else {
            return Vec::new();
        };
        // SAFETY: the flag says that the controller lives. Both types are the one C++ class of visualiser.rs.
        let controller = unsafe { &*(source.pointer as *const Controller) };
        let picture = controller.picture();
        let colours = Colours {
            base: colour_of(&state.color),
            tip: colour_of(&state.tip_color),
        };
        let (width, height) = (self.width(), self.height());
        match state.style {
            Style::Bars => geometry::bars(&picture.heights, width, height, &colours),
            Style::MirroredBars => {
                geometry::mirrored_bars(&picture.heights, width, height, &colours)
            }
            Style::Waveform => {
                let columns: &[WaveformColumn] = &picture.columns;
                geometry::waveform(columns, width, height, &colours)
            }
        }
    }

    /// The points of the triangles: the x and the y of each vertex, one after the other.
    fn triangle_points(&self) -> QList<f32> {
        let mut list = QList::<f32>::default();
        for vertex in self.triangles() {
            list.append(vertex.x);
            list.append(vertex.y);
        }
        list
    }

    unsafe fn update_paint_node(
        self: Pin<&mut Self>,
        old_node: *mut ffi::QSGNode,
        _data: *mut ffi::QQuickItemUpdatePaintNodeData,
    ) -> *mut ffi::QSGNode {
        let (positions, colours) = geometry::to_points(&self.triangles());
        // SAFETY: the vectors have the points for the call. The node belongs to the scene graph.
        unsafe {
            update_triangle_node(
                old_node,
                positions.as_ptr(),
                colours.as_ptr(),
                (positions.len() / 2) as i32,
            )
        }
    }
}
