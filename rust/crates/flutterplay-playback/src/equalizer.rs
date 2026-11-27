// SPDX-License-Identifier: GPL-3.0-or-later
//! Graphic equalizer curve maths, filter graph formatting, and built-in presets. The file matches `equalizer.*` of the C++ code.

use std::f64::consts::{LN_2, PI};
use std::ops::{Add, Div, Mul};
use std::sync::LazyLock;

pub use flutterplay_platform::EqSettings;

/// Type alias with the name of the C++ type.
pub type EqualizerSettings = EqSettings;

/// Number of live filter values. There are ten bands and one volume filter.
pub const VALUES: usize = EqSettings::BANDS + 1;

const REFERENCE_RATE_HZ: f64 = 48000.0;
const BAND_WIDTH_OCTAVES: f64 = 1.0;
const MIN_OUTPUT_GAIN_DB: f64 = -60.0;
const MAX_OUTPUT_GAIN_DB: f64 = 24.0;
const ACCEPTED_RATES: &str = "44100|48000|88200|96000|176400|192000";

#[derive(Clone, Copy)]
struct Complex {
    re: f64,
    im: f64,
}

impl Complex {
    fn polar(r: f64, theta: f64) -> Self {
        Self {
            re: r * theta.cos(),
            im: r * theta.sin(),
        }
    }

    fn abs(self) -> f64 {
        self.re.hypot(self.im)
    }
}

impl Add for Complex {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self {
            re: self.re + rhs.re,
            im: self.im + rhs.im,
        }
    }
}

impl Add<Complex> for f64 {
    type Output = Complex;

    fn add(self, rhs: Complex) -> Complex {
        Complex {
            re: self + rhs.re,
            im: rhs.im,
        }
    }
}

impl Mul<Complex> for f64 {
    type Output = Complex;

    fn mul(self, rhs: Complex) -> Complex {
        Complex {
            re: self * rhs.re,
            im: self * rhs.im,
        }
    }
}

impl Div for Complex {
    type Output = Self;

    fn div(self, rhs: Self) -> Self {
        let denom = rhs.re * rhs.re + rhs.im * rhs.im;
        Self {
            re: (self.re * rhs.re + self.im * rhs.im) / denom,
            im: (self.im * rhs.re - self.re * rhs.im) / denom,
        }
    }
}

fn clamp_finite(value: f64, low: f64, high: f64) -> f64 {
    if value.is_nan() {
        0.0
    } else {
        value.clamp(low, high)
    }
}

/// Return the gain in dB of one peaking filter at `hz`.
fn peaking_response_db(centre_hz: f64, gain_db: f64, hz: f64) -> f64 {
    let omega0 = 2.0 * PI * centre_hz / REFERENCE_RATE_HZ;
    let amplitude = 10.0_f64.powf(gain_db / 40.0);
    let alpha = omega0.sin() * (LN_2 / 2.0 * BAND_WIDTH_OCTAVES * omega0 / omega0.sin()).sinh();
    let cosine = omega0.cos();

    let omega = 2.0 * PI * hz / REFERENCE_RATE_HZ;
    let z1 = Complex::polar(1.0, -omega);
    let z2 = Complex::polar(1.0, -2.0 * omega);
    let numerator =
        (1.0 + alpha * amplitude) + (-2.0 * cosine) * z1 + (1.0 - alpha * amplitude) * z2;
    let denominator =
        (1.0 + alpha / amplitude) + (-2.0 * cosine) * z1 + (1.0 - alpha / amplitude) * z2;
    20.0 * (numerator / denominator).abs().log10()
}

fn format_decibels(value: f64) -> String {
    let normalized = if value == 0.0 { 0.0 } else { value };
    format!("{normalized:.2}")
}

/// Return the label of the equalizer filter in the audio filter chain.
pub fn filter_label() -> &'static str {
    "eq"
}

/// Return the filter name of one equalizer band. The name is used for live gain commands.
pub fn band_filter_name(band: usize) -> String {
    format!("equalizer@b{band}")
}

/// Return the filter name of the preamp and headroom volume stage.
pub fn volume_filter_name() -> &'static str {
    "volume@pre"
}

/// Clamp the preamp and all band gains into their valid ranges.
pub fn clamped(settings: &EqSettings) -> EqSettings {
    let mut result = *settings;
    result.preamp_db = clamp_finite(
        result.preamp_db,
        EqSettings::MIN_PREAMP_DB,
        EqSettings::MAX_PREAMP_DB,
    );
    for gain in &mut result.gains_db {
        *gain = clamp_finite(*gain, EqSettings::MIN_GAIN_DB, EqSettings::MAX_GAIN_DB);
    }
    result
}

/// Return `true` when the preamp and all band gains equal `0.0`.
pub fn is_flat(settings: &EqSettings) -> bool {
    settings.preamp_db == 0.0 && settings.gains_db.iter().all(|&gain| gain == 0.0)
}

/// Compute the highest boost of the equalizer curve in dB at 48 kHz.
pub fn headroom_db(settings: &EqSettings) -> f64 {
    if settings.gains_db.iter().all(|&gain| gain <= 0.0) {
        return 0.0;
    }
    let total_db = |hz: f64| -> f64 {
        let mut sum = 0.0;
        for (&centre_hz, &gain_db) in EqSettings::FREQUENCIES_HZ
            .iter()
            .zip(settings.gains_db.iter())
        {
            sum += peaking_response_db(centre_hz, gain_db, hz);
        }
        sum
    };
    let mut peak = 0.0_f64;
    let low_hz = 20.0_f64;
    let high_hz = 20000.0_f64;
    let steps = ((high_hz / low_hz).log2() * 24.0).ceil() as usize;
    for step in 0..=steps {
        let hz = low_hz * (high_hz / low_hz).powf(step as f64 / steps as f64);
        peak = peak.max(total_db(hz));
    }
    peak
}

