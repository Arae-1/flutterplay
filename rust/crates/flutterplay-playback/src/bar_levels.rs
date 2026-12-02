// SPDX-License-Identifier: GPL-3.0-or-later
//! Smoothed spectrum bar heights, peak hold, stereo VU levels, band resampling, and demo frame generation.

use flutterplay_platform::AnalysisFrame;

/// Symmetry remapping mode for spectrum bands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Symmetry {
    #[default]
    None = 0,
    CenterOut = 1,
    EdgesIn = 2,
    Reversed = 3,
}

impl Symmetry {
    pub const COUNT: i32 = 4;

    pub fn from_number(number: i32) -> Option<Self> {
        match number {
            0 => Some(Self::None),
            1 => Some(Self::CenterOut),
            2 => Some(Self::EdgesIn),
            3 => Some(Self::Reversed),
            _ => None,
        }
    }

    pub fn number(self) -> i32 {
        self as i32
    }
}

/// Configuration for [`BarLevels`] smoothing, sensitivity, tilt, and peak-hold behaviour.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarLevelsConfig {
    /// Gain offset applied to all bands and stereo levels in dB (`-12.0..=12.0`).
    pub sensitivity_db: f32,
    /// Spectral tilt in dB from lowest to highest band (`-6.0..=12.0`).
    pub frequency_tilt_db: f32,
    /// Attack time constant in seconds (`0.005..=0.12`).
    pub attack_secs: f32,
    /// Release time constant in seconds (`0.06..=0.8`).
    pub release_secs: f32,
    /// Duration in seconds a peak indicator holds before falling (`0.1..=2.0`).
    pub peak_hold_secs: f32,
    /// Fall speed of peak indicators in normalised units per second (`0.2..=3.0`).
    pub peak_fall_speed: f32,
}

impl BarLevelsConfig {
    pub const MIN_SENSITIVITY_DB: f32 = -12.0;
    pub const MAX_SENSITIVITY_DB: f32 = 12.0;
    pub const MIN_TILT_DB: f32 = -6.0;
    pub const MAX_TILT_DB: f32 = 12.0;
    pub const MIN_ATTACK_SECS: f32 = 0.005;
    pub const MAX_ATTACK_SECS: f32 = 0.12;
    pub const MIN_RELEASE_SECS: f32 = 0.06;
    pub const MAX_RELEASE_SECS: f32 = 0.8;
    pub const MIN_PEAK_HOLD_SECS: f32 = 0.1;
    pub const MAX_PEAK_HOLD_SECS: f32 = 2.0;
    pub const MIN_PEAK_FALL_SPEED: f32 = 0.2;
    pub const MAX_PEAK_FALL_SPEED: f32 = 3.0;

    /// Default configuration matching the original flat `BarLevels` response.
    pub const DEFAULT: Self = Self {
        sensitivity_db: 0.0,
        frequency_tilt_db: 0.0,
        attack_secs: BarLevels::ATTACK_SECONDS as f32,
        release_secs: BarLevels::RELEASE_SECONDS as f32,
        peak_hold_secs: 0.45,
        peak_fall_speed: 1.0,
    };

    /// Clamp all fields into their valid ranges.
    pub fn clamped(self) -> Self {
        Self {
            sensitivity_db: self
                .sensitivity_db
                .clamp(Self::MIN_SENSITIVITY_DB, Self::MAX_SENSITIVITY_DB),
            frequency_tilt_db: self
                .frequency_tilt_db
                .clamp(Self::MIN_TILT_DB, Self::MAX_TILT_DB),
            attack_secs: self
                .attack_secs
                .clamp(Self::MIN_ATTACK_SECS, Self::MAX_ATTACK_SECS),
            release_secs: self
                .release_secs
                .clamp(Self::MIN_RELEASE_SECS, Self::MAX_RELEASE_SECS),
            peak_hold_secs: self
                .peak_hold_secs
                .clamp(Self::MIN_PEAK_HOLD_SECS, Self::MAX_PEAK_HOLD_SECS),
            peak_fall_speed: self
                .peak_fall_speed
                .clamp(Self::MIN_PEAK_FALL_SPEED, Self::MAX_PEAK_FALL_SPEED),
        }
    }
}

