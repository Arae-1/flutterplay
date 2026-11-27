//! `TrayIcon` and `CloseToTrayGuard`, the system tray icon and close guard of the desktop player.
//!
//! `TrayIcon` subscribes to `Update::Player` from the core, formats translated menu and tooltip
//! strings via `src/ui/shim/texts.{h,cpp}`, drives `SniTray` on D-Bus (or a fake `Tray` backend in
//! tests), and tracks the main `QWindow*` via `src/ui/shim/traywindow.{h,cpp}`.

use std::pin::Pin;
use std::sync::{Arc, Mutex, OnceLock};

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QString, QStringList};
use flutterplay_core::{PlayerState, Update};
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_desktop_logic::tray::{CloseToTrayState, TrayReaction, TrayState, TrayTexts};
use flutterplay_platform::{Tray, TrayEvent, TrayMenuEntry, TrayMenuItem};
use flutterplay_platform_linux::tray::{SniTray, TrayConfig};

use crate::playback_controller::PlaybackController as PlaybackControllerRust;
use crate::qt_support::dispatcher::subscribe;
use crate::runtime;

#[cxx_qt::bridge]
pub(crate) mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
        include!("cxx-qt-lib/qbytearray.h");
        type QByteArray = cxx_qt_lib::QByteArray;
        include!(<QtGui/QWindow>);
        type QWindow;
        include!("flutterplay_desktop/src/playback_controller.cxxqt.h");
        #[namespace = "Flutterplay::Rust"]
        type PlaybackController;
    }

    // Translated menu labels and tooltip strings (src/ui/shim/texts.h).
    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/texts.h");
        #[rust_name = "tray_play_text"]
        fn trayPlayText() -> QString;
        #[rust_name = "tray_pause_text"]
        fn trayPauseText() -> QString;
        #[rust_name = "tray_next_text"]
        fn trayNextText() -> QString;
        #[rust_name = "tray_previous_text"]
        fn trayPreviousText() -> QString;
        #[rust_name = "tray_show_window_text"]
        fn trayShowWindowText() -> QString;
        #[rust_name = "tray_hide_window_text"]
        fn trayHideWindowText() -> QString;
        #[rust_name = "tray_mini_player_text"]
        fn trayMiniPlayerText() -> QString;
        #[rust_name = "tray_settings_text"]
        fn traySettingsText() -> QString;
        #[rust_name = "tray_quit_text"]
        fn trayQuitText() -> QString;
        #[rust_name = "tray_playing_text"]
        fn trayPlayingText() -> QString;
        #[rust_name = "tray_paused_text"]
        fn trayPausedText() -> QString;
        #[rust_name = "tray_artist_and_state_text"]
        fn trayArtistAndStateText(artist: &QString, state: &QString) -> QString;
    }

    // Window tracking and visibility helpers (src/ui/shim/traywindow.h).
    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/traywindow.h");
        #[rust_name = "bind_tray_window"]
        unsafe fn bindTrayWindow(tray: *mut TrayIcon, previous: *mut QWindow, window: *mut QWindow);
        #[rust_name = "is_tray_window_shown"]
        unsafe fn isTrayWindowShown(window: *const QWindow) -> bool;
        #[rust_name = "show_tray_window"]
        unsafe fn showTrayWindow(window: *mut QWindow);
        #[rust_name = "hide_tray_window"]
        unsafe fn hideTrayWindow(window: *mut QWindow);
        #[rust_name = "tray_icon_argb"]
        fn trayIconArgb(name: &QString, size: i32) -> QByteArray;
    }

    #[namespace = "Flutterplay::Rust"]
    struct CloseToTrayDecision {
        hide: bool,
        request_quit: bool,
        ignore_close: bool,
    }

    #[namespace = "Flutterplay::Rust"]
    extern "Rust" {
        type CloseToTrayGuard;

        /// Create a close guard state that is not quitting.
        fn new_close_to_tray_guard() -> Box<CloseToTrayGuard>;
        /// Record that the application received a quit event.
        fn begin_quit(self: &mut CloseToTrayGuard);
        /// Return true after the application starts quitting.
        fn is_quitting(self: &CloseToTrayGuard) -> bool;
        /// Decide how to handle a window close event.
        fn decide_window_close(
            self: &CloseToTrayGuard,
            is_main_window: bool,
            close_to_tray: bool,
            tray_available: bool,
            needs_confirmation: bool,
        ) -> CloseToTrayDecision;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(bool, available, READ = is_available, NOTIFY = available_changed)]
        type TrayIcon = super::TrayIconRust;

        #[qsignal]
        fn available_changed(self: Pin<&mut TrayIcon>);
        #[qsignal]
        fn mini_player_requested(self: Pin<&mut TrayIcon>);
        #[qsignal]
        fn quit_requested(self: Pin<&mut TrayIcon>);
        #[qsignal]
        fn settings_requested(self: Pin<&mut TrayIcon>);

        /// Connect to the session bus and start the StatusNotifierItem tray icon. Return false on error.
        fn start(self: Pin<&mut TrayIcon>) -> bool;
        /// Connect to a specific D-Bus address and start the StatusNotifierItem tray icon. A test uses this.
        fn start_on_address(self: Pin<&mut TrayIcon>, address: &QString) -> bool;
        /// Return the error text from the last failed `start` call, or an empty text on success.
        fn error_message(self: &TrayIcon) -> QString;

        /// Return true when a system tray is available.
        fn is_available(self: &TrayIcon) -> bool;
        /// Set the main window tracked by the tray icon.
        ///
        /// # Safety
        /// `window` must be null or point at a live `QWindow` until changed or destroyed.
        unsafe fn set_window(self: Pin<&mut TrayIcon>, window: *mut QWindow);
        /// Bind the `PlaybackController` object. A tray scroll steps its volume, and the volume shows at once.
        ///
        /// # Safety
        /// `controller` must be null or point at a live `PlaybackController` until it is replaced or the tray is destroyed.
        unsafe fn bind_controller(self: Pin<&mut TrayIcon>, controller: *mut PlaybackController);
        /// Return true when the tracked main window is visible and not minimized.
        fn is_window_shown(self: &TrayIcon) -> bool;
        /// Show, raise, and activate the tracked main window.
        fn show_window(self: Pin<&mut TrayIcon>);
        /// Hide the tracked main window.
        fn hide_window(self: Pin<&mut TrayIcon>);
        /// Update window visibility state after a `QWindow::visibilityChanged` signal.
        fn on_window_visibility_changed(self: Pin<&mut TrayIcon>, shown: bool);
        /// Clear the tracked main window pointer after `QObject::destroyed`.
        fn clear_window(self: Pin<&mut TrayIcon>);

        /// Install a fake `Tray` backend for tests with the initial availability.
        fn fake_use(self: Pin<&mut TrayIcon>, available: bool);
        /// Change the availability of the fake `Tray` backend.
        fn fake_set_available(self: Pin<&mut TrayIcon>, available: bool);
        /// Trigger `TrayEvent::ActivateRequested` on the fake `Tray` backend.
        fn fake_activate(self: Pin<&mut TrayIcon>);
        /// Trigger `TrayEvent::SecondaryActivateRequested` on the fake `Tray` backend.
        fn fake_secondary_activate(self: Pin<&mut TrayIcon>);
        /// Trigger `TrayEvent::ScrollRequested` on the fake `Tray` backend.
        fn fake_scroll(self: Pin<&mut TrayIcon>, delta: i32);
        /// Trigger an enabled menu item by id on the fake `Tray` backend.
        fn fake_trigger_menu(self: Pin<&mut TrayIcon>, id: &QString);
        /// Return the tooltip title stored in the fake `Tray` backend.
        fn fake_tooltip_title(self: &TrayIcon) -> QString;
        /// Return the tooltip subtitle stored in the fake `Tray` backend.
        fn fake_tooltip_subtitle(self: &TrayIcon) -> QString;
        /// Return the ordered menu item identifiers (`"-"` for separators) in the fake `Tray` backend.
        fn fake_menu_ids(self: &TrayIcon) -> QStringList;
        /// Return the label of a menu item in the fake `Tray` backend.
        fn fake_menu_label(self: &TrayIcon, id: &QString) -> QString;
        /// Return the icon name of a menu item in the fake `Tray` backend.
        fn fake_menu_icon(self: &TrayIcon, id: &QString) -> QString;
        /// Return true when a menu item in the fake `Tray` backend is enabled.
        fn fake_menu_enabled(self: &TrayIcon, id: &QString) -> bool;
    }

    impl cxx_qt::Threading for TrayIcon {}
    impl cxx_qt::Initialize for TrayIcon {}
}

