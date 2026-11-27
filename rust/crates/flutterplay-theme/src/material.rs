// SPDX-License-Identifier: GPL-3.0-or-later
//! Material 3 colour roles for a source colour, for a light scheme and for a dark scheme.
//!
//! All functions are pure: the same input gives the same output.
//!
//! Method: the hue and the chroma of the source colour give six tonal palettes (primary, secondary,
//! tertiary, error, neutral, neutral variant). Each role takes a colour of a palette at a fixed tone,
//! as the baseline of Material 3 does. Then the function moves the tone of a role until the contrast
//! rule is met (see below). Only the tone moves. The hue and the chroma stay.
//!
//! Contrast rule (ANDROID_DESIGN.md, section 6):
//!  - `primary` and `error` reach [`TEXT_CONTRAST`] on every surface and on their `on` colour.
//!    The tone of `primary` and `error` moves. The `on` colour keeps its tone.
//!  - The `on_*` colours of the containers, of `secondary`, and of `tertiary` reach [`TEXT_CONTRAST`]
//!    on the colour they belong to. The `on` colour moves there.
//!  - `on_surface`, `on_surface_variant`, and `on_background` reach [`TEXT_CONTRAST`] on every surface.
//!  - `outline` reaches [`CONTROL_CONTRAST`] on every surface.
//!
//! A source colour with almost no chroma (grey) gives a neutral scheme with no tint.

use crate::dynamic::{CONTROL_CONTRAST, TEXT_CONTRAST, source_colour};
use crate::hct::{hct_from_rgb, rgb_from_hct, with_contrast};

/// The source colour of an image with no clear colour. It is grey, so the scheme is neutral.
const NEUTRAL_SOURCE: u32 = 0xff80_8080;
/// A source colour with less chroma than this value gives a scheme with no tint.
const MIN_TINT_CHROMA: f64 = 5.0;

/// The chroma of the palettes (the baseline of Material 3).
const PRIMARY_MIN_CHROMA: f64 = 48.0;
const SECONDARY_CHROMA: f64 = 16.0;
const TERTIARY_CHROMA: f64 = 24.0;
const TERTIARY_HUE_SHIFT: f64 = 60.0;
const NEUTRAL_CHROMA: f64 = 4.0;
const NEUTRAL_VARIANT_CHROMA: f64 = 8.0;
const ERROR_HUE: f64 = 25.0;
const ERROR_CHROMA: f64 = 84.0;

const BLACK: u32 = 0xff00_0000;

/// The Material 3 colour roles of one scheme. Each colour is opaque, in the layout 0xAARRGGBB.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MaterialScheme {
    pub primary: u32,
    pub on_primary: u32,
    pub primary_container: u32,
    pub on_primary_container: u32,
    pub inverse_primary: u32,
    pub secondary: u32,
    pub on_secondary: u32,
    pub secondary_container: u32,
    pub on_secondary_container: u32,
    pub tertiary: u32,
    pub on_tertiary: u32,
    pub tertiary_container: u32,
    pub on_tertiary_container: u32,
    pub error: u32,
    pub on_error: u32,
    pub error_container: u32,
    pub on_error_container: u32,
    pub background: u32,
    pub on_background: u32,
    pub surface: u32,
    pub on_surface: u32,
    pub surface_variant: u32,
    pub on_surface_variant: u32,
    pub surface_tint: u32,
    pub inverse_surface: u32,
    pub inverse_on_surface: u32,
    pub outline: u32,
    pub outline_variant: u32,
    pub scrim: u32,
    pub surface_dim: u32,
    pub surface_bright: u32,
    pub surface_container_lowest: u32,
    pub surface_container_low: u32,
    pub surface_container: u32,
    pub surface_container_high: u32,
    pub surface_container_highest: u32,
}

/// The two schemes of one source colour.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MaterialPalette {
    pub source: u32,
    pub light: MaterialScheme,
    pub dark: MaterialScheme,
}

/// The hue and the chroma of a tonal palette.
#[derive(Clone, Copy)]
struct Tonal {
    hue: f64,
    chroma: f64,
}

impl Tonal {
    fn at(self, tone: f64) -> u32 {
        rgb_from_hct(self.hue, self.chroma, tone)
    }
}