impl Default for BarLevelsConfig {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Heights, peaks, and stereo VU levels of the visualiser. Values come from [`AnalysisFrame`].
#[derive(Debug, Clone, PartialEq)]
pub struct BarLevels {
    heights: [f32; Self::BARS],
    peaks: [f32; Self::BARS],
    peak_hold_timers: [f32; Self::BARS],
    left_level: f32,
    right_level: f32,
    left_peak: f32,
    right_peak: f32,
    left_peak_timer: f32,
    right_peak_timer: f32,
    config: BarLevelsConfig,
}

impl Default for BarLevels {
    fn default() -> Self {
        Self::new()
    }
}

impl BarLevels {
    /// Number of spectrum bars.
    pub const BARS: usize = AnalysisFrame::BANDS;
    /// Level in dB that maps to bar height `0.0`.
    pub const FLOOR_DB: f32 = -70.0;
    /// Level in dB that maps to bar height `1.0`.
    pub const CEILING_DB: f32 = -15.0;
    /// Default attack time constant in seconds.
    pub const ATTACK_SECONDS: f64 = 0.03;
    /// Default release time constant in seconds.
    pub const RELEASE_SECONDS: f64 = 0.22;
    /// Heights below this threshold snap to `0.0` when falling toward silence.
    pub const SNAP_TO_ZERO: f32 = 0.004;

    /// Create bar levels. All heights and peaks are `0.0`.
    pub const fn new() -> Self {
        Self {
            heights: [0.0; Self::BARS],
            peaks: [0.0; Self::BARS],
            peak_hold_timers: [0.0; Self::BARS],
            left_level: 0.0,
            right_level: 0.0,
            left_peak: 0.0,
            right_peak: 0.0,
            left_peak_timer: 0.0,
            right_peak_timer: 0.0,
            config: BarLevelsConfig::DEFAULT,
        }
    }

    /// Update the smoothing and sensitivity configuration.
    pub fn set_config(&mut self, config: BarLevelsConfig) {
        self.config = config.clamped();
    }

    /// Return the current configuration.
    pub fn config(&self) -> BarLevelsConfig {
        self.config
    }

    /// Map a decibel level to a height from `0.0` to `1.0`.
    ///
    /// Return `0.0` for `NaN`.
    pub fn height_from_db(db: f32) -> f32 {
        if db.is_nan() {
            return 0.0;
        }
        ((db - Self::FLOOR_DB) / (Self::CEILING_DB - Self::FLOOR_DB)).clamp(0.0, 1.0)
    }

    /// Update bar heights, peaks, and stereo levels from one analysis frame after `seconds` of elapsed time.
    pub fn update(&mut self, frame: &AnalysisFrame, seconds: f64) {
        let mut targets = [0.0_f32; Self::BARS];
        let denom = (Self::BARS.saturating_sub(1)).max(1) as f32;
        for (bar, target) in targets.iter_mut().enumerate() {
            let db = frame.band_db[bar];
            if db <= AnalysisFrame::SILENCE_DB + 0.5 || db.is_nan() {
                *target = 0.0;
            } else {
                let tilt = (bar as f32 / denom) * self.config.frequency_tilt_db;
                *target = Self::height_from_db(db + self.config.sensitivity_db + tilt);
            }
        }
        let left_target =
            if frame.left_db <= AnalysisFrame::SILENCE_DB + 0.5 || frame.left_db.is_nan() {
                0.0
            } else {
                Self::height_from_db(frame.left_db + self.config.sensitivity_db)
            };
        let right_target =
            if frame.right_db <= AnalysisFrame::SILENCE_DB + 0.5 || frame.right_db.is_nan() {
                0.0
            } else {
                Self::height_from_db(frame.right_db + self.config.sensitivity_db)
            };
        self.approach(&targets, left_target, right_target, seconds);
    }

    /// Decay bar heights, peaks, and stereo levels toward silence after `seconds` of elapsed time.
    pub fn fall(&mut self, seconds: f64) {
        let targets = [0.0_f32; Self::BARS];
        self.approach(&targets, 0.0, 0.0, seconds);
    }

    /// Set all bar heights, peaks, and stereo levels to `0.0`.
    pub fn reset(&mut self) {
        self.heights.fill(0.0);
        self.peaks.fill(0.0);
        self.peak_hold_timers.fill(0.0);
        self.left_level = 0.0;
        self.right_level = 0.0;
        self.left_peak = 0.0;
        self.right_peak = 0.0;
        self.left_peak_timer = 0.0;
        self.right_peak_timer = 0.0;
    }

    /// Return the current bar heights as a fixed-size array.
    pub fn heights(&self) -> &[f32; Self::BARS] {
        &self.heights
    }

    /// Return the current peak-hold levels as a fixed-size array.
    pub fn peaks(&self) -> &[f32; Self::BARS] {
        &self.peaks
    }

    /// Return the current bar heights as a `Vec<f32>`.
    pub fn height_list(&self) -> Vec<f32> {
        self.heights.to_vec()
    }

    /// Return the smoothed left stereo channel level (`0.0..=1.0`).
    pub fn left_level(&self) -> f32 {
        self.left_level
    }

