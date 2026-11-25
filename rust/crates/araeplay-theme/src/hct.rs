//! The HCT colour space: the hue and the chroma of the CAM16 appearance model, and the tone of CIELAB.
//!
//! The tone is the lightness that the contrast ratio of WCAG follows. A tone difference of 40 gives a
//! contrast of at least 3:1, and a difference of 50 gives at least 4.5:1. This is the colour space of the
//! Material colour utilities. The code is an own implementation of the published CAM16 equations.
//! It has no code of the Material library.
//!
//! A colour is an `u32` in the layout of `QRgb` (0xAARRGGBB). Input ignores the alpha value.
//! Output has the alpha value 0xff.

use std::f64::consts::PI;
use std::sync::LazyLock;

use crate::types::Hct;

type Vec3 = [f64; 3];

const EPSILON: f64 = 216.0 / 24389.0;
const KAPPA: f64 = 24389.0 / 27.0;

/// The red channel, 0 up to 255.
pub fn red(rgb: u32) -> i32 {
    ((rgb >> 16) & 0xff) as i32
}

/// The green channel, 0 up to 255.
pub fn green(rgb: u32) -> i32 {
    ((rgb >> 8) & 0xff) as i32
}

/// The blue channel, 0 up to 255.
pub fn blue(rgb: u32) -> i32 {
    (rgb & 0xff) as i32
}

/// An opaque colour from three 8 bit channels.
pub fn rgb(red: i32, green: i32, blue: i32) -> u32 {
    0xff00_0000 | ((red as u32 & 0xff) << 16) | ((green as u32 & 0xff) << 8) | (blue as u32 & 0xff)
}

fn clamp_tone(tone: f64) -> f64 {
    tone.clamp(0.0, 100.0)
}

fn sanitize_degrees(degrees: f64) -> f64 {
    let degrees = degrees % 360.0;
    if degrees < 0.0 {
        degrees + 360.0
    } else {
        degrees
    }
}

/// The linear value, 0 up to 100, of an 8 bit sRGB channel.
fn linearized(channel: i32) -> f64 {
    let normalized = f64::from(channel) / 255.0;
    let linear = if normalized <= 0.040449936 {
        normalized / 12.92
    } else {
        ((normalized + 0.055) / 1.055).powf(2.4)
    };
    linear * 100.0
}

/// The 8 bit sRGB channel for a linear value, 0 up to 100. A value outside the range is clamped.
fn delinearized(linear: f64) -> i32 {
    let normalized = linear.clamp(0.0, 100.0) / 100.0;
    let encoded = if normalized <= 0.0031308 {
        normalized * 12.92
    } else {
        1.055 * normalized.powf(1.0 / 2.4) - 0.055
    };
    ((encoded * 255.0).round() as i32).clamp(0, 255)
}

/// The luminance Y, 0 up to 100, of a tone.
fn y_from_tone(tone: f64) -> f64 {
    let fy = (tone + 16.0) / 116.0;
    let cube = fy * fy * fy;
    (if cube > EPSILON { cube } else { tone / KAPPA }) * 100.0
}

fn tone_from_y(y: f64) -> f64 {
    let normalized = y / 100.0;
    if normalized <= EPSILON {
        KAPPA * normalized
    } else {
        116.0 * normalized.cbrt() - 16.0
    }
}

fn xyz_from_linear(rgb: &Vec3) -> Vec3 {
    [
        0.41233895 * rgb[0] + 0.35762064 * rgb[1] + 0.18051042 * rgb[2],
        0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2],
        0.01932141 * rgb[0] + 0.11916382 * rgb[1] + 0.95034478 * rgb[2],
    ]
}

fn linear_from_xyz(xyz: &Vec3) -> Vec3 {
    [
        3.241377479238869 * xyz[0] - 1.537665240285185 * xyz[1] - 0.4988536684626805 * xyz[2],
        -0.9691452513005322 * xyz[0] + 1.875885345106787 * xyz[1] + 0.04156585616912063 * xyz[2],
        0.05562093689691305 * xyz[0] - 0.2039552456474213 * xyz[1] + 1.057179911122034 * xyz[2],
    ]
}

