//! Compares the Rust code with `golden/golden.txt`, the values of the C++ code before the port.
//!
//! Tolerances:
//! - Doubles (hue, chroma, tone, luminance, contrast ratio, fade): 1e-9, relative to the larger of the
//!   value and 1. The Rust code is the same algorithm in f64. Only the maths library can differ in the
//!   last bits, so 1e-9 leaves room for that and still finds any change of a formula or a constant.
//!   This is much tighter than the tolerance of the C++ tests (hue 1.0, chroma 1.5, tone 0.5), which
//!   compare with published values of another implementation.
//! - Colours (8 bit channels, ARGB integers) and the presence of a palette or a source colour: exact.

use std::collections::HashMap;

use flutterplay_theme::{ColorSet, Palette, Scheme};
use flutterplay_theme::{
    contrast_ratio, faded_text, hct_from_rgb, palette_from_source, relative_luminance,
    rgb_from_hct, source_colour, tone_of, with_contrast,
};

const GOLDEN: &str = include_str!("../golden/golden.txt");
const DOUBLE_TOLERANCE: f64 = 1e-9;

fn close(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() <= DOUBLE_TOLERANCE * expected.abs().max(1.0)
}

fn rgb(red: u32, green: u32, blue: u32) -> u32 {
    0xff00_0000 | (red << 16) | (green << 8) | blue
}

fn rgb_from(fields: &[&str]) -> u32 {
    rgb(
        fields[0].parse().unwrap(),
        fields[1].parse().unwrap(),
        fields[2].parse().unwrap(),
    )
}

fn double(text: &str) -> f64 {
    text.parse().unwrap()
}

fn lines_of(kind: &str) -> Vec<Vec<&'static str>> {
    GOLDEN
        .lines()
        .filter(|line| line.split(' ').next() == Some(kind))
        .map(|line| line.split(' ').skip(1).collect())
        .collect()
}

#[test]
fn golden_file_has_enough_colours() {
    let total: usize = [
        "hct",
        "rgbfromhct",
        "contrast",
        "withcontrast",
        "fadedtext",
        "palette",
        "source",
    ]
    .iter()
    .map(|kind| lines_of(kind).len())
    .sum();
    assert!(total >= 1000, "only {total} golden lines");
    assert!(lines_of("hct").len() >= 1000);
}

#[test]
fn hct_from_rgb_matches() {
    for fields in lines_of("hct") {
        let hct = hct_from_rgb(rgb_from(&fields));
        assert!(
            close(hct.hue, double(fields[3])),
            "hue of {fields:?}: {}",
            hct.hue
        );
        assert!(
            close(hct.chroma, double(fields[4])),
            "chroma of {fields:?}: {}",
            hct.chroma
        );
        assert!(
            close(hct.tone, double(fields[5])),
            "tone of {fields:?}: {}",
            hct.tone
        );
    }
}

#[test]
fn rgb_from_hct_matches() {
    let lines = lines_of("rgbfromhct");
    assert!(lines.len() >= 1000);
    for fields in lines {
        let actual = rgb_from_hct(double(fields[0]), double(fields[1]), double(fields[2]));
        assert_eq!(actual, rgb_from(&fields[3..]), "rgbfromhct {fields:?}");
    }
}

#[test]
fn contrast_and_luminance_match() {
    for fields in lines_of("contrast") {
        let first = rgb_from(&fields[0..3]);
        let second = rgb_from(&fields[3..6]);
        assert!(
            close(relative_luminance(first), double(fields[6])),
            "{fields:?}"
        );
        assert!(close(tone_of(first), double(fields[7])), "{fields:?}");
        assert!(
            close(contrast_ratio(first, second), double(fields[8])),
            "{fields:?}"
        );
    }
}

#[test]
fn with_contrast_matches() {
    for fields in lines_of("withcontrast") {
        let actual = with_contrast(
            rgb_from(&fields[0..3]),
            rgb_from(&fields[3..6]),
            double(fields[6]),
        );
        assert_eq!(actual, rgb_from(&fields[7..10]), "withcontrast {fields:?}");
    }
}

#[test]
fn faded_text_matches() {
    for fields in lines_of("fadedtext") {
        let actual = faded_text(
            rgb_from(&fields[0..3]),
            rgb_from(&fields[3..6]),
            double(fields[6]),
        );
        assert_eq!(actual, rgb_from(&fields[7..10]), "fadedtext {fields:?}");
    }
}

fn set_from(values: &[u32]) -> ColorSet {
    ColorSet {
        background: values[0],
        alternate_background: values[1],
        text: values[2],
        secondary_text: values[3],
        link: values[4],
        visited_link: values[5],
        negative_text: values[6],
        neutral_text: values[7],
        positive_text: values[8],
        accent: values[9],
    }
}

