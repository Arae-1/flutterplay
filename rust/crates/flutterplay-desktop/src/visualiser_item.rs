// SPDX-License-Identifier: GPL-3.0-or-later
//! `VisualiserItem`, the `QQuickItem` scene-graph renderer for the visualiser.
//!
//! Draws all 10 visualiser styles via a single vertex-coloured triangle geometry node.
//! Automatically registers/unregisters as a refcounted watcher (or preview watcher)
//! on its `VisualiserController` source based on item visibility.

use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use cxx_qt::{ConnectionType, CxxQtType, QMetaObjectConnectionGuard};
use cxx_qt_lib::{QColor, QList};
use flutterplay_desktop_logic::visualiser::Style;
use flutterplay_desktop_logic::visualiser_geometry::{self as geometry, Colour, RenderInput};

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
        include!("ui/shim/quickitemtypes.h");
        type QQuickItemUpdatePaintNodeData;
        type QQuickItemFlag = super::QQuickItemFlag;
    }

    unsafe extern "C++" {
        include!("flutterplay_desktop/src/visualiser.cxxqt.h");
        #[namespace = "Flutterplay::Rust"]
        type VisualiserController;
    }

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
        #[qproperty(QColor, secondary_color, READ = secondary_color_value, WRITE = set_secondary_color, NOTIFY = color_changed)]
        #[qproperty(QColor, tertiary_color, READ = tertiary_color_value, WRITE = set_tertiary_color, NOTIFY = color_changed)]
        #[qproperty(QColor, background_color, READ = background_color_value, WRITE = set_background_color, NOTIFY = color_changed)]
        #[qproperty(bool, backdrop_mode, READ = backdrop_mode_value, WRITE = set_backdrop_mode, NOTIFY = mode_changed)]
        #[qproperty(bool, preview_mode, READ = preview_mode_value, WRITE = set_preview_mode, NOTIFY = mode_changed)]
        #[qproperty(i32, override_style, READ = override_style_value, WRITE = set_override_style, NOTIFY = style_changed)]
        type VisualiserItem = super::VisualiserItemRust;

        #[qsignal]
        fn source_changed(self: Pin<&mut VisualiserItem>);
        #[qsignal]
        fn style_changed(self: Pin<&mut VisualiserItem>);
        #[qsignal]
        fn color_changed(self: Pin<&mut VisualiserItem>);
        #[qsignal]
        fn mode_changed(self: Pin<&mut VisualiserItem>);

        fn source_value(self: &VisualiserItem) -> *mut VisualiserController;
        fn style_value(self: &VisualiserItem) -> i32;
        fn color_value(self: &VisualiserItem) -> QColor;
        fn tip_color_value(self: &VisualiserItem) -> QColor;
        fn secondary_color_value(self: &VisualiserItem) -> QColor;
        fn tertiary_color_value(self: &VisualiserItem) -> QColor;
        fn background_color_value(self: &VisualiserItem) -> QColor;
        fn backdrop_mode_value(self: &VisualiserItem) -> bool;
        fn preview_mode_value(self: &VisualiserItem) -> bool;
        fn override_style_value(self: &VisualiserItem) -> i32;

        /// The points of the triangles of the picture now: x, y pairs. Empty without a source.
        fn triangle_points(self: &VisualiserItem) -> QList_f32;

        unsafe fn set_source(self: Pin<&mut VisualiserItem>, source: *mut VisualiserController);
        fn set_style(self: Pin<&mut VisualiserItem>, style: i32);
        fn set_color(self: Pin<&mut VisualiserItem>, color: &QColor);
        fn set_tip_color(self: Pin<&mut VisualiserItem>, color: &QColor);
        fn set_secondary_color(self: Pin<&mut VisualiserItem>, color: &QColor);
        fn set_tertiary_color(self: Pin<&mut VisualiserItem>, color: &QColor);
        fn set_background_color(self: Pin<&mut VisualiserItem>, color: &QColor);
        fn set_backdrop_mode(self: Pin<&mut VisualiserItem>, backdrop: bool);
        fn set_preview_mode(self: Pin<&mut VisualiserItem>, preview: bool);
        fn set_override_style(self: Pin<&mut VisualiserItem>, style: i32);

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
        #[inherit]
        fn is_visible(self: &VisualiserItem) -> bool;
        #[qsignal]
        #[inherit]
        fn visible_changed(self: Pin<&mut VisualiserItem>);
    }

    impl cxx_qt::Initialize for VisualiserItem {}
}

#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct QQuickItemFlag(i32);

unsafe impl cxx::ExternType for QQuickItemFlag {
    type Id = cxx::type_id!("QQuickItemFlag");
    type Kind = cxx::kind::Trivial;
}

const ITEM_HAS_CONTENTS: QQuickItemFlag = QQuickItemFlag(0x08);

pub use ffi::VisualiserItem;
use ffi::{VisualiserController, update_triangle_node};

struct Source {
    pointer: *mut VisualiserController,
    alive: Arc<AtomicBool>,
    _frame_connection: QMetaObjectConnectionGuard,
    _changed_connection: QMetaObjectConnectionGuard,
}

