// SPDX-License-Identifier: GPL-3.0-or-later
//! Rules, settings, presets, and animation state machine for the desktop visualiser.
//!
//! Pure Rust with no Qt dependency so `cargo test` exercises every rule directly.
//! The Qt bridge (`flutterplay_desktop::visualiser`) executes the returned [`Effect`]s.

use std::collections::VecDeque;

use flutterplay_platform::AnalysisFrame;
pub use flutterplay_playback::{BarLevels, Symmetry, WaveformColumn};
use flutterplay_playback::{BarLevelsConfig, WaveformHistory, demo_frame};

/// Default time between measurement arrival and display in milliseconds.
pub const DISPLAY_DELAY_MS: i64 = 200;
/// 60 Hz display interval in milliseconds.
pub const INTERVAL_60HZ_MS: u64 = 16;
/// 30 Hz display interval in milliseconds.
pub const INTERVAL_30HZ_MS: u64 = 33;
/// Legacy alias for the 30 Hz interval.
pub const INTERVAL_MS: u64 = INTERVAL_30HZ_MS;
/// Reduced-motion interval in milliseconds (4 Hz).
pub const REDUCED_INTERVAL_MS: u64 = 250;
/// Minimum interval between mpv `RequestAnalysis` polls in milliseconds (~30 Hz).
pub const ANALYSIS_POLL_INTERVAL_MS: i64 = 33;
/// Maximum animation step in seconds so a long pause never causes a jump.
const LONGEST_STEP_SECONDS: f64 = 0.25;
/// Minimum WCAG 2.x contrast ratio for non-text graphics.
const MINIMUM_CONTRAST: f64 = 3.0;

/// KConfig group name.
pub const GROUP: &str = "Visualiser";

// Backward-compatible KConfig keys
const ENABLED_KEY: &str = "Enabled";
const STYLE_KEY: &str = "Style";
const COLOUR_MODE_KEY: &str = "ColourMode";
const CUSTOM_COLOUR_KEY: &str = "CustomColour";
const GRADIENT_KEY: &str = "Gradient";
const SECOND_COLOUR_KEY: &str = "SecondColour";

// New KConfig keys
const SHOW_IN_SIDE_PANEL_KEY: &str = "ShowInSidePanel";
const SHOW_IN_BOTTOM_BAR_BACKDROP_KEY: &str = "ShowInBottomBarBackdrop";
const SHOW_IN_BOTTOM_BAR_STRIP_KEY: &str = "ShowInBottomBarStrip";
const SHOW_IN_NOW_PLAYING_KEY: &str = "ShowInNowPlaying";
const SHOW_IN_MINI_PLAYER_KEY: &str = "ShowInMiniPlayer";
const BACKDROP_OPACITY_KEY: &str = "BackdropOpacity";
const BAR_COUNT_KEY: &str = "BarCount";
const BAR_GAP_KEY: &str = "BarGap";
const CORNER_RADIUS_KEY: &str = "CornerRadius";
const PEAK_HOLD_KEY: &str = "PeakHold";
const PEAK_HOLD_MS_KEY: &str = "PeakHoldMs";
const PEAK_FALL_SPEED_KEY: &str = "PeakFallSpeed";
const SYMMETRY_KEY: &str = "Symmetry";
const IDLE_STYLE_KEY: &str = "IdleStyle";
const WAVEFORM_SMOOTH_KEY: &str = "WaveformSmooth";
const GLOW_KEY: &str = "Glow";
const OPACITY_KEY: &str = "Opacity";
const STRIP_HEIGHT_KEY: &str = "StripHeight";
const GRADIENT_MODE_KEY: &str = "GradientMode";
const MID_COLOUR_KEY: &str = "MidColour";
const USE_THREE_STOP_KEY: &str = "UseThreeStop";
const VERTICAL_FADE_KEY: &str = "VerticalFade";
const ENFORCE_CONTRAST_KEY: &str = "EnforceContrast";
const SENSITIVITY_DB_KEY: &str = "SensitivityDb";
const FREQUENCY_TILT_DB_KEY: &str = "FrequencyTiltDb";
const ATTACK_MS_KEY: &str = "AttackMs";
const RELEASE_MS_KEY: &str = "ReleaseMs";
const SYNC_OFFSET_MS_KEY: &str = "SyncOffsetMs";
const HIGH_REFRESH_KEY: &str = "HighRefresh";
const CUSTOM_PRESETS_KEY: &str = "CustomPresets";

/// Default primary custom colour (`#3daee9`).
pub const DEFAULT_CUSTOM_COLOUR: u32 = 0xff3d_aee9;
/// Default middle gradient stop colour (`#9b59b6`).
pub const DEFAULT_MID_COLOUR: u32 = 0xff9b_59b6;
/// Default secondary custom colour (`#f67400`).
pub const DEFAULT_SECOND_COLOUR: u32 = 0xfff6_7400;

/// Allowed explicit bar counts (`0` means Auto).
pub const ALLOWED_BAR_COUNTS: [u32; 6] = [0, 16, 24, 32, 48, 64];

/// Visualiser drawing styles. Numbers 0..=2 preserve backward compatibility with existing configs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Style {
    #[default]
    Bars = 0,
    Waveform = 1,
    MirroredBars = 2,
    SegmentedBars = 3,
    SmoothWave = 4,
    MirroredWave = 5,
    Circular = 6,
    StereoVu = 7,
    Dots = 8,
    Oscilloscope = 9,
}

pub type VisualiserStyle = Style;

/// Total number of visualiser styles.
pub const STYLE_COUNT: i32 = 10;

impl Style {
    pub fn from_number(number: i32) -> Option<Self> {
        match number {
            0 => Some(Self::Bars),
            1 => Some(Self::Waveform),
            2 => Some(Self::MirroredBars),
            3 => Some(Self::SegmentedBars),
            4 => Some(Self::SmoothWave),
            5 => Some(Self::MirroredWave),
            6 => Some(Self::Circular),
            7 => Some(Self::StereoVu),
            8 => Some(Self::Dots),
            9 => Some(Self::Oscilloscope),
            _ => None,
        }
    }

    pub fn number(self) -> i32 {
        self as i32
    }
}

/// Colouring mode. Numbers 0 and 1 match the legacy `ThemeColour` / `CustomColour` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColourMode {
    #[default]
    ThemeAccent = 0,
    CustomSolid = 1,
    CustomGradient = 2,
    AlbumPalette = 3,
    Spectrum = 4,
    EnergyReactive = 5,
}

pub const COLOUR_MODE_COUNT: i32 = 6;

impl ColourMode {
    pub fn from_number(number: i32) -> Option<Self> {
        match number {
            0 => Some(Self::ThemeAccent),
            1 => Some(Self::CustomSolid),
            2 => Some(Self::CustomGradient),
            3 => Some(Self::AlbumPalette),
            4 => Some(Self::Spectrum),
            5 => Some(Self::EnergyReactive),
            _ => None,
        }
    }

    pub fn number(self) -> i32 {
        self as i32
    }
}

/// Direction/mapping of colour gradients.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GradientMode {
    #[default]
    None = 0,
    Vertical = 1,
    PerBar = 2,
    Horizontal = 3,
    Radial = 4,
}

pub const GRADIENT_MODE_COUNT: i32 = 5;

impl GradientMode {
    pub fn from_number(number: i32) -> Option<Self> {
        match number {
            0 => Some(Self::None),
            1 => Some(Self::Vertical),
            2 => Some(Self::PerBar),
            3 => Some(Self::Horizontal),
            4 => Some(Self::Radial),
            _ => None,
        }
    }

    pub fn number(self) -> i32 {
        self as i32
    }
}

/// Appearance of the visualiser when audio is silent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IdleStyle {
    Hidden = 0,
    #[default]
    Baseline = 1,
    Dots = 2,
}

pub const IDLE_STYLE_COUNT: i32 = 3;

impl IdleStyle {
    pub fn from_number(number: i32) -> Option<Self> {
        match number {
            0 => Some(Self::Hidden),
            1 => Some(Self::Baseline),
            2 => Some(Self::Dots),
            _ => None,
        }
    }

    pub fn number(self) -> i32 {
        self as i32
    }
}