pub use ffi::TrayIcon;

/// Rust wrapper for `CloseToTrayState`.
#[derive(Default)]
pub struct CloseToTrayGuard {
    state: CloseToTrayState,
}

fn new_close_to_tray_guard() -> Box<CloseToTrayGuard> {
    Box::new(CloseToTrayGuard {
        state: CloseToTrayState::new(),
    })
}

impl CloseToTrayGuard {
    fn begin_quit(&mut self) {
        self.state.begin_quit();
    }

    fn is_quitting(&self) -> bool {
        self.state.is_quitting()
    }

    fn decide_window_close(
        &self,
        is_main_window: bool,
        close_to_tray: bool,
        tray_available: bool,
        needs_confirmation: bool,
    ) -> ffi::CloseToTrayDecision {
        let decision = self.state.on_window_close(
            is_main_window,
            close_to_tray,
            tray_available,
            needs_confirmation,
        );
        ffi::CloseToTrayDecision {
            hide: decision.should_hide(),
            request_quit: decision.should_request_quit(),
            ignore_close: decision.should_ignore_close(),
        }
    }
}

struct QtTrayTexts;

impl TrayTexts for QtTrayTexts {
    fn play(&self) -> String {
        ffi::tray_play_text().to_string()
    }

    fn pause(&self) -> String {
        ffi::tray_pause_text().to_string()
    }