pub struct VisualiserItemRust {
    source: Option<Source>,
    _visible_connection: Option<QMetaObjectConnectionGuard>,
    style: Style,
    style_explicit: bool,
    override_style: i32,
    color: QColor,
    tip_color: QColor,
    secondary_color: QColor,
    tertiary_color: QColor,
    background_color: QColor,
    backdrop_mode: bool,
    preview_mode: bool,
    registered_normal: bool,
    registered_preview: bool,
}

impl Default for VisualiserItemRust {
    fn default() -> Self {
        Self {
            source: None,
            _visible_connection: None,
            style: Style::Bars,
            style_explicit: false,
            override_style: -1,
            color: QColor::from_rgba(255, 255, 255, 255),
            tip_color: QColor::from_rgba(255, 255, 255, 255),
            secondary_color: QColor::from_rgba(246, 116, 0, 255),
            tertiary_color: QColor::from_rgba(155, 89, 182, 255),
            background_color: QColor::from_rgba(24, 24, 28, 255),
            backdrop_mode: false,
            preview_mode: false,
            registered_normal: false,
            registered_preview: false,
        }
    }
}

impl Drop for VisualiserItemRust {
    fn drop(&mut self) {
        if let Some(source) = &self.source
            && source.alive.load(Ordering::SeqCst)
        {
            let controller = unsafe { &mut *(source.pointer as *mut Controller) };
            if self.registered_normal {
                unsafe { Pin::new_unchecked(&mut *controller) }.unregister_watcher();
            }
            if self.registered_preview {
                unsafe { Pin::new_unchecked(&mut *controller) }.unregister_preview_watcher();
            }
        }
    }
}

struct ItemPointer(*mut VisualiserItem);
unsafe impl Send for ItemPointer {}

