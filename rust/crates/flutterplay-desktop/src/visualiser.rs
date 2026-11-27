//! `VisualiserController`, the QML singleton `Visualiser`: the settings of the visualiser and the data of the drawing items (see
//! `visualiser_item.rs`). It is the Rust port of the C++ class `VisualiserController` (`src/ui/glue/visualisercontroller.h`).
//!
//! The rules are in `flutterplay_desktop_logic::visualiser`. This file is the Qt side: the properties, the signals, the settings file
//! (`src/ui/shim/visualiserfile.h`), the commands to the core, and the timer. The core measures the levels of the audio and sends them
//! with `Update::Levels`. The object asks for them with `Command::RequestAnalysis` while the timer runs.
//!
//! NAMES. The C++ class `VisualiserController` is still in the program until the cutover ends, so this class is in the namespace
//! `Flutterplay::Rust`. The functions that are not properties and not invokables (`attach`, `applyFrame`, `filterActive`, `running`, and the
//! readers of the picture) are plain C++ methods for the tests and the application: they are not in the contract of QML.

use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QColor, QList, QString, QStringList};
use flutterplay_core::{Command, Update};
use flutterplay_desktop_logic::dispatcher::{Delta, Registration};
use flutterplay_desktop_logic::visualiser::{
    BarLevels, Effect, Effects, SettingsStore, Visualiser, WaveformColumn,
};
use flutterplay_platform::AnalysisFrame;

use ffi::{
    VisualiserFile, visualiser_colour_argb, visualiser_colour_valid, visualiser_read_bool,
    visualiser_read_int, visualiser_read_text, visualiser_style_name, visualiser_sync,
    visualiser_write_bool, visualiser_write_int, visualiser_write_text,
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

    // The group "Visualiser" of the settings file. See src/ui/shim/visualiserfile.h.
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
        #[rust_name = "visualiser_read_text"]
        fn visualiserReadText(file: &VisualiserFile, key: &QString, fallback: &QString) -> QString;
        #[rust_name = "visualiser_write_bool"]
        fn visualiserWriteBool(file: &VisualiserFile, key: &QString, value: bool);
        #[rust_name = "visualiser_write_int"]
        fn visualiserWriteInt(file: &VisualiserFile, key: &QString, value: i32);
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

    /// One measurement of the audio: the levels of the bands in dB and the extreme samples. The tests give it to `applyFrame`.
    #[namespace = "Flutterplay::Rust"]
    struct LevelFrame {
        band_db: [f32; 32],
        minimum: f32,
        maximum: f32,
    }

    /// The colour mode as a number: 0 the highlight colour of the theme, 1 the colour that the user chose. The QML name is
    /// `Visualiser.ColourMode` (the shim `VisualiserEnums`).
    #[qenum(VisualiserController)]
    enum VisualiserControllerColourMode {
        ThemeColour,
        CustomColour,
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[namespace = "Flutterplay::Rust"]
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
        type VisualiserController = super::VisualiserControllerRust;

        /// A setting changed.
        #[qsignal]
        fn changed(self: Pin<&mut VisualiserController>);
        /// The state of the view changed. The signal is not part of "changed": the strip sets this state, and its visibility follows "changed".
        #[qsignal]
        fn watching_changed(self: Pin<&mut VisualiserController>);
        #[qsignal]
        fn reduced_motion_changed(self: Pin<&mut VisualiserController>);
        /// The data of the picture changed.
        #[qsignal]
        fn frame_changed(self: Pin<&mut VisualiserController>);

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

        /// The visualiser is on. Off by default.
        fn set_enabled(self: Pin<&mut VisualiserController>, enabled: bool);
        /// A number outside the styles is ignored.
        fn set_style(self: Pin<&mut VisualiserController>, style: i32);
        fn set_colour_mode(self: Pin<&mut VisualiserController>, mode: i32);
        fn set_custom_colour(self: Pin<&mut VisualiserController>, colour: &QColor);
        fn set_gradient(self: Pin<&mut VisualiserController>, gradient: bool);
        fn set_second_colour(self: Pin<&mut VisualiserController>, colour: &QColor);
        fn set_watching(self: Pin<&mut VisualiserController>, watching: bool);
        fn set_reduced_motion(self: Pin<&mut VisualiserController>, reduced: bool);

        /// The file of the settings. Called once by the factory, before the object is used.
        unsafe fn attach(self: Pin<&mut VisualiserController>, file: *mut VisualiserFile);

        /// Go to the next style. After the last style, the first style follows.
        #[qinvokable]
        fn next_style(self: Pin<&mut VisualiserController>);
        /// The colour with the contrast of at least 3:1 to the background. The colour keeps its hue. A colour that has the contrast stays as it is.
        #[qinvokable]
        fn readable(self: &VisualiserController, colour: &QColor, background: &QColor) -> QColor;
        /// Set the style and the colours to their defaults. The switch stays.
        #[qinvokable]
        fn reset_to_defaults(self: Pin<&mut VisualiserController>);

        /// True while the measurement filter is on (the last command to the core). Not for QML.
        fn filter_active(self: &VisualiserController) -> bool;
        /// True while the timer runs. Not for QML.
        fn running(self: &VisualiserController) -> bool;
        /// Show the levels of one measurement now. `seconds` is the time since the last picture. Not for QML.
        fn apply_frame(self: Pin<&mut VisualiserController>, frame: &LevelFrame, seconds: f64);
        /// The heights of the bars, from 0 to 1. Not for QML.
        fn bar_heights(self: &VisualiserController) -> QList_f32;
        /// The columns of the waveform from the oldest to the newest: the minimum and the maximum of each column. Not for QML.
        fn waveform_values(self: &VisualiserController) -> QList_f32;
        /// True when all bars are zero. Not for QML.
        fn bars_silent(self: &VisualiserController) -> bool;
        /// True when all columns of the waveform are zero. Not for QML.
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

/// The levels as the core gives them.
pub(crate) fn core_frame(frame: &LevelFrame) -> AnalysisFrame {
    AnalysisFrame {
        band_db: frame.band_db,
        minimum: frame.minimum,
        maximum: frame.maximum,
    }
}

/// The milliseconds since the first call. The clock only goes forward.
fn now_ms() -> i64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as i64
}

/// A colour of Qt as `0xAARRGGBB`. None for a colour that is not valid.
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

/// What the object takes from the core.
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

/// The settings file as the rules see it.
struct FileStore<'a>(&'a VisualiserFile);

