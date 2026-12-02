//! `GlobalShortcuts`, the global shortcuts list model and portal adapter of the desktop player.
//!
//! `GlobalShortcuts` wraps `GlobalShortcutsModel` (`flutterplay_desktop_logic::global_shortcuts`),
//! reads translated labels from `src/ui/shim/texts.{h,cpp}`, starts `PortalShortcuts` on D-Bus (or
//! uses an injected fake `Shortcuts` backend in tests), and dispatches pressed activations to the
//! core, the main window helper, `miniPlayerRequested()`, and `sleepTimerRequested()`.

#[cfg(any(test, feature = "test-hooks"))]
use std::collections::BTreeMap;
use std::pin::Pin;
#[cfg(any(test, feature = "test-hooks"))]
use std::sync::Mutex;
use std::sync::{Arc, OnceLock};

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{
    QByteArray, QHash, QHashPair_i32_QByteArray, QList, QModelIndex, QString, QStringList, QVariant,
};
use flutterplay_core::{Command, PlayerState, Update};
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_desktop_logic::global_shortcuts::{
    GlobalShortcutsModel, ROLE_NAMES, SEQUENCE_ROLE, ShortcutAction, ShortcutLabels,
    dispatch_activation,
};
use flutterplay_platform::{ShortcutActivation, ShortcutBinding, Shortcuts};
use flutterplay_platform_linux::portal_shortcuts::PortalShortcuts;