/// Storage backend for the `Visualiser` KConfig group.
pub trait SettingsStore {
    fn read_bool(&self, key: &str, default: bool) -> bool;
    fn read_int(&self, key: &str, default: i32) -> i32;
    fn read_double(&self, key: &str, default: f64) -> f64 {
        self.read_text(key, &default.to_string())
            .parse()
            .unwrap_or(default)
    }
    fn read_text(&self, key: &str, default: &str) -> String;
    fn write_bool(&mut self, key: &str, value: bool);
    fn write_int(&mut self, key: &str, value: i32);
    fn write_double(&mut self, key: &str, value: f64) {
        self.write_text(key, &format!("{value:.4}"));
    }
    fn write_text(&mut self, key: &str, value: &str);
    fn sync(&mut self);
}

/// Format an `0xAARRGGBB` colour as `#rrggbb`.
pub fn colour_name(colour: u32) -> String {
    format!("#{:06x}", colour & 0x00ff_ffff)
}

/// Clamp `bar_count` to the nearest allowed preset (`0`, `16`, `24`, `32`, `48`, `64`).
pub fn clamp_bar_count(count: u32) -> u32 {
    if count == 0 {
        return 0;
    }
    *ALLOWED_BAR_COUNTS[1..]
        .iter()
        .min_by_key(|&&allowed| allowed.abs_diff(count))
        .unwrap_or(&32)
}

/// All user-configurable visualiser settings. Colours are `0xAARRGGBB`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub enabled: bool,
    pub style: Style,

    // Placements
    pub show_in_side_panel: bool,
    pub show_in_bottom_bar_backdrop: bool,
    pub show_in_bottom_bar_strip: bool,
    pub show_in_now_playing: bool,
    pub show_in_mini_player: bool,
    pub backdrop_opacity: f32,

    // Shape
    pub bar_count: u32,
    pub bar_gap: f32,
    pub corner_radius: f32,
    pub peak_hold: bool,
    pub peak_hold_ms: u32,
    pub peak_fall_speed: f32,
    pub symmetry: Symmetry,
    pub idle_style: IdleStyle,
    pub waveform_smooth: bool,
    pub glow: bool,
    pub opacity: f32,
    pub strip_height: u32,

    // Colour
    pub colour_mode: ColourMode,
    pub gradient_mode: GradientMode,
    pub custom_colour: u32,
    pub mid_colour: u32,
    pub second_colour: u32,
    pub use_three_stop: bool,
    pub vertical_fade: bool,
    pub enforce_contrast: bool,

    // Audio & Motion
    pub sensitivity_db: f32,
    pub frequency_tilt_db: f32,
    pub attack_ms: u32,
    pub release_ms: u32,
    pub sync_offset_ms: u32,
    pub high_refresh: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            style: Style::Bars,
            show_in_side_panel: true,
            show_in_bottom_bar_backdrop: true,
            show_in_bottom_bar_strip: false,
            show_in_now_playing: true,
            show_in_mini_player: false,
            backdrop_opacity: 0.22,
            bar_count: 0,
            bar_gap: 0.25,
            corner_radius: 0.35,
            peak_hold: true,
            peak_hold_ms: 450,
            peak_fall_speed: 1.0,
            symmetry: Symmetry::None,
            idle_style: IdleStyle::Baseline,
            waveform_smooth: true,
            glow: false,
            opacity: 1.0,
            strip_height: 28,
            colour_mode: ColourMode::ThemeAccent,
            gradient_mode: GradientMode::None,
            custom_colour: DEFAULT_CUSTOM_COLOUR,
            mid_colour: DEFAULT_MID_COLOUR,
            second_colour: DEFAULT_SECOND_COLOUR,
            use_three_stop: false,
            vertical_fade: false,
            enforce_contrast: true,
            sensitivity_db: 0.0,
            frequency_tilt_db: 3.0,
            attack_ms: 25,
            release_ms: 200,
            sync_offset_ms: 200,
            high_refresh: true,
        }
    }
}

impl Settings {
    /// Legacy boolean view of whether a gradient is active.
    pub fn gradient(&self) -> bool {
        self.gradient_mode != GradientMode::None
    }

    /// Clamp all numeric settings into their valid ranges.
    pub fn clamped(self) -> Self {
        Self {
            backdrop_opacity: self.backdrop_opacity.clamp(0.05, 0.8),
            bar_count: clamp_bar_count(self.bar_count),
            bar_gap: self.bar_gap.clamp(0.0, 0.6),
            corner_radius: self.corner_radius.clamp(0.0, 1.0),
            peak_hold_ms: self.peak_hold_ms.clamp(100, 2000),
            peak_fall_speed: self.peak_fall_speed.clamp(0.2, 3.0),
            opacity: self.opacity.clamp(0.1, 1.0),
            strip_height: self.strip_height.clamp(18, 96),
            sensitivity_db: self.sensitivity_db.clamp(-12.0, 12.0),
            frequency_tilt_db: self.frequency_tilt_db.clamp(-6.0, 12.0),
            attack_ms: self.attack_ms.clamp(5, 120),
            release_ms: self.release_ms.clamp(60, 800),
            sync_offset_ms: self.sync_offset_ms.clamp(0, 400),
            ..self
        }
    }

    /// Build the [`BarLevelsConfig`] corresponding to these settings.
    pub fn bar_levels_config(&self) -> BarLevelsConfig {
        BarLevelsConfig {
            sensitivity_db: self.sensitivity_db,
            frequency_tilt_db: self.frequency_tilt_db,
            attack_secs: self.attack_ms as f32 / 1000.0,
            release_secs: self.release_ms as f32 / 1000.0,
            peak_hold_secs: self.peak_hold_ms as f32 / 1000.0,
            peak_fall_speed: self.peak_fall_speed,
        }
        .clamped()
    }
}

/// A named visualiser preset (built-in or user-created).
#[derive(Debug, Clone, PartialEq)]
pub struct Preset {
    pub name: String,
    pub built_in: bool,
    pub settings: Settings,
}

/// Return the 7 built-in presets.
pub fn built_in_presets() -> Vec<Preset> {
    let base = Settings::default();
    vec![
        Preset {
            name: "Classic Bars".into(),
            built_in: true,
            settings: Settings {
                style: Style::Bars,
                colour_mode: ColourMode::ThemeAccent,
                gradient_mode: GradientMode::None,
                bar_count: 0,
                bar_gap: 0.25,
                corner_radius: 0.35,
                peak_hold: true,
                glow: false,
                vertical_fade: false,
                ..base
            },
        },
        Preset {
            name: "Ambient Glow".into(),
            built_in: true,
            settings: Settings {
                style: Style::SmoothWave,
                colour_mode: ColourMode::AlbumPalette,
                gradient_mode: GradientMode::Vertical,
                glow: true,
                vertical_fade: true,
                backdrop_opacity: 0.28,
                peak_hold: false,
                ..base
            },
        },
        Preset {
            name: "Retro LED".into(),
            built_in: true,
            settings: Settings {
                style: Style::SegmentedBars,
                colour_mode: ColourMode::CustomGradient,
                gradient_mode: GradientMode::Vertical,
                custom_colour: 0xff2e_cc71,
                mid_colour: 0xfff1_c40f,
                second_colour: 0xffe7_4c3c,
                use_three_stop: true,
                peak_hold: true,
                corner_radius: 0.15,
                bar_gap: 0.22,
                ..base
            },
        },
        Preset {
            name: "Silk Ribbon".into(),
            built_in: true,
            settings: Settings {
                style: Style::MirroredWave,
                colour_mode: ColourMode::CustomGradient,
                gradient_mode: GradientMode::Horizontal,
                custom_colour: 0xff3d_aee9,
                second_colour: 0xff9b_59b6,
                use_three_stop: false,
                glow: true,
                vertical_fade: true,
                ..base
            },
        },
        Preset {
            name: "Vinyl Halo".into(),
            built_in: true,
            settings: Settings {
                style: Style::Circular,
                colour_mode: ColourMode::AlbumPalette,
                gradient_mode: GradientMode::Radial,
                glow: true,
                bar_count: 48,
                corner_radius: 0.5,
                ..base
            },
        },
        Preset {
            name: "Studio VU".into(),
            built_in: true,
            settings: Settings {
                style: Style::StereoVu,
                colour_mode: ColourMode::CustomGradient,
                gradient_mode: GradientMode::Horizontal,
                custom_colour: 0xff2e_cc71,
                mid_colour: 0xfff3_9c12,
                second_colour: 0xffe7_4c3c,
                use_three_stop: true,
                peak_hold: true,
                peak_hold_ms: 650,
                ..base
            },
        },
        Preset {
            name: "Minimal Dots".into(),
            built_in: true,
            settings: Settings {
                style: Style::Dots,
                colour_mode: ColourMode::ThemeAccent,
                gradient_mode: GradientMode::None,
                bar_count: 32,
                corner_radius: 1.0,
                idle_style: IdleStyle::Dots,
                peak_hold: false,
                ..base
            },
        },
    ]
}