impl SettingsStore for FileStore<'_> {
    fn read_bool(&self, key: &str, default: bool) -> bool {
        visualiser_read_bool(self.0, &QString::from(key), default)
    }

    fn read_int(&self, key: &str, default: i32) -> i32 {
        visualiser_read_int(self.0, &QString::from(key), default)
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

    fn write_text(&mut self, key: &str, value: &str) {
        visualiser_write_text(self.0, &QString::from(key), &QString::from(value));
    }

    fn sync(&mut self) {
        visualiser_sync(self.0);
    }
}

/// The store of an object that has no file yet. It keeps nothing.
struct NullStore;

impl SettingsStore for NullStore {
    fn read_bool(&self, _key: &str, default: bool) -> bool {
        default
    }

    fn read_int(&self, _key: &str, default: i32) -> i32 {
        default
    }

    fn read_text(&self, _key: &str, default: &str) -> String {
        default.to_string()
    }

    fn write_bool(&mut self, _key: &str, _value: bool) {}

    fn write_int(&mut self, _key: &str, _value: i32) {}

    fn write_text(&mut self, _key: &str, _value: &str) {}

    fn sync(&mut self) {}
}

/// The state of the object.
pub struct VisualiserControllerRust {
    visualiser: Visualiser,
    /// The settings file of the object. None until it is attached. The factory owns the file.
    file: Option<*mut VisualiserFile>,
    ticker: Option<Ticker>,
    registration: Option<Registration>,
    /// True until the object ends. A drawing item that holds the object without owning it reads this flag.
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

/// The data of the picture, for the drawing item.
pub struct Picture {
    pub heights: [f32; BarLevels::BARS],
    pub columns: Vec<WaveformColumn>,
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
    /// The data of the picture now.
    pub fn picture(&self) -> Picture {
        let state = &self.rust().visualiser;
        Picture {
            heights: *state.bars().heights(),
            columns: state.columns(),
        }
    }