use crate::playback_controller::PlaybackController as PlaybackControllerRust;
use crate::qt_support::dispatcher::subscribe;
use crate::qt_support::variant::VariantMap;
use crate::runtime;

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
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!(<QtCore/QAbstractListModel>);
        type QAbstractListModel;
        include!("flutterplay_desktop/src/playback_controller.cxxqt.h");
        #[namespace = "Flutterplay::Rust"]
        type PlaybackController;
        include!(<QtGui/QWindow>);
        type QWindow;
    }

    // Translated action labels (src/ui/shim/texts.h).
    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/texts.h");
        #[rust_name = "global_shortcut_label"]
        fn globalShortcutLabel(id: &QString) -> QString;
    }

    // Window destruction tracking (src/ui/shim/traywindow.h).
    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/traywindow.h");
        #[rust_name = "bind_global_shortcuts_window"]
        unsafe fn bindGlobalShortcutsWindow(
            shortcuts: *mut GlobalShortcuts,
            previous: *mut QWindow,
            window: *mut QWindow,
        );
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[base = QAbstractListModel]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(bool, available, READ = is_available, CONSTANT)]
        #[qproperty(QList_QVariant, entries, READ = entries_list, NOTIFY = entries_changed)]
        type GlobalShortcuts = super::GlobalShortcutsRust;

        #[qsignal]
        fn entries_changed(self: Pin<&mut GlobalShortcuts>);
        #[qsignal]
        fn mini_player_requested(self: Pin<&mut GlobalShortcuts>);
        #[qsignal]
        fn sleep_timer_requested(self: Pin<&mut GlobalShortcuts>);

        /// Return true when the global shortcut service is available.
        fn is_available(self: &GlobalShortcuts) -> bool;
        /// Return all global shortcut entries as maps with `id`, `label`, and `sequence`.
        fn entries_list(self: &GlobalShortcuts) -> QList_QVariant;

        /// Return the active portable key sequence for `id`, or an empty text.
        #[qinvokable]
        fn sequence(self: &GlobalShortcuts, id: &QString) -> QString;
        /// Set the global shortcut for `id` to `sequence`. Return true when the backend accepts the change.
        #[qinvokable]
        fn set_global_shortcut(
            self: Pin<&mut GlobalShortcuts>,
            id: &QString,
            sequence: &QString,
        ) -> bool;
        /// Clear all global shortcuts or open the desktop configure dialog.
        #[qinvokable]
        fn reset_all(self: Pin<&mut GlobalShortcuts>);

        /// Connect to the session bus and start the portal backend. Return false when the bus connection fails.
        fn start(self: Pin<&mut GlobalShortcuts>) -> bool;
        /// Connect to `address` and start the portal backend. Tests use this method.
        fn start_on_address(self: Pin<&mut GlobalShortcuts>, address: &QString) -> bool;
        /// Return the error text from the last failed `start` call, or an empty text on success.
        fn error_message(self: &GlobalShortcuts) -> QString;

        /// Set the main window shown by the `showWindow` global shortcut.
        ///
        /// # Safety
        /// `window` must be null or point to a live `QWindow` until changed or destroyed.
        unsafe fn set_window(self: Pin<&mut GlobalShortcuts>, window: *mut QWindow);

        /// Bind the `PlaybackController` object. The volume and speed shortcuts step its values, and they show at once.
        ///
        /// # Safety
        /// `controller` must be null or point at a live `PlaybackController` until it is replaced or the object is destroyed.
        unsafe fn bind_controller(
            self: Pin<&mut GlobalShortcuts>,
            controller: *mut PlaybackController,
        );
        /// Clear the tracked main window pointer after `QObject::destroyed`.
        fn clear_window(self: Pin<&mut GlobalShortcuts>);

        /// Install a fake `Shortcuts` backend for tests.
        fn fake_use(self: Pin<&mut GlobalShortcuts>, available: bool, portal_mode: bool);
        /// Trigger one shortcut activation on the fake backend.
        fn fake_trigger(self: Pin<&mut GlobalShortcuts>, id: &QString, pressed: bool);
        /// Simulate an external binding change on the fake backend.
        fn fake_simulate_changed(self: Pin<&mut GlobalShortcuts>, id: &QString, sequence: &QString);
        /// Return the registered action identifiers on the fake backend.
        fn fake_registered_ids(self: &GlobalShortcuts) -> QStringList;
        /// Return the registered description for `id` on the fake backend.
        fn fake_registered_label(self: &GlobalShortcuts, id: &QString) -> QString;
        /// Return the stored shortcut text for `id` on the fake backend.
        fn fake_sequence(self: &GlobalShortcuts, id: &QString) -> QString;
        /// Return the number of portal configure requests since the last `fake_use`.
        fn fake_configure_count(self: &GlobalShortcuts) -> i32;

        #[cxx_override]
        fn data(self: &GlobalShortcuts, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        fn row_count(self: &GlobalShortcuts, parent: &QModelIndex) -> i32;
        #[cxx_override]
        fn role_names(self: &GlobalShortcuts) -> QHash_i32_QByteArray;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[inherit]
        fn index(
            self: &GlobalShortcuts,
            row: i32,
            column: i32,
            parent: &QModelIndex,
        ) -> QModelIndex;
        #[inherit]
        #[qsignal]
        fn data_changed(
            self: Pin<&mut GlobalShortcuts>,
            top_left: &QModelIndex,
            bottom_right: &QModelIndex,
            roles: &QList_i32,
        );
        #[inherit]
        fn begin_reset_model(self: Pin<&mut GlobalShortcuts>);
        #[inherit]
        fn end_reset_model(self: Pin<&mut GlobalShortcuts>);
    }

    impl cxx_qt::Threading for GlobalShortcuts {}
    impl cxx_qt::Initialize for GlobalShortcuts {}
}

pub use ffi::GlobalShortcuts;

struct QtShortcutLabels;

impl ShortcutLabels for QtShortcutLabels {
    fn label(&self, action_id: &str, default_label: &str) -> String {
        let translated = ffi::global_shortcut_label(&QString::from(action_id)).to_string();
        if translated.is_empty() {
            default_label.to_owned()
        } else {
            translated
        }
    }
}

fn shortcuts_runtime_handle() -> tokio::runtime::Handle {
    if let Some(handle) = runtime::core_handle() {
        return handle;
    }
    static FALLBACK: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    FALLBACK
        .get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .thread_name("flutterplay-shortcuts")
                .enable_all()
                .build()
                .expect("the fallback tokio runtime for GlobalShortcuts starts")
        })
        .handle()
        .clone()
}