    fn next(&self) -> String {
        ffi::tray_next_text().to_string()
    }

    fn previous(&self) -> String {
        ffi::tray_previous_text().to_string()
    }

    fn show_window(&self) -> String {
        ffi::tray_show_window_text().to_string()
    }

    fn hide_window(&self) -> String {
        ffi::tray_hide_window_text().to_string()
    }

    fn mini_player(&self) -> String {
        ffi::tray_mini_player_text().to_string()
    }

    fn settings(&self) -> String {
        ffi::tray_settings_text().to_string()
    }

    fn quit(&self) -> String {
        ffi::tray_quit_text().to_string()
    }

    fn playing(&self) -> String {
        ffi::tray_playing_text().to_string()
    }

    fn paused(&self) -> String {
        ffi::tray_paused_text().to_string()
    }

    fn artist_and_state(&self, artist: &str, state: &str) -> String {
        ffi::tray_artist_and_state_text(&QString::from(artist), &QString::from(state)).to_string()
    }
}

/// The name of the icon of the application in the icon theme.
const ICON_NAME: &str = "local.arae.flutterplay";
/// The sizes of the pixmaps of the tray icon, in pixels.
const ICON_SIZES: [i32; 3] = [22, 32, 64];

/// The tray host looks up an icon name in its own icon theme. It does not find the icon of an application that is not
/// installed in the system (an AppImage). So the tray sends the icon as pixmaps, drawn from the theme of this process.
/// The name goes out only when this process has no icon in its theme.
/// Call it on the Qt thread, because Qt draws the icon.
fn tray_config() -> TrayConfig {
    let icon_pixmaps: Vec<(i32, i32, Vec<u8>)> = ICON_SIZES
        .iter()
        .filter_map(|&size| {
            let bytes = ffi::tray_icon_argb(&QString::from(ICON_NAME), size);
            let argb = bytes.as_slice();
            (argb.len() == (size * size * 4) as usize).then(|| (size, size, argb.to_vec()))
        })
        .collect();
    let icon_name = if icon_pixmaps.is_empty() {
        ICON_NAME.to_owned()
    } else {
        String::new()
    };
    TrayConfig {
        app_id: "flutterplay".to_owned(),
        title: "Flutterplay".to_owned(),
        icon_name,
        icon_pixmaps,
    }
}

fn tray_runtime_handle() -> tokio::runtime::Handle {
    if let Some(handle) = runtime::core_handle() {
        return handle;
    }
    static FALLBACK: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    FALLBACK
        .get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .thread_name("flutterplay-tray")
                .enable_all()
                .build()
                .expect("the fallback tokio runtime for TrayIcon starts")
        })
        .handle()
        .clone()
}

struct FakeTrayInner {
    available: bool,
    tooltip: (String, String),
    entries: Vec<TrayMenuEntry>,
    handler: Option<Arc<dyn Fn(TrayEvent) + Send + Sync>>,
}

struct FakeTray(Mutex<FakeTrayInner>);

impl FakeTray {
    fn new(available: bool) -> Self {
        Self(Mutex::new(FakeTrayInner {
            available,
            tooltip: (String::new(), String::new()),
            entries: Vec::new(),
            handler: None,
        }))
    }

    fn item(&self, id: &str) -> Option<TrayMenuItem> {
        let guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        guard.entries.iter().find_map(|entry| match entry {
            TrayMenuEntry::Item(item) if item.id == id => Some(item.clone()),
            _ => None,
        })
    }
}