fn serialize_custom_presets(presets: &[Preset]) -> String {
    let list: Vec<serde_json::Value> = presets
        .iter()
        .map(|p| {
            let s = &p.settings;
            serde_json::json!({
                "name": p.name,
                "style": s.style.number(),
                "bar_count": s.bar_count,
                "bar_gap": s.bar_gap,
                "corner_radius": s.corner_radius,
                "peak_hold": s.peak_hold,
                "peak_hold_ms": s.peak_hold_ms,
                "peak_fall_speed": s.peak_fall_speed,
                "symmetry": s.symmetry.number(),
                "idle_style": s.idle_style.number(),
                "waveform_smooth": s.waveform_smooth,
                "glow": s.glow,
                "opacity": s.opacity,
                "strip_height": s.strip_height,
                "backdrop_opacity": s.backdrop_opacity,
                "colour_mode": s.colour_mode.number(),
                "gradient_mode": s.gradient_mode.number(),
                "custom_colour": colour_name(s.custom_colour),
                "mid_colour": colour_name(s.mid_colour),
                "second_colour": colour_name(s.second_colour),
                "use_three_stop": s.use_three_stop,
                "vertical_fade": s.vertical_fade,
                "enforce_contrast": s.enforce_contrast,
                "sensitivity_db": s.sensitivity_db,
                "frequency_tilt_db": s.frequency_tilt_db,
                "attack_ms": s.attack_ms,
                "release_ms": s.release_ms,
                "sync_offset_ms": s.sync_offset_ms,
                "high_refresh": s.high_refresh,
            })
        })
        .collect();
    serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_owned())
}

fn deserialize_custom_presets(
    raw: &str,
    parse_colour: &dyn Fn(&str) -> Option<u32>,
) -> Vec<Preset> {
    let Ok(serde_json::Value::Array(items)) = serde_json::from_str::<serde_json::Value>(raw) else {
        return Vec::new();
    };
    let defaults = Settings::default();
    let mut out = Vec::new();
    for item in items {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let Some(name) = obj.get("name").and_then(|v| v.as_str()) else {
            continue;
        };
        let trimmed = name.trim();
        if trimmed.is_empty() {
            continue;
        }
        let get_i32 = |k: &str, d: i32| obj.get(k).and_then(|v| v.as_i64()).map_or(d, |v| v as i32);
        let get_u32 = |k: &str, d: u32| obj.get(k).and_then(|v| v.as_u64()).map_or(d, |v| v as u32);
        let get_f32 = |k: &str, d: f32| obj.get(k).and_then(|v| v.as_f64()).map_or(d, |v| v as f32);
        let get_bool = |k: &str, d: bool| obj.get(k).and_then(|v| v.as_bool()).unwrap_or(d);
        let get_colour = |k: &str, d: u32| {
            obj.get(k)
                .and_then(|v| v.as_str())
                .and_then(parse_colour)
                .unwrap_or(d)
        };

        let settings = Settings {
            style: Style::from_number(get_i32("style", defaults.style.number()))
                .unwrap_or(defaults.style),
            bar_count: get_u32("bar_count", defaults.bar_count),
            bar_gap: get_f32("bar_gap", defaults.bar_gap),
            corner_radius: get_f32("corner_radius", defaults.corner_radius),
            peak_hold: get_bool("peak_hold", defaults.peak_hold),
            peak_hold_ms: get_u32("peak_hold_ms", defaults.peak_hold_ms),
            peak_fall_speed: get_f32("peak_fall_speed", defaults.peak_fall_speed),
            symmetry: Symmetry::from_number(get_i32("symmetry", defaults.symmetry.number()))
                .unwrap_or(defaults.symmetry),
            idle_style: IdleStyle::from_number(get_i32("idle_style", defaults.idle_style.number()))
                .unwrap_or(defaults.idle_style),
            waveform_smooth: get_bool("waveform_smooth", defaults.waveform_smooth),
            glow: get_bool("glow", defaults.glow),
            opacity: get_f32("opacity", defaults.opacity),
            strip_height: get_u32("strip_height", defaults.strip_height),
            backdrop_opacity: get_f32("backdrop_opacity", defaults.backdrop_opacity),
            colour_mode: ColourMode::from_number(get_i32(
                "colour_mode",
                defaults.colour_mode.number(),
            ))
            .unwrap_or(defaults.colour_mode),
            gradient_mode: GradientMode::from_number(get_i32(
                "gradient_mode",
                defaults.gradient_mode.number(),
            ))
            .unwrap_or(defaults.gradient_mode),
            custom_colour: get_colour("custom_colour", defaults.custom_colour),
            mid_colour: get_colour("mid_colour", defaults.mid_colour),
            second_colour: get_colour("second_colour", defaults.second_colour),
            use_three_stop: get_bool("use_three_stop", defaults.use_three_stop),
            vertical_fade: get_bool("vertical_fade", defaults.vertical_fade),
            enforce_contrast: get_bool("enforce_contrast", defaults.enforce_contrast),
            sensitivity_db: get_f32("sensitivity_db", defaults.sensitivity_db),
            frequency_tilt_db: get_f32("frequency_tilt_db", defaults.frequency_tilt_db),
            attack_ms: get_u32("attack_ms", defaults.attack_ms),
            release_ms: get_u32("release_ms", defaults.release_ms),
            sync_offset_ms: get_u32("sync_offset_ms", defaults.sync_offset_ms),
            high_refresh: get_bool("high_refresh", defaults.high_refresh),
            ..defaults
        }
        .clamped();

        out.push(Preset {
            name: trimmed.to_owned(),
            built_in: false,
            settings,
        });
    }
    out
}

/// Side effects the Qt bridge must execute in order after a state transition.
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
    /// Emit `changed`: a setting or preset list changed.
    Changed,
    /// Emit `watchingChanged`.
    WatchingChanged,
    /// Emit `reducedMotionChanged`.
    ReducedMotionChanged,
    /// Emit `frameChanged`: the data of the picture changed.
    FrameChanged,
}

pub type Effects = Vec<Effect>;

struct Pending {
    frame: AnalysisFrame,
    arrived_ms: i64,
}

/// State machine for the visualiser controller.
pub struct Visualiser {
    settings: Settings,
    custom_presets: Vec<Preset>,
    watchers: u32,
    legacy_watching: bool,
    preview_watchers: u32,
    reduced_motion: bool,
    playing: bool,
    filter: bool,
    timer_active: bool,
    last_tick_ms: i64,
    last_poll_ms: i64,
    phase_secs: f64,
    pending: VecDeque<Pending>,
    last_arrived: Option<AnalysisFrame>,
    active_frame: Option<AnalysisFrame>,
    bars: BarLevels,
    waveform: WaveformHistory,
}

impl Default for Visualiser {
    fn default() -> Self {
        Self::with_settings(Settings::default())
    }
}

impl Visualiser {
    pub fn with_settings(settings: Settings) -> Self {
        let settings = settings.clamped();
        let mut bars = BarLevels::new();
        bars.set_config(settings.bar_levels_config());
        Self {
            settings,
            custom_presets: Vec::new(),
            watchers: 0,
            legacy_watching: false,
            preview_watchers: 0,
            reduced_motion: false,
            playing: false,
            filter: false,
            timer_active: false,
            last_tick_ms: 0,
            last_poll_ms: 0,
            phase_secs: 0.0,
            pending: VecDeque::new(),
            last_arrived: None,
            active_frame: None,
            bars,
            waveform: WaveformHistory::new(),
        }
    }

