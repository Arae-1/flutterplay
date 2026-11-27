//! The rules of `Visualiser`, the settings and the data of the visualiser. They need no Qt. It is the Rust port of the rules of the C++
//! class `VisualiserController` (`src/ui/glue/visualisercontroller.cpp`).
//!
//! The visualiser is off by default. The measurement filter of the player is on only while the visualiser is on and the user interface
//! shows it. While the filter is on, a timer asks for the levels 30 times a second, but only while a song plays. Each measurement waits
//! for `DISPLAY_DELAY_MS` before the bars show it, because the audio output buffers the sound.
//!
//! The state machine has no clock and no timer of its own. Each call that needs the time gets `now_ms`. Each call gives the effects in
//! the order that the C++ class does its work. The Qt object does the effects: it sends the commands, runs the ticker thread, and
//! emits the signals.

use std::collections::VecDeque;

use flutterplay_platform::AnalysisFrame;
use flutterplay_playback::WaveformHistory;
pub use flutterplay_playback::{BarLevels, WaveformColumn};

/// The time between the measurement and the picture in milliseconds.
pub const DISPLAY_DELAY_MS: i64 = 200;
/// The time between two pictures in milliseconds: 30 pictures a second.
pub const INTERVAL_MS: u64 = 33;
/// The time between two pictures with reduced motion in milliseconds: 4 pictures a second.
pub const REDUCED_INTERVAL_MS: u64 = 250;
/// The longest step of the animation in seconds. A long pause (a stopped timer) does not make a jump.
const LONGEST_STEP_SECONDS: f64 = 0.25;
/// The smallest contrast ratio of WCAG 2.x for graphics.
const MINIMUM_CONTRAST: f64 = 3.0;

/// The group of the settings file.
pub const GROUP: &str = "Visualiser";
const ENABLED_KEY: &str = "Enabled";
const STYLE_KEY: &str = "Style";
const COLOUR_MODE_KEY: &str = "ColourMode";
const CUSTOM_COLOUR_KEY: &str = "CustomColour";
const GRADIENT_KEY: &str = "Gradient";
const SECOND_COLOUR_KEY: &str = "SecondColour";

/// The colour of the shapes when the user chose the colours and chose no colour yet (`#3daee9`).
pub const DEFAULT_CUSTOM_COLOUR: u32 = 0xff3d_aee9;
/// The second colour of the gradient when the user chose none (`#f67400`).
pub const DEFAULT_SECOND_COLOUR: u32 = 0xfff6_7400;

/// The styles of the visualiser. The number is the value that the settings store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Bars,
    Waveform,
    MirroredBars,
}

/// The number of styles.
pub const STYLE_COUNT: i32 = 3;

impl Style {
    /// The style of a number. None for a number that is not a style.
    pub fn from_number(number: i32) -> Option<Self> {
        match number {
            0 => Some(Self::Bars),
            1 => Some(Self::Waveform),
            2 => Some(Self::MirroredBars),
            _ => None,
        }
    }

    /// The number of the style.
    pub fn number(self) -> i32 {
        self as i32
    }
}

/// The stored settings of the group "Visualiser".
pub trait SettingsStore {
    fn read_bool(&self, key: &str, default: bool) -> bool;
    fn read_int(&self, key: &str, default: i32) -> i32;
    fn read_text(&self, key: &str, default: &str) -> String;
    fn write_bool(&mut self, key: &str, value: bool);
    fn write_int(&mut self, key: &str, value: i32);
    fn write_text(&mut self, key: &str, value: &str);
    fn sync(&mut self);
}

/// The text of a colour as the settings store it: `#rrggbb`, without the alpha value.
pub fn colour_name(colour: u32) -> String {
    format!("#{:06x}", colour & 0x00ff_ffff)
}