    /// Return the smoothed right stereo channel level (`0.0..=1.0`).
    pub fn right_level(&self) -> f32 {
        self.right_level
    }

    /// Return the left stereo channel peak-hold level (`0.0..=1.0`).
    pub fn left_peak(&self) -> f32 {
        self.left_peak
    }

    /// Return the right stereo channel peak-hold level (`0.0..=1.0`).
    pub fn right_peak(&self) -> f32 {
        self.right_peak
    }

    /// Return `true` when all bar heights, peaks, and stereo levels equal `0.0`.
    pub fn is_silent(&self) -> bool {
        self.heights.iter().all(|&h| h == 0.0)
            && self.peaks.iter().all(|&p| p == 0.0)
            && self.left_level == 0.0
            && self.right_level == 0.0
            && self.left_peak == 0.0
            && self.right_peak == 0.0
    }

    fn approach(
        &mut self,
        targets: &[f32; Self::BARS],
        left_target: f32,
        right_target: f32,
        seconds: f64,
    ) {
        let dt = seconds.max(0.0);
        if dt == 0.0 {
            return;
        }
        let attack = (1.0 - (-dt / f64::from(self.config.attack_secs)).exp()) as f32;
        let release = (1.0 - (-dt / f64::from(self.config.release_secs)).exp()) as f32;
        let dt_f32 = dt as f32;
        let hold_secs = self.config.peak_hold_secs;
        let fall_speed = self.config.peak_fall_speed;

        for (bar, &target) in targets.iter().enumerate() {
            let height = &mut self.heights[bar];
            let factor = if target > *height { attack } else { release };
            *height += (target - *height) * factor;
            if *height < Self::SNAP_TO_ZERO && target == 0.0 {
                *height = 0.0;
            }
            update_peak(
                *height,
                &mut self.peaks[bar],
                &mut self.peak_hold_timers[bar],
                dt_f32,
                hold_secs,
                fall_speed,
            );
        }

        step_scalar(
            left_target,
            &mut self.left_level,
            &mut self.left_peak,
            &mut self.left_peak_timer,
            attack,
            release,
            dt_f32,
            hold_secs,
            fall_speed,
        );
        step_scalar(
            right_target,
            &mut self.right_level,
            &mut self.right_peak,
            &mut self.right_peak_timer,
            attack,
            release,
            dt_f32,
            hold_secs,
            fall_speed,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn step_scalar(
    target: f32,
    level: &mut f32,
    peak: &mut f32,
    timer: &mut f32,
    attack: f32,
    release: f32,
    dt: f32,
    hold_secs: f32,
    fall_speed: f32,
) {
    let factor = if target > *level { attack } else { release };
    *level += (target - *level) * factor;
    if *level < BarLevels::SNAP_TO_ZERO && target == 0.0 {
        *level = 0.0;
    }
    update_peak(*level, peak, timer, dt, hold_secs, fall_speed);
}

fn update_peak(
    level: f32,
    peak: &mut f32,
    timer: &mut f32,
    dt: f32,
    hold_secs: f32,
    fall_speed: f32,
) {
    if level >= *peak {
        *peak = level;
        *timer = hold_secs;
    } else if *timer > 0.0 {
        *timer = (*timer - dt).max(0.0);
    } else {
        *peak = (*peak - fall_speed * dt).max(level);
    }
    if *peak < BarLevels::SNAP_TO_ZERO && level == 0.0 {
        *peak = 0.0;
        *timer = 0.0;
    }
}

/// Resample a slice of spectrum band values to `target_count` bands.
///
/// Uses Catmull-Rom interpolation when upsampling (`target_count > src.len()` and `src.len() >= 4`),
/// and smooth linear/area sampling when downsampling. Output values are clamped to `0.0..=1.0`.
pub fn resample_bands(src: &[f32], target_count: usize) -> Vec<f32> {
    if target_count == 0 || src.is_empty() {
        return Vec::new();
    }
    if target_count == src.len() {
        return src.to_vec();
    }
    if src.len() == 1 {
        return vec![src[0].clamp(0.0, 1.0); target_count];
    }
    if target_count == 1 {
        let sum: f32 = src.iter().copied().sum();
        return vec![(sum / src.len() as f32).clamp(0.0, 1.0)];
    }

    let mut out = Vec::with_capacity(target_count);
    let max_idx = (src.len() - 1) as f32;
    let use_catmull = target_count > src.len() && src.len() >= 4;

    for i in 0..target_count {
        let pos = (i as f32 / (target_count - 1) as f32) * max_idx;
        let idx = (pos.floor() as usize).min(src.len() - 2);
        let t = pos - idx as f32;

        let val = if use_catmull {
            let p0 = src[idx.saturating_sub(1)];
            let p1 = src[idx];
            let p2 = src[(idx + 1).min(src.len() - 1)];
            let p3 = src[(idx + 2).min(src.len() - 1)];
            catmull_rom(p0, p1, p2, p3, t)
        } else {
            let a = src[idx];
            let b = src[idx + 1];
            a + (b - a) * t
        };
        out.push(val.clamp(0.0, 1.0));
    }
    out
}

fn catmull_rom(p0: f32, p1: f32, p2: f32, p3: f32, t: f32) -> f32 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}

/// Remap spectrum bands according to a [`Symmetry`] layout.
pub fn apply_symmetry(bands: &[f32], symmetry: Symmetry) -> Vec<f32> {
    let n = bands.len();
    if n == 0 {
        return Vec::new();
    }
    match symmetry {
        Symmetry::None => bands.to_vec(),
        Symmetry::Reversed => bands.iter().copied().rev().collect(),
        Symmetry::CenterOut => {
            let center = (n - 1) as f32 * 0.5;
            let half = center.max(1.0);
            let max_src = (n - 1) as f32;
            (0..n)
                .map(|i| {
                    let norm = ((i as f32 - center).abs() / half).clamp(0.0, 1.0);
                    sample_linear(bands, norm * max_src)
                })
                .collect()
        }
        Symmetry::EdgesIn => {
            let center = (n - 1) as f32 * 0.5;
            let half = center.max(1.0);
            let max_src = (n - 1) as f32;
            (0..n)
                .map(|i| {
                    let norm = (1.0 - (i as f32 - center).abs() / half).clamp(0.0, 1.0);
                    sample_linear(bands, norm * max_src)
                })
                .collect()
        }
    }
}

fn sample_linear(src: &[f32], pos: f32) -> f32 {
    if src.len() <= 1 {
        return src.first().copied().unwrap_or(0.0);
    }
    let idx = (pos.floor() as usize).min(src.len() - 2);
    let t = (pos - idx as f32).clamp(0.0, 1.0);
    src[idx] + (src[idx + 1] - src[idx]) * t
}

/// Generate a synthetic musical [`AnalysisFrame`] at `time_secs` for live settings previews when paused.
pub fn demo_frame(time_secs: f64) -> AnalysisFrame {
    let t = time_secs as f32;
    let mut frame = AnalysisFrame::silent();

    // Smooth beat pulse (~120 BPM = 2 Hz)
    let beat = (t * std::f32::consts::TAU * 1.0)
        .sin()
        .mul_add(0.5, 0.5)
        .powf(2.0);
    let sway = (t * 0.85).sin() * 0.5 + 0.5;

    for (band, slot) in frame.band_db.iter_mut().enumerate() {
        let u = band as f32 / (AnalysisFrame::BANDS - 1) as f32;
        // Bass warmth + travelling mid-range wave + gentle upper sparkle
        let bass = (-u * 5.0).exp() * (0.45 + 0.45 * beat);
        let mid_peak = (-(u - (0.28 + 0.24 * sway)).powi(2) * 28.0).exp() * 0.65;
        let ripple = ((u * 10.0 - t * 3.2).sin() * 0.5 + 0.5) * 0.25 * (1.0 - u * 0.4);
        let shimmer = ((u * 21.0 + t * 5.1).cos() * 0.5 + 0.5) * 0.14 * u;
        let energy = (bass + mid_peak + ripple + shimmer).clamp(0.05, 0.96);
        *slot = BarLevels::FLOOR_DB + energy * (BarLevels::CEILING_DB - BarLevels::FLOOR_DB);
    }

    // Stereo L/R levels with gentle stereo imaging drift
    let pan = (t * 1.1).sin() * 0.12;
    let base_amp = (0.48 + 0.32 * beat + 0.12 * sway).clamp(0.1, 0.95);
    let left_amp = (base_amp + pan).clamp(0.05, 0.98);
    let right_amp = (base_amp - pan).clamp(0.05, 0.98);
    frame.left_db = BarLevels::FLOOR_DB + left_amp * (BarLevels::CEILING_DB - BarLevels::FLOOR_DB);
    frame.right_db =
        BarLevels::FLOOR_DB + right_amp * (BarLevels::CEILING_DB - BarLevels::FLOOR_DB);

    // Waveform extremes matching the beat and harmonic wave
    let wave_env = (0.25 + 0.55 * beat + 0.15 * (t * 5.5).sin().abs()).clamp(0.08, 0.92);
    let asym = (t * 3.7).sin() * 0.08;
    frame.maximum = (wave_env + asym).clamp(0.0, 1.0);
    frame.minimum = -(wave_env - asym).clamp(0.0, 1.0);

    frame
}