    /// Load settings and custom presets from `store`. Invalid values fall back to safe defaults.
    pub fn load(store: &dyn SettingsStore, parse_colour: &dyn Fn(&str) -> Option<u32>) -> Self {
        let defaults = Settings::default();
        let colour = |key: &str, fallback: u32| {
            parse_colour(&store.read_text(key, &colour_name(fallback))).unwrap_or(fallback)
        };
        let style_num = store.read_int(STYLE_KEY, defaults.style.number());
        let style = Style::from_number(style_num.clamp(0, STYLE_COUNT - 1)).unwrap_or(Style::Bars);

        let colour_mode_num = store
            .read_int(COLOUR_MODE_KEY, defaults.colour_mode.number())
            .clamp(0, COLOUR_MODE_COUNT - 1);
        let mut colour_mode =
            ColourMode::from_number(colour_mode_num).unwrap_or(ColourMode::ThemeAccent);

        // Read gradient mode; fall back to legacy boolean `Gradient` key when `GradientMode` is absent (-1).
        let raw_gradient_mode = store.read_int(GRADIENT_MODE_KEY, -1);
        let gradient_mode = if raw_gradient_mode >= 0 {
            GradientMode::from_number(raw_gradient_mode.clamp(0, GRADIENT_MODE_COUNT - 1))
                .unwrap_or(GradientMode::None)
        } else if store.read_bool(GRADIENT_KEY, false) {
            if colour_mode == ColourMode::CustomSolid {
                colour_mode = ColourMode::CustomGradient;
            }
            GradientMode::Vertical
        } else {
            GradientMode::None
        };

        let symmetry = Symmetry::from_number(
            store
                .read_int(SYMMETRY_KEY, defaults.symmetry.number())
                .clamp(0, Symmetry::COUNT - 1),
        )
        .unwrap_or(Symmetry::None);
        let idle_style = IdleStyle::from_number(
            store
                .read_int(IDLE_STYLE_KEY, defaults.idle_style.number())
                .clamp(0, IDLE_STYLE_COUNT - 1),
        )
        .unwrap_or(IdleStyle::Baseline);

        let settings = Settings {
            enabled: store.read_bool(ENABLED_KEY, defaults.enabled),
            style,
            show_in_side_panel: store
                .read_bool(SHOW_IN_SIDE_PANEL_KEY, defaults.show_in_side_panel),
            show_in_bottom_bar_backdrop: store.read_bool(
                SHOW_IN_BOTTOM_BAR_BACKDROP_KEY,
                defaults.show_in_bottom_bar_backdrop,
            ),
            show_in_bottom_bar_strip: store.read_bool(
                SHOW_IN_BOTTOM_BAR_STRIP_KEY,
                defaults.show_in_bottom_bar_strip,
            ),
            show_in_now_playing: store
                .read_bool(SHOW_IN_NOW_PLAYING_KEY, defaults.show_in_now_playing),
            show_in_mini_player: store
                .read_bool(SHOW_IN_MINI_PLAYER_KEY, defaults.show_in_mini_player),
            backdrop_opacity: store
                .read_double(BACKDROP_OPACITY_KEY, f64::from(defaults.backdrop_opacity))
                as f32,
            bar_count: store
                .read_int(BAR_COUNT_KEY, defaults.bar_count as i32)
                .max(0) as u32,
            bar_gap: store.read_double(BAR_GAP_KEY, f64::from(defaults.bar_gap)) as f32,
            corner_radius: store.read_double(CORNER_RADIUS_KEY, f64::from(defaults.corner_radius))
                as f32,
            peak_hold: store.read_bool(PEAK_HOLD_KEY, defaults.peak_hold),
            peak_hold_ms: store
                .read_int(PEAK_HOLD_MS_KEY, defaults.peak_hold_ms as i32)
                .max(0) as u32,
            peak_fall_speed: store
                .read_double(PEAK_FALL_SPEED_KEY, f64::from(defaults.peak_fall_speed))
                as f32,
            symmetry,
            idle_style,
            waveform_smooth: store.read_bool(WAVEFORM_SMOOTH_KEY, defaults.waveform_smooth),
            glow: store.read_bool(GLOW_KEY, defaults.glow),
            opacity: store.read_double(OPACITY_KEY, f64::from(defaults.opacity)) as f32,
            strip_height: store
                .read_int(STRIP_HEIGHT_KEY, defaults.strip_height as i32)
                .max(0) as u32,
            colour_mode,
            gradient_mode,
            custom_colour: colour(CUSTOM_COLOUR_KEY, DEFAULT_CUSTOM_COLOUR),
            mid_colour: colour(MID_COLOUR_KEY, DEFAULT_MID_COLOUR),
            second_colour: colour(SECOND_COLOUR_KEY, DEFAULT_SECOND_COLOUR),
            use_three_stop: store.read_bool(USE_THREE_STOP_KEY, defaults.use_three_stop),
            vertical_fade: store.read_bool(VERTICAL_FADE_KEY, defaults.vertical_fade),
            enforce_contrast: store.read_bool(ENFORCE_CONTRAST_KEY, defaults.enforce_contrast),
            sensitivity_db: store
                .read_double(SENSITIVITY_DB_KEY, f64::from(defaults.sensitivity_db))
                as f32,
            frequency_tilt_db: store
                .read_double(FREQUENCY_TILT_DB_KEY, f64::from(defaults.frequency_tilt_db))
                as f32,
            attack_ms: store
                .read_int(ATTACK_MS_KEY, defaults.attack_ms as i32)
                .max(0) as u32,
            release_ms: store
                .read_int(RELEASE_MS_KEY, defaults.release_ms as i32)
                .max(0) as u32,
            sync_offset_ms: store
                .read_int(SYNC_OFFSET_MS_KEY, defaults.sync_offset_ms as i32)
                .max(0) as u32,
            high_refresh: store.read_bool(HIGH_REFRESH_KEY, defaults.high_refresh),
        };

        let mut vis = Self::with_settings(settings);
        let raw_presets = store.read_text(CUSTOM_PRESETS_KEY, "");
        if !raw_presets.is_empty() {
            vis.custom_presets = deserialize_custom_presets(&raw_presets, parse_colour);
        }
        vis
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
        self.watchers > 0 || self.legacy_watching
    }

    pub fn watcher_count(&self) -> u32 {
        self.watchers + u32::from(self.legacy_watching)
    }

    pub fn preview_active(&self) -> bool {
        self.preview_watchers > 0
    }

    pub fn reduced_motion(&self) -> bool {
        self.reduced_motion
    }

    pub fn filter_active(&self) -> bool {
        self.filter
    }

    pub fn running(&self) -> bool {
        self.timer_active
    }

    pub fn phase_secs(&self) -> f64 {
        self.phase_secs
    }

    pub fn interval_ms(&self) -> u64 {
        if self.reduced_motion {
            REDUCED_INTERVAL_MS
        } else if self.settings.high_refresh {
            INTERVAL_60HZ_MS
        } else {
            INTERVAL_30HZ_MS
        }
    }

    pub fn bars(&self) -> &BarLevels {
        &self.bars
    }

    pub fn waveform(&self) -> &WaveformHistory {
        &self.waveform
    }

    pub fn columns(&self) -> Vec<WaveformColumn> {
        self.waveform.columns()
    }

    /// All presets: built-ins followed by user custom presets.
    pub fn presets(&self) -> Vec<Preset> {
        let mut all = built_in_presets();
        all.extend(self.custom_presets.iter().cloned());
        all
    }

    pub fn preset_names(&self) -> Vec<String> {
        self.presets().into_iter().map(|p| p.name).collect()
    }

    pub fn custom_preset_names(&self) -> Vec<String> {
        self.custom_presets.iter().map(|p| p.name.clone()).collect()
    }

