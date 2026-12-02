// SPDX-License-Identifier: GPL-3.0-or-later
//! `VisualiserController`, the QML singleton `Visualiser`: settings, presets, watcher refcounting,
//! and audio-analysis frame data for `VisualiserItem`.

use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QColor, QList, QString, QStringList};
use flutterplay_core::{Command, Update};
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_desktop_logic::visualiser::{
    BarLevels, Effect, Effects, Settings, SettingsStore, Visualiser, WaveformColumn,
};
use flutterplay_platform::AnalysisFrame;

use ffi::{
    VisualiserFile, visualiser_colour_argb, visualiser_colour_valid, visualiser_read_bool,
    visualiser_read_double, visualiser_read_int, visualiser_read_text, visualiser_style_name,
    visualiser_sync, visualiser_write_bool, visualiser_write_double, visualiser_write_int,
    visualiser_write_text,
};

use crate::qt_support::dispatcher::subscribe;
use crate::qt_support::ticker::Ticker;
use crate::runtime;

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qcolor.h");
        type QColor = cxx_qt_lib::QColor;
        include!("cxx-qt-lib/core/qlist/qlist_f32.h");
        type QList_f32 = cxx_qt_lib::QList<f32>;
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
    }

    unsafe extern "C++" {
        include!("ui/shim/visualiserfile.h");
        #[namespace = "Flutterplay"]
        type VisualiserFile;
    }

    #[namespace = "Flutterplay::Shim"]
    unsafe extern "C++" {
        include!("ui/shim/visualiserfile.h");

        #[rust_name = "visualiser_read_bool"]
        fn visualiserReadBool(file: &VisualiserFile, key: &QString, fallback: bool) -> bool;
        #[rust_name = "visualiser_read_int"]
        fn visualiserReadInt(file: &VisualiserFile, key: &QString, fallback: i32) -> i32;
        #[rust_name = "visualiser_read_double"]
        fn visualiserReadDouble(file: &VisualiserFile, key: &QString, fallback: f64) -> f64;
        #[rust_name = "visualiser_read_text"]
        fn visualiserReadText(file: &VisualiserFile, key: &QString, fallback: &QString) -> QString;
        #[rust_name = "visualiser_write_bool"]
        fn visualiserWriteBool(file: &VisualiserFile, key: &QString, value: bool);
        #[rust_name = "visualiser_write_int"]
        fn visualiserWriteInt(file: &VisualiserFile, key: &QString, value: i32);
        #[rust_name = "visualiser_write_double"]
        fn visualiserWriteDouble(file: &VisualiserFile, key: &QString, value: f64);
        #[rust_name = "visualiser_write_text"]
        fn visualiserWriteText(file: &VisualiserFile, key: &QString, value: &QString);
        #[rust_name = "visualiser_sync"]
        fn visualiserSync(file: &VisualiserFile);
        #[rust_name = "visualiser_colour_valid"]
        fn visualiserColourValid(text: &QString) -> bool;
        #[rust_name = "visualiser_colour_argb"]
        fn visualiserColourArgb(text: &QString) -> u32;
        #[rust_name = "visualiser_style_name"]
        fn visualiserStyleName(style: i32) -> QString;
    }

    /// One measurement of the audio: the levels of the bands in dB and the extreme samples.
    #[namespace = "Flutterplay::Rust"]
    struct LevelFrame {
        band_db: [f32; 32],
        minimum: f32,
        maximum: f32,
    }

    /// Colour modes. Values 0 and 1 preserve legacy `ThemeColour` / `CustomColour`.
    #[qenum(VisualiserController)]
    enum VisualiserControllerColourMode {
        ThemeColour,
        CustomColour,
        CustomGradient,
        AlbumPalette,
        Spectrum,
        EnergyReactive,
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
        // Core & legacy properties
        #[qproperty(bool, enabled, READ = enabled_value, WRITE = set_enabled, NOTIFY = changed)]
        #[qproperty(i32, style, READ = style_value, WRITE = set_style, NOTIFY = changed)]
        #[qproperty(QString, style_name, READ = style_name_value, NOTIFY = changed)]
        #[qproperty(QStringList, style_names, READ = style_names_value, CONSTANT)]
        #[qproperty(i32, colour_mode, READ = colour_mode_value, WRITE = set_colour_mode, NOTIFY = changed)]
        #[qproperty(QColor, custom_colour, READ = custom_colour_value, WRITE = set_custom_colour, NOTIFY = changed)]
        #[qproperty(bool, gradient, READ = gradient_value, WRITE = set_gradient, NOTIFY = changed)]
        #[qproperty(QColor, second_colour, READ = second_colour_value, WRITE = set_second_colour, NOTIFY = changed)]
        #[qproperty(bool, watching, READ = watching_value, WRITE = set_watching, NOTIFY = watching_changed)]
        #[qproperty(bool, reduced_motion, READ = reduced_motion_value, WRITE = set_reduced_motion, NOTIFY = reduced_motion_changed)]
        // Placements
        #[qproperty(bool, show_in_side_panel, READ = show_in_side_panel_value, WRITE = set_show_in_side_panel, NOTIFY = changed)]
        #[qproperty(bool, show_in_bottom_bar_backdrop, READ = show_in_bottom_bar_backdrop_value, WRITE = set_show_in_bottom_bar_backdrop, NOTIFY = changed)]
        #[qproperty(bool, show_in_bottom_bar_strip, READ = show_in_bottom_bar_strip_value, WRITE = set_show_in_bottom_bar_strip, NOTIFY = changed)]
        #[qproperty(bool, show_in_now_playing, READ = show_in_now_playing_value, WRITE = set_show_in_now_playing, NOTIFY = changed)]
        #[qproperty(bool, show_in_mini_player, READ = show_in_mini_player_value, WRITE = set_show_in_mini_player, NOTIFY = changed)]
        #[qproperty(f64, backdrop_opacity, READ = backdrop_opacity_value, WRITE = set_backdrop_opacity, NOTIFY = changed)]
        // Shape
        #[qproperty(i32, bar_count, READ = bar_count_value, WRITE = set_bar_count, NOTIFY = changed)]
        #[qproperty(f64, bar_gap, READ = bar_gap_value, WRITE = set_bar_gap, NOTIFY = changed)]
        #[qproperty(f64, corner_radius, READ = corner_radius_value, WRITE = set_corner_radius, NOTIFY = changed)]
        #[qproperty(bool, peak_hold, READ = peak_hold_value, WRITE = set_peak_hold, NOTIFY = changed)]
        #[qproperty(i32, peak_hold_ms, READ = peak_hold_ms_value, WRITE = set_peak_hold_ms, NOTIFY = changed)]
        #[qproperty(f64, peak_fall_speed, READ = peak_fall_speed_value, WRITE = set_peak_fall_speed, NOTIFY = changed)]
        #[qproperty(i32, symmetry, READ = symmetry_value, WRITE = set_symmetry, NOTIFY = changed)]
        #[qproperty(i32, idle_style, READ = idle_style_value, WRITE = set_idle_style, NOTIFY = changed)]
        #[qproperty(bool, waveform_smooth, READ = waveform_smooth_value, WRITE = set_waveform_smooth, NOTIFY = changed)]
        #[qproperty(bool, glow, READ = glow_value, WRITE = set_glow, NOTIFY = changed)]
        #[qproperty(f64, opacity, READ = opacity_value, WRITE = set_opacity, NOTIFY = changed)]
        #[qproperty(i32, strip_height, READ = strip_height_value, WRITE = set_strip_height, NOTIFY = changed)]
        // Extended colour
        #[qproperty(i32, gradient_mode, READ = gradient_mode_value, WRITE = set_gradient_mode, NOTIFY = changed)]
        #[qproperty(QColor, mid_colour, READ = mid_colour_value, WRITE = set_mid_colour, NOTIFY = changed)]
        #[qproperty(bool, use_three_stop, READ = use_three_stop_value, WRITE = set_use_three_stop, NOTIFY = changed)]
        #[qproperty(bool, vertical_fade, READ = vertical_fade_value, WRITE = set_vertical_fade, NOTIFY = changed)]
        #[qproperty(bool, enforce_contrast, READ = enforce_contrast_value, WRITE = set_enforce_contrast, NOTIFY = changed)]
        // Audio & Motion
        #[qproperty(f64, sensitivity_db, READ = sensitivity_db_value, WRITE = set_sensitivity_db, NOTIFY = changed)]
        #[qproperty(f64, frequency_tilt_db, READ = frequency_tilt_db_value, WRITE = set_frequency_tilt_db, NOTIFY = changed)]
        #[qproperty(i32, attack_ms, READ = attack_ms_value, WRITE = set_attack_ms, NOTIFY = changed)]
        #[qproperty(i32, release_ms, READ = release_ms_value, WRITE = set_release_ms, NOTIFY = changed)]
        #[qproperty(i32, sync_offset_ms, READ = sync_offset_ms_value, WRITE = set_sync_offset_ms, NOTIFY = changed)]
        #[qproperty(bool, high_refresh, READ = high_refresh_value, WRITE = set_high_refresh, NOTIFY = changed)]
        // Presets
        #[qproperty(QStringList, preset_names, READ = preset_names_value, NOTIFY = changed)]
        #[qproperty(QStringList, custom_preset_names, READ = custom_preset_names_value, NOTIFY = changed)]
        type VisualiserController = super::VisualiserControllerRust;

        #[qsignal]
        fn changed(self: Pin<&mut VisualiserController>);
        #[qsignal]
        fn watching_changed(self: Pin<&mut VisualiserController>);
        #[qsignal]
        fn reduced_motion_changed(self: Pin<&mut VisualiserController>);
        #[qsignal]
        fn frame_changed(self: Pin<&mut VisualiserController>);

        // Getters
        fn enabled_value(self: &VisualiserController) -> bool;
        fn style_value(self: &VisualiserController) -> i32;
        fn style_name_value(self: &VisualiserController) -> QString;
        fn style_names_value(self: &VisualiserController) -> QStringList;
        fn colour_mode_value(self: &VisualiserController) -> i32;
        fn custom_colour_value(self: &VisualiserController) -> QColor;
        fn gradient_value(self: &VisualiserController) -> bool;
        fn second_colour_value(self: &VisualiserController) -> QColor;
        fn watching_value(self: &VisualiserController) -> bool;
        fn reduced_motion_value(self: &VisualiserController) -> bool;

        fn show_in_side_panel_value(self: &VisualiserController) -> bool;
        fn show_in_bottom_bar_backdrop_value(self: &VisualiserController) -> bool;
        fn show_in_bottom_bar_strip_value(self: &VisualiserController) -> bool;
        fn show_in_now_playing_value(self: &VisualiserController) -> bool;
        fn show_in_mini_player_value(self: &VisualiserController) -> bool;
        fn backdrop_opacity_value(self: &VisualiserController) -> f64;

        fn bar_count_value(self: &VisualiserController) -> i32;
        fn bar_gap_value(self: &VisualiserController) -> f64;
        fn corner_radius_value(self: &VisualiserController) -> f64;
        fn peak_hold_value(self: &VisualiserController) -> bool;
        fn peak_hold_ms_value(self: &VisualiserController) -> i32;
        fn peak_fall_speed_value(self: &VisualiserController) -> f64;
        fn symmetry_value(self: &VisualiserController) -> i32;
        fn idle_style_value(self: &VisualiserController) -> i32;
        fn waveform_smooth_value(self: &VisualiserController) -> bool;
        fn glow_value(self: &VisualiserController) -> bool;
        fn opacity_value(self: &VisualiserController) -> f64;
        fn strip_height_value(self: &VisualiserController) -> i32;

        fn gradient_mode_value(self: &VisualiserController) -> i32;
        fn mid_colour_value(self: &VisualiserController) -> QColor;
        fn use_three_stop_value(self: &VisualiserController) -> bool;
        fn vertical_fade_value(self: &VisualiserController) -> bool;
        fn enforce_contrast_value(self: &VisualiserController) -> bool;

        fn sensitivity_db_value(self: &VisualiserController) -> f64;
        fn frequency_tilt_db_value(self: &VisualiserController) -> f64;
        fn attack_ms_value(self: &VisualiserController) -> i32;
        fn release_ms_value(self: &VisualiserController) -> i32;
        fn sync_offset_ms_value(self: &VisualiserController) -> i32;
        fn high_refresh_value(self: &VisualiserController) -> bool;

        fn preset_names_value(self: &VisualiserController) -> QStringList;
        fn custom_preset_names_value(self: &VisualiserController) -> QStringList;

        // Setters
        fn set_enabled(self: Pin<&mut VisualiserController>, enabled: bool);
        fn set_style(self: Pin<&mut VisualiserController>, style: i32);
        fn set_colour_mode(self: Pin<&mut VisualiserController>, mode: i32);
        fn set_custom_colour(self: Pin<&mut VisualiserController>, colour: &QColor);
        fn set_gradient(self: Pin<&mut VisualiserController>, gradient: bool);
        fn set_second_colour(self: Pin<&mut VisualiserController>, colour: &QColor);
        fn set_watching(self: Pin<&mut VisualiserController>, watching: bool);
        fn set_reduced_motion(self: Pin<&mut VisualiserController>, reduced: bool);

        fn set_show_in_side_panel(self: Pin<&mut VisualiserController>, value: bool);
        fn set_show_in_bottom_bar_backdrop(self: Pin<&mut VisualiserController>, value: bool);
        fn set_show_in_bottom_bar_strip(self: Pin<&mut VisualiserController>, value: bool);
        fn set_show_in_now_playing(self: Pin<&mut VisualiserController>, value: bool);
        fn set_show_in_mini_player(self: Pin<&mut VisualiserController>, value: bool);
        fn set_backdrop_opacity(self: Pin<&mut VisualiserController>, value: f64);

        fn set_bar_count(self: Pin<&mut VisualiserController>, value: i32);
        fn set_bar_gap(self: Pin<&mut VisualiserController>, value: f64);
        fn set_corner_radius(self: Pin<&mut VisualiserController>, value: f64);
        fn set_peak_hold(self: Pin<&mut VisualiserController>, value: bool);
        fn set_peak_hold_ms(self: Pin<&mut VisualiserController>, value: i32);
        fn set_peak_fall_speed(self: Pin<&mut VisualiserController>, value: f64);
        fn set_symmetry(self: Pin<&mut VisualiserController>, value: i32);
        fn set_idle_style(self: Pin<&mut VisualiserController>, value: i32);
        fn set_waveform_smooth(self: Pin<&mut VisualiserController>, value: bool);
        fn set_glow(self: Pin<&mut VisualiserController>, value: bool);
        fn set_opacity(self: Pin<&mut VisualiserController>, value: f64);
        fn set_strip_height(self: Pin<&mut VisualiserController>, value: i32);

        fn set_gradient_mode(self: Pin<&mut VisualiserController>, mode: i32);
        fn set_mid_colour(self: Pin<&mut VisualiserController>, colour: &QColor);
        fn set_use_three_stop(self: Pin<&mut VisualiserController>, value: bool);
        fn set_vertical_fade(self: Pin<&mut VisualiserController>, value: bool);
        fn set_enforce_contrast(self: Pin<&mut VisualiserController>, value: bool);

        fn set_sensitivity_db(self: Pin<&mut VisualiserController>, value: f64);
        fn set_frequency_tilt_db(self: Pin<&mut VisualiserController>, value: f64);
        fn set_attack_ms(self: Pin<&mut VisualiserController>, value: i32);
        fn set_release_ms(self: Pin<&mut VisualiserController>, value: i32);
        fn set_sync_offset_ms(self: Pin<&mut VisualiserController>, value: i32);
        fn set_high_refresh(self: Pin<&mut VisualiserController>, value: bool);

        /// Attach KConfig store. Called once by the factory.
        unsafe fn attach(self: Pin<&mut VisualiserController>, file: *mut VisualiserFile);

        // QML invokables
        #[qinvokable]
        fn next_style(self: Pin<&mut VisualiserController>);
        #[qinvokable]
        fn readable(self: &VisualiserController, colour: &QColor, background: &QColor) -> QColor;
        #[qinvokable]
        fn reset_to_defaults(self: Pin<&mut VisualiserController>);
        #[qinvokable]
        fn apply_preset(self: Pin<&mut VisualiserController>, name: &QString);
        #[qinvokable]
        fn save_custom_preset(self: Pin<&mut VisualiserController>, name: &QString);
        #[qinvokable]
        fn delete_custom_preset(self: Pin<&mut VisualiserController>, name: &QString);
        #[qinvokable]
        fn add_watcher(self: Pin<&mut VisualiserController>);
        #[qinvokable]
        fn remove_watcher(self: Pin<&mut VisualiserController>);
        #[qinvokable]
        fn add_preview_watcher(self: Pin<&mut VisualiserController>);
        #[qinvokable]
        fn remove_preview_watcher(self: Pin<&mut VisualiserController>);

        // C++ test/internal methods
        fn filter_active(self: &VisualiserController) -> bool;
        fn running(self: &VisualiserController) -> bool;
        fn apply_frame(self: Pin<&mut VisualiserController>, frame: &LevelFrame, seconds: f64);
        fn bar_heights(self: &VisualiserController) -> QList_f32;
        fn waveform_values(self: &VisualiserController) -> QList_f32;
        fn bars_silent(self: &VisualiserController) -> bool;
        fn waveform_silent(self: &VisualiserController) -> bool;
    }

    impl cxx_qt::Threading for VisualiserController {}
    impl cxx_qt::Initialize for VisualiserController {}
}