/// Reads one scheme: 6 sets of 10 integers, then the fade. Returns the scheme and the rest.
fn scheme_from<'a>(fields: &'a [&'a str]) -> (Scheme, &'a [&'a str]) {
    let values: Vec<u32> = fields[..60]
        .iter()
        .map(|text| text.parse().unwrap())
        .collect();
    let scheme = Scheme {
        window: set_from(&values[0..10]),
        view: set_from(&values[10..20]),
        button: set_from(&values[20..30]),
        header: set_from(&values[30..40]),
        selection: set_from(&values[40..50]),
        tooltip: set_from(&values[50..60]),
        disabled_fade: double(fields[60]),
    };
    (scheme, &fields[61..])
}

#[test]
fn palettes_match() {
    let lines = lines_of("palette");
    assert!(lines.len() >= 300);
    let mut made = 0;
    let mut refused = 0;
    for fields in lines {
        let source: u32 = fields[0].parse().unwrap();
        let actual = palette_from_source(source);
        if fields[1] == "none" {
            assert!(actual.is_none(), "palette {source:#x} should have none");
            refused += 1;
            continue;
        }
        let actual = actual.unwrap_or_else(|| panic!("palette {source:#x} should exist"));
        let (light, rest) = scheme_from(&fields[3..]);
        let (dark, rest) = scheme_from(rest);
        assert!(rest.is_empty());
        let expected = Palette {
            source: fields[2].parse().unwrap(),
            light,
            dark,
        };
        // Colours are exact. The fade is a double.
        assert!(close(
            actual.light.disabled_fade,
            expected.light.disabled_fade
        ));
        assert!(close(
            actual.dark.disabled_fade,
            expected.dark.disabled_fade
        ));
        let mut actual_exact = actual;
        actual_exact.light.disabled_fade = expected.light.disabled_fade;
        actual_exact.dark.disabled_fade = expected.dark.disabled_fade;
        assert_eq!(actual_exact, expected, "palette {source:#x}");
        made += 1;
    }
    assert!(made > 250 && refused > 0, "made {made}, refused {refused}");
}

/// The linear congruential generator of `golden/gen_golden.cpp`.
struct Lcg(u32);

impl Lcg {
    fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(2_654_435_761).wrapping_add(12345))
    }

    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.0 >> 8
    }
}

/// The test images of `golden/gen_golden.cpp`, as RGBA bytes.
fn make_image(kind: u32, seed: u32) -> (Vec<u8>, usize, usize) {
    let mut rng = Lcg::new(seed);
    let (width, height) = if kind == 3 { (128, 100) } else { (48, 40) };
    let base = rng.next();
    let strip_a = rng.next();
    let strip_b = rng.next();
    let grey = (rng.next() % 256) as u8;
    let channels = |value: u32| [(value >> 16) as u8, (value >> 8) as u8, value as u8];
    let mut bytes = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        for x in 0..width {
            let (colour, alpha): ([u8; 3], u8) = match kind {
                0 => (channels(rng.next()), 255),
                1 => {
                    let value = if x < width / 3 {
                        strip_a
                    } else if y > height * 2 / 3 {
                        strip_b
                    } else {
                        base
                    };
                    (channels(value), 255)
                }
                2 => {
                    let colour = if x < width / 4 {
                        channels(strip_a)
                    } else {
                        [grey; 3]
                    };
                    (colour, if (x + y) % 5 == 0 { 0 } else { 255 })
                }
                _ => {
                    let value = rng.next();
                    (
                        [
                            100 + (value % 40) as u8,
                            100 + ((value >> 6) % 40) as u8,
                            100 + ((value >> 12) % 40) as u8,
                        ],
                        255,
                    )
                }
            };
            bytes.extend_from_slice(&[colour[0], colour[1], colour[2], alpha]);
        }
    }
    (bytes, width, height)
}

#[test]
fn source_colours_match() {
    let mut seen = HashMap::new();
    for fields in lines_of("source") {
        let kind: u32 = fields[0].parse().unwrap();
        let seed: u32 = fields[1].parse().unwrap();
        let (bytes, width, height) = make_image(kind, seed);
        let actual = source_colour(&bytes, width, height);
        let expected = (fields[2] == "some").then(|| rgb_from(&fields[3..6]));
        assert_eq!(actual, expected, "source image {kind} {seed}");
        *seen.entry(expected.is_some()).or_insert(0) += 1;
    }
    assert!(seen.get(&true).copied().unwrap_or(0) >= 40);
}