    fn store(&self, store: &mut dyn SettingsStore) {
        let s = &self.settings;
        store.write_bool(ENABLED_KEY, s.enabled);
        store.write_int(STYLE_KEY, s.style.number());
        store.write_int(COLOUR_MODE_KEY, s.colour_mode.number());
        store.write_text(CUSTOM_COLOUR_KEY, &colour_name(s.custom_colour));
        store.write_bool(GRADIENT_KEY, s.gradient());
        store.write_text(SECOND_COLOUR_KEY, &colour_name(s.second_colour));

        store.write_bool(SHOW_IN_SIDE_PANEL_KEY, s.show_in_side_panel);
        store.write_bool(
            SHOW_IN_BOTTOM_BAR_BACKDROP_KEY,
            s.show_in_bottom_bar_backdrop,
        );
        store.write_bool(SHOW_IN_BOTTOM_BAR_STRIP_KEY, s.show_in_bottom_bar_strip);
        store.write_bool(SHOW_IN_NOW_PLAYING_KEY, s.show_in_now_playing);
        store.write_bool(SHOW_IN_MINI_PLAYER_KEY, s.show_in_mini_player);
        store.write_double(BACKDROP_OPACITY_KEY, f64::from(s.backdrop_opacity));

        store.write_int(BAR_COUNT_KEY, s.bar_count as i32);
        store.write_double(BAR_GAP_KEY, f64::from(s.bar_gap));
        store.write_double(CORNER_RADIUS_KEY, f64::from(s.corner_radius));
        store.write_bool(PEAK_HOLD_KEY, s.peak_hold);
        store.write_int(PEAK_HOLD_MS_KEY, s.peak_hold_ms as i32);
        store.write_double(PEAK_FALL_SPEED_KEY, f64::from(s.peak_fall_speed));
        store.write_int(SYMMETRY_KEY, s.symmetry.number());
        store.write_int(IDLE_STYLE_KEY, s.idle_style.number());
        store.write_bool(WAVEFORM_SMOOTH_KEY, s.waveform_smooth);
        store.write_bool(GLOW_KEY, s.glow);
        store.write_double(OPACITY_KEY, f64::from(s.opacity));
        store.write_int(STRIP_HEIGHT_KEY, s.strip_height as i32);

        store.write_int(GRADIENT_MODE_KEY, s.gradient_mode.number());
        store.write_text(MID_COLOUR_KEY, &colour_name(s.mid_colour));
        store.write_bool(USE_THREE_STOP_KEY, s.use_three_stop);
        store.write_bool(VERTICAL_FADE_KEY, s.vertical_fade);
        store.write_bool(ENFORCE_CONTRAST_KEY, s.enforce_contrast);

        store.write_double(SENSITIVITY_DB_KEY, f64::from(s.sensitivity_db));
        store.write_double(FREQUENCY_TILT_DB_KEY, f64::from(s.frequency_tilt_db));
        store.write_int(ATTACK_MS_KEY, s.attack_ms as i32);
        store.write_int(RELEASE_MS_KEY, s.release_ms as i32);
        store.write_int(SYNC_OFFSET_MS_KEY, s.sync_offset_ms as i32);
        store.write_bool(HIGH_REFRESH_KEY, s.high_refresh);

        store.write_text(
            CUSTOM_PRESETS_KEY,
            &serialize_custom_presets(&self.custom_presets),
        );
        store.sync();
    }

    fn sync_bar_config(&mut self) {
        self.bars.set_config(self.settings.bar_levels_config());
    }