pub use ffi::{LevelFrame, VisualiserController, VisualiserControllerColourMode};

impl Default for VisualiserControllerColourMode {
    fn default() -> Self {
        Self::ThemeColour
    }
}

pub(crate) fn core_frame(frame: &LevelFrame) -> AnalysisFrame {
    AnalysisFrame {
        band_db: frame.band_db,
        minimum: frame.minimum,
        maximum: frame.maximum,
        left_db: AnalysisFrame::SILENCE_DB,
        right_db: AnalysisFrame::SILENCE_DB,
    }
}

fn now_ms() -> i64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as i64
}

fn argb_of(colour: &QColor) -> Option<u32> {
    colour.is_valid().then(|| {
        (colour.alpha() as u32) << 24
            | (colour.red() as u32) << 16
            | (colour.green() as u32) << 8
            | colour.blue() as u32
    })
}

fn qcolor_of(argb: u32) -> QColor {
    QColor::from_rgba(
        ((argb >> 16) & 0xff) as i32,
        ((argb >> 8) & 0xff) as i32,
        (argb & 0xff) as i32,
        (argb >> 24) as i32,
    )
}

enum Feed {
    Levels(AnalysisFrame),
    Playing(bool),
}

struct Feeds(Vec<Feed>);

impl Delta for Feeds {
    fn merge(&mut self, newer: Self) {
        self.0.extend(newer.0);
    }
}