impl Tray for FakeTray {
    fn is_available(&self) -> bool {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).available
    }

    fn set_tooltip(&self, title: &str, subtitle: &str) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).tooltip =
            (title.to_owned(), subtitle.to_owned());
    }

    fn set_menu(&self, entries: Vec<TrayMenuEntry>) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).entries = entries;
    }

    fn set_event_handler(&self, handler: Option<Arc<dyn Fn(TrayEvent) + Send + Sync>>) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).handler = handler;
    }
}

#[derive(Default)]
enum TrayBackend {
    #[default]
    None,
    Sni(Arc<SniTray>),
    Fake(Arc<FakeTray>),
}

/// Core player state feed for `TrayIcon`.
struct PlayerFeed(PlayerState);

impl Delta for PlayerFeed {
    fn merge(&mut self, newer: Self) {
        *self = newer;
    }
}

/// The state of `TrayIcon`.
pub struct TrayIconRust {
    logic: TrayState,
    last_player: PlayerState,
    window: *mut ffi::QWindow,
    controller: *mut PlaybackControllerRust,
    backend: TrayBackend,
    error_message: QString,
    registration: Option<Registration>,
}

impl Default for TrayIconRust {
    fn default() -> Self {
        Self {
            logic: TrayState::new(false),
            last_player: PlayerState::default(),
            window: std::ptr::null_mut(),
            controller: std::ptr::null_mut(),
            backend: TrayBackend::None,
            error_message: QString::default(),
            registration: None,
        }
    }
}

impl TrayIconRust {
    fn reset_logic_availability(&mut self, available: bool) {
        let shown = !self.window.is_null() && unsafe { ffi::is_tray_window_shown(self.window) };
        let mut logic = TrayState::new(available);
        logic.set_window(!self.window.is_null(), shown);
        logic.set_player(self.last_player.clone());
        self.logic = logic;
    }
}

impl cxx_qt::Initialize for TrayIcon {
    fn initialize(mut self: Pin<&mut Self>) {
        let registration = subscribe(
            self.qt_thread(),
            |update| match update {
                Update::Player(state) => Some(PlayerFeed(state.clone())),
                _ => None,
            },
            Self::apply_player,
        );
        self.as_mut().rust_mut().get_mut().registration = Some(registration);
    }
}

impl TrayIcon {
    fn start(self: Pin<&mut Self>) -> bool {
        self.start_with_address(None)
    }

    fn start_on_address(self: Pin<&mut Self>, address: &QString) -> bool {
        let text = address.to_string();
        self.start_with_address(Some(&text))
    }