#[cfg(any(test, feature = "test-hooks"))]
struct FakeShortcutsInner {
    available: bool,
    portal_mode: bool,
    registered: Vec<(String, String)>,
    triggers: BTreeMap<String, String>,
    configure_count: i32,
    change_handler: Option<Arc<dyn Fn(ShortcutBinding) + Send + Sync>>,
    activation_handler: Option<Arc<dyn Fn(ShortcutActivation) + Send + Sync>>,
}

#[cfg(any(test, feature = "test-hooks"))]
struct FakeShortcuts(Mutex<FakeShortcutsInner>);

#[cfg(any(test, feature = "test-hooks"))]
impl FakeShortcuts {
    fn new(available: bool, portal_mode: bool) -> Self {
        Self(Mutex::new(FakeShortcutsInner {
            available,
            portal_mode,
            registered: Vec::new(),
            triggers: BTreeMap::new(),
            configure_count: 0,
            change_handler: None,
            activation_handler: None,
        }))
    }
}

#[cfg(any(test, feature = "test-hooks"))]
impl Shortcuts for FakeShortcuts {
    fn is_available(&self) -> bool {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).available
    }

    fn register_action(&self, action_id: &str, description: &str) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .registered
            .push((action_id.to_owned(), description.to_owned()));
    }

    fn shortcut(&self, action_id: &str) -> String {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .triggers
            .get(action_id)
            .cloned()
            .unwrap_or_default()
    }

    fn set_shortcut(&self, action_id: &str, sequence: &str) -> bool {
        let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if !guard.available {
            return false;
        }
        if guard.portal_mode && sequence.is_empty() {
            return false;
        }
        if sequence.is_empty() {
            guard.triggers.remove(action_id);
        } else {
            guard
                .triggers
                .insert(action_id.to_owned(), sequence.to_owned());
        }
        true
    }

    fn set_change_handler(&self, handler: Option<Arc<dyn Fn(ShortcutBinding) + Send + Sync>>) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .change_handler = handler;
    }

    fn set_activation_handler(
        &self,
        handler: Option<Arc<dyn Fn(ShortcutActivation) + Send + Sync>>,
    ) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .activation_handler = handler;
    }
}

#[derive(Default)]
enum ShortcutsBackend {
    #[default]
    None,
    Portal(Arc<PortalShortcuts>),
    #[cfg(any(test, feature = "test-hooks"))]
    Fake(Arc<FakeShortcuts>),
}

/// Core player state feed for `GlobalShortcuts`.
struct PlayerFeed(PlayerState);

impl Delta for PlayerFeed {
    fn merge(&mut self, newer: Self) {
        *self = newer;
    }
}

/// The state of `GlobalShortcuts`.
pub struct GlobalShortcutsRust {
    model: GlobalShortcutsModel,
    last_player: PlayerState,
    window: *mut ffi::QWindow,
    controller: *mut PlaybackControllerRust,
    backend: ShortcutsBackend,
    error_message: QString,
    registration: Option<Registration>,
}

impl Default for GlobalShortcutsRust {
    fn default() -> Self {
        Self {
            model: GlobalShortcutsModel::default(),
            last_player: PlayerState::default(),
            window: std::ptr::null_mut(),
            controller: std::ptr::null_mut(),
            backend: ShortcutsBackend::None,
            error_message: QString::default(),
            registration: None,
        }
    }
}

impl cxx_qt::Initialize for GlobalShortcuts {
    fn initialize(mut self: Pin<&mut Self>) {
        let registration = subscribe(
            self.qt_thread(),
            |update| match update {
                Update::Player(state) => Some(PlayerFeed(state.clone())),
                _ => None,
            },
            Self::apply_player,
        );
        let state = self.as_mut().rust_mut().get_mut();
        state.model = GlobalShortcutsModel::new(false, &QtShortcutLabels);
        state.registration = Some(registration);
    }
}

impl GlobalShortcuts {
    fn start(self: Pin<&mut Self>) -> bool {
        self.start_with_address(None)
    }

    fn start_on_address(self: Pin<&mut Self>, address: &QString) -> bool {
        let text = address.to_string();
        self.start_with_address(Some(&text))
    }

