//! `DynamicTheme`, the colours of the application from the cover of the song that plays, as a QObject. It is the Rust port of the C++
//! class `DynamicTheme` (`src/ui/glue/dynamictheme.h`). The QML name is "DynamicTheme".
//!
//! The rules are in `flutterplay_desktop_logic::dynamic_theme`. This file gives the events of the player and the session to the rules,
//! fetches a cover and calculates its source colour on a thread, and applies the scheme through the writer of the shim (the colour
//! scheme file and the palette of the application).
//!
//! The setting "dynamicTheme" comes from the C++ settings: the C++ side calls `setDynamicThemeOption` (not an invokable). The
//! colour scheme of the system is read once at the start. A change of the system scheme is not followed yet.
//!
//! NAMES. The C++ class `DynamicTheme` is still in the program until the cutover ends, so this class is in the namespace `Flutterplay::Rust`.

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use flutterplay_core::{CoreError, Update};
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_desktop_logic::dynamic_theme::{
    DynamicThemeState, LOOKUP_SIZES, REQUEST_SIZE, Step,
};

use crate::playback_controller::PlaybackController as PlaybackControllerRust;
use crate::qt_support::dispatcher::subscribe;
use crate::runtime;
use crate::search::block_on_core;

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("flutterplay_desktop/src/playback_controller.cxxqt.h");
        #[namespace = "Flutterplay::Rust"]
        type PlaybackController;
    }

    // The Qt parts (ui/shim/dynamictheme.cpp, compiled with this crate).
    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/dynamictheme.h");
        type SchemeWriter;
        unsafe fn newSchemeWriter() -> *mut SchemeWriter;
        unsafe fn deleteSchemeWriter(writer: *mut SchemeWriter);
        unsafe fn applyScheme(
            writer: *mut SchemeWriter,
            file_content: &[u8],
            palette_roles: &[u32],
        );
        unsafe fn restoreScheme(writer: *mut SchemeWriter);
        fn systemColourSchemeIsDark() -> bool;
        fn decodeCoverSample(
            file: &QString,
            data: &[u8],
            max_side: u32,
            width: &mut u32,
            height: &mut u32,
        ) -> Vec<u8>;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        #[qproperty(bool, active, READ = active_value, NOTIFY = changed)]
        type DynamicTheme = super::DynamicThemeRust;

        /// The colours in use changed (the palette, or the scheme).
        #[qsignal]
        fn changed(self: Pin<&mut DynamicTheme>);

        /// The setting "dynamicTheme" changed. Not an invokable: the C++ settings call it.
        fn set_dynamic_theme_option(self: Pin<&mut DynamicTheme>, on: bool);
        /// Take the cover of the song that the controller shows. Not an invokable: the C++ wiring calls it on each song change.
        ///
        /// # Safety
        /// `controller` must be null or point at a live `PlaybackController` object.
        unsafe fn follow_controller(
            self: Pin<&mut DynamicTheme>,
            controller: *mut PlaybackController,
        );
        /// Use the dark or the light scheme, whatever the system says.
        fn set_scheme_override(self: Pin<&mut DynamicTheme>, dark: bool);
        /// Follow the system scheme again.
        fn clear_scheme_override(self: Pin<&mut DynamicTheme>);
        fn active_value(self: &DynamicTheme) -> bool;
        /// The number of palettes calculated since the start.
        fn calculations(self: &DynamicTheme) -> i32;
        /// The window background of the scheme in use (0 while the system colours are in use).
        fn window_background(self: &DynamicTheme) -> u32;
        /// The selection background of the scheme in use (0 while the system colours are in use).
        fn selection_background(self: &DynamicTheme) -> u32;
        /// The colours of the scheme in use, for the tests (not an invokable). Six sets in the order window, view, button, header,
        /// selection, tooltip. Each set has ten colours as 0xAARRGGBB: background, alternate background, text, secondary text, link,
        /// visited link, negative text, neutral text, positive text, accent. Empty while the system colours are in use.
        fn scheme_colours(self: &DynamicTheme) -> Vec<u32>;
        /// The disabled fade of the scheme in use, for the tests. 0 while the system colours are in use.
        fn scheme_disabled_fade(self: &DynamicTheme) -> f64;
    }

    impl cxx_qt::Threading for DynamicTheme {}
    impl cxx_qt::Initialize for DynamicTheme {}
}

pub use ffi::DynamicTheme;