    fn start_with_address(mut self: Pin<&mut Self>, address: Option<&str>) -> bool {
        if matches!(self.rust().backend, TrayBackend::Sni(_)) {
            return true;
        }
        let handle = tray_runtime_handle();
        let config = tray_config();
        let started = handle.block_on(async move {
            let connection = match address {
                Some(addr) => zbus::connection::Builder::address(addr).build().await?,
                None => zbus::Connection::session().await?,
            };
            SniTray::start(connection, config).await
        });
        match started {
            Ok(sni) => {
                let thread = self.qt_thread();
                sni.set_event_handler(Some(Arc::new(move |event| {
                    let _ = thread.queue(move |object| object.handle_tray_event(event));
                })));
                let available = sni.is_available();
                let prev_available = self.rust().logic.is_available();
                {
                    let state = self.as_mut().rust_mut().get_mut();
                    state.backend = TrayBackend::Sni(Arc::new(sni));
                    state.error_message = QString::default();
                    state.reset_logic_availability(available);
                }
                self.as_mut().sync_backend();
                if available != prev_available {
                    self.as_mut().available_changed();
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
        self.rust().logic.is_available()
    }

    unsafe fn bind_controller(mut self: Pin<&mut Self>, controller: *mut ffi::PlaybackController) {
        self.as_mut().rust_mut().get_mut().controller = controller as *mut PlaybackControllerRust;
    }

    /// Step the volume of the bound controller. Nothing happens without a bound controller.
    fn step_volume(self: Pin<&mut Self>, steps: i32) {
        let controller = self.rust().controller;
        if controller.is_null() {
            return;
        }
        // SAFETY: `bind_controller` promises a live controller until it is replaced or the tray is destroyed.
        let controller = unsafe { Pin::new_unchecked(&mut *controller) };
        controller.step_volume(steps);
    }

    unsafe fn set_window(mut self: Pin<&mut Self>, window: *mut ffi::QWindow) {
        let previous = self.rust().window;
        if previous == window {
            return;
        }
        // SAFETY: `self` is a pinned QObject whose address stays valid while alive.
        let this = unsafe { self.as_mut().get_unchecked_mut() as *mut Self };
        // SAFETY: The caller ensures `previous` (until cleared) and `window` are valid `QWindow` pointers.
        unsafe {
            ffi::bind_tray_window(this, previous, window);
        }
        // SAFETY: `window` is null or points at a live `QWindow`.
        let shown = !window.is_null() && unsafe { ffi::is_tray_window_shown(window) };
        {
            let state = self.as_mut().rust_mut().get_mut();
            state.window = window;
            state.logic.set_window(!window.is_null(), shown);
        }
        self.sync_backend();
    }

    fn is_window_shown(&self) -> bool {
        let window = self.rust().window;
        // SAFETY: `window` is cleared on `QObject::destroyed` and valid while non-null.
        !window.is_null() && unsafe { ffi::is_tray_window_shown(window) }
    }

    fn show_window(mut self: Pin<&mut Self>) {
        let window = self.rust().window;
        if window.is_null() {
            return;
        }
        // SAFETY: `window` is non-null and alive.
        unsafe {
            ffi::show_tray_window(window);
        }
        // SAFETY: `window` is non-null and alive.
        let shown = unsafe { ffi::is_tray_window_shown(window) };
        self.as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_window_shown(shown);
        self.sync_backend();
    }

    fn hide_window(mut self: Pin<&mut Self>) {
        let window = self.rust().window;
        if window.is_null() {
            return;
        }
        // SAFETY: `window` is non-null and alive.
        unsafe {
            ffi::hide_tray_window(window);
        }
        // SAFETY: `window` is non-null and alive.
        let shown = unsafe { ffi::is_tray_window_shown(window) };
        self.as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_window_shown(shown);
        self.sync_backend();
    }

    fn on_window_visibility_changed(mut self: Pin<&mut Self>, shown: bool) {
        if self.rust().window.is_null() {
            return;
        }
        self.as_mut()
            .rust_mut()
            .get_mut()
            .logic
            .set_window_shown(shown);
        self.sync_backend();
    }

    fn clear_window(mut self: Pin<&mut Self>) {
        {
            let state = self.as_mut().rust_mut().get_mut();
            state.window = std::ptr::null_mut();
            state.logic.set_window(false, false);
        }
        self.sync_backend();
    }

    fn apply_player(mut self: Pin<&mut Self>, feed: PlayerFeed) {
        {
            let state = self.as_mut().rust_mut().get_mut();
            state.last_player = feed.0.clone();
            state.logic.set_player(feed.0);
        }
        self.sync_backend();
    }

    fn sync_window_shown(mut self: Pin<&mut Self>) {
        let window = self.rust().window;
        if !window.is_null() {
            // SAFETY: `window` is non-null and alive.
            let shown = unsafe { ffi::is_tray_window_shown(window) };
            self.as_mut()
                .rust_mut()
                .get_mut()
                .logic
                .set_window_shown(shown);
        }
    }

    fn sync_backend(&self) {
        let entries = self.rust().logic.menu_entries(&QtTrayTexts);
        let tip = self.rust().logic.tooltip(&QtTrayTexts);
        match &self.rust().backend {
            TrayBackend::None => {}
            TrayBackend::Sni(sni) => {
                sni.set_menu(entries);
                sni.set_tooltip(&tip.title, &tip.subtitle);
            }
            TrayBackend::Fake(fake) => {
                fake.set_menu(entries);
                fake.set_tooltip(&tip.title, &tip.subtitle);
            }
        }
    }

    fn handle_tray_event(mut self: Pin<&mut Self>, event: TrayEvent) {
        self.as_mut().sync_window_shown();
        let reactions = self.as_mut().rust_mut().get_mut().logic.handle_event(event);
        for reaction in reactions {
            match reaction {
                TrayReaction::AvailableChanged(_) => {
                    self.as_mut().available_changed();
                }
                TrayReaction::ShowWindow => {
                    self.as_mut().show_window();
                }
                TrayReaction::HideWindow => {
                    self.as_mut().hide_window();
                }
                TrayReaction::MiniPlayerRequested => {
                    self.as_mut().mini_player_requested();
                }
                TrayReaction::SettingsRequested => {
                    self.as_mut().settings_requested();
                }
                TrayReaction::QuitRequested => {
                    self.as_mut().quit_requested();
                }
                TrayReaction::Core(command) => {
                    if let Some(core) = runtime::core() {
                        core.send(command);
                    }
                }
                TrayReaction::StepVolume(steps) => {
                    self.as_mut().step_volume(steps);
                }
            }
        }
    }

    fn fake_use(mut self: Pin<&mut Self>, available: bool) {
        let prev_available = self.rust().logic.is_available();
        let fake = Arc::new(FakeTray::new(available));
        {
            let state = self.as_mut().rust_mut().get_mut();
            state.backend = TrayBackend::Fake(fake);
            state.error_message = QString::default();
            state.reset_logic_availability(available);
        }
        self.as_mut().sync_backend();
        if available != prev_available {
            self.as_mut().available_changed();
        }
    }

    fn fake_set_available(self: Pin<&mut Self>, available: bool) {
        let changed = match &self.rust().backend {
            TrayBackend::Fake(fake) => {
                let mut guard = fake.0.lock().unwrap_or_else(|e| e.into_inner());
                std::mem::replace(&mut guard.available, available) != available
            }
            _ => false,
        };
        if changed {
            self.handle_tray_event(TrayEvent::AvailableChanged(available));
        }
    }

    fn fake_activate(self: Pin<&mut Self>) {
        if matches!(self.rust().backend, TrayBackend::Fake(_)) {
            self.handle_tray_event(TrayEvent::ActivateRequested);
        }
    }

    fn fake_secondary_activate(self: Pin<&mut Self>) {
        if matches!(self.rust().backend, TrayBackend::Fake(_)) {
            self.handle_tray_event(TrayEvent::SecondaryActivateRequested);
        }
    }

    fn fake_scroll(self: Pin<&mut Self>, delta: i32) {
        if matches!(self.rust().backend, TrayBackend::Fake(_)) {
            self.handle_tray_event(TrayEvent::ScrollRequested(delta));
        }
    }

    fn fake_trigger_menu(self: Pin<&mut Self>, id: &QString) {
        let id_str = id.to_string();
        let enabled = match &self.rust().backend {
            TrayBackend::Fake(fake) => fake.item(&id_str).is_some_and(|item| item.enabled),
            _ => false,
        };
        if enabled {
            self.handle_tray_event(TrayEvent::MenuTriggered(id_str));
        }
    }

    fn fake_tooltip_title(&self) -> QString {
        match &self.rust().backend {
            TrayBackend::Fake(fake) => {
                let title = fake
                    .0
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .tooltip
                    .0
                    .clone();
                QString::from(title.as_str())
            }
            _ => QString::default(),
        }
    }

    fn fake_tooltip_subtitle(&self) -> QString {
        match &self.rust().backend {
            TrayBackend::Fake(fake) => {
                let subtitle = fake
                    .0
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .tooltip
                    .1
                    .clone();
                QString::from(subtitle.as_str())
            }
            _ => QString::default(),
        }
    }

    fn fake_menu_ids(&self) -> QStringList {
        let mut list = QStringList::default();
        if let TrayBackend::Fake(fake) = &self.rust().backend {
            let guard = fake.0.lock().unwrap_or_else(|e| e.into_inner());
            for entry in &guard.entries {
                let id = match entry {
                    TrayMenuEntry::Separator => "-",
                    TrayMenuEntry::Item(item) => item.id.as_str(),
                };
                list.append(QString::from(id));
            }
        }
        list
    }

    fn fake_menu_label(&self, id: &QString) -> QString {
        let id_str = id.to_string();
        match &self.rust().backend {
            TrayBackend::Fake(fake) => fake
                .item(&id_str)
                .map(|item| QString::from(item.label.as_str()))
                .unwrap_or_default(),
            _ => QString::default(),
        }
    }

    fn fake_menu_icon(&self, id: &QString) -> QString {
        let id_str = id.to_string();
        match &self.rust().backend {
            TrayBackend::Fake(fake) => fake
                .item(&id_str)
                .map(|item| QString::from(item.icon.as_str()))
                .unwrap_or_default(),
            _ => QString::default(),
        }
    }

    fn fake_menu_enabled(&self, id: &QString) -> bool {
        let id_str = id.to_string();
        match &self.rust().backend {
            TrayBackend::Fake(fake) => fake.item(&id_str).is_some_and(|item| item.enabled),
            _ => false,
        }
    }
}