    fn start_with_address(mut self: Pin<&mut Self>, address: Option<&str>) -> bool {
        if matches!(self.rust().backend, ShortcutsBackend::Portal(_)) {
            return true;
        }
        let handle = shortcuts_runtime_handle();
        let started = handle.block_on(async move {
            let connection = match address {
                Some(addr) => zbus::connection::Builder::address(addr).build().await?,
                None => zbus::Connection::session().await?,
            };
            Ok::<_, zbus::Error>(PortalShortcuts::start(connection).await)
        });
        match started {
            Ok(portal) => {
                let available = portal.is_available();
                let change_thread = self.qt_thread();
                portal.set_change_handler(Some(Arc::new(move |binding| {
                    let _ =
                        change_thread.queue(move |object| object.handle_binding_changed(binding));
                })));
                let activation_thread = self.qt_thread();
                portal.set_activation_handler(Some(Arc::new(move |activation| {
                    let _ =
                        activation_thread.queue(move |object| object.handle_activation(activation));
                })));
                let portal = Arc::new(portal);
                self.as_mut().begin_reset_model();
                let changed_rows = {
                    let state = self.as_mut().rust_mut().get_mut();
                    state.backend = ShortcutsBackend::Portal(Arc::clone(&portal));
                    state.error_message = QString::default();
                    state.model = GlobalShortcutsModel::new(available, &QtShortcutLabels);
                    state.model.register_all(portal.as_ref())
                };
                self.as_mut().end_reset_model();
                if !changed_rows.is_empty() {
                    self.as_mut().entries_changed();
                }
                true
            }
            Err(error) => {
                self.as_mut().rust_mut().get_mut().error_message =
                    QString::from(error.to_string().as_str());
                false
            }
        }
    }

    fn error_message(&self) -> QString {
        self.rust().error_message.clone()
    }

    fn is_available(&self) -> bool {
        self.rust().model.is_available()
    }

    fn entries_list(&self) -> QList<QVariant> {
        let mut list = QList::<QVariant>::default();
        for entry in self.rust().model.entries() {
            let mut map = VariantMap::default();
            map.insert(
                QString::from("id"),
                QVariant::from(&QString::from(entry.id)),
            );
            map.insert(
                QString::from("label"),
                QVariant::from(&QString::from(entry.label.as_str())),
            );
            map.insert(
                QString::from("sequence"),
                QVariant::from(&QString::from(entry.sequence.as_str())),
            );
            list.append(QVariant::from(&map));
        }
        list
    }

    fn sequence(&self, id: &QString) -> QString {
        let seq = self.rust().model.sequence(&id.to_string());
        QString::from(seq)
    }

    fn set_global_shortcut(mut self: Pin<&mut Self>, id: &QString, sequence: &QString) -> bool {
        let id_str = id.to_string();
        let seq_str = sequence.to_string();
        let (outcome, portal_to_configure, fake_to_configure) = {
            let state = self.as_mut().rust_mut().get_mut();
            let outcome = match &state.backend {
                ShortcutsBackend::None => Default::default(),
                ShortcutsBackend::Portal(portal) => {
                    state
                        .model
                        .set_global_shortcut(portal.as_ref(), &id_str, &seq_str)
                }
                #[cfg(any(test, feature = "test-hooks"))]
                ShortcutsBackend::Fake(fake) => {
                    state
                        .model
                        .set_global_shortcut(fake.as_ref(), &id_str, &seq_str)
                }
            };
            let portal_to_configure = match &state.backend {
                ShortcutsBackend::Portal(portal) if outcome.open_configure => {
                    Some(Arc::clone(portal))
                }
                _ => None,
            };
            #[cfg(any(test, feature = "test-hooks"))]
            let fake_to_configure = match &state.backend {
                ShortcutsBackend::Fake(fake) if outcome.open_configure => Some(Arc::clone(fake)),
                _ => None,
            };
            #[cfg(not(any(test, feature = "test-hooks")))]
            let fake_to_configure: Option<()> = None;
            (outcome, portal_to_configure, fake_to_configure)
        };
        if let Some(row) = outcome.changed_row {
            self.as_mut().emit_row_changed(row);
            self.as_mut().entries_changed();
        }
        if let Some(portal) = portal_to_configure {
            shortcuts_runtime_handle().spawn(async move {
                let _ = portal.configure().await;
            });
        }
        #[cfg(any(test, feature = "test-hooks"))]
        if let Some(fake) = fake_to_configure {
            fake.0
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .configure_count += 1;
        }
        #[cfg(not(any(test, feature = "test-hooks")))]
        let _ = fake_to_configure;
        outcome.accepted
    }