/// What the object takes from the core.
enum Feed {
    /// The cover key of the song that plays. None when there is no song.
    Cover(Option<String>),
    Server(u64),
}

struct Feeds(Vec<Feed>);

impl Delta for Feeds {
    fn merge(&mut self, newer: Self) {
        self.0.extend(newer.0);
    }
}

/// The cover comes from the controller, which reports each change of its song. The core only sends the server epoch here.
fn theme_delta(update: &Update) -> Option<Feeds> {
    match update {
        Update::Session(session) => Some(Feeds(vec![Feed::Server(session.server_epoch)])),
        _ => None,
    }
}

/// The state of the object: the rules, the writer of the scheme, and the feed.
pub struct DynamicThemeRust {
    state: DynamicThemeState,
    writer: *mut ffi::SchemeWriter,
    server_epoch: u64,
    registration: Option<Registration>,
}

impl Default for DynamicThemeRust {
    fn default() -> Self {
        Self {
            state: DynamicThemeState::new(ffi::systemColourSchemeIsDark()),
            writer: std::ptr::null_mut(),
            server_epoch: 0,
            registration: None,
        }
    }
}

impl Drop for DynamicThemeRust {
    fn drop(&mut self) {
        if !self.writer.is_null() {
            // SAFETY: the writer was made by `newSchemeWriter` and is deleted once. Deleting it gives the system colours back.
            unsafe { ffi::deleteSchemeWriter(self.writer) };
            self.writer = std::ptr::null_mut();
        }
    }
}

impl cxx_qt::Initialize for DynamicTheme {
    fn initialize(mut self: Pin<&mut Self>) {
        // SAFETY: the writer is made once, and the object deletes it in its drop.
        let writer = unsafe { ffi::newSchemeWriter() };
        let registration = subscribe(self.qt_thread(), theme_delta, Self::apply_feeds);
        let state = CxxQtType::rust_mut(self.as_mut()).get_mut();
        state.writer = writer;
        state.registration = Some(registration);
    }
}

impl DynamicTheme {
    fn active_value(&self) -> bool {
        self.rust().state.active()
    }

    fn calculations(&self) -> i32 {
        self.rust().state.calculations()
    }

    fn window_background(&self) -> u32 {
        self.rust().state.window_background().unwrap_or(0)
    }

    fn selection_background(&self) -> u32 {
        self.rust().state.selection_background().unwrap_or(0)
    }

    fn scheme_colours(&self) -> Vec<u32> {
        let Some(scheme) = self.rust().state.scheme() else {
            return Vec::new();
        };
        [
            &scheme.window,
            &scheme.view,
            &scheme.button,
            &scheme.header,
            &scheme.selection,
            &scheme.tooltip,
        ]
        .into_iter()
        .flat_map(|set| {
            [
                set.background,
                set.alternate_background,
                set.text,
                set.secondary_text,
                set.link,
                set.visited_link,
                set.negative_text,
                set.neutral_text,
                set.positive_text,
                set.accent,
            ]
        })
        .collect()
    }

    fn scheme_disabled_fade(&self) -> f64 {
        self.rust()
            .state
            .scheme()
            .map_or(0.0, |scheme| scheme.disabled_fade)
    }

    fn set_dynamic_theme_option(mut self: Pin<&mut Self>, on: bool) {
        let step = self.as_mut().update_state(|state| state.set_option(on));
        self.handle(step);
    }

    fn set_scheme_override(mut self: Pin<&mut Self>, dark: bool) {
        let step = self
            .as_mut()
            .update_state(|state| state.set_scheme_override(Some(dark)));
        self.handle(step);
    }

    fn clear_scheme_override(mut self: Pin<&mut Self>) {
        let step = self
            .as_mut()
            .update_state(|state| state.set_scheme_override(None));
        self.handle(step);
    }

    /// Apply a change to the rules. The closure gets the state of the rules only.
    fn update_state<R>(
        mut self: Pin<&mut Self>,
        change: impl FnOnce(&mut DynamicThemeState) -> R,
    ) -> R {
        change(&mut CxxQtType::rust_mut(self.as_mut()).get_mut().state)
    }