/// The settings that the user sets. Colours are `0xAARRGGBB`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub enabled: bool,
    pub style: Style,
    /// 0: the highlight colour of the theme. 1: the colours that the user chose.
    pub colour_mode: i32,
    pub custom_colour: u32,
    pub gradient: bool,
    pub second_colour: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            style: Style::Bars,
            colour_mode: 0,
            custom_colour: DEFAULT_CUSTOM_COLOUR,
            gradient: false,
            second_colour: DEFAULT_SECOND_COLOUR,
        }
    }
}

/// What the Qt object has to do after a call, in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Switch the measurement filter of the player on or off.
    SetAnalysis(bool),
    /// Ask the player for the newest levels.
    RequestAnalysis,
    StartTimer,
    StopTimer,
    /// The interval of the timer changed.
    SetInterval(u64),
    /// Emit `changed`: a setting changed.
    Changed,
    /// Emit `watchingChanged`.
    WatchingChanged,
    /// Emit `reducedMotionChanged`.
    ReducedMotionChanged,
    /// Emit `frameChanged`: the data of the picture changed.
    FrameChanged,
}

pub type Effects = Vec<Effect>;

/// One measurement that waits for its time.
struct Pending {
    frame: AnalysisFrame,
    arrived_ms: i64,
}

/// The state of the visualiser.
pub struct Visualiser {
    settings: Settings,
    watching: bool,
    reduced_motion: bool,
    /// A song plays now (the last `PlayerState` of the core).
    playing: bool,
    /// The last value that `SetAnalysis` gave.
    filter: bool,
    timer_active: bool,
    last_tick_ms: i64,
    pending: VecDeque<Pending>,
    last_arrived: Option<AnalysisFrame>,
    bars: BarLevels,
    waveform: WaveformHistory,
}

impl Default for Visualiser {
    fn default() -> Self {
        Self::with_settings(Settings::default())
    }
}

impl Visualiser {
    /// A visualiser with the settings. The view state is the default: not watching, not reduced.
    pub fn with_settings(settings: Settings) -> Self {
        Self {
            settings,
            watching: false,
            reduced_motion: false,
            playing: false,
            filter: false,
            timer_active: false,
            last_tick_ms: 0,
            pending: VecDeque::new(),
            last_arrived: None,
            bars: BarLevels::new(),
            waveform: WaveformHistory::new(),
        }
    }

