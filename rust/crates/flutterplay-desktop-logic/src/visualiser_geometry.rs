// SPDX-License-Identifier: GPL-3.0-or-later
//! Triangle mesh builders for all visualiser styles, colour modes, gradients, and effects.
//!
//! Pure Rust with no Qt or scene-graph dependency so `cargo test` can verify every style and edge case.
//! All output coordinates lie inside `[0, width] x [0, height]`.

use std::f32::consts::{FRAC_PI_2, TAU};

use flutterplay_playback::{WaveformColumn, apply_symmetry, resample_bands};

use crate::visualiser::{ColourMode, GradientMode, IdleStyle, Settings, Style, Visualiser};

/// The default number of bars of the legacy picture API.
pub const BARS: usize = flutterplay_playback::BarLevels::BARS;

/// The height of the thinnest shape in pixels. A bar of silence is a line of this height in baseline mode.
pub const MINIMUM_THICKNESS: f32 = 1.0;

/// Legacy gap share used by the compatibility `bars()` / `mirrored_bars()` functions.
const GAP_SHARE: f32 = 0.28;

/// A colour with 16 bits for each channel (non-premultiplied), matching `QColor::rgba64()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Colour {
    pub red: u16,
    pub green: u16,
    pub blue: u16,
    pub alpha: u16,
}

impl Colour {
    pub fn from_bytes(red: u8, green: u8, blue: u8, alpha: u8) -> Self {
        let wide = |value: u8| u16::from(value) * 257;
        Self {
            red: wide(red),
            green: wide(green),
            blue: wide(blue),
            alpha: wide(alpha),
        }
    }

    pub fn from_argb(argb: u32) -> Self {
        Self::from_bytes(
            ((argb >> 16) & 0xff) as u8,
            ((argb >> 8) & 0xff) as u8,
            (argb & 0xff) as u8,
            ((argb >> 24) & 0xff) as u8,
        )
    }

    pub fn to_argb(self) -> u32 {
        let b = |v: u16| (v >> 8) as u32;
        (b(self.alpha) << 24) | (b(self.red) << 16) | (b(self.green) << 8) | b(self.blue)
    }

    pub fn from_floats(red: f32, green: f32, blue: f32, alpha: f32) -> Self {
        let narrow = |value: f32| (value.clamp(0.0, 1.0) * 65535.0).round() as u16;
        Self {
            red: narrow(red),
            green: narrow(green),
            blue: narrow(blue),
            alpha: narrow(alpha),
        }
    }

    pub fn with_alpha_scale(self, scale: f32) -> Self {
        Self {
            alpha: ((f32::from(self.alpha) * scale.clamp(0.0, 1.0)).round() as u16),
            ..self
        }
    }

    pub fn red_f(self) -> f32 {
        f32::from(self.red) / 65535.0
    }

    pub fn green_f(self) -> f32 {
        f32::from(self.green) / 65535.0
    }

    pub fn blue_f(self) -> f32 {
        f32::from(self.blue) / 65535.0
    }

    pub fn alpha_f(self) -> f32 {
        f32::from(self.alpha) / 65535.0
    }
}

/// One point of a triangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex {
    pub x: f32,
    pub y: f32,
    pub colour: Colour,
}

/// Legacy two-colour pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colours {
    pub base: Colour,
    pub tip: Colour,
}

/// Complete input bundle for [`build_geometry`].
#[derive(Debug, Clone)]
pub struct RenderInput<'a> {
    pub style: Style,
    pub settings: &'a Settings,
    pub heights: &'a [f32; BARS],
    pub peaks: &'a [f32; BARS],
    pub left_level: f32,
    pub right_level: f32,
    pub left_peak: f32,
    pub right_peak: f32,
    pub columns: &'a [WaveformColumn],
    pub phase_secs: f64,
    pub width: f64,
    pub height: f64,
    pub theme_accent: Colour,
    pub secondary_color: Colour,
    pub tertiary_color: Colour,
    pub background: Colour,
    pub backdrop_mode: bool,
}

/// Linearly interpolate between `base` and `tip` at `position` (`0.0..=1.0`).
pub fn mix(base: Colour, tip: Colour, position: f32) -> Colour {
    let t = clamp(position, 0.0, 1.0);
    let channel = |from: f32, to: f32| from + (to - from) * t;
    Colour::from_floats(
        channel(base.red_f(), tip.red_f()),
        channel(base.green_f(), tip.green_f()),
        channel(base.blue_f(), tip.blue_f()),
        channel(base.alpha_f(), tip.alpha_f()),
    )
}