    /// The flag of the life of the object: false after the object ended.
    pub fn alive_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.rust().alive)
    }

    /// The number of the style.
    pub fn style_number(&self) -> i32 {
        self.rust().visualiser.style().number()
    }

    /// The file is attached once. The settings load from it.
    unsafe fn attach(mut self: Pin<&mut Self>, file: *mut VisualiserFile) {
        // SAFETY: the factory gives a file that lives as long as the object.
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

    /// Run a change of the rules with the settings file, then do the effects.
    fn change_with(
        mut self: Pin<&mut Self>,
        change: impl FnOnce(&mut Visualiser, &mut dyn SettingsStore) -> Effects,
    ) {
        let state = self.as_mut().rust_mut().get_mut();
        let effects = match state.file {
            // SAFETY: the factory gives a file that lives as long as the object.
            Some(file) => change(&mut state.visualiser, &mut FileStore(unsafe { &*file })),
            None => change(&mut state.visualiser, &mut NullStore),
        };
        self.run(effects);
    }

    /// Do what the rules ask for, in order.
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
        self.rust().visualiser.settings().colour_mode
    }

    fn custom_colour_value(&self) -> QColor {
        qcolor_of(self.rust().visualiser.settings().custom_colour)
    }

    fn gradient_value(&self) -> bool {
        self.rust().visualiser.settings().gradient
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

    fn set_enabled(self: Pin<&mut Self>, enabled: bool) {
        self.change_with(|visualiser, store| visualiser.set_enabled(store, enabled, now_ms()));
    }

    fn set_style(self: Pin<&mut Self>, style: i32) {
        self.change_with(|visualiser, store| visualiser.set_style(store, style));
    }

    fn next_style(self: Pin<&mut Self>) {
        self.change_with(|visualiser, store| visualiser.next_style(store));
    }

    fn set_colour_mode(self: Pin<&mut Self>, mode: i32) {
        self.change_with(|visualiser, store| visualiser.set_colour_mode(store, mode));
    }

    fn set_custom_colour(self: Pin<&mut Self>, colour: &QColor) {
        let colour = argb_of(colour);
        self.change_with(|visualiser, store| visualiser.set_custom_colour(store, colour));
    }

    fn set_gradient(self: Pin<&mut Self>, gradient: bool) {
        self.change_with(|visualiser, store| visualiser.set_gradient(store, gradient));
    }

    fn set_second_colour(self: Pin<&mut Self>, colour: &QColor) {
        let colour = argb_of(colour);
        self.change_with(|visualiser, store| visualiser.set_second_colour(store, colour));
    }

    fn set_watching(self: Pin<&mut Self>, watching: bool) {
        self.change_with(|visualiser, _| visualiser.set_watching(watching, now_ms()));
    }

    fn set_reduced_motion(self: Pin<&mut Self>, reduced: bool) {
        self.change_with(|visualiser, _| visualiser.set_reduced_motion(reduced));
    }

    fn reset_to_defaults(self: Pin<&mut Self>) {
        self.change_with(|visualiser, store| visualiser.reset_to_defaults(store));
    }

    fn readable(&self, colour: &QColor, background: &QColor) -> QColor {
        let colour = argb_of(colour).unwrap_or(0xff00_0000);
        let background = argb_of(background).unwrap_or(0xff00_0000);
        qcolor_of(Visualiser::readable(colour, background))
    }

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

/// Send a command to the core. Without a core (no application), the object drops the command.
fn send(command: Command) {
    if let Some(core) = runtime::core() {
        core.send(command);
    }
}