fn cam_rgb_from_xyz(xyz: &Vec3) -> Vec3 {
    [
        0.401288 * xyz[0] + 0.650173 * xyz[1] - 0.051461 * xyz[2],
        -0.250268 * xyz[0] + 1.204414 * xyz[1] + 0.045854 * xyz[2],
        -0.002079 * xyz[0] + 0.048952 * xyz[1] + 0.953127 * xyz[2],
    ]
}

fn xyz_from_cam_rgb(rgb: &Vec3) -> Vec3 {
    [
        1.862067855087233 * rgb[0] - 1.011254630531685 * rgb[1] + 0.1491867754444517 * rgb[2],
        0.3875265432361372 * rgb[0] + 0.6214474419314753 * rgb[1] - 0.008973985167612521 * rgb[2],
        -0.01584149884933386 * rgb[0] - 0.03412293802851557 * rgb[1] + 1.04996443687785 * rgb[2],
    ]
}

/// The fixed viewing conditions of the CAM16 model: the white point D65, a background of tone 50,
/// an average surround.
struct ViewingConditions {
    n: f64,
    aw: f64,
    nbb: f64,
    ncb: f64,
    c: f64,
    nc: f64,
    fl: f64,
    z: f64,
    rgb_d: Vec3,
}

impl ViewingConditions {
    fn new() -> Self {
        let white_point: Vec3 = [95.047, 100.0, 108.883];
        let adapting_luminance = 200.0 / PI * y_from_tone(50.0) / 100.0;
        let surround = 2.0;
        let white = cam_rgb_from_xyz(&white_point);
        let f = 0.8 + surround / 10.0;
        let c = if surround >= 0.9 {
            0.59 + (0.69 - 0.59) * ((f - 0.9) * 10.0)
        } else {
            0.525 + (0.59 - 0.525) * ((f - 0.8) * 10.0)
        };
        let d =
            (f * (1.0 - (1.0 / 3.6) * ((-adapting_luminance - 42.0) / 92.0).exp())).clamp(0.0, 1.0);
        let nc = f;
        let rgb_d: Vec3 = std::array::from_fn(|i| d * (100.0 / white[i]) + 1.0 - d);
        let k = 1.0 / (5.0 * adapting_luminance + 1.0);
        let k4 = k * k * k * k;
        let k4_f = 1.0 - k4;
        let fl = k4 * adapting_luminance + 0.1 * k4_f * k4_f * (5.0 * adapting_luminance).cbrt();
        let n = y_from_tone(50.0) / white_point[1];
        let z = 1.48 + n.sqrt();
        let nbb = 0.725 / n.powf(0.2);
        let ncb = nbb;
        let adapted: Vec3 = std::array::from_fn(|i| {
            let factor = (fl * rgb_d[i] * white[i] / 100.0).powf(0.42);
            400.0 * factor / (factor + 27.13)
        });
        let aw = (40.0 * adapted[0] + 20.0 * adapted[1] + adapted[2]) / 20.0 * nbb;
        Self {
            n,
            aw,
            nbb,
            ncb,
            c,
            nc,
            fl,
            z,
            rgb_d,
        }
    }
}

static CONDITIONS: LazyLock<ViewingConditions> = LazyLock::new(ViewingConditions::new);