    fn commit_visual_change(&mut self, store: &mut dyn SettingsStore) -> Effects {
        self.sync_bar_config();
        self.store(store);
        vec![Effect::Changed, Effect::FrameChanged]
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

    pub fn set_style(&mut self, store: &mut dyn SettingsStore, style: i32) -> Effects {
        let Some(style) = Style::from_number(style) else {
            return Effects::new();
        };
        if style == self.settings.style {
            return Effects::new();
        }
        self.settings.style = style;
        self.commit_visual_change(store)
    }

    pub fn next_style(&mut self, store: &mut dyn SettingsStore) -> Effects {
        self.set_style(store, (self.settings.style.number() + 1) % STYLE_COUNT)
    }

    pub fn set_colour_mode(&mut self, store: &mut dyn SettingsStore, mode: i32) -> Effects {
        let mode = ColourMode::from_number(mode.clamp(0, COLOUR_MODE_COUNT - 1))
            .unwrap_or(ColourMode::ThemeAccent);
        if self.settings.colour_mode == mode {
            return Effects::new();
        }
        self.settings.colour_mode = mode;
        self.commit_visual_change(store)
    }

    pub fn set_gradient_mode(&mut self, store: &mut dyn SettingsStore, mode: i32) -> Effects {
        let mode = GradientMode::from_number(mode.clamp(0, GRADIENT_MODE_COUNT - 1))
            .unwrap_or(GradientMode::None);
        if self.settings.gradient_mode == mode {
            return Effects::new();
        }
        self.settings.gradient_mode = mode;
        self.commit_visual_change(store)
    }

    /// Legacy boolean setter for gradient: `true` selects `Vertical`, `false` selects `None`.
    pub fn set_gradient(&mut self, store: &mut dyn SettingsStore, gradient: bool) -> Effects {
        let target = if gradient {
            if self.settings.gradient_mode == GradientMode::None {
                GradientMode::Vertical
            } else {
                self.settings.gradient_mode
            }
        } else {
            GradientMode::None
        };
        if self.settings.gradient_mode == target {
            return Effects::new();
        }
        self.settings.gradient_mode = target;
        self.commit_visual_change(store)
    }

    pub fn set_custom_colour(
        &mut self,
        store: &mut dyn SettingsStore,
        colour: Option<u32>,
    ) -> Effects {
        match colour {
            Some(colour) if colour != self.settings.custom_colour => {
                self.settings.custom_colour = colour;
                self.commit_visual_change(store)
            }
            _ => Effects::new(),
        }
    }

    pub fn set_mid_colour(
        &mut self,
        store: &mut dyn SettingsStore,
        colour: Option<u32>,
    ) -> Effects {
        match colour {
            Some(colour) if colour != self.settings.mid_colour => {
                self.settings.mid_colour = colour;
                self.commit_visual_change(store)
            }
            _ => Effects::new(),
        }
    }

    pub fn set_second_colour(
        &mut self,
        store: &mut dyn SettingsStore,
        colour: Option<u32>,
    ) -> Effects {
        match colour {
            Some(colour) if colour != self.settings.second_colour => {
                self.settings.second_colour = colour;
                self.commit_visual_change(store)
            }
            _ => Effects::new(),
        }
    }

    pub fn set_use_three_stop(&mut self, store: &mut dyn SettingsStore, value: bool) -> Effects {
        if self.settings.use_three_stop == value {
            return Effects::new();
        }
        self.settings.use_three_stop = value;
        self.commit_visual_change(store)
    }

    pub fn set_vertical_fade(&mut self, store: &mut dyn SettingsStore, value: bool) -> Effects {
        if self.settings.vertical_fade == value {
            return Effects::new();
        }
        self.settings.vertical_fade = value;
        self.commit_visual_change(store)
    }

    pub fn set_enforce_contrast(&mut self, store: &mut dyn SettingsStore, value: bool) -> Effects {
        if self.settings.enforce_contrast == value {
            return Effects::new();
        }
        self.settings.enforce_contrast = value;
        self.commit_visual_change(store)
    }

    // Placement setters
    pub fn set_show_in_side_panel(
        &mut self,
        store: &mut dyn SettingsStore,
        value: bool,
    ) -> Effects {
        if self.settings.show_in_side_panel == value {
            return Effects::new();
        }
        self.settings.show_in_side_panel = value;
        self.store(store);
        vec![Effect::Changed]
    }

    pub fn set_show_in_bottom_bar_backdrop(
        &mut self,
        store: &mut dyn SettingsStore,
        value: bool,
    ) -> Effects {
        if self.settings.show_in_bottom_bar_backdrop == value {
            return Effects::new();
        }
        self.settings.show_in_bottom_bar_backdrop = value;
        self.store(store);
        vec![Effect::Changed]
    }

    pub fn set_show_in_bottom_bar_strip(
        &mut self,
        store: &mut dyn SettingsStore,
        value: bool,
    ) -> Effects {
        if self.settings.show_in_bottom_bar_strip == value {
            return Effects::new();
        }
        self.settings.show_in_bottom_bar_strip = value;
        self.store(store);
        vec![Effect::Changed]
    }

    pub fn set_show_in_now_playing(
        &mut self,
        store: &mut dyn SettingsStore,
        value: bool,
    ) -> Effects {
        if self.settings.show_in_now_playing == value {
            return Effects::new();
        }
        self.settings.show_in_now_playing = value;
        self.store(store);
        vec![Effect::Changed]
    }

    pub fn set_show_in_mini_player(
        &mut self,
        store: &mut dyn SettingsStore,
        value: bool,
    ) -> Effects {
        if self.settings.show_in_mini_player == value {
            return Effects::new();
        }
        self.settings.show_in_mini_player = value;
        self.store(store);
        vec![Effect::Changed]
    }

    pub fn set_backdrop_opacity(&mut self, store: &mut dyn SettingsStore, value: f32) -> Effects {
        let value = value.clamp(0.05, 0.8);
        if (self.settings.backdrop_opacity - value).abs() < 1e-4 {
            return Effects::new();
        }
        self.settings.backdrop_opacity = value;
        self.commit_visual_change(store)
    }

    // Shape setters
    pub fn set_bar_count(&mut self, store: &mut dyn SettingsStore, value: u32) -> Effects {
        let value = clamp_bar_count(value);
        if self.settings.bar_count == value {
            return Effects::new();
        }
        self.settings.bar_count = value;
        self.commit_visual_change(store)
    }

    pub fn set_bar_gap(&mut self, store: &mut dyn SettingsStore, value: f32) -> Effects {
        let value = value.clamp(0.0, 0.6);
        if (self.settings.bar_gap - value).abs() < 1e-4 {
            return Effects::new();
        }
        self.settings.bar_gap = value;
        self.commit_visual_change(store)
    }

    pub fn set_corner_radius(&mut self, store: &mut dyn SettingsStore, value: f32) -> Effects {
        let value = value.clamp(0.0, 1.0);
        if (self.settings.corner_radius - value).abs() < 1e-4 {
            return Effects::new();
        }
        self.settings.corner_radius = value;
        self.commit_visual_change(store)
    }

    pub fn set_peak_hold(&mut self, store: &mut dyn SettingsStore, value: bool) -> Effects {
        if self.settings.peak_hold == value {
            return Effects::new();
        }
        self.settings.peak_hold = value;
        self.commit_visual_change(store)
    }

    pub fn set_peak_hold_ms(&mut self, store: &mut dyn SettingsStore, value: u32) -> Effects {
        let value = value.clamp(100, 2000);
        if self.settings.peak_hold_ms == value {
            return Effects::new();
        }
        self.settings.peak_hold_ms = value;
        self.commit_visual_change(store)
    }

    pub fn set_peak_fall_speed(&mut self, store: &mut dyn SettingsStore, value: f32) -> Effects {
        let value = value.clamp(0.2, 3.0);
        if (self.settings.peak_fall_speed - value).abs() < 1e-4 {
            return Effects::new();
        }
        self.settings.peak_fall_speed = value;
        self.commit_visual_change(store)
    }

    pub fn set_symmetry(&mut self, store: &mut dyn SettingsStore, value: i32) -> Effects {
        let symmetry =
            Symmetry::from_number(value.clamp(0, Symmetry::COUNT - 1)).unwrap_or(Symmetry::None);
        if self.settings.symmetry == symmetry {
            return Effects::new();
        }
        self.settings.symmetry = symmetry;
        self.commit_visual_change(store)
    }

    pub fn set_idle_style(&mut self, store: &mut dyn SettingsStore, value: i32) -> Effects {
        let idle = IdleStyle::from_number(value.clamp(0, IDLE_STYLE_COUNT - 1))
            .unwrap_or(IdleStyle::Baseline);
        if self.settings.idle_style == idle {
            return Effects::new();
        }
        self.settings.idle_style = idle;
        self.commit_visual_change(store)
    }

    pub fn set_waveform_smooth(&mut self, store: &mut dyn SettingsStore, value: bool) -> Effects {
        if self.settings.waveform_smooth == value {
            return Effects::new();
        }
        self.settings.waveform_smooth = value;
        self.commit_visual_change(store)
    }

    pub fn set_glow(&mut self, store: &mut dyn SettingsStore, value: bool) -> Effects {
        if self.settings.glow == value {
            return Effects::new();
        }
        self.settings.glow = value;
        self.commit_visual_change(store)
    }

    pub fn set_opacity(&mut self, store: &mut dyn SettingsStore, value: f32) -> Effects {
        let value = value.clamp(0.1, 1.0);
        if (self.settings.opacity - value).abs() < 1e-4 {
            return Effects::new();
        }
        self.settings.opacity = value;
        self.commit_visual_change(store)
    }

    pub fn set_strip_height(&mut self, store: &mut dyn SettingsStore, value: u32) -> Effects {
        let value = value.clamp(18, 96);
        if self.settings.strip_height == value {
            return Effects::new();
        }
        self.settings.strip_height = value;
        self.store(store);
        vec![Effect::Changed]
    }

    // Audio & Motion setters
    pub fn set_sensitivity_db(&mut self, store: &mut dyn SettingsStore, value: f32) -> Effects {
        let value = value.clamp(-12.0, 12.0);
        if (self.settings.sensitivity_db - value).abs() < 1e-4 {
            return Effects::new();
        }
        self.settings.sensitivity_db = value;
        self.commit_visual_change(store)
    }

    pub fn set_frequency_tilt_db(&mut self, store: &mut dyn SettingsStore, value: f32) -> Effects {
        let value = value.clamp(-6.0, 12.0);
        if (self.settings.frequency_tilt_db - value).abs() < 1e-4 {
            return Effects::new();
        }
        self.settings.frequency_tilt_db = value;
        self.commit_visual_change(store)
    }

    pub fn set_attack_ms(&mut self, store: &mut dyn SettingsStore, value: u32) -> Effects {
        let value = value.clamp(5, 120);
        if self.settings.attack_ms == value {
            return Effects::new();
        }
        self.settings.attack_ms = value;
        self.commit_visual_change(store)
    }

    pub fn set_release_ms(&mut self, store: &mut dyn SettingsStore, value: u32) -> Effects {
        let value = value.clamp(60, 800);
        if self.settings.release_ms == value {
            return Effects::new();
        }
        self.settings.release_ms = value;
        self.commit_visual_change(store)
    }

    pub fn set_sync_offset_ms(&mut self, store: &mut dyn SettingsStore, value: u32) -> Effects {
        let value = value.clamp(0, 400);
        if self.settings.sync_offset_ms == value {
            return Effects::new();
        }
        self.settings.sync_offset_ms = value;
        self.store(store);
        vec![Effect::Changed]
    }

    pub fn set_high_refresh(&mut self, store: &mut dyn SettingsStore, value: bool) -> Effects {
        if self.settings.high_refresh == value {
            return Effects::new();
        }
        self.settings.high_refresh = value;
        self.store(store);
        vec![Effect::SetInterval(self.interval_ms()), Effect::Changed]
    }

    // Presets
    pub fn apply_preset(
        &mut self,
        store: &mut dyn SettingsStore,
        name: &str,
        _now_ms: i64,
    ) -> Effects {
        let Some(preset) = self.presets().into_iter().find(|p| p.name == name) else {
            return Effects::new();
        };
        let prev = self.settings;
        let mut next = preset.settings.clamped();
        // Preserve master enable switch and surface placements.
        next.enabled = prev.enabled;
        next.show_in_side_panel = prev.show_in_side_panel;
        next.show_in_bottom_bar_backdrop = prev.show_in_bottom_bar_backdrop;
        next.show_in_bottom_bar_strip = prev.show_in_bottom_bar_strip;
        next.show_in_now_playing = prev.show_in_now_playing;
        next.show_in_mini_player = prev.show_in_mini_player;
        self.settings = next;
        self.sync_bar_config();
        self.store(store);
        let mut effects = Vec::new();
        if prev.high_refresh != next.high_refresh {
            effects.push(Effect::SetInterval(self.interval_ms()));
        }
        effects.push(Effect::Changed);
        effects.push(Effect::FrameChanged);
        effects
    }

    pub fn save_custom_preset(&mut self, store: &mut dyn SettingsStore, name: &str) -> Effects {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Effects::new();
        }
        // Do not overwrite built-in preset names.
        if built_in_presets().iter().any(|p| p.name == trimmed) {
            return Effects::new();
        }
        let preset = Preset {
            name: trimmed.to_owned(),
            built_in: false,
            settings: self.settings,
        };
        if let Some(existing) = self.custom_presets.iter_mut().find(|p| p.name == trimmed) {
            *existing = preset;
        } else {
            self.custom_presets.push(preset);
        }
        self.store(store);
        vec![Effect::Changed]
    }