    /// Give the events of the core to the rules, and act on the step of each.
    fn apply_feeds(mut self: Pin<&mut Self>, feeds: Feeds) {
        for feed in feeds.0 {
            let step = match feed {
                Feed::Cover(key) => self
                    .as_mut()
                    .update_state(|state| state.set_song_cover(key)),
                Feed::Server(epoch) => {
                    let changed = self.rust().server_epoch != epoch;
                    CxxQtType::rust_mut(self.as_mut()).get_mut().server_epoch = epoch;
                    if changed {
                        self.as_mut().update_state(|state| state.library_changed())
                    } else {
                        Step::None
                    }
                }
            };
            self.as_mut().handle(step);
        }
    }

    /// Take the cover key of the song that the controller shows, at once.
    ///
    /// # Safety
    /// `controller` must be null or point at a live `PlaybackController` object.
    unsafe fn follow_controller(self: Pin<&mut Self>, controller: *mut ffi::PlaybackController) {
        let key = if controller.is_null() {
            None
        } else {
            // SAFETY: the caller guarantees a live controller. Its Rust struct is the object behind the pointer.
            unsafe { &*(controller as *const PlaybackControllerRust) }.current_cover_key()
        };
        self.apply_feeds(Feeds(vec![Feed::Cover(key)]));
    }

    /// Act on a step: apply the scheme and emit `changed`, or fetch a cover.
    fn handle(mut self: Pin<&mut Self>, step: Step) {
        match step {
            Step::None => {}
            Step::Changed => {
                self.as_mut().apply_scheme();
                self.as_mut().changed();
            }
            Step::Fetch { key, request } => self.start_fetch(key, request),
        }
    }

    /// Give the palette in use to the application, or give the system colours back when there is none.
    fn apply_scheme(self: Pin<&mut Self>) {
        let object = self.rust();
        let writer = object.writer;
        if writer.is_null() {
            return;
        }
        let scheme = object.state.scheme();
        // SAFETY: the writer lives as long as the object. The GUI thread uses it.
        unsafe {
            match scheme {
                Some(scheme) => {
                    let content = flutterplay_theme::kde::file_content(scheme, "flutterplay");
                    let roles = flutterplay_theme::kde::palette(scheme).to_array();
                    ffi::applyScheme(writer, content.as_bytes(), &roles);
                }
                None => ffi::restoreScheme(writer),
            }
        }
    }

    /// Fetch the cover and calculate its source colour on a thread. The answer comes back to the GUI thread with its request.
    fn start_fetch(self: Pin<&mut Self>, key: String, request: u64) {
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let outcome = runtime::core().and_then(|core| fetch_source(&core, &key));
            let _ = thread.queue(move |object| object.finish_fetch(key, request, outcome));
        });
    }

    /// The answer of a fetch. `None` is a cover that is not there. `Some(-1)` is a cover without a clear colour.
    fn finish_fetch(mut self: Pin<&mut Self>, key: String, request: u64, outcome: Option<i64>) {
        let step = match outcome {
            None => self
                .as_mut()
                .update_state(|state| state.cover_unavailable(request)),
            Some(source) => {
                self.as_mut()
                    .update_state(|state| state.begin_calculation());
                let source = u32::try_from(source).ok();
                self.as_mut()
                    .update_state(|state| state.calculated(&key, request, source))
            }
        };
        self.handle(step);
    }
}

/// Decode the cover image in Qt and score its source colour in `flutterplay_theme`. -1 when the image has no clear colour.
fn sample_source_colour(file: &QString, data: &[u8]) -> i64 {
    let mut width = 0_u32;
    let mut height = 0_u32;
    let rgba = ffi::decodeCoverSample(
        file,
        data,
        flutterplay_theme::dynamic::SAMPLE_SIDE,
        &mut width,
        &mut height,
    );
    if rgba.is_empty() {
        return -1;
    }
    flutterplay_theme::source_colour(&rgba, width as usize, height as usize).map_or(-1, i64::from)
}

/// The source colour of a cover. The object reads a file of the cache first. That file is the cover of a size, and it needs no request.
/// Otherwise the object makes one request to the core.
/// `None` when the cover is not there.
fn fetch_source(core: &flutterplay_core::Core, key: &str) -> Option<i64> {
    for size in LOOKUP_SIZES {
        let file = block_on_core(async {
            Ok::<_, CoreError>(core.cover_art_file(key.to_owned(), size).await)
        })
        .ok()
        .flatten();
        if let Some(file) = file {
            return Some(sample_source_colour(&QString::from(file.as_str()), &[]));
        }
    }
    let bytes = block_on_core(core.cover_art(key.to_owned(), REQUEST_SIZE, true)).ok()?;
    Some(sample_source_colour(&QString::default(), &bytes))
}
