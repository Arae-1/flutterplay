// SPDX-License-Identifier: GPL-3.0-or-later
//! Smoothed spectrum bar heights. The file matches `barlevels.*` of the C++ code.

use flutterplay_platform::AnalysisFrame;

/// Heights of the visualiser spectrum bars. The heights come from [`AnalysisFrame`] values.
#[derive(Debug, Clone, PartialEq)]
pub struct BarLevels {
    heights: [f32; Self::BARS],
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
    /// Attack time constant in seconds.
    pub const ATTACK_SECONDS: f64 = 0.03;
    /// Release time constant in seconds.
    pub const RELEASE_SECONDS: f64 = 0.22;
    /// Heights below this threshold snap to `0.0` when falling toward silence.
    pub const SNAP_TO_ZERO: f32 = 0.004;

    /// Create bar levels. All heights are `0.0`.
    pub const fn new() -> Self {
        Self {
            heights: [0.0; Self::BARS],
        }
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

    /// Update bar heights from one analysis frame after `seconds` of elapsed time.
    pub fn update(&mut self, frame: &AnalysisFrame, seconds: f64) {
        let mut targets = [0.0_f32; Self::BARS];
        for (bar, target) in targets.iter_mut().enumerate() {
            *target = Self::height_from_db(frame.band_db[bar]);
        }
        self.approach(&targets, seconds);
    }

    /// Decay bar heights toward silence after `seconds` of elapsed time.
    pub fn fall(&mut self, seconds: f64) {
        let targets = [0.0_f32; Self::BARS];
        self.approach(&targets, seconds);
    }

    /// Set all bar heights to `0.0`.
    pub fn reset(&mut self) {
        self.heights.fill(0.0);
    }

    /// Return the current bar heights as a fixed-size array.
    pub fn heights(&self) -> &[f32; Self::BARS] {
        &self.heights
    }

    /// Return the current bar heights as a `Vec<f32>`.
    pub fn height_list(&self) -> Vec<f32> {
        self.heights.to_vec()
    }

    /// Return `true` when all bar heights equal `0.0`.
    pub fn is_silent(&self) -> bool {
        self.heights.iter().all(|&height| height == 0.0)
    }

    fn approach(&mut self, targets: &[f32; Self::BARS], seconds: f64) {
        let dt = seconds.max(0.0);
        let attack = (1.0 - (-dt / Self::ATTACK_SECONDS).exp()) as f32;
        let release = (1.0 - (-dt / Self::RELEASE_SECONDS).exp()) as f32;
        for (bar, &target) in targets.iter().enumerate() {
            let height = &mut self.heights[bar];
            let factor = if target > *height { attack } else { release };
            *height += (target - *height) * factor;
            if *height < Self::SNAP_TO_ZERO && target == 0.0 {
                *height = 0.0;
            }
        }
    }
}