    /// Read the settings from the store. A number out of range gives the nearest valid number. A text that `parse_colour` does not
    /// accept gives the default colour. `parse_colour` is the colour parser of Qt (`#rgb`, `#rrggbb`, and the names of the colours).
    pub fn load(store: &dyn SettingsStore, parse_colour: &dyn Fn(&str) -> Option<u32>) -> Self {
        let defaults = Settings::default();
        let colour = |key: &str, fallback: u32| {
            parse_colour(&store.read_text(key, &colour_name(fallback))).unwrap_or(fallback)
        };
        let style = store.read_int(STYLE_KEY, 0).clamp(0, STYLE_COUNT - 1);
        Self::with_settings(Settings {
            enabled: store.read_bool(ENABLED_KEY, defaults.enabled),
            style: Style::from_number(style).unwrap_or(Style::Bars),
            colour_mode: store.read_int(COLOUR_MODE_KEY, 0).clamp(0, 1),
            custom_colour: colour(CUSTOM_COLOUR_KEY, DEFAULT_CUSTOM_COLOUR),
            gradient: store.read_bool(GRADIENT_KEY, defaults.gradient),
            second_colour: colour(SECOND_COLOUR_KEY, DEFAULT_SECOND_COLOUR),
        })
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn enabled(&self) -> bool {
        self.settings.enabled
    }

    pub fn style(&self) -> Style {
        self.settings.style
    }

    pub fn watching(&self) -> bool {
        self.watching
    }

    pub fn reduced_motion(&self) -> bool {
        self.reduced_motion
    }

    /// True while the measurement filter is on.
    pub fn filter_active(&self) -> bool {
        self.filter
    }

    /// True while the timer runs.
    pub fn running(&self) -> bool {
        self.timer_active
    }

    /// The interval of the timer in milliseconds.
    pub fn interval_ms(&self) -> u64 {
        if self.reduced_motion {
            REDUCED_INTERVAL_MS
        } else {
            INTERVAL_MS
        }
    }

    pub fn bars(&self) -> &BarLevels {
        &self.bars
    }

    pub fn waveform(&self) -> &WaveformHistory {
        &self.waveform
    }

    /// The columns of the waveform, from the oldest to the newest.
    pub fn columns(&self) -> Vec<WaveformColumn> {
        self.waveform.columns()
    }

    fn store(&self, store: &mut dyn SettingsStore) {
        let settings = &self.settings;
        store.write_bool(ENABLED_KEY, settings.enabled);
        store.write_int(STYLE_KEY, settings.style.number());
        store.write_int(COLOUR_MODE_KEY, settings.colour_mode);
        store.write_text(CUSTOM_COLOUR_KEY, &colour_name(settings.custom_colour));
        store.write_bool(GRADIENT_KEY, settings.gradient);
        store.write_text(SECOND_COLOUR_KEY, &colour_name(settings.second_colour));
        store.sync();
    }

    pub fn set_enabled(
        &mut self,
        store: &mut dyn SettingsStore,
        enabled: bool,
        now_ms: i64,
    ) -> Effects {
        if self.settings.enabled == enabled {
            return Effects::new();
        }
        self.settings.enabled = enabled;
        self.store(store);
        let mut effects = self.refresh(now_ms);
        effects.push(Effect::Changed);
        effects
    }

    /// A number that is not a style does nothing.
    pub fn set_style(&mut self, store: &mut dyn SettingsStore, style: i32) -> Effects {
        let Some(style) = Style::from_number(style) else {
            return Effects::new();
        };
        if style == self.settings.style {
            return Effects::new();
        }
        self.settings.style = style;
        self.store(store);
        vec![Effect::Changed, Effect::FrameChanged]
    }

    /// Go to the next style. After the last style, the first style follows.
    pub fn next_style(&mut self, store: &mut dyn SettingsStore) -> Effects {
        self.set_style(store, (self.settings.style.number() + 1) % STYLE_COUNT)
    }

    /// A number out of range gives the nearest mode.
    pub fn set_colour_mode(&mut self, store: &mut dyn SettingsStore, mode: i32) -> Effects {
        let mode = mode.clamp(0, 1);
        if self.settings.colour_mode == mode {
            return Effects::new();
        }
        self.settings.colour_mode = mode;
        self.store(store);
        vec![Effect::Changed]
    }

    /// A colour that is not valid (None) does nothing.
    pub fn set_custom_colour(
        &mut self,
        store: &mut dyn SettingsStore,
        colour: Option<u32>,
    ) -> Effects {
        match colour {
            Some(colour) if colour != self.settings.custom_colour => {
                self.settings.custom_colour = colour;
                self.store(store);
                vec![Effect::Changed]
            }
            _ => Effects::new(),
        }
    }

    pub fn set_gradient(&mut self, store: &mut dyn SettingsStore, gradient: bool) -> Effects {
        if self.settings.gradient == gradient {
            return Effects::new();
        }
        self.settings.gradient = gradient;
        self.store(store);
        vec![Effect::Changed]
    }

    /// A colour that is not valid (None) does nothing.
    pub fn set_second_colour(
        &mut self,
        store: &mut dyn SettingsStore,
        colour: Option<u32>,
    ) -> Effects {
        match colour {
            Some(colour) if colour != self.settings.second_colour => {
                self.settings.second_colour = colour;
                self.store(store);
                vec![Effect::Changed]
            }
            _ => Effects::new(),
        }
    }

    /// The user interface shows the visualiser now (the strip is visible and the window is not minimised). The state is not stored.
    pub fn set_watching(&mut self, watching: bool, now_ms: i64) -> Effects {
        if self.watching == watching {
            return Effects::new();
        }
        self.watching = watching;
        let mut effects = self.refresh(now_ms);
        effects.push(Effect::WatchingChanged);
        effects
    }

    /// The system asks for less motion. The timer then runs at a low rate.
    pub fn set_reduced_motion(&mut self, reduced: bool) -> Effects {
        if self.reduced_motion == reduced {
            return Effects::new();
        }
        self.reduced_motion = reduced;
        vec![
            Effect::SetInterval(self.interval_ms()),
            Effect::ReducedMotionChanged,
        ]
    }

    /// Set the style and the colours to their defaults. The switch stays.
    pub fn reset_to_defaults(&mut self, store: &mut dyn SettingsStore) -> Effects {
        let defaults = Settings::default();
        self.settings = Settings {
            enabled: self.settings.enabled,
            ..defaults
        };
        self.store(store);
        vec![Effect::Changed, Effect::FrameChanged]
    }

    /// The colour with the contrast of at least 3:1 to the background. The colour keeps its hue and its alpha value. A colour that has
    /// the contrast stays as it is. The colours are `0xAARRGGBB`.
    pub fn readable(colour: u32, background: u32) -> u32 {
        let adjusted = flutterplay_theme::with_contrast(
            0xff00_0000 | (colour & 0x00ff_ffff),
            0xff00_0000 | (background & 0x00ff_ffff),
            MINIMUM_CONTRAST,
        );
        (colour & 0xff00_0000) | (adjusted & 0x00ff_ffff)
    }

    /// The state of the playback changed: a song plays, or it does not.
    pub fn set_playing(&mut self, playing: bool, now_ms: i64) -> Effects {
        if self.playing == playing {
            return Effects::new();
        }
        self.playing = playing;
        self.refresh(now_ms)
    }

    /// Bring the filter and the timer in line with the settings and the state of the playback.
    fn refresh(&mut self, now_ms: i64) -> Effects {
        let mut effects = Effects::new();
        let measure = self.settings.enabled && self.watching;
        if self.filter != measure {
            self.filter = measure;
            effects.push(Effect::SetAnalysis(measure));
        }
        let picture = !self.bars.is_silent() || !self.waveform.is_silent();
        if !measure {
            self.pending.clear();
            self.last_arrived = None;
            self.stop_timer(&mut effects);
            if picture {
                self.bars.reset();
                self.waveform.reset();
                effects.push(Effect::FrameChanged);
            }
            return effects;
        }
        if !self.playing {
            self.pending.clear();
            self.last_arrived = None;
        }
        if (self.playing || picture) && !self.timer_active {
            self.start_timer(now_ms, &mut effects);
        }
        effects
    }

    fn start_timer(&mut self, now_ms: i64, effects: &mut Effects) {
        self.last_tick_ms = now_ms;
        self.timer_active = true;
        effects.push(Effect::StartTimer);
    }

    fn stop_timer(&mut self, effects: &mut Effects) {
        if self.timer_active {
            self.timer_active = false;
            effects.push(Effect::StopTimer);
        }
    }

    /// The player gave the newest levels. The same measurement can come twice. The levels wait for the display delay.
    pub fn on_analysis(&mut self, frame: AnalysisFrame, now_ms: i64) {
        if !self.settings.enabled || !self.watching || self.last_arrived == Some(frame) {
            return;
        }
        self.last_arrived = Some(frame);
        self.pending.push_back(Pending {
            frame,
            arrived_ms: now_ms,
        });
    }

    /// The timer ticked.
    pub fn tick(&mut self, now_ms: i64) -> Effects {
        let seconds =
            ((now_ms - self.last_tick_ms) as f64 / 1000.0).clamp(0.0, LONGEST_STEP_SECONDS);
        self.last_tick_ms = now_ms;
        if !self.playing {
            return self.fall(seconds);
        }
        let mut effects = vec![Effect::RequestAnalysis];
        // Take the newest measurement that is old enough. The measurements before it are not shown, but the waveform keeps their extremes.
        let mut ready = None;
        while self
            .pending
            .front()
            .is_some_and(|front| now_ms - front.arrived_ms >= DISPLAY_DELAY_MS)
        {
            ready = self.pending.pop_front().map(|pending| pending.frame);
        }
        if let Some(frame) = ready {
            effects.extend(self.apply_frame(&frame, seconds, now_ms));
        }
        effects
    }

    /// Let the picture fall one step. The timer stops when the picture is silent.
    fn fall(&mut self, seconds: f64) -> Effects {
        self.bars.fall(seconds);
        self.waveform.push_silence();
        let mut effects = vec![Effect::FrameChanged];
        if self.bars.is_silent() && self.waveform.is_silent() {
            self.stop_timer(&mut effects);
        }
        effects
    }

    /// Show the levels of one measurement now. `seconds` is the time since the last picture.
    pub fn apply_frame(&mut self, frame: &AnalysisFrame, seconds: f64, now_ms: i64) -> Effects {
        self.bars.update(frame, seconds);
        self.waveform.push(frame.minimum, frame.maximum);
        let mut effects = vec![Effect::FrameChanged];
        // The picture must fall to zero when no more levels come, also when the call came from outside the timer.
        if self.settings.enabled && self.watching && !self.timer_active {
            self.start_timer(now_ms, &mut effects);
        }
        effects
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// A store in memory.
    #[derive(Default)]
    struct MemoryStore {
        values: HashMap<String, String>,
        syncs: usize,
    }

    impl SettingsStore for MemoryStore {
        fn read_bool(&self, key: &str, default: bool) -> bool {
            self.values.get(key).map_or(default, |text| text == "true")
        }
        fn read_int(&self, key: &str, default: i32) -> i32 {
            self.values
                .get(key)
                .and_then(|text| text.parse().ok())
                .unwrap_or(default)
        }
        fn read_text(&self, key: &str, default: &str) -> String {
            self.values
                .get(key)
                .cloned()
                .unwrap_or_else(|| default.to_string())
        }
        fn write_bool(&mut self, key: &str, value: bool) {
            self.values.insert(key.into(), value.to_string());
        }
        fn write_int(&mut self, key: &str, value: i32) {
            self.values.insert(key.into(), value.to_string());
        }
        fn write_text(&mut self, key: &str, value: &str) {
            self.values.insert(key.into(), value.into());
        }
        fn sync(&mut self) {
            self.syncs += 1;
        }
    }

    /// The parser of the tests: only `#rrggbb`.
    fn parse(text: &str) -> Option<u32> {
        let digits = text.strip_prefix('#')?;
        if digits.len() != 6 {
            return None;
        }
        u32::from_str_radix(digits, 16)
            .ok()
            .map(|rgb| 0xff00_0000 | rgb)
    }

    fn loud_frame() -> AnalysisFrame {
        let mut frame = AnalysisFrame::silent();
        frame.band_db[8] = -20.0;
        frame.minimum = -0.5;
        frame.maximum = 0.5;
        frame
    }

    fn fresh() -> (Visualiser, MemoryStore) {
        let store = MemoryStore::default();
        (Visualiser::load(&store, &parse), store)
    }

    #[test]
    fn the_defaults_are_off_with_the_theme_colour() {
        let (visualiser, _) = fresh();
        assert!(!visualiser.enabled());
        assert_eq!(visualiser.style(), Style::Bars);
        assert_eq!(visualiser.settings().colour_mode, 0);
        assert!(!visualiser.settings().gradient);
        assert_eq!(visualiser.settings().custom_colour, DEFAULT_CUSTOM_COLOUR);
        assert!(!visualiser.watching());
        assert!(!visualiser.filter_active());
        assert!(!visualiser.running());
        assert!(visualiser.bars().is_silent());
    }

    #[test]
    fn the_settings_come_back_from_the_store() {
        let (mut visualiser, mut store) = fresh();
        visualiser.set_enabled(&mut store, true, 0);
        visualiser.set_style(&mut store, 2);
        visualiser.set_colour_mode(&mut store, 1);
        visualiser.set_custom_colour(&mut store, Some(0xff12_3456));
        visualiser.set_gradient(&mut store, true);
        visualiser.set_second_colour(&mut store, Some(0xffab_cdef));
        let again = Visualiser::load(&store, &parse);
        assert_eq!(again.settings(), visualiser.settings());
        assert_eq!(again.settings().custom_colour, 0xff12_3456);
        // The view state is not stored.
        assert!(!again.watching());
        // Every key is in the store, and each change synced.
        assert_eq!(store.values.len(), 6);
        assert!(store.syncs >= 6);
        assert_eq!(store.values["CustomColour"], "#123456");
    }

    #[test]
    fn a_wrong_value_in_the_store_gives_a_valid_setting() {
        let mut store = MemoryStore::default();
        store.write_int("Style", 99);
        store.write_int("ColourMode", -4);
        store.write_text("CustomColour", "not a colour");
        let visualiser = Visualiser::load(&store, &parse);
        assert_eq!(visualiser.style().number(), STYLE_COUNT - 1);
        assert_eq!(visualiser.settings().colour_mode, 0);
        assert_eq!(visualiser.settings().custom_colour, DEFAULT_CUSTOM_COLOUR);
    }

    #[test]
    fn the_style_goes_round_and_ignores_wrong_numbers() {
        let (mut visualiser, mut store) = fresh();
        let mut changes = 0;
        let mut count = |effects: Effects| {
            changes += effects.iter().filter(|e| **e == Effect::Changed).count();
        };
        count(visualiser.next_style(&mut store));
        assert_eq!(visualiser.style().number(), 1);
        count(visualiser.next_style(&mut store));
        count(visualiser.next_style(&mut store));
        assert_eq!(visualiser.style().number(), 0);
        count(visualiser.set_style(&mut store, 7));
        count(visualiser.set_style(&mut store, -1));
        assert_eq!(visualiser.style().number(), 0);
        assert_eq!(changes, 3);
    }

    #[test]
    fn a_colour_that_is_not_valid_is_ignored() {
        let (mut visualiser, mut store) = fresh();
        let before = *visualiser.settings();
        assert!(visualiser.set_custom_colour(&mut store, None).is_empty());
        assert!(visualiser.set_second_colour(&mut store, None).is_empty());
        assert_eq!(*visualiser.settings(), before);
    }

    #[test]
    fn the_colour_mode_is_limited_to_its_range() {
        let (mut visualiser, mut store) = fresh();
        visualiser.set_colour_mode(&mut store, 5);
        assert_eq!(visualiser.settings().colour_mode, 1);
        visualiser.set_colour_mode(&mut store, -5);
        assert_eq!(visualiser.settings().colour_mode, 0);
    }

    #[test]
    fn the_filter_is_on_only_when_the_visualiser_is_on_and_shown() {
        let (mut visualiser, mut store) = fresh();
        assert!(
            visualiser
                .set_watching(true, 0)
                .contains(&Effect::WatchingChanged)
        );
        assert!(!visualiser.filter_active()); // The switch is off.
        let effects = visualiser.set_enabled(&mut store, true, 0);
        assert_eq!(effects.first(), Some(&Effect::SetAnalysis(true)));
        assert!(visualiser.filter_active());
        let effects = visualiser.set_watching(false, 0); // The window is minimised.
        assert_eq!(effects.first(), Some(&Effect::SetAnalysis(false)));
        assert!(!visualiser.filter_active());
        visualiser.set_watching(true, 0);
        assert!(visualiser.filter_active());
        visualiser.set_enabled(&mut store, false, 0);
        assert!(!visualiser.filter_active());
    }

    #[test]
    fn no_timer_runs_while_nothing_plays() {
        let (mut visualiser, mut store) = fresh();
        visualiser.set_enabled(&mut store, true, 0);
        visualiser.set_watching(true, 0);
        assert!(!visualiser.running());
    }

    #[test]
    fn a_song_that_plays_starts_the_timer_and_a_stop_lets_the_picture_fall() {
        let (mut visualiser, mut store) = fresh();
        visualiser.set_enabled(&mut store, true, 0);
        visualiser.set_watching(true, 0);
        assert!(
            visualiser
                .set_playing(true, 10)
                .contains(&Effect::StartTimer)
        );
        assert!(visualiser.running());
        // No picture: a stop of the song stops the timer in the next step.
        visualiser.set_playing(false, 20);
        let effects = visualiser.tick(53);
        assert_eq!(effects, vec![Effect::FrameChanged, Effect::StopTimer]);
        assert!(!visualiser.running());
    }

    #[test]
    fn the_bars_fall_to_zero_after_the_playback_stops_and_the_timer_stops() {
        let (mut visualiser, mut store) = fresh();
        visualiser.set_enabled(&mut store, true, 0);
        visualiser.set_watching(true, 0);
        for _ in 0..20 {
            visualiser.apply_frame(&loud_frame(), 0.033, 0);
        }
        assert!(visualiser.bars().heights()[8] > 0.8);
        assert!(!visualiser.waveform().is_silent());
        assert!(visualiser.running()); // Nothing plays, so the timer lets the picture fall.
        let mut now = 0;
        let mut frames = 0;
        while visualiser.running() {
            now += 33;
            let effects = visualiser.tick(now);
            frames += effects
                .iter()
                .filter(|e| **e == Effect::FrameChanged)
                .count();
            assert!(now < 60_000, "the picture does not fall");
        }
        assert!(frames > 5);
        assert!(visualiser.bars().is_silent());
        assert!(visualiser.waveform().is_silent());
    }

    #[test]
    fn hiding_the_visualiser_clears_the_picture_and_stops_the_timer() {
        let (mut visualiser, mut store) = fresh();
        visualiser.set_enabled(&mut store, true, 0);
        visualiser.set_watching(true, 0);
        visualiser.apply_frame(&loud_frame(), 0.5, 0);
        assert!(visualiser.running());
        let effects = visualiser.set_watching(false, 0);
        assert!(effects.contains(&Effect::StopTimer));
        assert!(effects.contains(&Effect::FrameChanged));
        assert!(!visualiser.running());
        assert!(visualiser.bars().is_silent());
        assert!(visualiser.waveform().is_silent());
    }

    #[test]
    fn a_frame_while_hidden_does_not_start_the_timer() {
        let (mut visualiser, mut store) = fresh();
        visualiser.set_enabled(&mut store, true, 0);
        visualiser.apply_frame(&loud_frame(), 0.5, 0);
        assert!(!visualiser.running());
    }

    #[test]
    fn reduced_motion_slows_the_timer() {
        let (mut visualiser, _) = fresh();
        assert_eq!(visualiser.interval_ms(), INTERVAL_MS);
        let effects = visualiser.set_reduced_motion(true);
        assert_eq!(
            effects,
            vec![
                Effect::SetInterval(REDUCED_INTERVAL_MS),
                Effect::ReducedMotionChanged
            ]
        );
        assert!(visualiser.reduced_motion());
        assert!(visualiser.set_reduced_motion(true).is_empty());
        visualiser.set_reduced_motion(false);
        assert_eq!(visualiser.interval_ms(), INTERVAL_MS);
    }

    #[test]
    fn a_readable_colour_has_the_contrast() {
        let background = 0xfffa_fafa;
        let yellow = 0xffff_eb3b;
        let adjusted = Visualiser::readable(yellow, background);
        assert!(flutterplay_theme::contrast_ratio(adjusted, background) >= 3.0);
        assert_eq!(adjusted >> 24, 0xff);
        assert_eq!(Visualiser::readable(0xff00_0000, background), 0xff00_0000);
        // The alpha value of the colour stays.
        assert_eq!(Visualiser::readable(0x80ff_eb3b, background) >> 24, 0x80);
    }

    #[test]
    fn reset_goes_back_to_the_defaults_and_keeps_the_switch() {
        let (mut visualiser, mut store) = fresh();
        visualiser.set_enabled(&mut store, true, 0);
        visualiser.set_style(&mut store, 2);
        visualiser.set_colour_mode(&mut store, 1);
        visualiser.set_gradient(&mut store, true);
        let effects = visualiser.reset_to_defaults(&mut store);
        assert_eq!(effects, vec![Effect::Changed, Effect::FrameChanged]);
        assert!(visualiser.enabled());
        assert_eq!(visualiser.style(), Style::Bars);
        assert_eq!(visualiser.settings().colour_mode, 0);
        assert!(!visualiser.settings().gradient);
        assert_eq!(store.values["Style"], "0");
        assert_eq!(store.values["Enabled"], "true");
    }

    #[test]
    fn the_levels_wait_for_the_display_delay() {
        let (mut visualiser, mut store) = fresh();
        visualiser.set_enabled(&mut store, true, 0);
        visualiser.set_watching(true, 0);
        visualiser.set_playing(true, 0);
        visualiser.on_analysis(loud_frame(), 1000);
        // The tick asks for the newest levels, and shows nothing before the delay.
        assert_eq!(visualiser.tick(1033), vec![Effect::RequestAnalysis]);
        assert!(visualiser.bars().is_silent());
        let effects = visualiser.tick(1000 + DISPLAY_DELAY_MS);
        assert_eq!(effects, vec![Effect::RequestAnalysis, Effect::FrameChanged]);
        assert!(!visualiser.bars().is_silent());
    }

    #[test]
    fn the_same_measurement_twice_counts_once() {
        let (mut visualiser, mut store) = fresh();
        visualiser.set_enabled(&mut store, true, 0);
        visualiser.set_watching(true, 0);
        visualiser.set_playing(true, 0);
        visualiser.on_analysis(loud_frame(), 0);
        visualiser.on_analysis(loud_frame(), 10);
        assert_eq!(visualiser.pending.len(), 1);
    }

    #[test]
    fn a_measurement_while_off_or_hidden_is_dropped() {
        let (mut visualiser, mut store) = fresh();
        visualiser.on_analysis(loud_frame(), 0);
        assert!(visualiser.pending.is_empty());
        visualiser.set_enabled(&mut store, true, 0);
        visualiser.on_analysis(loud_frame(), 0);
        assert!(visualiser.pending.is_empty());
    }

    #[test]
    fn only_the_newest_ready_measurement_shows_but_the_pause_of_the_song_clears_the_queue() {
        let (mut visualiser, mut store) = fresh();
        visualiser.set_enabled(&mut store, true, 0);
        visualiser.set_watching(true, 0);
        visualiser.set_playing(true, 0);
        let mut quiet = AnalysisFrame::silent();
        quiet.band_db[3] = -30.0;
        visualiser.on_analysis(quiet, 100);
        visualiser.on_analysis(loud_frame(), 120);
        visualiser.tick(400);
        // Both were old enough: the newest one shows, so band 8 is up and band 3 is not.
        assert!(visualiser.bars().heights()[8] > 0.0);
        assert_eq!(visualiser.bars().heights()[3], 0.0);
        visualiser.on_analysis(quiet, 450);
        visualiser.set_playing(false, 460);
        assert!(visualiser.pending.is_empty());
        assert!(visualiser.running()); // The picture is not silent: it falls.
    }

    #[test]
    fn a_long_pause_makes_no_jump() {
        let (mut visualiser, mut store) = fresh();
        visualiser.set_enabled(&mut store, true, 0);
        visualiser.set_watching(true, 0);
        visualiser.set_playing(true, 0);
        visualiser.on_analysis(loud_frame(), 0);
        // The step is limited to a quarter of a second.
        visualiser.tick(60_000);
        let mut limited = BarLevels::new();
        limited.update(&loud_frame(), LONGEST_STEP_SECONDS);
        assert_eq!(visualiser.bars().heights(), limited.heights());
    }

    #[test]
    fn a_change_of_the_playing_state_without_a_change_does_nothing() {
        let (mut visualiser, mut store) = fresh();
        visualiser.set_enabled(&mut store, true, 0);
        visualiser.set_watching(true, 0);
        assert!(visualiser.set_playing(false, 0).is_empty());
    }
}