struct FileStore<'a>(&'a VisualiserFile);

impl SettingsStore for FileStore<'_> {
    fn read_bool(&self, key: &str, default: bool) -> bool {
        visualiser_read_bool(self.0, &QString::from(key), default)
    }

    fn read_int(&self, key: &str, default: i32) -> i32 {
        visualiser_read_int(self.0, &QString::from(key), default)
    }

    fn read_double(&self, key: &str, default: f64) -> f64 {
        visualiser_read_double(self.0, &QString::from(key), default)
    }

    fn read_text(&self, key: &str, default: &str) -> String {
        visualiser_read_text(self.0, &QString::from(key), &QString::from(default)).to_string()
    }

    fn write_bool(&mut self, key: &str, value: bool) {
        visualiser_write_bool(self.0, &QString::from(key), value);
    }

    fn write_int(&mut self, key: &str, value: i32) {
        visualiser_write_int(self.0, &QString::from(key), value);
    }

    fn write_double(&mut self, key: &str, value: f64) {
        visualiser_write_double(self.0, &QString::from(key), value);
    }

    fn write_text(&mut self, key: &str, value: &str) {
        visualiser_write_text(self.0, &QString::from(key), &QString::from(value));
    }

    fn sync(&mut self) {
        visualiser_sync(self.0);
    }
}