    fn reset_all(mut self: Pin<&mut Self>) {
        let (outcome, portal_to_configure, fake_to_configure) = {
            let state = self.as_mut().rust_mut().get_mut();
            let outcome = match &state.backend {
                ShortcutsBackend::None => Default::default(),
                ShortcutsBackend::Portal(portal) => state.model.reset_all(portal.as_ref()),
                #[cfg(any(test, feature = "test-hooks"))]
                ShortcutsBackend::Fake(fake) => state.model.reset_all(fake.as_ref()),
            };
            let portal_to_configure = match &state.backend {
                ShortcutsBackend::Portal(portal) if outcome.open_configure => {
                    Some(Arc::clone(portal))
                }
                _ => None,
            };
            #[cfg(any(test, feature = "test-hooks"))]
            let fake_to_configure = match &state.backend {
                ShortcutsBackend::Fake(fake) if outcome.open_configure => Some(Arc::clone(fake)),
                _ => None,
            };
            #[cfg(not(any(test, feature = "test-hooks")))]
            let fake_to_configure: Option<()> = None;
            (outcome, portal_to_configure, fake_to_configure)
        };
        if !outcome.changed_rows.is_empty() {
            for row in outcome.changed_rows {
                self.as_mut().emit_row_changed(row);
            }
            self.as_mut().entries_changed();
        }
        if let Some(portal) = portal_to_configure {
            shortcuts_runtime_handle().spawn(async move {
                let _ = portal.configure().await;
            });
        }
        #[cfg(any(test, feature = "test-hooks"))]
        if let Some(fake) = fake_to_configure {
            fake.0
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .configure_count += 1;
        }
        #[cfg(not(any(test, feature = "test-hooks")))]
        let _ = fake_to_configure;
    }

    unsafe fn set_window(mut self: Pin<&mut Self>, window: *mut ffi::QWindow) {
        let previous = self.rust().window;
        if previous == window {
            return;
        }
        // SAFETY: `self` is a pinned QObject whose address stays valid while alive.
        let this = unsafe { self.as_mut().get_unchecked_mut() as *mut Self };
        // SAFETY: The caller ensures `previous` and `window` are valid `QWindow` pointers.
        unsafe {
            ffi::bind_global_shortcuts_window(this, previous, window);
        }
        self.as_mut().rust_mut().get_mut().window = window;
    }

    fn clear_window(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().get_mut().window = std::ptr::null_mut();
    }

    fn apply_player(mut self: Pin<&mut Self>, feed: PlayerFeed) {
        self.as_mut().rust_mut().get_mut().last_player = feed.0;
    }

    fn emit_row_changed(mut self: Pin<&mut Self>, row: usize) {
        let idx = self.index(row as i32, 0, &QModelIndex::default());
        let mut roles = QList::<i32>::default();
        roles.append(SEQUENCE_ROLE);
        self.as_mut().data_changed(&idx, &idx, &roles);
    }

    fn handle_binding_changed(mut self: Pin<&mut Self>, binding: ShortcutBinding) {
        let changed = self
            .as_mut()
            .rust_mut()
            .get_mut()
            .model
            .apply_binding(&binding);
        if let Some(row) = changed {
            self.as_mut().emit_row_changed(row);
            self.as_mut().entries_changed();
        }
    }

    unsafe fn bind_controller(mut self: Pin<&mut Self>, controller: *mut ffi::PlaybackController) {
        self.as_mut().rust_mut().get_mut().controller = controller as *mut PlaybackControllerRust;
    }