    pub fn delete_custom_preset(&mut self, store: &mut dyn SettingsStore, name: &str) -> Effects {
        let before = self.custom_presets.len();
        self.custom_presets.retain(|p| p.name != name);
        if self.custom_presets.len() == before {
            return Effects::new();
        }
        self.store(store);
        vec![Effect::Changed]
    }

    // Watchers
    /// Refcounted watcher registration for a visible visualiser surface.
    pub fn add_watcher(&mut self, now_ms: i64) -> Effects {
        let was_watching = self.watching();
        self.watchers = self.watchers.saturating_add(1);
        let mut effects = self.refresh(now_ms);
        if !was_watching && self.watching() {
            effects.push(Effect::WatchingChanged);
        }
        effects
    }

    /// Refcounted watcher removal when a visualiser surface hides or is destroyed.
    pub fn remove_watcher(&mut self, now_ms: i64) -> Effects {
        if self.watchers == 0 {
            return Effects::new();
        }
        let was_watching = self.watching();
        self.watchers -= 1;
        let mut effects = self.refresh(now_ms);
        if was_watching && !self.watching() {
            effects.push(Effect::WatchingChanged);
        }
        effects
    }

    /// Legacy boolean setter for `watching` (kept for backward compatibility with existing QML/tests).
    pub fn set_watching(&mut self, watching: bool, now_ms: i64) -> Effects {
        if self.legacy_watching == watching {
            return Effects::new();
        }
        let was_watching = self.watching();
        self.legacy_watching = watching;
        let mut effects = self.refresh(now_ms);
        if was_watching != self.watching() {
            effects.push(Effect::WatchingChanged);
        }
        effects
    }

    /// Register a settings live-preview surface. Drives synthetic demo animation when paused.
    pub fn add_preview_watcher(&mut self, now_ms: i64) -> Effects {
        self.preview_watchers = self.preview_watchers.saturating_add(1);
        self.refresh(now_ms)
    }

    /// Unregister a settings live-preview surface.
    pub fn remove_preview_watcher(&mut self, now_ms: i64) -> Effects {
        if self.preview_watchers == 0 {
            return Effects::new();
        }
        self.preview_watchers -= 1;
        self.refresh(now_ms)
    }

    /// The system asks for less motion. The timer then runs at 4 Hz.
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

    /// Reset all style/colour/audio/placement settings to defaults, preserving `enabled` and custom presets.
    pub fn reset_to_defaults(&mut self, store: &mut dyn SettingsStore) -> Effects {
        let prev_high_refresh = self.settings.high_refresh;
        let defaults = Settings::default();
        self.settings = Settings {
            enabled: self.settings.enabled,
            ..defaults
        };
        self.sync_bar_config();
        self.store(store);
        let mut effects = Vec::new();
        if prev_high_refresh != self.settings.high_refresh {
            effects.push(Effect::SetInterval(self.interval_ms()));
        }
        effects.push(Effect::Changed);
        effects.push(Effect::FrameChanged);
        effects
    }

    /// Return `colour` adjusted to have at least 3:1 WCAG contrast against `background`.
    pub fn readable(colour: u32, background: u32) -> u32 {
        let adjusted = flutterplay_theme::with_contrast(
            0xff00_0000 | (colour & 0x00ff_ffff),
            0xff00_0000 | (background & 0x00ff_ffff),
            MINIMUM_CONTRAST,
        );
        (colour & 0xff00_0000) | (adjusted & 0x00ff_ffff)
    }

    /// The state of playback changed.
    pub fn set_playing(&mut self, playing: bool, now_ms: i64) -> Effects {
        if self.playing == playing {
            return Effects::new();
        }
        self.playing = playing;
        self.refresh(now_ms)
    }

    /// Reconcile mpv analysis filter and animation timer with current state.
    fn refresh(&mut self, now_ms: i64) -> Effects {
        let mut effects = Effects::new();
        let any_surface = self.watching() || self.preview_watchers > 0;
        let measure = self.settings.enabled && any_surface;
        if self.filter != measure {
            self.filter = measure;
            effects.push(Effect::SetAnalysis(measure));
        }

        let demo_active = self.preview_watchers > 0 && (!self.playing || !self.settings.enabled);
        let picture = !self.bars.is_silent() || !self.waveform.is_silent();

        if !measure && !demo_active {
            self.pending.clear();
            self.last_arrived = None;
            self.active_frame = None;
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
            self.active_frame = None;
        }
        if (self.playing || demo_active || picture) && !self.timer_active {
            self.start_timer(now_ms, &mut effects);
        }
        effects
    }

    fn start_timer(&mut self, now_ms: i64, effects: &mut Effects) {
        self.last_tick_ms = now_ms;
        self.last_poll_ms = now_ms - ANALYSIS_POLL_INTERVAL_MS;
        self.timer_active = true;
        effects.push(Effect::StartTimer);
    }

    fn stop_timer(&mut self, effects: &mut Effects) {
        if self.timer_active {
            self.timer_active = false;
            effects.push(Effect::StopTimer);
        }
    }

    /// Queue a newly arrived analysis frame for `sync_offset_ms` display delay.
    pub fn on_analysis(&mut self, frame: AnalysisFrame, now_ms: i64) {
        let any_surface = self.watching() || self.preview_watchers > 0;
        if !self.settings.enabled || !any_surface || self.last_arrived == Some(frame) {
            return;
        }
        self.last_arrived = Some(frame);
        self.pending.push_back(Pending {
            frame,
            arrived_ms: now_ms,
        });
    }

    /// Advance one animation tick.
    pub fn tick(&mut self, now_ms: i64) -> Effects {
        let seconds =
            ((now_ms - self.last_tick_ms) as f64 / 1000.0).clamp(0.0, LONGEST_STEP_SECONDS);
        self.last_tick_ms = now_ms;
        self.phase_secs += seconds;

        let demo_active = self.preview_watchers > 0 && (!self.playing || !self.settings.enabled);
        if demo_active {
            let frame = demo_frame(self.phase_secs);
            self.bars.update(&frame, seconds);
            self.waveform.push(frame.minimum, frame.maximum);
            return vec![Effect::FrameChanged];
        }

        if !self.playing {
            return self.fall(seconds);
        }

        let mut effects = Vec::new();
        // Decouple mpv polling (~30 Hz) from display tick (up to 60 Hz).
        if now_ms - self.last_poll_ms >= ANALYSIS_POLL_INTERVAL_MS {
            self.last_poll_ms = now_ms;
            effects.push(Effect::RequestAnalysis);
        }

        let delay = i64::from(self.settings.sync_offset_ms);
        let mut ready = None;
        while self
            .pending
            .front()
            .is_some_and(|front| now_ms - front.arrived_ms >= delay)
        {
            ready = self.pending.pop_front().map(|pending| pending.frame);
        }

        if let Some(frame) = ready {
            self.active_frame = Some(frame);
            effects.extend(self.apply_frame(&frame, seconds, now_ms));
        } else if let Some(frame) = self.active_frame {
            // Intermediate 60 Hz interpolation step between mpv frames.
            self.bars.update(&frame, seconds);
            effects.push(Effect::FrameChanged);
        }
        effects
    }

    fn fall(&mut self, seconds: f64) -> Effects {
        self.bars.fall(seconds);
        self.waveform.push_silence();
        let mut effects = vec![Effect::FrameChanged];
        if self.bars.is_silent() && self.waveform.is_silent() {
            self.stop_timer(&mut effects);
        }
        effects
    }