struct NullStore;

impl SettingsStore for NullStore {
    fn read_bool(&self, _key: &str, default: bool) -> bool {
        default
    }
    fn read_int(&self, _key: &str, default: i32) -> i32 {
        default
    }
    fn read_double(&self, _key: &str, default: f64) -> f64 {
        default
    }
    fn read_text(&self, _key: &str, default: &str) -> String {
        default.to_string()
    }
    fn write_bool(&mut self, _key: &str, _value: bool) {}
    fn write_int(&mut self, _key: &str, _value: i32) {}
    fn write_double(&mut self, _key: &str, _value: f64) {}
    fn write_text(&mut self, _key: &str, _value: &str) {}
    fn sync(&mut self) {}
}

pub struct VisualiserControllerRust {
    visualiser: Visualiser,
    file: Option<*mut VisualiserFile>,
    ticker: Option<Ticker>,
    registration: Option<Registration>,
    alive: Arc<AtomicBool>,
}

impl Default for VisualiserControllerRust {
    fn default() -> Self {
        Self {
            visualiser: Visualiser::default(),
            file: None,
            ticker: None,
            registration: None,
            alive: Arc::new(AtomicBool::new(true)),
        }
    }
}

impl Drop for VisualiserControllerRust {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::SeqCst);
    }
}