    fn controller_pin(self: Pin<&mut Self>) -> Option<Pin<&mut PlaybackControllerRust>> {
        let controller = self.rust().controller;
        if controller.is_null() {
            return None;
        }
        // SAFETY: `bind_controller` promises a live controller until it is replaced or the object is destroyed.
        Some(unsafe { Pin::new_unchecked(&mut *controller) })
    }

    /// Step the volume of the bound controller. Nothing happens without a bound controller.
    fn step_volume(self: Pin<&mut Self>, steps: i32) {
        if let Some(controller) = self.controller_pin() {
            controller.step_volume(steps);
        }
    }

    /// Step the speed of the bound controller. Nothing happens without a bound controller.
    fn step_speed(self: Pin<&mut Self>, steps: i32) {
        if let Some(controller) = self.controller_pin() {
            controller.step_speed(steps);
        }
    }

    fn handle_activation(mut self: Pin<&mut Self>, activation: ShortcutActivation) {
        let Some(action) = dispatch_activation(&activation, &self.rust().last_player) else {
            return;
        };
        match action {
            ShortcutAction::Core(Command::ToggleSleepTimer) => {
                // Keep the `sleepTimerRequested` signal path so `main.cpp` connects to the active sleep timer.
                self.as_mut().sleep_timer_requested();
            }
            ShortcutAction::Core(command) => match command {
                Command::TogglePlayPause => {
                    if let Some(controller) = self.as_mut().controller_pin() {
                        controller.toggle_play_pause();
                    } else if let Some(core) = runtime::core() {
                        core.send(Command::TogglePlayPause);
                    }
                }
                Command::Next => {
                    if let Some(controller) = self.as_mut().controller_pin() {
                        controller.next();
                    } else if let Some(core) = runtime::core() {
                        core.send(Command::Next);
                    }
                }
                Command::Previous => {
                    if let Some(controller) = self.as_mut().controller_pin() {
                        controller.previous();
                    } else if let Some(core) = runtime::core() {
                        core.send(Command::Previous);
                    }
                }
                Command::Stop => {
                    if let Some(controller) = self.as_mut().controller_pin() {
                        controller.stop();
                    } else if let Some(core) = runtime::core() {
                        core.send(Command::Stop);
                    }
                }
                other => {
                    if let Some(core) = runtime::core() {
                        core.send(other);
                    }
                }
            },
            ShortcutAction::ShowApp => {
                let window = self.rust().window;
                if !window.is_null() {
                    // SAFETY: `window` is cleared on `QObject::destroyed` and valid while non-null.
                    unsafe {
                        crate::tray::ffi::show_tray_window(window.cast());
                    }
                }
            }
            ShortcutAction::ShowMiniPlayer => {
                self.as_mut().mini_player_requested();
            }
            ShortcutAction::StepVolume(steps) => {
                self.as_mut().step_volume(steps);
            }
            ShortcutAction::StepSpeed(steps) => {
                self.as_mut().step_speed(steps);
            }
        }
    }

    #[cfg(any(test, feature = "test-hooks"))]
    fn fake_use(mut self: Pin<&mut Self>, available: bool, portal_mode: bool) {
        let fake = Arc::new(FakeShortcuts::new(available, portal_mode));
        self.as_mut().begin_reset_model();
        let changed_rows = {
            let state = self.as_mut().rust_mut().get_mut();
            state.backend = ShortcutsBackend::Fake(Arc::clone(&fake));
            state.error_message = QString::default();
            state.model = GlobalShortcutsModel::new(available, &QtShortcutLabels);
            state.model.register_all(fake.as_ref())
        };
        self.as_mut().end_reset_model();
        if !changed_rows.is_empty() {
            self.as_mut().entries_changed();
        }
    }

    #[cfg(not(any(test, feature = "test-hooks")))]
    fn fake_use(self: Pin<&mut Self>, _available: bool, _portal_mode: bool) {}

    #[cfg(any(test, feature = "test-hooks"))]
    fn fake_trigger(self: Pin<&mut Self>, id: &QString, pressed: bool) {
        if !matches!(self.rust().backend, ShortcutsBackend::Fake(_)) {
            return;
        }
        self.handle_activation(ShortcutActivation {
            action_id: id.to_string(),
            pressed,
            timestamp_ms: 0,
        });
    }