impl cxx_qt::Initialize for VisualiserItem {
    fn initialize(mut self: Pin<&mut Self>) {
        self.as_mut().set_flag(ITEM_HAS_CONTENTS, true);
        let item = ItemPointer(unsafe { self.as_mut().get_unchecked_mut() as *mut VisualiserItem });
        let vis_conn = self.as_mut().connect_visible_changed(
            move |_| {
                let item = &item;
                unsafe { Pin::new_unchecked(&mut *item.0) }.sync_watcher();
            },
            ConnectionType::DirectConnection,
        );
        self.as_mut().rust_mut().get_mut()._visible_connection = Some(vis_conn);
    }
}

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

    fn secondary_color_value(&self) -> QColor {
        self.rust().secondary_color.clone()
    }

    fn tertiary_color_value(&self) -> QColor {
        self.rust().tertiary_color.clone()
    }

    fn background_color_value(&self) -> QColor {
        self.rust().background_color.clone()
    }

    fn backdrop_mode_value(&self) -> bool {
        self.rust().backdrop_mode
    }

    fn preview_mode_value(&self) -> bool {
        self.rust().preview_mode
    }

    fn override_style_value(&self) -> i32 {
        self.rust().override_style
    }

    fn unregister_current_source(mut self: Pin<&mut Self>) {
        let state = self.as_mut().rust_mut().get_mut();
        if let Some(source) = &state.source
            && source.alive.load(Ordering::SeqCst)
        {
            let controller = unsafe { &mut *(source.pointer as *mut Controller) };
            if state.registered_normal {
                state.registered_normal = false;
                unsafe { Pin::new_unchecked(&mut *controller) }.unregister_watcher();
            }
            if state.registered_preview {
                state.registered_preview = false;
                unsafe { Pin::new_unchecked(&mut *controller) }.unregister_preview_watcher();
            }
        } else {
            state.registered_normal = false;
            state.registered_preview = false;
        }
    }

    fn sync_watcher(mut self: Pin<&mut Self>) {
        let visible = self.as_ref().is_visible();
        let state = self.as_mut().rust_mut().get_mut();
        let preview = state.preview_mode;
        let Some(source) = &state.source else {
            state.registered_normal = false;
            state.registered_preview = false;
            return;
        };
        if !source.alive.load(Ordering::SeqCst) {
            state.registered_normal = false;
            state.registered_preview = false;
            return;
        }
        let want_normal = visible && !preview;
        let want_preview = visible && preview;
        let ptr = source.pointer as *mut Controller;

        if state.registered_normal && !want_normal {
            state.registered_normal = false;
            unsafe { Pin::new_unchecked(&mut *ptr) }.unregister_watcher();
        }
        if state.registered_preview && !want_preview {
            state.registered_preview = false;
            unsafe { Pin::new_unchecked(&mut *ptr) }.unregister_preview_watcher();
        }
        if !state.registered_normal && want_normal {
            state.registered_normal = true;
            unsafe { Pin::new_unchecked(&mut *ptr) }.register_watcher();
        }
        if !state.registered_preview && want_preview {
            state.registered_preview = true;
            unsafe { Pin::new_unchecked(&mut *ptr) }.register_preview_watcher();
        }
    }

    unsafe fn set_source(mut self: Pin<&mut Self>, source: *mut VisualiserController) {
        if source == self.as_ref().source_value() {
            return;
        }
        self.as_mut().unregister_current_source();
        self.as_mut().rust_mut().get_mut().source = None;
        if !source.is_null() {
            let controller = unsafe { &mut *(source as *mut Controller) };
            let alive = controller.alive_flag();
            let item_ptr = unsafe { self.as_mut().get_unchecked_mut() as *mut VisualiserItem };
            let item_a = ItemPointer(item_ptr);
            let frame_connection = unsafe { Pin::new_unchecked(&mut *controller) }
                .connect_frame_changed(
                    move |_| {
                        let item = &item_a;
                        unsafe { Pin::new_unchecked(&mut *item.0) }.update();
                    },
                    ConnectionType::DirectConnection,
                );
            let item_b = ItemPointer(item_ptr);
            let changed_connection = unsafe { Pin::new_unchecked(&mut *controller) }
                .connect_changed(
                    move |_| {
                        let item = &item_b;
                        unsafe { Pin::new_unchecked(&mut *item.0) }.update();
                    },
                    ConnectionType::DirectConnection,
                );
            self.as_mut().rust_mut().get_mut().source = Some(Source {
                pointer: source,
                alive,
                _frame_connection: frame_connection,
                _changed_connection: changed_connection,
            });
            self.as_mut().sync_watcher();
        }
        self.as_mut().update();
        self.source_changed();
    }

    fn set_style(mut self: Pin<&mut Self>, style: i32) {
        let Some(style) = Style::from_number(style) else {
            return;
        };
        let state = self.as_mut().rust_mut().get_mut();
        let changed = style != state.style || !state.style_explicit;
        state.style = style;
        state.style_explicit = true;
        if !changed {
            return;
        }
        self.as_mut().update();
        self.style_changed();
    }

    fn set_override_style(mut self: Pin<&mut Self>, style: i32) {
        let normalized = if style < 0 {
            -1
        } else if Style::from_number(style).is_some() {
            style
        } else {
            return;
        };
        if normalized == self.rust().override_style {
            return;
        }
        self.as_mut().rust_mut().get_mut().override_style = normalized;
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

    fn set_secondary_color(mut self: Pin<&mut Self>, color: &QColor) {
        if *color == self.rust().secondary_color {
            return;
        }
        self.as_mut().rust_mut().get_mut().secondary_color = color.clone();
        self.as_mut().update();
        self.color_changed();
    }

    fn set_tertiary_color(mut self: Pin<&mut Self>, color: &QColor) {
        if *color == self.rust().tertiary_color {
            return;
        }
        self.as_mut().rust_mut().get_mut().tertiary_color = color.clone();
        self.as_mut().update();
        self.color_changed();
    }

    fn set_background_color(mut self: Pin<&mut Self>, color: &QColor) {
        if *color == self.rust().background_color {
            return;
        }
        self.as_mut().rust_mut().get_mut().background_color = color.clone();
        self.as_mut().update();
        self.color_changed();
    }

    fn set_backdrop_mode(mut self: Pin<&mut Self>, backdrop: bool) {
        if backdrop == self.rust().backdrop_mode {
            return;
        }
        self.as_mut().rust_mut().get_mut().backdrop_mode = backdrop;
        self.as_mut().update();
        self.mode_changed();
    }

    fn set_preview_mode(mut self: Pin<&mut Self>, preview: bool) {
        if preview == self.rust().preview_mode {
            return;
        }
        self.as_mut().rust_mut().get_mut().preview_mode = preview;
        self.as_mut().sync_watcher();
        self.as_mut().update();
        self.mode_changed();
    }

    fn triangles(&self) -> Vec<geometry::Vertex> {
        let state = self.rust();
        let Some(source) = state
            .source
            .as_ref()
            .filter(|s| s.alive.load(Ordering::SeqCst))
        else {
            return Vec::new();
        };
        let controller = unsafe { &*(source.pointer as *const Controller) };
        let picture = controller.picture();
        let style = if state.override_style >= 0 {
            Style::from_number(state.override_style).unwrap_or(picture.settings.style)
        } else if state.style_explicit {
            state.style
        } else {
            picture.settings.style
        };

        // Use explicit tip_color as secondary when secondary_color hasn't been customized
        // and caller passed a distinct tip_color (legacy QML/test compatibility).
        let secondary = if state.tip_color != state.color
            && state.secondary_color == QColor::from_rgba(246, 116, 0, 255)
        {
            colour_of(&state.tip_color)
        } else {
            colour_of(&state.secondary_color)
        };

        geometry::build_geometry(&RenderInput {
            style,
            settings: &picture.settings,
            heights: &picture.heights,
            peaks: &picture.peaks,
            left_level: picture.left_level,
            right_level: picture.right_level,
            left_peak: picture.left_peak,
            right_peak: picture.right_peak,
            columns: &picture.columns,
            phase_secs: picture.phase_secs,
            width: self.width(),
            height: self.height(),
            theme_accent: colour_of(&state.color),
            secondary_color: secondary,
            tertiary_color: colour_of(&state.tertiary_color),
            background: colour_of(&state.background_color),
            backdrop_mode: state.backdrop_mode,
        })
    }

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