/// The hue and the chroma of CAM16 for a colour in XYZ.
fn cam_from_xyz(xyz: &Vec3) -> (f64, f64) {
    let vc = &*CONDITIONS;
    let cone = cam_rgb_from_xyz(xyz);
    let response: Vec3 = std::array::from_fn(|i| {
        let adapted = vc.rgb_d[i] * cone[i];
        let factor = (vc.fl * adapted.abs() / 100.0).powf(0.42);
        (if adapted < 0.0 { -1.0 } else { 1.0 }) * 400.0 * factor / (factor + 27.13)
    });
    let a = (11.0 * response[0] - 12.0 * response[1] + response[2]) / 11.0;
    let b = (response[0] + response[1] - 2.0 * response[2]) / 9.0;
    let u = (20.0 * response[0] + 20.0 * response[1] + 21.0 * response[2]) / 20.0;
    let p2 = (40.0 * response[0] + 20.0 * response[1] + response[2]) / 20.0;
    let hue = sanitize_degrees(b.atan2(a) * 180.0 / PI);
    let ac = p2 * vc.nbb;
    let j = 100.0 * (ac / vc.aw).max(0.0).powf(vc.c * vc.z);
    let hue_prime = if hue < 20.14 { hue + 360.0 } else { hue };
    let e_hue = 0.25 * ((hue_prime * PI / 180.0 + 2.0).cos() + 3.8);
    let p1 = 50000.0 / 13.0 * e_hue * vc.nc * vc.ncb;
    let t = p1 * a.hypot(b) / (u + 0.305);
    let alpha = t.powf(0.9) * (1.64 - 0.29_f64.powf(vc.n)).powf(0.73);
    (hue, alpha * (j / 100.0).sqrt())
}

/// The XYZ colour for a lightness J, a chroma, and a hue of CAM16.
fn xyz_from_cam(j: f64, chroma: f64, hue: f64) -> Vec3 {
    let vc = &*CONDITIONS;
    let alpha = if chroma == 0.0 || j == 0.0 {
        0.0
    } else {
        chroma / (j / 100.0).sqrt()
    };
    let t = (alpha / (1.64 - 0.29_f64.powf(vc.n)).powf(0.73)).powf(1.0 / 0.9);
    let hue_radians = hue * PI / 180.0;
    let e_hue = 0.25 * ((hue_radians + 2.0).cos() + 3.8);
    let ac = vc.aw * (j / 100.0).powf(1.0 / (vc.c * vc.z));
    let p1 = e_hue * (50000.0 / 13.0) * vc.nc * vc.ncb;
    let p2 = ac / vc.nbb;
    let hue_sin = hue_radians.sin();
    let hue_cos = hue_radians.cos();
    let gamma = 23.0 * (p2 + 0.305) * t / (23.0 * p1 + 11.0 * t * hue_cos + 108.0 * t * hue_sin);
    let a = gamma * hue_cos;
    let b = gamma * hue_sin;
    let response: Vec3 = [
        (460.0 * p2 + 451.0 * a + 288.0 * b) / 1403.0,
        (460.0 * p2 - 891.0 * a - 261.0 * b) / 1403.0,
        (460.0 * p2 - 220.0 * a - 6300.0 * b) / 1403.0,
    ];
    let cone: Vec3 = std::array::from_fn(|i| {
        let magnitude = response[i].abs();
        let base = (27.13 * magnitude / (400.0 - magnitude)).max(0.0);
        let adapted =
            (if response[i] < 0.0 { -1.0 } else { 1.0 }) * (100.0 / vc.fl) * base.powf(1.0 / 0.42);
        adapted / vc.rgb_d[i]
    });
    xyz_from_cam_rgb(&cone)
}

/// The result of the search for one chroma: the colour in linear sRGB, and whether it is inside the gamut.
struct Solution {
    linear: Vec3,
    in_gamut: bool,
}

/// Solves for the colour at one chroma. It finds the lightness J whose luminance is the wanted one.
/// It gives `None` when the numbers are not finite.
fn solve_at_chroma(chroma: f64, hue: f64, target_y: f64) -> Option<Solution> {
    let mut low = 0.0;
    let mut high = 100.0;
    for _ in 0..32 {
        let middle = (low + high) / 2.0;
        let xyz = xyz_from_cam(middle, chroma, hue);
        if !xyz[1].is_finite() {
            return None;
        }
        if xyz[1] < target_y {
            low = middle;
        } else {
            high = middle;
        }
    }
    let linear = linear_from_xyz(&xyz_from_cam((low + high) / 2.0, chroma, hue));
    const TOLERANCE: f64 = 0.5;
    let in_gamut = linear
        .iter()
        .all(|value| value.is_finite() && *value >= -TOLERANCE && *value <= 100.0 + TOLERANCE);
    Some(Solution { linear, in_gamut })
}