struct Palettes {
    primary: Tonal,
    secondary: Tonal,
    tertiary: Tonal,
    error: Tonal,
    neutral: Tonal,
    neutral_variant: Tonal,
}

impl Palettes {
    fn of(source: u32) -> Self {
        let hct = hct_from_rgb(source);
        let tinted = hct.chroma >= MIN_TINT_CHROMA;
        let tint = |chroma: f64| if tinted { chroma } else { 0.0 };
        let tonal = |hue: f64, chroma: f64| Tonal { hue, chroma };
        Self {
            primary: tonal(hct.hue, tint(hct.chroma.max(PRIMARY_MIN_CHROMA))),
            secondary: tonal(hct.hue, tint(SECONDARY_CHROMA)),
            tertiary: tonal(hct.hue + TERTIARY_HUE_SHIFT, tint(TERTIARY_CHROMA)),
            error: tonal(ERROR_HUE, ERROR_CHROMA),
            neutral: tonal(hct.hue, tint(NEUTRAL_CHROMA)),
            neutral_variant: tonal(hct.hue, tint(NEUTRAL_VARIANT_CHROMA)),
        }
    }
}

/// The start tones of the roles. The contrast rule can move a tone.
struct Tones {
    accent: f64,
    on_accent: f64,
    accent_container: f64,
    on_accent_container: f64,
    inverse_primary: f64,
    surface: f64,
    surface_dim: f64,
    surface_bright: f64,
    container_lowest: f64,
    container_low: f64,
    container: f64,
    container_high: f64,
    container_highest: f64,
    on_surface: f64,
    surface_variant: f64,
    on_surface_variant: f64,
    inverse_surface: f64,
    inverse_on_surface: f64,
    outline: f64,
    outline_variant: f64,
}

const LIGHT: Tones = Tones {
    accent: 40.0,
    on_accent: 100.0,
    accent_container: 90.0,
    on_accent_container: 10.0,
    inverse_primary: 80.0,
    surface: 98.0,
    surface_dim: 87.0,
    surface_bright: 98.0,
    container_lowest: 100.0,
    container_low: 96.0,
    container: 94.0,
    container_high: 92.0,
    container_highest: 90.0,
    on_surface: 10.0,
    surface_variant: 90.0,
    on_surface_variant: 30.0,
    inverse_surface: 20.0,
    inverse_on_surface: 95.0,
    outline: 50.0,
    outline_variant: 80.0,
};

const DARK: Tones = Tones {
    accent: 80.0,
    on_accent: 20.0,
    accent_container: 30.0,
    on_accent_container: 90.0,
    inverse_primary: 40.0,
    surface: 6.0,
    surface_dim: 6.0,
    surface_bright: 24.0,
    container_lowest: 4.0,
    container_low: 10.0,
    container: 12.0,
    container_high: 17.0,
    container_highest: 22.0,
    on_surface: 90.0,
    surface_variant: 30.0,
    on_surface_variant: 80.0,
    inverse_surface: 90.0,
    inverse_on_surface: 20.0,
    outline: 60.0,
    outline_variant: 30.0,
};

/// `colour` with the tone moved until its contrast to every background is at least `ratio`.
fn fit(colour: u32, backgrounds: &[u32], ratio: f64) -> u32 {
    backgrounds.iter().fold(colour, |fitted, background| {
        with_contrast(fitted, *background, ratio)
    })
}

/// A colour and its `on` colour. The `on` colour starts at `on_tone` and gets its contrast to the colour.
fn pair(palette: Tonal, tone: f64, on_tone: f64) -> (u32, u32) {
    let colour = palette.at(tone);
    (
        colour,
        with_contrast(palette.at(on_tone), colour, TEXT_CONTRAST),
    )
}