/// Snapshot of all visualiser state required by `VisualiserItem` to build geometry.
pub struct Picture {
    pub heights: [f32; BarLevels::BARS],
    pub peaks: [f32; BarLevels::BARS],
    pub left_level: f32,
    pub right_level: f32,
    pub left_peak: f32,
    pub right_peak: f32,
    pub columns: Vec<WaveformColumn>,
    pub phase_secs: f64,
    pub settings: Settings,
}

impl cxx_qt::Initialize for VisualiserController {
    fn initialize(mut self: Pin<&mut Self>) {
        let registration = subscribe(
            self.qt_thread(),
            |update| match update {
                Update::Levels(frame) => Some(Feeds(vec![Feed::Levels(*frame)])),
                Update::Player(state) => Some(Feeds(vec![Feed::Playing(state.playing)])),
                _ => None,
            },
            Self::apply_feeds,
        );
        self.as_mut().rust_mut().get_mut().registration = Some(registration);
    }
}

impl VisualiserController {
    pub fn picture(&self) -> Picture {
        let state = &self.rust().visualiser;
        let bars = state.bars();
        Picture {
            heights: *bars.heights(),
            peaks: *bars.peaks(),
            left_level: bars.left_level(),
            right_level: bars.right_level(),
            left_peak: bars.left_peak(),
            right_peak: bars.right_peak(),
            columns: state.columns(),
            phase_secs: state.phase_secs(),
            settings: *state.settings(),
        }
    }