fn rgb_from_linear(linear: &Vec3) -> u32 {
    rgb(
        delinearized(linear[0]),
        delinearized(linear[1]),
        delinearized(linear[2]),
    )
}

fn linear_of(colour: u32) -> Vec3 {
    [
        linearized(red(colour)),
        linearized(green(colour)),
        linearized(blue(colour)),
    ]
}

/// The HCT value of an sRGB colour. The alpha value is ignored.
pub fn hct_from_rgb(colour: u32) -> Hct {
    let xyz = xyz_from_linear(&linear_of(colour));
    let (hue, chroma) = cam_from_xyz(&xyz);
    Hct {
        hue,
        chroma,
        tone: tone_from_y(xyz[1]),
    }
}

/// The sRGB colour for a hue, a chroma, and a tone. The tone is kept. The hue is kept. When the sRGB
/// gamut has no colour with this chroma, the function gives the colour with the largest chroma that
/// fits. Result: opaque.
pub fn rgb_from_hct(hue: f64, chroma: f64, tone: f64) -> u32 {
    let tone = clamp_tone(tone);
    let chroma = chroma.max(0.0);
    if chroma < 0.0001 || tone < 0.0001 || tone > 99.9999 {
        let grey = delinearized(y_from_tone(tone));
        return rgb(grey, grey, grey);
    }
    let hue = sanitize_degrees(hue);
    let target_y = y_from_tone(tone);
    match solve_at_chroma(chroma, hue, target_y) {
        Some(solution) if solution.in_gamut => return rgb_from_linear(&solution.linear),
        _ => {}
    }
    // The gamut has no colour with this chroma. Search the largest chroma that fits.
    let mut low = 0.0;
    let mut high = chroma;
    for _ in 0..20 {
        let middle = (low + high) / 2.0;
        if solve_at_chroma(middle, hue, target_y).is_some_and(|solution| solution.in_gamut) {
            low = middle;
        } else {
            high = middle;
        }
    }
    // The colour of the largest chroma that fits is used even when its rounding is a little outside of the
    // gamut. Its channels are clamped. Grey is the fallback when the numbers are not finite.
    match solve_at_chroma(low, hue, target_y) {
        Some(solution) => rgb_from_linear(&solution.linear),
        None => {
            let grey = delinearized(target_y);
            rgb(grey, grey, grey)
        }
    }
}

/// The tone (L*) of an sRGB colour.
pub fn tone_of(colour: u32) -> f64 {
    tone_from_y(relative_luminance(colour) * 100.0)
}

/// The relative luminance of WCAG 2.x for an sRGB colour: 0 for black, 1 for white.
pub fn relative_luminance(colour: u32) -> f64 {
    xyz_from_linear(&linear_of(colour))[1] / 100.0
}

/// The contrast ratio of WCAG 2.x of two colours: 1 up to 21. The order of the colours does not matter.
pub fn contrast_ratio(first: u32, second: u32) -> f64 {
    let a = relative_luminance(first);
    let b = relative_luminance(second);
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The colour with the hue and the chroma of `colour` whose contrast ratio to `background` is at
/// least `minimum_ratio`. The function changes only the tone: lighter on a dark background, darker on
/// a light background. A colour that has the contrast already stays as it is. When even black or white
/// is not enough, the result is the one of the two with the larger contrast.
pub fn with_contrast(colour: u32, background: u32, minimum_ratio: f64) -> u32 {
    if contrast_ratio(colour, background) >= minimum_ratio {
        return colour;
    }
    let hct = hct_from_rgb(colour);
    // A dark background needs a lighter colour. A light background needs a darker colour.
    let lighter = tone_of(background) < 50.0;
    let step = if lighter { 1.0 } else { -1.0 };
    let mut best = colour;
    let mut tone = hct.tone;
    while (0.0..=100.0).contains(&tone) {
        best = rgb_from_hct(hct.hue, hct.chroma, tone);
        if contrast_ratio(best, background) >= minimum_ratio {
            return best;
        }
        tone += step;
    }
    best
}