fn build(palettes: &Palettes, tones: &Tones) -> MaterialScheme {
    let surface = palettes.neutral.at(tones.surface);
    let surface_dim = palettes.neutral.at(tones.surface_dim);
    let surface_bright = palettes.neutral.at(tones.surface_bright);
    let lowest = palettes.neutral.at(tones.container_lowest);
    let low = palettes.neutral.at(tones.container_low);
    let container = palettes.neutral.at(tones.container);
    let high = palettes.neutral.at(tones.container_high);
    let highest = palettes.neutral.at(tones.container_highest);
    let surfaces = [
        surface,
        surface_dim,
        surface_bright,
        lowest,
        low,
        container,
        high,
        highest,
    ];

    // `primary` and `error` are text and icon colours on the surfaces, and the base of their `on` colours.
    // The surfaces and the `on` colour fix them: the tone of the base moves, the `on` colour stays.
    let on_primary = palettes.primary.at(tones.on_accent);
    let primary = fit(
        palettes.primary.at(tones.accent),
        &[&surfaces[..], &[on_primary]].concat(),
        TEXT_CONTRAST,
    );
    let on_error = palettes.error.at(tones.on_accent);
    let error = fit(
        palettes.error.at(tones.accent),
        &[&surfaces[..], &[on_error]].concat(),
        TEXT_CONTRAST,
    );
    let (primary_container, on_primary_container) = pair(
        palettes.primary,
        tones.accent_container,
        tones.on_accent_container,
    );
    let (secondary, on_secondary) = pair(palettes.secondary, tones.accent, tones.on_accent);
    let (secondary_container, on_secondary_container) = pair(
        palettes.secondary,
        tones.accent_container,
        tones.on_accent_container,
    );
    let (tertiary, on_tertiary) = pair(palettes.tertiary, tones.accent, tones.on_accent);
    let (tertiary_container, on_tertiary_container) = pair(
        palettes.tertiary,
        tones.accent_container,
        tones.on_accent_container,
    );
    let (error_container, on_error_container) = pair(
        palettes.error,
        tones.accent_container,
        tones.on_accent_container,
    );

    let on_surface = fit(
        palettes.neutral.at(tones.on_surface),
        &surfaces,
        TEXT_CONTRAST,
    );
    let surface_variant = palettes.neutral_variant.at(tones.surface_variant);
    let on_surface_variant = fit(
        palettes.neutral_variant.at(tones.on_surface_variant),
        &[&surfaces[..], &[surface_variant]].concat(),
        TEXT_CONTRAST,
    );
    let outline = fit(
        palettes.neutral_variant.at(tones.outline),
        &surfaces,
        CONTROL_CONTRAST,
    );
    let inverse_surface = palettes.neutral.at(tones.inverse_surface);
    let inverse_on_surface = with_contrast(
        palettes.neutral.at(tones.inverse_on_surface),
        inverse_surface,
        TEXT_CONTRAST,
    );
    let inverse_primary = with_contrast(
        palettes.primary.at(tones.inverse_primary),
        inverse_surface,
        TEXT_CONTRAST,
    );

    MaterialScheme {
        primary,
        on_primary,
        primary_container,
        on_primary_container,
        inverse_primary,
        secondary,
        on_secondary,
        secondary_container,
        on_secondary_container,
        tertiary,
        on_tertiary,
        tertiary_container,
        on_tertiary_container,
        error,
        on_error,
        error_container,
        on_error_container,
        background: surface,
        on_background: on_surface,
        surface,
        on_surface,
        surface_variant,
        on_surface_variant,
        surface_tint: primary,
        inverse_surface,
        inverse_on_surface,
        outline,
        outline_variant: palettes.neutral_variant.at(tones.outline_variant),
        scrim: BLACK,
        surface_dim,
        surface_bright,
        surface_container_lowest: lowest,
        surface_container_low: low,
        surface_container: container,
        surface_container_high: high,
        surface_container_highest: highest,
    }
}

/// The Material 3 colour roles for a source colour (the alpha value is ignored).
pub fn material_from_source(source: u32) -> MaterialPalette {
    let palettes = Palettes::of(source);
    MaterialPalette {
        source: source | 0xff00_0000,
        light: build(&palettes, &LIGHT),
        dark: build(&palettes, &DARK),
    }
}

/// The Material 3 colour roles for an image of RGBA pixels (4 bytes for each pixel: red, green, blue,
/// alpha; not premultiplied), row by row. The source colour comes from [`source_colour`]. An image
/// with no clear colour gives a neutral scheme. `None` when the length of the data does not fit the size.
pub fn material_from_image(rgba: &[u8], width: usize, height: usize) -> Option<MaterialPalette> {
    if width.checked_mul(height)?.checked_mul(4)? != rgba.len() {
        return None;
    }
    let source = source_colour(rgba, width, height).unwrap_or(NEUTRAL_SOURCE);
    Some(material_from_source(source))
}