    pub fn alive_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.rust().alive)
    }

    pub fn style_number(&self) -> i32 {
        self.rust().visualiser.style().number()
    }

    pub fn register_watcher(self: Pin<&mut Self>) {
        self.add_watcher();
    }

    pub fn unregister_watcher(self: Pin<&mut Self>) {
        self.remove_watcher();
    }

    pub fn register_preview_watcher(self: Pin<&mut Self>) {
        self.add_preview_watcher();
    }

    pub fn unregister_preview_watcher(self: Pin<&mut Self>) {
        self.remove_preview_watcher();
    }

    unsafe fn attach(mut self: Pin<&mut Self>, file: *mut VisualiserFile) {
        let store = FileStore(unsafe { &*file });
        let parse = |text: &str| {
            let text = QString::from(text);
            visualiser_colour_valid(&text).then(|| visualiser_colour_argb(&text))
        };
        let loaded = Visualiser::load(&store, &parse);
        let state = self.as_mut().rust_mut().get_mut();
        state.file = Some(file);
        state.visualiser = loaded;
    }

    fn change_with(
        mut self: Pin<&mut Self>,
        change: impl FnOnce(&mut Visualiser, &mut dyn SettingsStore) -> Effects,
    ) {
        let state = self.as_mut().rust_mut().get_mut();
        let effects = match state.file {
            Some(file) => change(&mut state.visualiser, &mut FileStore(unsafe { &*file })),
            None => change(&mut state.visualiser, &mut NullStore),
        };
        self.run(effects);
    }

    fn run(mut self: Pin<&mut Self>, effects: Effects) {
        for effect in effects {
            match effect {
                Effect::SetAnalysis(enabled) => send(Command::SetAnalysisEnabled(enabled)),
                Effect::RequestAnalysis => send(Command::RequestAnalysis),
                Effect::StartTimer => self.as_mut().start_ticker(),
                Effect::StopTimer => self.as_mut().rust_mut().get_mut().ticker = None,
                Effect::SetInterval(interval) => {
                    if let Some(ticker) = &self.rust().ticker {
                        ticker.set_interval(interval);
                    }
                }
                Effect::Changed => self.as_mut().changed(),
                Effect::WatchingChanged => self.as_mut().watching_changed(),
                Effect::ReducedMotionChanged => self.as_mut().reduced_motion_changed(),
                Effect::FrameChanged => self.as_mut().frame_changed(),
            }
        }
    }

    fn start_ticker(mut self: Pin<&mut Self>) {
        let interval = self.rust().visualiser.interval_ms();
        let thread = self.qt_thread();
        self.as_mut().rust_mut().get_mut().ticker =
            Some(Ticker::start(thread, interval, Self::tick));
    }

    fn tick(mut self: Pin<&mut Self>) {
        if !self.rust().visualiser.running() {
            return;
        }
        let effects = self.as_mut().rust_mut().get_mut().visualiser.tick(now_ms());
        self.run(effects);
    }

    fn apply_feeds(mut self: Pin<&mut Self>, feeds: Feeds) {
        for feed in feeds.0 {
            match feed {
                Feed::Levels(frame) => self
                    .as_mut()
                    .rust_mut()
                    .get_mut()
                    .visualiser
                    .on_analysis(frame, now_ms()),
                Feed::Playing(playing) => {
                    let effects = self
                        .as_mut()
                        .rust_mut()
                        .get_mut()
                        .visualiser
                        .set_playing(playing, now_ms());
                    self.as_mut().run(effects);
                }
            }
        }
    }

    // --- Getters ---
    fn enabled_value(&self) -> bool {
        self.rust().visualiser.enabled()
    }
    fn style_value(&self) -> i32 {
        self.style_number()
    }
    fn style_name_value(&self) -> QString {
        visualiser_style_name(self.style_number())
    }
    fn style_names_value(&self) -> QStringList {
        (0..flutterplay_desktop_logic::visualiser::STYLE_COUNT)
            .map(visualiser_style_name)
            .collect()
    }
    fn colour_mode_value(&self) -> i32 {
        self.rust().visualiser.settings().colour_mode.number()
    }
    fn custom_colour_value(&self) -> QColor {
        qcolor_of(self.rust().visualiser.settings().custom_colour)
    }
    fn gradient_value(&self) -> bool {
        self.rust().visualiser.settings().gradient()
    }
    fn second_colour_value(&self) -> QColor {
        qcolor_of(self.rust().visualiser.settings().second_colour)
    }
    fn watching_value(&self) -> bool {
        self.rust().visualiser.watching()
    }
    fn reduced_motion_value(&self) -> bool {
        self.rust().visualiser.reduced_motion()
    }

    fn show_in_side_panel_value(&self) -> bool {
        self.rust().visualiser.settings().show_in_side_panel
    }
    fn show_in_bottom_bar_backdrop_value(&self) -> bool {
        self.rust()
            .visualiser
            .settings()
            .show_in_bottom_bar_backdrop
    }
    fn show_in_bottom_bar_strip_value(&self) -> bool {
        self.rust().visualiser.settings().show_in_bottom_bar_strip
    }
    fn show_in_now_playing_value(&self) -> bool {
        self.rust().visualiser.settings().show_in_now_playing
    }
    fn show_in_mini_player_value(&self) -> bool {
        self.rust().visualiser.settings().show_in_mini_player
    }
    fn backdrop_opacity_value(&self) -> f64 {
        f64::from(self.rust().visualiser.settings().backdrop_opacity)
    }

    fn bar_count_value(&self) -> i32 {
        self.rust().visualiser.settings().bar_count as i32
    }
    fn bar_gap_value(&self) -> f64 {
        f64::from(self.rust().visualiser.settings().bar_gap)
    }
    fn corner_radius_value(&self) -> f64 {
        f64::from(self.rust().visualiser.settings().corner_radius)
    }
    fn peak_hold_value(&self) -> bool {
        self.rust().visualiser.settings().peak_hold
    }
    fn peak_hold_ms_value(&self) -> i32 {
        self.rust().visualiser.settings().peak_hold_ms as i32
    }
    fn peak_fall_speed_value(&self) -> f64 {
        f64::from(self.rust().visualiser.settings().peak_fall_speed)
    }
    fn symmetry_value(&self) -> i32 {
        self.rust().visualiser.settings().symmetry.number()
    }
    fn idle_style_value(&self) -> i32 {
        self.rust().visualiser.settings().idle_style.number()
    }
    fn waveform_smooth_value(&self) -> bool {
        self.rust().visualiser.settings().waveform_smooth
    }
    fn glow_value(&self) -> bool {
        self.rust().visualiser.settings().glow
    }
    fn opacity_value(&self) -> f64 {
        f64::from(self.rust().visualiser.settings().opacity)
    }
    fn strip_height_value(&self) -> i32 {
        self.rust().visualiser.settings().strip_height as i32
    }

    fn gradient_mode_value(&self) -> i32 {
        self.rust().visualiser.settings().gradient_mode.number()
    }
    fn mid_colour_value(&self) -> QColor {
        qcolor_of(self.rust().visualiser.settings().mid_colour)
    }
    fn use_three_stop_value(&self) -> bool {
        self.rust().visualiser.settings().use_three_stop
    }
    fn vertical_fade_value(&self) -> bool {
        self.rust().visualiser.settings().vertical_fade
    }
    fn enforce_contrast_value(&self) -> bool {
        self.rust().visualiser.settings().enforce_contrast
    }

    fn sensitivity_db_value(&self) -> f64 {
        f64::from(self.rust().visualiser.settings().sensitivity_db)
    }
    fn frequency_tilt_db_value(&self) -> f64 {
        f64::from(self.rust().visualiser.settings().frequency_tilt_db)
    }
    fn attack_ms_value(&self) -> i32 {
        self.rust().visualiser.settings().attack_ms as i32
    }
    fn release_ms_value(&self) -> i32 {
        self.rust().visualiser.settings().release_ms as i32
    }
    fn sync_offset_ms_value(&self) -> i32 {
        self.rust().visualiser.settings().sync_offset_ms as i32
    }
    fn high_refresh_value(&self) -> bool {
        self.rust().visualiser.settings().high_refresh
    }

    fn preset_names_value(&self) -> QStringList {
        self.rust()
            .visualiser
            .preset_names()
            .into_iter()
            .map(|n| QString::from(&n))
            .collect()
    }
    fn custom_preset_names_value(&self) -> QStringList {
        self.rust()
            .visualiser
            .custom_preset_names()
            .into_iter()
            .map(|n| QString::from(&n))
            .collect()
    }

    // --- Setters ---
    fn set_enabled(self: Pin<&mut Self>, enabled: bool) {
        self.change_with(|vis, store| vis.set_enabled(store, enabled, now_ms()));
    }
    fn set_style(self: Pin<&mut Self>, style: i32) {
        self.change_with(|vis, store| vis.set_style(store, style));
    }
    fn next_style(self: Pin<&mut Self>) {
        self.change_with(|vis, store| vis.next_style(store));
    }
    fn set_colour_mode(self: Pin<&mut Self>, mode: i32) {
        self.change_with(|vis, store| vis.set_colour_mode(store, mode));
    }
    fn set_custom_colour(self: Pin<&mut Self>, colour: &QColor) {
        let colour = argb_of(colour);
        self.change_with(|vis, store| vis.set_custom_colour(store, colour));
    }
    fn set_gradient(self: Pin<&mut Self>, gradient: bool) {
        self.change_with(|vis, store| vis.set_gradient(store, gradient));
    }
    fn set_second_colour(self: Pin<&mut Self>, colour: &QColor) {
        let colour = argb_of(colour);
        self.change_with(|vis, store| vis.set_second_colour(store, colour));
    }
    fn set_watching(self: Pin<&mut Self>, watching: bool) {
        self.change_with(|vis, _| vis.set_watching(watching, now_ms()));
    }
    fn set_reduced_motion(self: Pin<&mut Self>, reduced: bool) {
        self.change_with(|vis, _| vis.set_reduced_motion(reduced));
    }

    fn set_show_in_side_panel(self: Pin<&mut Self>, value: bool) {
        self.change_with(|vis, store| vis.set_show_in_side_panel(store, value));
    }
    fn set_show_in_bottom_bar_backdrop(self: Pin<&mut Self>, value: bool) {
        self.change_with(|vis, store| vis.set_show_in_bottom_bar_backdrop(store, value));
    }
    fn set_show_in_bottom_bar_strip(self: Pin<&mut Self>, value: bool) {
        self.change_with(|vis, store| vis.set_show_in_bottom_bar_strip(store, value));
    }
    fn set_show_in_now_playing(self: Pin<&mut Self>, value: bool) {
        self.change_with(|vis, store| vis.set_show_in_now_playing(store, value));
    }
    fn set_show_in_mini_player(self: Pin<&mut Self>, value: bool) {
        self.change_with(|vis, store| vis.set_show_in_mini_player(store, value));
    }
    fn set_backdrop_opacity(self: Pin<&mut Self>, value: f64) {
        self.change_with(|vis, store| vis.set_backdrop_opacity(store, value as f32));
    }

    fn set_bar_count(self: Pin<&mut Self>, value: i32) {
        self.change_with(|vis, store| vis.set_bar_count(store, value.max(0) as u32));
    }
    fn set_bar_gap(self: Pin<&mut Self>, value: f64) {
        self.change_with(|vis, store| vis.set_bar_gap(store, value as f32));
    }
    fn set_corner_radius(self: Pin<&mut Self>, value: f64) {
        self.change_with(|vis, store| vis.set_corner_radius(store, value as f32));
    }
    fn set_peak_hold(self: Pin<&mut Self>, value: bool) {
        self.change_with(|vis, store| vis.set_peak_hold(store, value));
    }
    fn set_peak_hold_ms(self: Pin<&mut Self>, value: i32) {
        self.change_with(|vis, store| vis.set_peak_hold_ms(store, value.max(0) as u32));
    }
    fn set_peak_fall_speed(self: Pin<&mut Self>, value: f64) {
        self.change_with(|vis, store| vis.set_peak_fall_speed(store, value as f32));
    }
    fn set_symmetry(self: Pin<&mut Self>, value: i32) {
        self.change_with(|vis, store| vis.set_symmetry(store, value));
    }
    fn set_idle_style(self: Pin<&mut Self>, value: i32) {
        self.change_with(|vis, store| vis.set_idle_style(store, value));
    }
    fn set_waveform_smooth(self: Pin<&mut Self>, value: bool) {
        self.change_with(|vis, store| vis.set_waveform_smooth(store, value));
    }
    fn set_glow(self: Pin<&mut Self>, value: bool) {
        self.change_with(|vis, store| vis.set_glow(store, value));
    }
    fn set_opacity(self: Pin<&mut Self>, value: f64) {
        self.change_with(|vis, store| vis.set_opacity(store, value as f32));
    }
    fn set_strip_height(self: Pin<&mut Self>, value: i32) {
        self.change_with(|vis, store| vis.set_strip_height(store, value.max(0) as u32));
    }

    fn set_gradient_mode(self: Pin<&mut Self>, mode: i32) {
        self.change_with(|vis, store| vis.set_gradient_mode(store, mode));
    }
    fn set_mid_colour(self: Pin<&mut Self>, colour: &QColor) {
        let colour = argb_of(colour);
        self.change_with(|vis, store| vis.set_mid_colour(store, colour));
    }
    fn set_use_three_stop(self: Pin<&mut Self>, value: bool) {
        self.change_with(|vis, store| vis.set_use_three_stop(store, value));
    }
    fn set_vertical_fade(self: Pin<&mut Self>, value: bool) {
        self.change_with(|vis, store| vis.set_vertical_fade(store, value));
    }
    fn set_enforce_contrast(self: Pin<&mut Self>, value: bool) {
        self.change_with(|vis, store| vis.set_enforce_contrast(store, value));
    }

    fn set_sensitivity_db(self: Pin<&mut Self>, value: f64) {
        self.change_with(|vis, store| vis.set_sensitivity_db(store, value as f32));
    }
    fn set_frequency_tilt_db(self: Pin<&mut Self>, value: f64) {
        self.change_with(|vis, store| vis.set_frequency_tilt_db(store, value as f32));
    }
    fn set_attack_ms(self: Pin<&mut Self>, value: i32) {
        self.change_with(|vis, store| vis.set_attack_ms(store, value.max(0) as u32));
    }
    fn set_release_ms(self: Pin<&mut Self>, value: i32) {
        self.change_with(|vis, store| vis.set_release_ms(store, value.max(0) as u32));
    }
    fn set_sync_offset_ms(self: Pin<&mut Self>, value: i32) {
        self.change_with(|vis, store| vis.set_sync_offset_ms(store, value.max(0) as u32));
    }
    fn set_high_refresh(self: Pin<&mut Self>, value: bool) {
        self.change_with(|vis, store| vis.set_high_refresh(store, value));
    }

    // --- Invokables ---
    fn reset_to_defaults(self: Pin<&mut Self>) {
        self.change_with(|vis, store| vis.reset_to_defaults(store));
    }

    fn apply_preset(self: Pin<&mut Self>, name: &QString) {
        let name = name.to_string();
        self.change_with(|vis, store| vis.apply_preset(store, &name, now_ms()));
    }

    fn save_custom_preset(self: Pin<&mut Self>, name: &QString) {
        let name = name.to_string();
        self.change_with(|vis, store| vis.save_custom_preset(store, &name));
    }

    fn delete_custom_preset(self: Pin<&mut Self>, name: &QString) {
        let name = name.to_string();
        self.change_with(|vis, store| vis.delete_custom_preset(store, &name));
    }

    fn add_watcher(self: Pin<&mut Self>) {
        self.change_with(|vis, _| vis.add_watcher(now_ms()));
    }

    fn remove_watcher(self: Pin<&mut Self>) {
        self.change_with(|vis, _| vis.remove_watcher(now_ms()));
    }

    fn add_preview_watcher(self: Pin<&mut Self>) {
        self.change_with(|vis, _| vis.add_preview_watcher(now_ms()));
    }

    fn remove_preview_watcher(self: Pin<&mut Self>) {
        self.change_with(|vis, _| vis.remove_preview_watcher(now_ms()));
    }

    fn readable(&self, colour: &QColor, background: &QColor) -> QColor {
        let colour = argb_of(colour).unwrap_or(0xff00_0000);
        let background = argb_of(background).unwrap_or(0xff00_0000);
        qcolor_of(Visualiser::readable(colour, background))
    }

    // --- C++ test/internal methods ---
    fn filter_active(&self) -> bool {
        self.rust().visualiser.filter_active()
    }

    fn running(&self) -> bool {
        self.rust().visualiser.running()
    }

    fn apply_frame(mut self: Pin<&mut Self>, frame: &LevelFrame, seconds: f64) {
        let frame = core_frame(frame);
        let effects =
            self.as_mut()
                .rust_mut()
                .get_mut()
                .visualiser
                .apply_frame(&frame, seconds, now_ms());
        self.run(effects);
    }

    fn bar_heights(&self) -> QList<f32> {
        let mut list = QList::<f32>::default();
        for height in self.rust().visualiser.bars().heights() {
            list.append(*height);
        }
        list
    }

    fn waveform_values(&self) -> QList<f32> {
        let mut list = QList::<f32>::default();
        for column in self.rust().visualiser.columns() {
            list.append(column.minimum);
            list.append(column.maximum);
        }
        list
    }

    fn bars_silent(&self) -> bool {
        self.rust().visualiser.bars().is_silent()
    }

    fn waveform_silent(&self) -> bool {
        self.rust().visualiser.waveform().is_silent()
    }
}

fn send(command: Command) {
    if let Some(core) = runtime::core() {
        core.send(command);
    }
}