/// Compute the gain of the volume filter in front of the bands.
pub fn output_gain_db(settings: &EqSettings) -> f64 {
    let reduction = if settings.auto_headroom {
        headroom_db(settings)
    } else {
        0.0
    };
    clamp_finite(
        settings.preamp_db - reduction,
        MIN_OUTPUT_GAIN_DB,
        MAX_OUTPUT_GAIN_DB,
    )
}

/// Return the live filter values. The values are ten band gains and the output volume gain.
///
/// All values are `0.0` when the equalizer is off.
pub fn filter_values(settings: &EqSettings) -> [f64; VALUES] {
    let mut values = [0.0; VALUES];
    if settings.enabled {
        values[..EqSettings::BANDS].copy_from_slice(&settings.gains_db);
        values[EqSettings::BANDS] = output_gain_db(settings);
    }
    values
}

/// Format the FFmpeg filter graph string for the equalizer.
///
/// Return an empty string when the equalizer is off.
pub fn filter_spec(settings: &EqSettings) -> String {
    if !settings.enabled {
        return String::new();
    }
    let values = filter_values(settings);
    let mut filters = Vec::with_capacity(EqSettings::BANDS + 2);
    filters.push(format!("aformat=sample_rates={ACCEPTED_RATES}"));
    filters.push(format!(
        "{}=volume={}dB",
        volume_filter_name(),
        format_decibels(values[EqSettings::BANDS])
    ));
    for (band, &gain) in values.iter().take(EqSettings::BANDS).enumerate() {
        filters.push(format!(
            "{}=f={}:t=o:w={}:g={}",
            band_filter_name(band),
            EqSettings::FREQUENCIES_HZ[band],
            BAND_WIDTH_OCTAVES,
            format_decibels(gain)
        ));
    }
    format!("@{}:lavfi=[{}]", filter_label(), filters.join(","))
}

/// Methods on [`EqSettings`]. They match the C++ `EqualizerSettings` interface.
pub trait EqualizerSettingsExt {
    fn clamped(&self) -> EqSettings;
    fn is_flat(&self) -> bool;
    fn headroom_db(&self) -> f64;
    fn output_gain_db(&self) -> f64;
    fn filter_values(&self) -> [f64; VALUES];
    fn filter_spec(&self) -> String;
}

impl EqualizerSettingsExt for EqSettings {
    fn clamped(&self) -> EqSettings {
        clamped(self)
    }

    fn is_flat(&self) -> bool {
        is_flat(self)
    }

    fn headroom_db(&self) -> f64 {
        headroom_db(self)
    }

    fn output_gain_db(&self) -> f64 {
        output_gain_db(self)
    }

    fn filter_values(&self) -> [f64; VALUES] {
        filter_values(self)
    }

    fn filter_spec(&self) -> String {
        filter_spec(self)
    }
}

/// A set of equalizer gains. It has an identifier and an optional user name.
#[derive(Debug, Clone, PartialEq)]
pub struct EqualizerPreset {
    pub id: String,
    pub name: String,
    pub preamp_db: f64,
    pub gains_db: [f64; EqSettings::BANDS],
}

impl Default for EqualizerPreset {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            preamp_db: 0.0,
            gains_db: [0.0; EqSettings::BANDS],
        }
    }
}

impl EqualizerPreset {
    /// Return `true` for a built-in preset. Return `false` for a user preset (`user:...`).
    pub fn is_built_in(&self) -> bool {
        !self.id.starts_with("user:")
    }
}

fn preset(id: &str, gains_db: [f64; EqSettings::BANDS]) -> EqualizerPreset {
    EqualizerPreset {
        id: id.to_owned(),
        name: String::new(),
        preamp_db: 0.0,
        gains_db,
    }
}

/// Return the built-in equalizer presets. The first preset is `"flat"`.
pub fn built_in_equalizer_presets() -> &'static [EqualizerPreset] {
    static PRESETS: LazyLock<Vec<EqualizerPreset>> = LazyLock::new(|| {
        vec![
            preset("flat", [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
            preset(
                "bass-boost",
                [6.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            ),
            preset(
                "treble-boost",
                [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 4.0, 5.0, 6.0],
            ),
            preset(
                "loudness",
                [5.0, 4.0, 2.0, 0.0, -1.0, -1.0, 0.0, 2.0, 4.0, 5.0],
            ),
            preset(
                "vocal",
                [-3.0, -3.0, -2.0, 1.0, 3.0, 3.0, 3.0, 1.0, 0.0, -1.0],
            ),
            preset(
                "rock",
                [4.0, 3.0, 2.0, -1.0, -2.0, -1.0, 1.0, 3.0, 4.0, 4.0],
            ),
            preset("pop", [-1.0, 1.0, 3.0, 4.0, 3.0, 0.0, -1.0, -1.0, 1.0, 2.0]),
            preset("jazz", [3.0, 2.0, 1.0, 2.0, -2.0, -2.0, 0.0, 1.0, 2.0, 3.0]),
            preset(
                "classical",
                [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -3.0, -3.0, -3.0, -4.0],
            ),
            preset(
                "electronic",
                [5.0, 4.0, 1.0, 0.0, -2.0, 2.0, 1.0, 1.0, 4.0, 5.0],
            ),
        ]
    });
    &PRESETS
}