    /// Apply one measurement immediately.
    pub fn apply_frame(&mut self, frame: &AnalysisFrame, seconds: f64, now_ms: i64) -> Effects {
        self.bars.update(frame, seconds);
        self.waveform.push(frame.minimum, frame.maximum);
        let mut effects = vec![Effect::FrameChanged];
        let any_surface = self.watching() || self.preview_watchers > 0;
        if self.settings.enabled && any_surface && !self.timer_active {
            self.start_timer(now_ms, &mut effects);
        }
        effects
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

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
        fn read_double(&self, key: &str, default: f64) -> f64 {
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
        fn write_double(&mut self, key: &str, value: f64) {
            self.values.insert(key.into(), format!("{value:.4}"));
        }
        fn write_text(&mut self, key: &str, value: &str) {
            self.values.insert(key.into(), value.into());
        }
        fn sync(&mut self) {
            self.syncs += 1;
        }
    }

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
        frame.left_db = -20.0;
        frame.right_db = -24.0;
        frame.minimum = -0.5;
        frame.maximum = 0.5;
        frame
    }

    fn fresh() -> (Visualiser, MemoryStore) {
        let store = MemoryStore::default();
        (Visualiser::load(&store, &parse), store)
    }

    #[test]
    fn defaults_are_sensible_and_off() {
        let (vis, _) = fresh();
        assert!(!vis.enabled());
        assert_eq!(vis.style(), Style::Bars);
        assert_eq!(vis.settings().colour_mode, ColourMode::ThemeAccent);
        assert_eq!(vis.settings().gradient_mode, GradientMode::None);
        assert!(!vis.settings().gradient());
        assert_eq!(vis.settings().custom_colour, DEFAULT_CUSTOM_COLOUR);
        assert!(vis.settings().show_in_side_panel);
        assert!(vis.settings().show_in_bottom_bar_backdrop);
        assert!(!vis.settings().show_in_bottom_bar_strip);
        assert!(vis.settings().high_refresh);
        assert_eq!(vis.interval_ms(), INTERVAL_60HZ_MS);
        assert!(!vis.watching());
        assert!(!vis.filter_active());
        assert!(!vis.running());
        assert!(vis.bars().is_silent());
    }

    #[test]
    fn settings_round_trip_through_store() {
        let (mut vis, mut store) = fresh();
        vis.set_enabled(&mut store, true, 0);
        vis.set_style(&mut store, Style::Circular.number());
        vis.set_colour_mode(&mut store, ColourMode::CustomGradient.number());
        vis.set_gradient_mode(&mut store, GradientMode::Radial.number());
        vis.set_custom_colour(&mut store, Some(0xff12_3456));
        vis.set_mid_colour(&mut store, Some(0xff65_4321));
        vis.set_second_colour(&mut store, Some(0xffab_cdef));
        vis.set_use_three_stop(&mut store, true);
        vis.set_bar_count(&mut store, 48);
        vis.set_sensitivity_db(&mut store, 6.0);
        vis.set_high_refresh(&mut store, false);

        let again = Visualiser::load(&store, &parse);
        assert_eq!(again.settings(), vis.settings());
        assert_eq!(again.interval_ms(), INTERVAL_30HZ_MS);
        assert!(!again.watching());
    }

    #[test]
    fn legacy_kconfig_migrates_gradient_flag() {
        let mut store = MemoryStore::default();
        store.write_bool("Enabled", true);
        store.write_int("Style", 2);
        store.write_int("ColourMode", 1);
        store.write_bool("Gradient", true);
        let vis = Visualiser::load(&store, &parse);
        assert!(vis.enabled());
        assert_eq!(vis.style(), Style::MirroredBars);
        assert_eq!(vis.settings().colour_mode, ColourMode::CustomGradient);
        assert_eq!(vis.settings().gradient_mode, GradientMode::Vertical);
    }

    #[test]
    fn refcounted_watchers_do_not_clobber_each_other() {
        let (mut vis, mut store) = fresh();
        vis.set_enabled(&mut store, true, 0);

        let e1 = vis.add_watcher(0);
        assert!(e1.contains(&Effect::SetAnalysis(true)));
        assert!(e1.contains(&Effect::WatchingChanged));
        assert!(vis.watching());
        assert_eq!(vis.watcher_count(), 1);

        let e2 = vis.add_watcher(10);
        assert!(!e2.contains(&Effect::WatchingChanged));
        assert_eq!(vis.watcher_count(), 2);

        // Removing one watcher keeps watching active!
        let e3 = vis.remove_watcher(20);
        assert!(!e3.contains(&Effect::SetAnalysis(false)));
        assert!(!e3.contains(&Effect::WatchingChanged));
        assert!(vis.watching());
        assert!(vis.filter_active());

        // Removing the second watcher turns watching and filter off.
        let e4 = vis.remove_watcher(30);
        assert!(e4.contains(&Effect::SetAnalysis(false)));
        assert!(e4.contains(&Effect::WatchingChanged));
        assert!(!vis.watching());
        assert!(!vis.filter_active());
    }

    #[test]
    fn preview_watcher_drives_demo_frames_while_paused() {
        let (mut vis, _store) = fresh();
        let e = vis.add_preview_watcher(0);
        assert!(e.contains(&Effect::StartTimer));
        assert!(vis.running());
        assert!(!vis.filter_active()); // visualiser is disabled, so mpv filter stays off

        let t1 = vis.tick(16);
        assert_eq!(t1, vec![Effect::FrameChanged]);
        assert!(!vis.bars().is_silent());

        let e_end = vis.remove_preview_watcher(32);
        assert!(e_end.contains(&Effect::StopTimer));
        assert!(!vis.running());
        assert!(vis.bars().is_silent());
    }

    #[test]
    fn polling_is_decoupled_from_60hz_display_ticks() {
        let (mut vis, mut store) = fresh();
        vis.set_enabled(&mut store, true, 0);
        vis.add_watcher(0);
        vis.set_playing(true, 0);

        // Tick at 16ms: first poll fires.
        let e1 = vis.tick(16);
        assert!(e1.contains(&Effect::RequestAnalysis));

        // Tick at 32ms (16ms later): no RequestAnalysis yet (< 33ms).
        let e2 = vis.tick(32);
        assert!(!e2.contains(&Effect::RequestAnalysis));

        // Tick at 49ms (33ms after 16ms): next RequestAnalysis fires.
        let e3 = vis.tick(49);
        assert!(e3.contains(&Effect::RequestAnalysis));
    }

    #[test]
    fn presets_apply_save_persist_and_delete() {
        let (mut vis, mut store) = fresh();
        vis.set_enabled(&mut store, true, 0);
        assert_eq!(vis.presets().len(), 7);

        let e = vis.apply_preset(&mut store, "Retro LED", 0);
        assert!(e.contains(&Effect::Changed));
        assert!(vis.enabled()); // preserved
        assert_eq!(vis.style(), Style::SegmentedBars);
        assert!(vis.settings().use_three_stop);

        vis.set_bar_count(&mut store, 64);
        vis.save_custom_preset(&mut store, "My Custom");
        assert_eq!(vis.presets().len(), 8);

        let reloaded = Visualiser::load(&store, &parse);
        assert_eq!(reloaded.presets().len(), 8);
        assert_eq!(reloaded.custom_preset_names(), vec!["My Custom"]);

        vis.delete_custom_preset(&mut store, "My Custom");
        assert_eq!(vis.presets().len(), 7);
    }

    #[test]
    fn bars_fall_to_zero_after_playback_stops() {
        let (mut vis, mut store) = fresh();
        vis.set_enabled(&mut store, true, 0);
        vis.set_watching(true, 0);
        for _ in 0..20 {
            vis.apply_frame(&loud_frame(), 0.033, 0);
        }
        assert!(vis.bars().heights()[8] > 0.8);
        assert!(vis.running());
        let mut now = 0;
        while vis.running() {
            now += 16;
            vis.tick(now);
            assert!(now < 60_000, "bars did not fall to zero");
        }
        assert!(vis.bars().is_silent());
        assert!(vis.waveform().is_silent());
    }

    #[test]
    fn readable_colour_meets_contrast() {
        let background = 0xfffa_fafa;
        let yellow = 0xffff_eb3b;
        let adjusted = Visualiser::readable(yellow, background);
        assert!(flutterplay_theme::contrast_ratio(adjusted, background) >= 3.0);
        assert_eq!(Visualiser::readable(0x80ff_eb3b, background) >> 24, 0x80);
    }
}