fn hsv_to_colour(h_deg: f32, s: f32, v: f32, alpha: f32) -> Colour {
    let h = ((h_deg % 360.0) + 360.0) % 360.0;
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h as u32 {
        0..=59 => (c, x, 0.0),
        60..=119 => (x, c, 0.0),
        120..=179 => (0.0, c, x),
        180..=239 => (0.0, x, c),
        240..=299 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Colour::from_floats(r + m, g + m, b + m, alpha)
}

fn clamp(value: f32, low: f32, high: f32) -> f32 {
    if value < low {
        low
    } else if high < value {
        high
    } else {
        value
    }
}

fn clamped_height(level: f32, limit: f32) -> f32 {
    clamp(level * limit, MINIMUM_THICKNESS.min(limit), limit)
}

fn slot(index: usize, count: usize, width: f32) -> (f32, f32) {
    let pitch = width / count as f32;
    let gap = 1.0_f32.max(pitch * GAP_SHARE).min(pitch * 0.5);
    let left = index as f32 * pitch + gap * 0.5;
    (left, left + pitch - gap)
}

fn slot_with_gap(index: usize, count: usize, width: f32, gap_share: f32) -> (f32, f32) {
    let pitch = width / count as f32;
    let gap = if gap_share <= 0.0 {
        0.0
    } else {
        (pitch * gap_share).min(pitch * 0.65)
    };
    let left = index as f32 * pitch + gap * 0.5;
    let right = (left + (pitch - gap).max(1.0)).min(width);
    (left.clamp(0.0, width), right.clamp(0.0, width))
}

fn add_quad(
    out: &mut Vec<Vertex>,
    lower_left: Vertex,
    lower_right: Vertex,
    upper_right: Vertex,
    upper_left: Vertex,
) {
    out.extend([
        lower_left,
        lower_right,
        upper_right,
        lower_left,
        upper_right,
        upper_left,
    ]);
}

fn vertex(x: f32, y: f32, colour: Colour) -> Vertex {
    Vertex { x, y, colour }
}

/// Emit a rectangle with optional rounded corners (4-segment quarter-circle fans per corner).
#[allow(clippy::too_many_arguments)]
fn add_rounded_rect(
    out: &mut Vec<Vertex>,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    radius: f32,
    c_top_l: Colour,
    c_top_r: Colour,
    c_bot_r: Colour,
    c_bot_l: Colour,
) {
    let w = x1 - x0;
    let h = y1 - y0;
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let r = radius.min(w * 0.5).min(h * 0.5);
    if r <= 0.35 {
        add_quad(
            out,
            vertex(x0, y1, c_bot_l),
            vertex(x1, y1, c_bot_r),
            vertex(x1, y0, c_top_r),
            vertex(x0, y0, c_top_l),
        );
        return;
    }

    let ix0 = x0 + r;
    let ix1 = x1 - r;
    let iy0 = y0 + r;
    let iy1 = y1 - r;

    let sample = |x: f32, y: f32| {
        let u = ((x - x0) / w).clamp(0.0, 1.0);
        let v = ((y - y0) / h).clamp(0.0, 1.0);
        let top = mix(c_top_l, c_top_r, u);
        let bot = mix(c_bot_l, c_bot_r, u);
        mix(top, bot, v)
    };

    // Center rectangle
    if ix1 > ix0 && iy1 > iy0 {
        add_quad(
            out,
            vertex(ix0, iy1, sample(ix0, iy1)),
            vertex(ix1, iy1, sample(ix1, iy1)),
            vertex(ix1, iy0, sample(ix1, iy0)),
            vertex(ix0, iy0, sample(ix0, iy0)),
        );
    }
    // Top strip
    if ix1 > ix0 {
        add_quad(
            out,
            vertex(ix0, iy0, sample(ix0, iy0)),
            vertex(ix1, iy0, sample(ix1, iy0)),
            vertex(ix1, y0, sample(ix1, y0)),
            vertex(ix0, y0, sample(ix0, y0)),
        );
        // Bottom strip
        add_quad(
            out,
            vertex(ix0, y1, sample(ix0, y1)),
            vertex(ix1, y1, sample(ix1, y1)),
            vertex(ix1, iy1, sample(ix1, iy1)),
            vertex(ix0, iy1, sample(ix0, iy1)),
        );
    }
    // Left & right strips
    if iy1 > iy0 {
        add_quad(
            out,
            vertex(x0, iy1, sample(x0, iy1)),
            vertex(ix0, iy1, sample(ix0, iy1)),
            vertex(ix0, iy0, sample(ix0, iy0)),
            vertex(x0, iy0, sample(x0, iy0)),
        );
        add_quad(
            out,
            vertex(ix1, iy1, sample(ix1, iy1)),
            vertex(x1, iy1, sample(x1, iy1)),
            vertex(x1, iy0, sample(x1, iy0)),
            vertex(ix1, iy0, sample(ix1, iy0)),
        );
    }

    // 4 rounded corners
    const SEGMENTS: usize = 4;
    let corners = [
        (ix0, iy0, std::f32::consts::PI, 1.5 * std::f32::consts::PI), // top-left
        (ix1, iy0, 1.5 * std::f32::consts::PI, TAU),                  // top-right
        (ix1, iy1, 0.0, FRAC_PI_2),                                   // bottom-right
        (ix0, iy1, FRAC_PI_2, std::f32::consts::PI),                  // bottom-left
    ];
    for (cx, cy, start, end) in corners {
        let center_v = vertex(cx, cy, sample(cx, cy));
        for seg in 0..SEGMENTS {
            let a0 = start + (end - start) * (seg as f32 / SEGMENTS as f32);
            let a1 = start + (end - start) * ((seg + 1) as f32 / SEGMENTS as f32);
            let px0 = cx + r * a0.cos();
            let py0 = cy + r * a0.sin();
            let px1 = cx + r * a1.cos();
            let py1 = cy + r * a1.sin();
            out.extend([
                center_v,
                vertex(px0, py0, sample(px0, py0)),
                vertex(px1, py1, sample(px1, py1)),
            ]);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn add_circle(
    out: &mut Vec<Vertex>,
    cx: f32,
    cy: f32,
    r: f32,
    center_colour: Colour,
    edge_colour: Colour,
    segments: usize,
    width: f32,
    height: f32,
) {
    if r <= 0.1 || segments < 3 {
        return;
    }
    let center_v = vertex(cx.clamp(0.0, width), cy.clamp(0.0, height), center_colour);
    for seg in 0..segments {
        let a0 = TAU * (seg as f32 / segments as f32);
        let a1 = TAU * ((seg + 1) as f32 / segments as f32);
        let x0 = (cx + r * a0.cos()).clamp(0.0, width);
        let y0 = (cy + r * a0.sin()).clamp(0.0, height);
        let x1 = (cx + r * a1.cos()).clamp(0.0, width);
        let y1 = (cy + r * a1.sin()).clamp(0.0, height);
        out.extend([
            center_v,
            vertex(x0, y0, edge_colour),
            vertex(x1, y1, edge_colour),
        ]);
    }
}

/// Emit a soft feathered glow halo behind a rectangle.
#[allow(clippy::too_many_arguments)]
fn add_glow_rect(
    out: &mut Vec<Vertex>,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    expand: f32,
    colour: Colour,
    width: f32,
    height: f32,
) {
    let inner = colour.with_alpha_scale(0.32);
    let outer = colour.with_alpha_scale(0.0);
    let gx0 = (x0 - expand).clamp(0.0, width);
    let gy0 = (y0 - expand).clamp(0.0, height);
    let gx1 = (x1 + expand).clamp(0.0, width);
    let gy1 = (y1 + expand).clamp(0.0, height);

    // Core glow
    add_quad(
        out,
        vertex(x0, y1, inner),
        vertex(x1, y1, inner),
        vertex(x1, y0, inner),
        vertex(x0, y0, inner),
    );
    // 4 feathered border quads
    add_quad(
        out,
        vertex(x0, y0, inner),
        vertex(x1, y0, inner),
        vertex(gx1, gy0, outer),
        vertex(gx0, gy0, outer),
    );
    add_quad(
        out,
        vertex(gx0, gy1, outer),
        vertex(gx1, gy1, outer),
        vertex(x1, y1, inner),
        vertex(x0, y1, inner),
    );
    add_quad(
        out,
        vertex(gx0, gy1, outer),
        vertex(x0, y1, inner),
        vertex(x0, y0, inner),
        vertex(gx0, gy0, outer),
    );
    add_quad(
        out,
        vertex(x1, y1, inner),
        vertex(gx1, gy1, outer),
        vertex(gx1, gy0, outer),
        vertex(x1, y0, inner),
    );
}

// --- Colour Resolver ---

struct ColourResolver {
    mode: ColourMode,
    gradient: GradientMode,
    stop0: Colour,
    stop1: Colour,
    stop2: Colour,
    three_stop: bool,
    vertical_fade: bool,
    opacity: f32,
}

impl ColourResolver {
    fn from_input(input: &RenderInput<'_>) -> Self {
        let s = input.settings;
        let opacity = if input.backdrop_mode {
            s.backdrop_opacity
        } else {
            s.opacity
        };
        let enforce = s.enforce_contrast && !input.backdrop_mode;
        let bg_argb = input.background.to_argb();
        let adjust = |c: Colour| -> Colour {
            if enforce {
                Colour::from_argb(Visualiser::readable(c.to_argb(), bg_argb))
            } else {
                c
            }
        };

        let (stop0, stop1, stop2, three_stop) = match s.colour_mode {
            ColourMode::ThemeAccent => {
                let base = adjust(input.theme_accent);
                let bright = mix(base, Colour::from_bytes(255, 255, 255, 255), 0.35);
                (base, bright, bright, false)
            }
            ColourMode::AlbumPalette => {
                let p = adjust(input.theme_accent);
                let sec = adjust(input.secondary_color);
                let ter = adjust(input.tertiary_color);
                if s.use_three_stop {
                    (p, sec, ter, true)
                } else {
                    (p, sec, sec, false)
                }
            }
            ColourMode::CustomSolid => {
                let c = adjust(Colour::from_argb(s.custom_colour));
                (c, c, c, false)
            }
            ColourMode::CustomGradient => {
                let c0 = adjust(Colour::from_argb(s.custom_colour));
                let c1 = adjust(Colour::from_argb(s.mid_colour));
                let c2 = adjust(Colour::from_argb(s.second_colour));
                if s.use_three_stop {
                    (c0, c1, c2, true)
                } else {
                    (c0, c2, c2, false)
                }
            }
            ColourMode::Spectrum => {
                let c0 = Colour::from_bytes(255, 80, 80, 255);
                let c2 = Colour::from_bytes(160, 80, 255, 255);
                (c0, c2, c2, false)
            }
            ColourMode::EnergyReactive => {
                let cool = adjust(input.theme_accent);
                let hot = adjust(Colour::from_argb(s.second_colour));
                (cool, hot, hot, false)
            }
        };

        Self {
            mode: s.colour_mode,
            gradient: s.gradient_mode,
            stop0,
            stop1,
            stop2,
            three_stop,
            vertical_fade: s.vertical_fade,
            opacity,
        }
    }

    fn palette_at(&self, t: f32) -> Colour {
        let t = t.clamp(0.0, 1.0);
        if self.three_stop {
            if t < 0.5 {
                mix(self.stop0, self.stop1, t * 2.0)
            } else {
                mix(self.stop1, self.stop2, (t - 0.5) * 2.0)
            }
        } else {
            mix(self.stop0, self.stop1, t)
        }
    }

    /// Sample colour given normalised coordinates:
    /// `x_norm` (0..1 left-to-right), `y_norm` (0..1 base-to-tip), `level` (0..1 bar/energy), `r_norm` (0..1 radial).
    fn sample(&self, x_norm: f32, y_norm: f32, level: f32, r_norm: f32) -> Colour {
        let mut colour = match self.mode {
            ColourMode::Spectrum => {
                let t = match self.gradient {
                    GradientMode::Vertical => y_norm,
                    GradientMode::PerBar => level,
                    GradientMode::Radial => r_norm,
                    GradientMode::None | GradientMode::Horizontal => x_norm,
                };
                hsv_to_colour(t * 300.0, 0.82, 0.96, 1.0)
            }
            ColourMode::EnergyReactive => {
                let t = match self.gradient {
                    GradientMode::Vertical => (level * 0.55 + y_norm * 0.45).clamp(0.0, 1.0),
                    GradientMode::Radial => (level * 0.55 + r_norm * 0.45).clamp(0.0, 1.0),
                    _ => level,
                };
                self.palette_at(t)
            }
            _ => match self.gradient {
                GradientMode::None => self.stop0,
                GradientMode::Vertical => self.palette_at(y_norm),
                GradientMode::PerBar => self.palette_at(level),
                GradientMode::Horizontal => self.palette_at(x_norm),
                GradientMode::Radial => self.palette_at(r_norm),
            },
        };

        let mut alpha_scale = self.opacity;
        if self.vertical_fade {
            alpha_scale *= 0.2 + 0.8 * y_norm.clamp(0.0, 1.0);
        }
        colour = colour.with_alpha_scale(alpha_scale);
        colour
    }
}

fn resolved_bar_count(requested: u32, width: f32) -> usize {
    if requested > 0 {
        return requested as usize;
    }
    (width / 9.0).round().clamp(16.0, 64.0) as usize
}

fn prepare_bands(src: &[f32; BARS], count: usize, settings: &Settings) -> Vec<f32> {
    let resampled = resample_bands(src, count);
    apply_symmetry(&resampled, settings.symmetry)
}

fn build_idle_dots(
    out: &mut Vec<Vertex>,
    count: usize,
    width: f32,
    y_center: f32,
    height: f32,
    resolver: &ColourResolver,
) {
    let pitch = width / count as f32;
    let r = (pitch * 0.16).clamp(1.0, 2.5);
    for i in 0..count {
        let x_norm = if count > 1 {
            i as f32 / (count - 1) as f32
        } else {
            0.5
        };
        let cx = (i as f32 + 0.5) * pitch;
        let col = resolver
            .sample(x_norm, 0.2, 0.1, x_norm)
            .with_alpha_scale(0.5);
        add_circle(out, cx, y_center, r, col, col, 8, width, height);
    }
}

/// Build the full triangle mesh for any of the 10 visualiser styles.
pub fn build_geometry(input: &RenderInput<'_>) -> Vec<Vertex> {
    let (width, height) = (input.width as f32, input.height as f32);
    if width <= 0.0 || height <= 0.0 {
        return Vec::new();
    }

    let s = input.settings;
    let resolver = ColourResolver::from_input(input);

    let is_silent = input.heights.iter().all(|&h| h <= 0.0)
        && input.peaks.iter().all(|&p| p <= 0.0)
        && input.left_level <= 0.0
        && input.right_level <= 0.0
        && input
            .columns
            .iter()
            .all(|c| c.minimum == 0.0 && c.maximum == 0.0);

    if is_silent && s.idle_style == IdleStyle::Hidden {
        return Vec::new();
    }

    let count = resolved_bar_count(s.bar_count, width);
    if is_silent && s.idle_style == IdleStyle::Dots && input.style != Style::Circular {
        let mut out = Vec::new();
        let y_pos = match input.style {
            Style::MirroredBars | Style::MirroredWave | Style::Waveform | Style::Oscilloscope => {
                height * 0.5
            }
            _ => (height - 3.0).max(height * 0.5),
        };
        build_idle_dots(&mut out, count, width, y_pos, height, &resolver);
        return out;
    }

    match input.style {
        Style::Bars => build_bars(input, count, width, height, &resolver),
        Style::MirroredBars => build_mirrored_bars(input, count, width, height, &resolver),
        Style::SegmentedBars => build_segmented_bars(input, count, width, height, &resolver),
        Style::SmoothWave => build_smooth_wave(input, count, width, height, &resolver),
        Style::MirroredWave => build_mirrored_wave(input, count, width, height, &resolver),
        Style::Waveform => build_waveform_styled(input, width, height, &resolver),
        Style::Circular => build_circular(input, count, width, height, &resolver),
        Style::StereoVu => build_stereo_vu(input, width, height, &resolver),
        Style::Dots => build_dots(input, count, width, height, &resolver),
        Style::Oscilloscope => build_oscilloscope(input, width, height, &resolver),
    }
}

fn build_bars(
    input: &RenderInput<'_>,
    count: usize,
    width: f32,
    height: f32,
    resolver: &ColourResolver,
) -> Vec<Vertex> {
    let s = input.settings;
    let heights = prepare_bands(input.heights, count, s);
    let peaks = prepare_bands(input.peaks, count, s);
    let mut out = Vec::with_capacity(count * 32);

    for (i, &level) in heights.iter().enumerate() {
        let (left, right) = slot_with_gap(i, count, width, s.bar_gap);
        let bar_w = right - left;
        let x_norm = if count > 1 {
            i as f32 / (count - 1) as f32
        } else {
            0.5
        };
        let bar_h = clamped_height(level, height);
        let top = height - bar_h;
        let tip_norm = (bar_h / height).clamp(0.0, 1.0);
        let c_base = resolver.sample(x_norm, 0.0, level, 0.0);
        let c_tip = resolver.sample(x_norm, tip_norm, level, tip_norm);
        let radius = s.corner_radius * (bar_w * 0.5);

        if s.glow && level > 0.02 {
            add_glow_rect(
                &mut out,
                left,
                top,
                right,
                height,
                (bar_w * 0.45).clamp(2.0, 8.0),
                c_tip,
                width,
                height,
            );
        }

        add_rounded_rect(
            &mut out, left, top, right, height, radius, c_tip, c_tip, c_base, c_base,
        );

        if s.peak_hold {
            let peak = peaks[i];
            if peak > 0.02 {
                let cap_h = (height * 0.04).clamp(1.5, 3.0);
                let py0 = (height - peak * height).clamp(0.0, (height - cap_h).max(0.0));
                let py1 = (py0 + cap_h).min(height);
                let c_peak = resolver.sample(x_norm, peak, peak, peak);
                add_rounded_rect(
                    &mut out,
                    left,
                    py0,
                    right,
                    py1,
                    (radius * 0.5).min(cap_h * 0.5),
                    c_peak,
                    c_peak,
                    c_peak,
                    c_peak,
                );
            }
        }
    }
    out
}

fn build_mirrored_bars(
    input: &RenderInput<'_>,
    count: usize,
    width: f32,
    height: f32,
    resolver: &ColourResolver,
) -> Vec<Vertex> {
    let s = input.settings;
    let heights = prepare_bands(input.heights, count, s);
    let peaks = prepare_bands(input.peaks, count, s);
    let centre = height * 0.5;
    let mut out = Vec::with_capacity(count * 48);

    for (i, &level) in heights.iter().enumerate() {
        let (left, right) = slot_with_gap(i, count, width, s.bar_gap);
        let bar_w = right - left;
        let x_norm = if count > 1 {
            i as f32 / (count - 1) as f32
        } else {
            0.5
        };
        let half = clamp(level * centre, MINIMUM_THICKNESS * 0.5, centre);
        let tip_norm = (half / centre).clamp(0.0, 1.0);
        let c_base = resolver.sample(x_norm, 0.0, level, 0.0);
        let c_tip = resolver.sample(x_norm, tip_norm, level, tip_norm);
        let radius = s.corner_radius * (bar_w * 0.5);

        if s.glow && level > 0.02 {
            add_glow_rect(
                &mut out,
                left,
                centre - half,
                right,
                centre + half,
                (bar_w * 0.45).clamp(2.0, 8.0),
                c_tip,
                width,
                height,
            );
        }

        // Upper half
        add_rounded_rect(
            &mut out,
            left,
            centre - half,
            right,
            centre,
            radius.min(half * 0.5),
            c_tip,
            c_tip,
            c_base,
            c_base,
        );
        // Lower half
        add_rounded_rect(
            &mut out,
            left,
            centre,
            right,
            centre + half,
            radius.min(half * 0.5),
            c_base,
            c_base,
            c_tip,
            c_tip,
        );

        if s.peak_hold {
            let peak = peaks[i];
            if peak > 0.02 {
                let cap_h = (height * 0.03).clamp(1.2, 2.5);
                let p_off = (peak * centre).clamp(cap_h, centre);
                let c_peak = resolver.sample(x_norm, peak, peak, peak);
                let top_y0 = (centre - p_off).clamp(0.0, centre);
                let top_y1 = (top_y0 + cap_h).min(centre);
                let bot_y1 = (centre + p_off).clamp(centre, height);
                let bot_y0 = (bot_y1 - cap_h).max(centre);
                add_quad(
                    &mut out,
                    vertex(left, top_y1, c_peak),
                    vertex(right, top_y1, c_peak),
                    vertex(right, top_y0, c_peak),
                    vertex(left, top_y0, c_peak),
                );
                add_quad(
                    &mut out,
                    vertex(left, bot_y1, c_peak),
                    vertex(right, bot_y1, c_peak),
                    vertex(right, bot_y0, c_peak),
                    vertex(left, bot_y0, c_peak),
                );
            }
        }
    }
    out
}

fn build_segmented_bars(
    input: &RenderInput<'_>,
    count: usize,
    width: f32,
    height: f32,
    resolver: &ColourResolver,
) -> Vec<Vertex> {
    let s = input.settings;
    let heights = prepare_bands(input.heights, count, s);
    let peaks = prepare_bands(input.peaks, count, s);

    let seg_pitch = (height / 14.0).clamp(3.0, 7.0);
    let seg_gap = (seg_pitch * 0.3).clamp(1.0, 2.5);
    let seg_h = (seg_pitch - seg_gap).max(1.0);
    let max_segs = ((height / seg_pitch).floor() as usize).max(1);

    let mut out = Vec::with_capacity(count * max_segs * 6);

    for (i, &level) in heights.iter().enumerate() {
        let (left, right) = slot_with_gap(i, count, width, s.bar_gap);
        let bar_w = right - left;
        let x_norm = if count > 1 {
            i as f32 / (count - 1) as f32
        } else {
            0.5
        };
        let lit = ((level * max_segs as f32).round() as usize).min(max_segs);
        let lit_effective = if lit == 0 && s.idle_style == IdleStyle::Baseline {
            1
        } else {
            lit
        };
        let radius = (s.corner_radius * seg_h * 0.45).min(bar_w * 0.4);

        for seg in 0..lit_effective {
            let y1 = (height - seg as f32 * seg_pitch).clamp(0.0, height);
            let y0 = (y1 - seg_h).clamp(0.0, y1);
            let y_norm = ((seg as f32 + 0.5) / max_segs as f32).clamp(0.0, 1.0);
            let col = resolver.sample(x_norm, y_norm, level, y_norm);
            add_rounded_rect(&mut out, left, y0, right, y1, radius, col, col, col, col);
        }

        if s.peak_hold {
            let peak_seg = ((peaks[i] * max_segs as f32).floor() as usize).min(max_segs - 1);
            if peaks[i] > 0.02 && peak_seg >= lit_effective {
                let y1 = (height - peak_seg as f32 * seg_pitch).clamp(0.0, height);
                let y0 = (y1 - seg_h).clamp(0.0, y1);
                let y_norm = ((peak_seg as f32 + 0.5) / max_segs as f32).clamp(0.0, 1.0);
                let col = resolver.sample(x_norm, y_norm, peaks[i], y_norm);
                add_rounded_rect(&mut out, left, y0, right, y1, radius, col, col, col, col);
            }
        }
    }
    out
}

fn build_smooth_wave(
    input: &RenderInput<'_>,
    count: usize,
    width: f32,
    height: f32,
    resolver: &ColourResolver,
) -> Vec<Vertex> {
    let s = input.settings;
    let bands = prepare_bands(input.heights, count, s);
    let subdivisions = (count * 3).clamp(48, 160);
    let samples = resample_bands(&bands, subdivisions);
    let mut out = Vec::with_capacity(subdivisions * 18);

    let step = width / (subdivisions - 1).max(1) as f32;
    let stroke_h = (height * 0.045).clamp(1.2, 2.8);

    for i in 0..subdivisions - 1 {
        let x0 = (i as f32 * step).clamp(0.0, width);
        let x1 = ((i + 1) as f32 * step).clamp(0.0, width);
        let u0 = i as f32 / (subdivisions - 1) as f32;
        let u1 = (i + 1) as f32 / (subdivisions - 1) as f32;
        let l0 = samples[i];
        let l1 = samples[i + 1];
        let y0 = height - clamped_height(l0, height);
        let y1 = height - clamped_height(l1, height);

        let c_base0 = resolver.sample(u0, 0.0, l0, 0.0).with_alpha_scale(0.35);
        let c_base1 = resolver.sample(u1, 0.0, l1, 0.0).with_alpha_scale(0.35);
        let c_top0 = resolver.sample(u0, l0, l0, l0).with_alpha_scale(0.65);
        let c_top1 = resolver.sample(u1, l1, l1, l1).with_alpha_scale(0.65);

        // Filled body
        add_quad(
            &mut out,
            vertex(x0, height, c_base0),
            vertex(x1, height, c_base1),
            vertex(x1, y1, c_top1),
            vertex(x0, y0, c_top0),
        );

        // Optional glow ribbon
        if s.glow {
            let g_off = stroke_h * 2.8;
            let g0 = resolver.sample(u0, l0, l0, l0).with_alpha_scale(0.28);
            let g1 = resolver.sample(u1, l1, l1, l1).with_alpha_scale(0.28);
            let z0 = g0.with_alpha_scale(0.0);
            let z1 = g1.with_alpha_scale(0.0);
            add_quad(
                &mut out,
                vertex(x0, y0, g0),
                vertex(x1, y1, g1),
                vertex(x1, (y1 - g_off).max(0.0), z1),
                vertex(x0, (y0 - g_off).max(0.0), z0),
            );
        }

        // Crisp top stroke
        let s0 = resolver.sample(u0, l0, l0, l0);
        let s1 = resolver.sample(u1, l1, l1, l1);
        add_quad(
            &mut out,
            vertex(x0, (y0 + stroke_h).min(height), s0),
            vertex(x1, (y1 + stroke_h).min(height), s1),
            vertex(x1, y1, s1),
            vertex(x0, y0, s0),
        );
    }
    out
}

fn build_mirrored_wave(
    input: &RenderInput<'_>,
    count: usize,
    width: f32,
    height: f32,
    resolver: &ColourResolver,
) -> Vec<Vertex> {
    let s = input.settings;
    let bands = prepare_bands(input.heights, count, s);
    let subdivisions = (count * 3).clamp(48, 160);
    let samples = resample_bands(&bands, subdivisions);
    let centre = height * 0.5;
    let step = width / (subdivisions - 1).max(1) as f32;
    let stroke_h = (height * 0.035).clamp(1.0, 2.2);
    let mut out = Vec::with_capacity(subdivisions * 24);

    for i in 0..subdivisions - 1 {
        let x0 = (i as f32 * step).clamp(0.0, width);
        let x1 = ((i + 1) as f32 * step).clamp(0.0, width);
        let u0 = i as f32 / (subdivisions - 1) as f32;
        let u1 = (i + 1) as f32 / (subdivisions - 1) as f32;
        let l0 = samples[i];
        let l1 = samples[i + 1];
        let h0 = clamp(l0 * centre, MINIMUM_THICKNESS * 0.5, centre);
        let h1 = clamp(l1 * centre, MINIMUM_THICKNESS * 0.5, centre);

        let c_mid0 = resolver.sample(u0, 0.0, l0, 0.0).with_alpha_scale(0.35);
        let c_mid1 = resolver.sample(u1, 0.0, l1, 0.0).with_alpha_scale(0.35);
        let c_tip0 = resolver.sample(u0, l0, l0, l0).with_alpha_scale(0.65);
        let c_tip1 = resolver.sample(u1, l1, l1, l1).with_alpha_scale(0.65);

        // Upper & lower fill
        add_quad(
            &mut out,
            vertex(x0, centre, c_mid0),
            vertex(x1, centre, c_mid1),
            vertex(x1, centre - h1, c_tip1),
            vertex(x0, centre - h0, c_tip0),
        );
        add_quad(
            &mut out,
            vertex(x0, centre + h0, c_tip0),
            vertex(x1, centre + h1, c_tip1),
            vertex(x1, centre, c_mid1),
            vertex(x0, centre, c_mid0),
        );

        // Crisp upper & lower strokes
        let s0 = resolver.sample(u0, l0, l0, l0);
        let s1 = resolver.sample(u1, l1, l1, l1);
        add_quad(
            &mut out,
            vertex(x0, (centre - h0 + stroke_h).min(centre), s0),
            vertex(x1, (centre - h1 + stroke_h).min(centre), s1),
            vertex(x1, centre - h1, s1),
            vertex(x0, centre - h0, s0),
        );
        add_quad(
            &mut out,
            vertex(x0, centre + h0, s0),
            vertex(x1, centre + h1, s1),
            vertex(x1, (centre + h1 - stroke_h).max(centre), s1),
            vertex(x0, (centre + h0 - stroke_h).max(centre), s0),
        );
    }
    out
}

fn build_waveform_styled(
    input: &RenderInput<'_>,
    width: f32,
    height: f32,
    resolver: &ColourResolver,
) -> Vec<Vertex> {
    let columns = input.columns;
    let count = columns.len();
    if count < 2 {
        return Vec::new();
    }
    let centre = height * 0.5;
    let s = input.settings;
    let mut out = Vec::with_capacity(count * 12);

    if s.waveform_smooth {
        let step = width / (count - 1) as f32;
        for i in 0..count - 1 {
            let a = columns[i];
            let b = columns[i + 1];
            let x0 = (i as f32 * step).clamp(0.0, width);
            let x1 = ((i + 1) as f32 * step).clamp(0.0, width);
            let u0 = i as f32 / (count - 1) as f32;
            let u1 = (i + 1) as f32 / (count - 1) as f32;

            let up0 = clamp(a.maximum * centre, MINIMUM_THICKNESS * 0.5, centre);
            let dn0 = clamp(-a.minimum * centre, MINIMUM_THICKNESS * 0.5, centre);
            let up1 = clamp(b.maximum * centre, MINIMUM_THICKNESS * 0.5, centre);
            let dn1 = clamp(-b.minimum * centre, MINIMUM_THICKNESS * 0.5, centre);

            let c_mid0 = resolver.sample(u0, 0.0, up0 / centre, 0.0);
            let c_mid1 = resolver.sample(u1, 0.0, up1 / centre, 0.0);
            let c_top0 = resolver.sample(u0, up0 / centre, up0 / centre, up0 / centre);
            let c_top1 = resolver.sample(u1, up1 / centre, up1 / centre, up1 / centre);
            let c_bot0 = resolver.sample(u0, dn0 / centre, dn0 / centre, dn0 / centre);
            let c_bot1 = resolver.sample(u1, dn1 / centre, dn1 / centre, dn1 / centre);

            add_quad(
                &mut out,
                vertex(x0, centre, c_mid0),
                vertex(x1, centre, c_mid1),
                vertex(x1, centre - up1, c_top1),
                vertex(x0, centre - up0, c_top0),
            );
            add_quad(
                &mut out,
                vertex(x0, centre + dn0, c_bot0),
                vertex(x1, centre + dn1, c_bot1),
                vertex(x1, centre, c_mid1),
                vertex(x0, centre, c_mid0),
            );
        }
    } else {
        // Discrete rounded pills
        for (i, col) in columns.iter().enumerate() {
            let (left, right) = slot_with_gap(i, count, width, s.bar_gap.max(0.2));
            let u = i as f32 / (count - 1) as f32;
            let up = clamp(col.maximum * centre, MINIMUM_THICKNESS * 0.5, centre);
            let dn = clamp(-col.minimum * centre, MINIMUM_THICKNESS * 0.5, centre);
            let level = (up.max(dn) / centre).clamp(0.0, 1.0);
            let c_top = resolver.sample(u, level, level, level);
            let c_bot = resolver.sample(u, level, level, level);
            let radius = s.corner_radius * ((right - left) * 0.5);
            add_rounded_rect(
                &mut out,
                left,
                centre - up,
                right,
                centre + dn,
                radius,
                c_top,
                c_top,
                c_bot,
                c_bot,
            );
        }
    }
    out
}

fn build_circular(
    input: &RenderInput<'_>,
    count: usize,
    width: f32,
    height: f32,
    resolver: &ColourResolver,
) -> Vec<Vertex> {
    let s = input.settings;
    let heights = prepare_bands(input.heights, count, s);
    let peaks = prepare_bands(input.peaks, count, s);

    let cx = width * 0.5;
    let cy = height * 0.5;
    let min_dim = width.min(height);
    let inner_r = min_dim * 0.22;
    let max_bar = (min_dim * 0.48 - inner_r).max(1.0);
    let step_angle = TAU / count as f32;
    let half_w = (step_angle * (1.0 - s.bar_gap.clamp(0.1, 0.6)) * 0.5).max(0.01);

    let mut out = Vec::with_capacity(count * 12);

    for (i, &level) in heights.iter().enumerate() {
        let u = i as f32 / count as f32;
        let angle = u * TAU - FRAC_PI_2;
        let bar_len = (level * max_bar).max(MINIMUM_THICKNESS);
        let outer_r = inner_r + bar_len;

        let a0 = angle - half_w;
        let a1 = angle + half_w;

        let ix0 = (cx + inner_r * a0.cos()).clamp(0.0, width);
        let iy0 = (cy + inner_r * a0.sin()).clamp(0.0, height);
        let ix1 = (cx + inner_r * a1.cos()).clamp(0.0, width);
        let iy1 = (cy + inner_r * a1.sin()).clamp(0.0, height);
        let ox0 = (cx + outer_r * a0.cos()).clamp(0.0, width);
        let oy0 = (cy + outer_r * a0.sin()).clamp(0.0, height);
        let ox1 = (cx + outer_r * a1.cos()).clamp(0.0, width);
        let oy1 = (cy + outer_r * a1.sin()).clamp(0.0, height);

        let c_in = resolver.sample(u, 0.0, level, 0.0);
        let c_out = resolver.sample(u, level, level, level);

        if s.glow && level > 0.05 {
            let glow_r = (outer_r + max_bar * 0.14).min(min_dim * 0.5);
            let gx0 = (cx + glow_r * a0.cos()).clamp(0.0, width);
            let gy0 = (cy + glow_r * a0.sin()).clamp(0.0, height);
            let gx1 = (cx + glow_r * a1.cos()).clamp(0.0, width);
            let gy1 = (cy + glow_r * a1.sin()).clamp(0.0, height);
            let g_in = c_out.with_alpha_scale(0.28);
            let g_out = c_out.with_alpha_scale(0.0);
            add_quad(
                &mut out,
                vertex(ox0, oy0, g_in),
                vertex(ox1, oy1, g_in),
                vertex(gx1, gy1, g_out),
                vertex(gx0, gy0, g_out),
            );
        }

        add_quad(
            &mut out,
            vertex(ix0, iy0, c_in),
            vertex(ix1, iy1, c_in),
            vertex(ox1, oy1, c_out),
            vertex(ox0, oy0, c_out),
        );

        if s.peak_hold && peaks[i] > 0.02 {
            let p_r0 = (inner_r + peaks[i] * max_bar).min(min_dim * 0.49);
            let p_r1 = (p_r0 + 2.0).min(min_dim * 0.5);
            let px0 = (cx + p_r0 * a0.cos()).clamp(0.0, width);
            let py0 = (cy + p_r0 * a0.sin()).clamp(0.0, height);
            let px1 = (cx + p_r0 * a1.cos()).clamp(0.0, width);
            let py1 = (cy + p_r0 * a1.sin()).clamp(0.0, height);
            let qx0 = (cx + p_r1 * a0.cos()).clamp(0.0, width);
            let qy0 = (cy + p_r1 * a0.sin()).clamp(0.0, height);
            let qx1 = (cx + p_r1 * a1.cos()).clamp(0.0, width);
            let qy1 = (cy + p_r1 * a1.sin()).clamp(0.0, height);
            let c_p = resolver.sample(u, peaks[i], peaks[i], peaks[i]);
            add_quad(
                &mut out,
                vertex(px0, py0, c_p),
                vertex(px1, py1, c_p),
                vertex(qx1, qy1, c_p),
                vertex(qx0, qy0, c_p),
            );
        }
    }
    out
}

fn build_stereo_vu(
    input: &RenderInput<'_>,
    width: f32,
    height: f32,
    resolver: &ColourResolver,
) -> Vec<Vertex> {
    let s = input.settings;
    let horizontal = width >= height;
    let channels = [
        (input.left_level, input.left_peak),
        (input.right_level, input.right_peak),
    ];
    let mut out = Vec::new();

    if horizontal {
        let gap = (height * 0.14).clamp(2.0, 8.0);
        let ch_h = ((height - gap) * 0.5).max(1.0);
        let seg_count = (width / 7.0).round().clamp(12.0, 48.0) as usize;
        let seg_pitch = width / seg_count as f32;
        let seg_gap = (seg_pitch * 0.25).clamp(1.0, 2.5);
        let seg_w = (seg_pitch - seg_gap).max(1.0);
        let radius = s.corner_radius * (ch_h.min(seg_w) * 0.35);

        for (ch_idx, &(level, peak)) in channels.iter().enumerate() {
            let y0 = if ch_idx == 0 { 0.0 } else { ch_h + gap };
            let y1 = (y0 + ch_h).min(height);
            let lit = ((level * seg_count as f32).round() as usize).min(seg_count);
            let peak_idx = ((peak * seg_count as f32).floor() as usize).min(seg_count - 1);

            for seg in 0..seg_count {
                let x0 = seg as f32 * seg_pitch + seg_gap * 0.5;
                let x1 = (x0 + seg_w).min(width);
                let u = (seg as f32 + 0.5) / seg_count as f32;
                let is_lit = seg < lit;
                let is_peak = s.peak_hold && peak > 0.02 && seg == peak_idx;

                let col = if is_lit || is_peak {
                    resolver.sample(u, u, level, u)
                } else {
                    resolver.sample(u, u, 0.1, u).with_alpha_scale(0.14)
                };
                add_rounded_rect(&mut out, x0, y0, x1, y1, radius, col, col, col, col);
            }
        }
    } else {
        let gap = (width * 0.16).clamp(2.0, 8.0);
        let ch_w = ((width - gap) * 0.5).max(1.0);
        let seg_count = (height / 7.0).round().clamp(12.0, 48.0) as usize;
        let seg_pitch = height / seg_count as f32;
        let seg_gap = (seg_pitch * 0.25).clamp(1.0, 2.5);
        let seg_h = (seg_pitch - seg_gap).max(1.0);
        let radius = s.corner_radius * (ch_w.min(seg_h) * 0.35);

        for (ch_idx, &(level, peak)) in channels.iter().enumerate() {
            let x0 = if ch_idx == 0 { 0.0 } else { ch_w + gap };
            let x1 = (x0 + ch_w).min(width);
            let lit = ((level * seg_count as f32).round() as usize).min(seg_count);
            let peak_idx = ((peak * seg_count as f32).floor() as usize).min(seg_count - 1);

            for seg in 0..seg_count {
                let y1 = (height - seg as f32 * seg_pitch).clamp(0.0, height);
                let y0 = (y1 - seg_h).clamp(0.0, y1);
                let u = (seg as f32 + 0.5) / seg_count as f32;
                let is_lit = seg < lit;
                let is_peak = s.peak_hold && peak > 0.02 && seg == peak_idx;

                let col = if is_lit || is_peak {
                    resolver.sample(ch_idx as f32, u, level, u)
                } else {
                    resolver
                        .sample(ch_idx as f32, u, 0.1, u)
                        .with_alpha_scale(0.14)
                };
                add_rounded_rect(&mut out, x0, y0, x1, y1, radius, col, col, col, col);
            }
        }
    }
    out
}

fn build_dots(
    input: &RenderInput<'_>,
    count: usize,
    width: f32,
    height: f32,
    resolver: &ColourResolver,
) -> Vec<Vertex> {
    let s = input.settings;
    let heights = prepare_bands(input.heights, count, s);
    let pitch = width / count as f32;
    let radius = (pitch * (1.0 - s.bar_gap) * 0.42).clamp(1.5, (height * 0.22).max(1.5));
    let mut out = Vec::with_capacity(count * 36);

    for (i, &level) in heights.iter().enumerate() {
        let x_norm = if count > 1 {
            i as f32 / (count - 1) as f32
        } else {
            0.5
        };
        let cx = ((i as f32 + 0.5) * pitch).clamp(radius, (width - radius).max(0.0));
        let cy = (height - radius - level * (height - 2.0 * radius).max(0.0))
            .clamp(radius.min(height), height);
        let col = resolver.sample(x_norm, level, level, level);

        if s.glow && level > 0.05 {
            add_circle(
                &mut out,
                cx,
                cy,
                radius * 2.2,
                col.with_alpha_scale(0.32),
                col.with_alpha_scale(0.0),
                12,
                width,
                height,
            );
        }

        // Subtle trailing echo dots below the main dot
        if level > 0.12 {
            for trail in 1..=2 {
                let ty = (cy + trail as f32 * radius * 2.1).min(height - radius * 0.5);
                let tr = radius * (1.0 - trail as f32 * 0.22);
                let tc = col.with_alpha_scale(0.32 / trail as f32);
                add_circle(&mut out, cx, ty, tr, tc, tc, 10, width, height);
            }
        }

        add_circle(&mut out, cx, cy, radius, col, col, 12, width, height);
    }
    out
}

fn build_oscilloscope(
    input: &RenderInput<'_>,
    width: f32,
    height: f32,
    resolver: &ColourResolver,
) -> Vec<Vertex> {
    let s = input.settings;
    let bass: f32 = input.heights[0..8].iter().sum::<f32>() / 8.0;
    let mid: f32 = input.heights[8..20].iter().sum::<f32>() / 12.0;
    let treble: f32 = input.heights[20..32].iter().sum::<f32>() / 12.0;
    let overall = (bass * 0.5 + mid * 0.35 + treble * 0.15).clamp(0.0, 1.0);

    let segments = (width / 3.0).round().clamp(48.0, 180.0) as usize;
    let centre = height * 0.5;
    let max_amp = (centre - 2.0).max(1.0);
    let phase = input.phase_secs as f32;
    let stroke_half = (height * 0.03).clamp(1.0, 2.2);

    let mut pts = Vec::with_capacity(segments + 1);
    for i in 0..=segments {
        let u = i as f32 / segments as f32;
        // Hann window so endpoints settle cleanly near the center line
        let env = (u * std::f32::consts::PI).sin().max(0.0).powf(0.65);
        let w1 = (u * TAU * 2.0 + phase * 4.2).sin() * bass * 0.65;
        let w2 = (u * TAU * 5.0 - phase * 7.5).sin() * mid * 0.45;
        let w3 = (u * TAU * 11.0 + phase * 13.0).sin() * treble * 0.25;
        let y = (centre - (w1 + w2 + w3) * env * max_amp).clamp(0.0, height);
        pts.push((u * width, y, u));
    }

    let mut out = Vec::with_capacity(segments * 18);
    for pair in pts.windows(2) {
        let (x0, y0, u0) = pair[0];
        let (x1, y1, u1) = pair[1];
        let y_norm0 = ((centre - y0).abs() / max_amp).clamp(0.0, 1.0);
        let y_norm1 = ((centre - y1).abs() / max_amp).clamp(0.0, 1.0);
        let c0 = resolver.sample(u0, y_norm0, overall, y_norm0);
        let c1 = resolver.sample(u1, y_norm1, overall, y_norm1);

        if s.glow {
            let g_half = stroke_half * 3.5;
            let g0 = c0.with_alpha_scale(0.32);
            let g1 = c1.with_alpha_scale(0.32);
            let z0 = c0.with_alpha_scale(0.0);
            let z1 = c1.with_alpha_scale(0.0);
            add_quad(
                &mut out,
                vertex(x0, y0, g0),
                vertex(x1, y1, g1),
                vertex(x1, (y1 - g_half).max(0.0), z1),
                vertex(x0, (y0 - g_half).max(0.0), z0),
            );
            add_quad(
                &mut out,
                vertex(x0, (y0 + g_half).min(height), z0),
                vertex(x1, (y1 + g_half).min(height), z1),
                vertex(x1, y1, g1),
                vertex(x0, y0, g0),
            );
        }

        add_quad(
            &mut out,
            vertex(x0, (y0 + stroke_half).min(height), c0),
            vertex(x1, (y1 + stroke_half).min(height), c1),
            vertex(x1, (y1 - stroke_half).max(0.0), c1),
            vertex(x0, (y0 - stroke_half).max(0.0), c0),
        );
    }
    out
}

// --- Legacy compatibility API (kept intact for C++ visualiser_geometry bridge & tests) ---

/// The bars stand on the lower edge and go up. A size without area gives no triangles.
pub fn bars(heights: &[f32; BARS], width: f64, height: f64, colours: &Colours) -> Vec<Vertex> {
    let (width, height) = (width as f32, height as f32);
    let mut out = Vec::new();
    if width <= 0.0 || height <= 0.0 {
        return out;
    }
    out.reserve(BARS * 6);
    for (index, level) in heights.iter().enumerate() {
        let (left, right) = slot(index, BARS, width);
        let top = height - clamped_height(*level, height);
        let tip = mix(colours.base, colours.tip, (height - top) / height);
        add_quad(
            &mut out,
            vertex(left, height, colours.base),
            vertex(right, height, colours.base),
            vertex(right, top, tip),
            vertex(left, top, tip),
        );
    }
    out
}

/// The bars go from the centre line up and down by the same height.
pub fn mirrored_bars(
    heights: &[f32; BARS],
    width: f64,
    height: f64,
    colours: &Colours,
) -> Vec<Vertex> {
    let (width, height) = (width as f32, height as f32);
    let mut out = Vec::new();
    if width <= 0.0 || height <= 0.0 {
        return out;
    }
    let centre = height * 0.5;
    out.reserve(BARS * 12);
    for (index, level) in heights.iter().enumerate() {
        let (left, right) = slot(index, BARS, width);
        let half = clamp(*level * centre, MINIMUM_THICKNESS * 0.5, centre);
        let tip = mix(colours.base, colours.tip, half / centre);
        add_quad(
            &mut out,
            vertex(left, centre, colours.base),
            vertex(right, centre, colours.base),
            vertex(right, centre - half, tip),
            vertex(left, centre - half, tip),
        );
        add_quad(
            &mut out,
            vertex(left, centre + half, tip),
            vertex(right, centre + half, tip),
            vertex(right, centre, colours.base),
            vertex(left, centre, colours.base),
        );
    }
    out
}

/// The newest column is on the right. Each half of the shape goes from the centre line to the extreme sample.
pub fn waveform(
    columns: &[WaveformColumn],
    width: f64,
    height: f64,
    colours: &Colours,
) -> Vec<Vertex> {
    let (width, height) = (width as f32, height as f32);
    let count = columns.len();
    let mut out = Vec::new();
    if width <= 0.0 || height <= 0.0 || count < 2 {
        return out;
    }
    let centre = height * 0.5;
    let step = width / (count - 1) as f32;
    struct Edge {
        x: f32,
        top: f32,
        bottom: f32,
        top_colour: Colour,
        bottom_colour: Colour,
    }
    let edges: Vec<Edge> = columns
        .iter()
        .enumerate()
        .map(|(index, column)| {
            let up = clamp(column.maximum * centre, MINIMUM_THICKNESS * 0.5, centre);
            let down = clamp(-column.minimum * centre, MINIMUM_THICKNESS * 0.5, centre);
            Edge {
                x: index as f32 * step,
                top: centre - up,
                bottom: centre + down,
                top_colour: mix(colours.base, colours.tip, up / centre),
                bottom_colour: mix(colours.base, colours.tip, down / centre),
            }
        })
        .collect();
    out.reserve((count - 1) * 12);
    for pair in edges.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        add_quad(
            &mut out,
            vertex(a.x, centre, colours.base),
            vertex(b.x, centre, colours.base),
            vertex(b.x, b.top, b.top_colour),
            vertex(a.x, a.top, a.top_colour),
        );
        add_quad(
            &mut out,
            vertex(a.x, a.bottom, a.bottom_colour),
            vertex(b.x, b.bottom, b.bottom_colour),
            vertex(b.x, centre, colours.base),
            vertex(a.x, centre, colours.base),
        );
    }
    out
}

/// Convert vertices to flat `(x, y)` positions and premultiplied RGBA8 colour bytes for Qt's scene graph.
pub fn to_points(vertices: &[Vertex]) -> (Vec<f32>, Vec<u8>) {
    let mut positions = Vec::with_capacity(vertices.len() * 2);
    let mut colours = Vec::with_capacity(vertices.len() * 4);
    for vertex in vertices {
        let alpha = vertex.colour.alpha_f();
        let byte = |value: f32| (value * alpha * 255.0 + 0.5) as u8;
        positions.extend([vertex.x, vertex.y]);
        colours.extend([
            byte(vertex.colour.red_f()),
            byte(vertex.colour.green_f()),
            byte(vertex.colour.blue_f()),
            (alpha * 255.0 + 0.5) as u8,
        ]);
    }
    (positions, colours)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visualiser::STYLE_COUNT;
    use flutterplay_playback::WaveformHistory;

    const WIDTH: f64 = 128.0;
    const HEIGHT: f64 = 40.0;

    const RED: Colour = Colour {
        red: 65535,
        green: 0,
        blue: 0,
        alpha: 65535,
    };
    const BLUE: Colour = Colour {
        red: 0,
        green: 0,
        blue: 65535,
        alpha: 65535,
    };
    const YELLOW: Colour = Colour {
        red: 65535,
        green: 65535,
        blue: 0,
        alpha: 65535,
    };
    const BLACK: Colour = Colour {
        red: 0,
        green: 0,
        blue: 0,
        alpha: 65535,
    };
    const WHITE: Colour = Colour {
        red: 65535,
        green: 65535,
        blue: 65535,
        alpha: 65535,
    };

    const PLAIN: Colours = Colours {
        base: RED,
        tip: RED,
    };
    const GRADIENT: Colours = Colours {
        base: BLUE,
        tip: YELLOW,
    };

    fn uniform(height: f32) -> [f32; BARS] {
        [height; BARS]
    }

    fn columns_with(minimum: f32, maximum: f32) -> Vec<WaveformColumn> {
        vec![WaveformColumn { minimum, maximum }; WaveformHistory::COLUMNS]
    }

    fn inside(triangles: &[Vertex], width: f64, height: f64) -> bool {
        triangles.iter().all(|v| {
            v.x >= -0.001
                && f64::from(v.x) <= width + 0.001
                && v.y >= -0.001
                && f64::from(v.y) <= height + 0.001
        })
    }

    #[test]
    fn all_ten_styles_produce_valid_triangles_within_bounds() {
        let settings = Settings {
            glow: true,
            peak_hold: true,
            ..Settings::default()
        };
        let heights = uniform(0.6);
        let peaks = uniform(0.8);
        let cols = columns_with(-0.5, 0.5);

        for style_num in 0..STYLE_COUNT {
            let style = Style::from_number(style_num).expect("valid style");
            let verts = build_geometry(&RenderInput {
                style,
                settings: &settings,
                heights: &heights,
                peaks: &peaks,
                left_level: 0.7,
                right_level: 0.5,
                left_peak: 0.9,
                right_peak: 0.75,
                columns: &cols,
                phase_secs: 1.25,
                width: 240.0,
                height: 60.0,
                theme_accent: BLUE,
                secondary_color: YELLOW,
                tertiary_color: RED,
                background: BLACK,
                backdrop_mode: false,
            });
            assert!(!verts.is_empty(), "style {style:?} produced no vertices");
            assert_eq!(verts.len() % 3, 0, "style {style:?} not multiple of 3");
            assert!(
                inside(&verts, 240.0, 60.0),
                "style {style:?} had out-of-bounds vertex"
            );
        }
    }

    #[test]
    fn idle_hidden_produces_empty_geometry() {
        let settings = Settings {
            idle_style: IdleStyle::Hidden,
            ..Settings::default()
        };
        let silent = uniform(0.0);
        let cols = columns_with(0.0, 0.0);
        let verts = build_geometry(&RenderInput {
            style: Style::Bars,
            settings: &settings,
            heights: &silent,
            peaks: &silent,
            left_level: 0.0,
            right_level: 0.0,
            left_peak: 0.0,
            right_peak: 0.0,
            columns: &cols,
            phase_secs: 0.0,
            width: WIDTH,
            height: HEIGHT,
            theme_accent: BLUE,
            secondary_color: YELLOW,
            tertiary_color: RED,
            background: BLACK,
            backdrop_mode: false,
        });
        assert!(verts.is_empty());
    }

    #[test]
    fn backdrop_mode_uses_backdrop_opacity() {
        let settings = Settings {
            backdrop_opacity: 0.2,
            opacity: 1.0,
            ..Settings::default()
        };
        let heights = uniform(0.5);
        let cols = columns_with(-0.5, 0.5);
        let verts = build_geometry(&RenderInput {
            style: Style::Bars,
            settings: &settings,
            heights: &heights,
            peaks: &heights,
            left_level: 0.5,
            right_level: 0.5,
            left_peak: 0.5,
            right_peak: 0.5,
            columns: &cols,
            phase_secs: 0.0,
            width: WIDTH,
            height: HEIGHT,
            theme_accent: WHITE,
            secondary_color: YELLOW,
            tertiary_color: RED,
            background: BLACK,
            backdrop_mode: true,
        });
        assert!(!verts.is_empty());
        assert!(verts.iter().all(|v| v.colour.alpha_f() <= 0.25));
    }

    #[test]
    fn all_colour_and_gradient_modes_produce_valid_points() {
        let heights = uniform(0.6);
        let cols = columns_with(-0.4, 0.4);
        for cm in 0..crate::visualiser::COLOUR_MODE_COUNT {
            for gm in 0..crate::visualiser::GRADIENT_MODE_COUNT {
                let settings = Settings {
                    colour_mode: ColourMode::from_number(cm).unwrap(),
                    gradient_mode: GradientMode::from_number(gm).unwrap(),
                    use_three_stop: true,
                    vertical_fade: true,
                    ..Settings::default()
                };
                let verts = build_geometry(&RenderInput {
                    style: Style::Bars,
                    settings: &settings,
                    heights: &heights,
                    peaks: &heights,
                    left_level: 0.5,
                    right_level: 0.5,
                    left_peak: 0.5,
                    right_peak: 0.5,
                    columns: &cols,
                    phase_secs: 0.5,
                    width: WIDTH,
                    height: HEIGHT,
                    theme_accent: BLUE,
                    secondary_color: YELLOW,
                    tertiary_color: RED,
                    background: BLACK,
                    backdrop_mode: false,
                });
                let (pos, col) = to_points(&verts);
                assert_eq!(pos.len(), verts.len() * 2);
                assert_eq!(col.len(), verts.len() * 4);
            }
        }
    }

    #[test]
    fn legacy_bars_and_waveform_remain_exact() {
        assert_eq!(bars(&uniform(0.5), WIDTH, HEIGHT, &PLAIN).len(), BARS * 6);
        assert_eq!(
            mirrored_bars(&uniform(0.5), WIDTH, HEIGHT, &PLAIN).len(),
            BARS * 12
        );
        assert_eq!(
            waveform(&columns_with(-0.5, 0.5), WIDTH, HEIGHT, &GRADIENT).len(),
            (WaveformHistory::COLUMNS - 1) * 12
        );
    }

    #[test]
    fn to_points_premultiplies_alpha() {
        let half = Colour::from_bytes(255, 128, 0, 128);
        let (positions, colours) = to_points(&[vertex(1.0, 2.0, half), vertex(3.0, 4.0, RED)]);
        assert_eq!(positions, vec![1.0, 2.0, 3.0, 4.0]);
        assert_eq!(&colours[..4], &[128, 64, 0, 128]);
        assert_eq!(&colours[4..], &[255, 0, 0, 255]);
    }
}