    #[cfg(not(any(test, feature = "test-hooks")))]
    fn fake_trigger(self: Pin<&mut Self>, _id: &QString, _pressed: bool) {}

    #[cfg(any(test, feature = "test-hooks"))]
    fn fake_simulate_changed(mut self: Pin<&mut Self>, id: &QString, sequence: &QString) {
        let id_str = id.to_string();
        let seq_str = sequence.to_string();
        let is_fake = match &self.rust().backend {
            ShortcutsBackend::Fake(fake) => {
                let mut guard = fake.0.lock().unwrap_or_else(|e| e.into_inner());
                if seq_str.is_empty() {
                    guard.triggers.remove(&id_str);
                } else {
                    guard.triggers.insert(id_str.clone(), seq_str.clone());
                }
                true
            }
            _ => false,
        };
        if is_fake {
            self.as_mut().handle_binding_changed(ShortcutBinding {
                action_id: id_str,
                sequence: seq_str,
            });
        }
    }

    #[cfg(not(any(test, feature = "test-hooks")))]
    fn fake_simulate_changed(self: Pin<&mut Self>, _id: &QString, _sequence: &QString) {}

    #[cfg(any(test, feature = "test-hooks"))]
    fn fake_registered_ids(&self) -> QStringList {
        let mut list = QStringList::default();
        if let ShortcutsBackend::Fake(fake) = &self.rust().backend {
            let guard = fake.0.lock().unwrap_or_else(|e| e.into_inner());
            for (id, _) in &guard.registered {
                list.append(QString::from(id.as_str()));
            }
        }
        list
    }

    #[cfg(not(any(test, feature = "test-hooks")))]
    fn fake_registered_ids(&self) -> QStringList {
        QStringList::default()
    }

    #[cfg(any(test, feature = "test-hooks"))]
    fn fake_registered_label(&self, id: &QString) -> QString {
        let id_str = id.to_string();
        if let ShortcutsBackend::Fake(fake) = &self.rust().backend {
            let guard = fake.0.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((_, label)) = guard
                .registered
                .iter()
                .find(|(entry_id, _)| entry_id == &id_str)
            {
                return QString::from(label.as_str());
            }
        }
        QString::default()
    }

    #[cfg(not(any(test, feature = "test-hooks")))]
    fn fake_registered_label(&self, _id: &QString) -> QString {
        QString::default()
    }

    #[cfg(any(test, feature = "test-hooks"))]
    fn fake_sequence(&self, id: &QString) -> QString {
        match &self.rust().backend {
            ShortcutsBackend::Fake(fake) => QString::from(fake.shortcut(&id.to_string()).as_str()),
            _ => QString::default(),
        }
    }

    #[cfg(not(any(test, feature = "test-hooks")))]
    fn fake_sequence(&self, _id: &QString) -> QString {
        QString::default()
    }

    #[cfg(any(test, feature = "test-hooks"))]
    fn fake_configure_count(&self) -> i32 {
        match &self.rust().backend {
            ShortcutsBackend::Fake(fake) => {
                fake.0
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .configure_count
            }
            _ => 0,
        }
    }

    #[cfg(not(any(test, feature = "test-hooks")))]
    fn fake_configure_count(&self) -> i32 {
        0
    }

    fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        if !index.is_valid() || index.parent().is_valid() {
            return QVariant::default();
        }
        let Ok(row) = usize::try_from(index.row()) else {
            return QVariant::default();
        };
        let Some(text) = self.rust().model.data(row, role) else {
            return QVariant::default();
        };
        QVariant::from(&QString::from(text))
    }

    fn row_count(&self, parent: &QModelIndex) -> i32 {
        if parent.is_valid() {
            return 0;
        }
        self.rust().model.row_count() as i32
    }

    fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        let mut names = QHash::<QHashPair_i32_QByteArray>::default();
        for (role, name) in ROLE_NAMES {
            names.insert(role, QByteArray::from(name));
        }
        names
    }
}
