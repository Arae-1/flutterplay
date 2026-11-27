//! Dynamic colours in the style of Material 3, calculated from a cover image.
//!
//! All functions are pure: the same input gives the same output.
//!
//! Method:
//!  1. [`source_colour`] reads the pixels. It groups them into colour bins, and scores each bin with the
//!     population of its hue and its chroma (the scoring of the Material colour utilities). The best bin
//!     is the source colour. A cover with no colour (grey, black, white) or with no opaque pixel has no
//!     source colour. The caller scales a large image down first ([`SAMPLE_SIDE`] is the side to use).
//!  2. [`palette_from_source`] keeps only the hue and the chroma of the source colour. It takes colours
//!     with fixed tones in the HCT colour space, for a light scheme and for a dark scheme. The accent has
//!     a strong chroma. The surfaces have a small chroma of the same hue, so they carry a weak tint.
//!  3. A source colour that is too dark or too light does not matter, because only the hue and the
//!     chroma stay.
//!
//! The colours are grouped like the colour sets of KDE and Kirigami (Window, View, Button, Header,
//! Selection, Tooltip).
//!
//! Contrast: for each colour set, the function checks each pair of text and background against the
//! limits in [`TEXT_CONTRAST`] and [`CONTROL_CONTRAST`]. It moves the tone of a text colour (hue and
//! chroma stay) until the limit is met. When no tone meets a limit, or the check of the end result
//! fails, the function gives no scheme, and the application uses the colours of the system.

use crate::hct::{blue, contrast_ratio, green, hct_from_rgb, red, rgb, rgb_from_hct, tone_of};
use crate::types::{ColorSet, Palette, Scheme};

/// Normal text on its background.
pub const TEXT_CONTRAST: f64 = 4.5;
/// Large text, icons, marks of controls, and disabled text.
pub const CONTROL_CONTRAST: f64 = 3.0;
/// The side, in pixels, that the caller scales an image to before it reads the colours.
pub const SAMPLE_SIDE: u32 = 128;
/// The most that disabled text fades (the value of the default scheme of KDE).
pub const MAX_DISABLED_FADE: f64 = 0.65;

/// A source colour needs at least this chroma. A cover with less chroma is grey for the application.
const MIN_SOURCE_CHROMA: f64 = 10.0;
/// The hue of a colour needs at least this share of the opaque pixels (after the smoothing over the hues).
const MIN_HUE_SHARE: f64 = 0.02;
/// The scoring of the Material colour utilities: the weight of the share of the hue, and the chroma
/// that a good colour has.
const SHARE_WEIGHT: f64 = 0.7;
const TARGET_CHROMA: f64 = 48.0;
/// A pixel with less alpha than this value does not count.
const MIN_ALPHA: u8 = 128;
/// The smoothing of the hue share covers this many degrees around a hue.
const HUE_SMOOTHING_BEFORE: i32 = 14;
const HUE_SMOOTHING_AFTER: i32 = 15;
/// The pixels go into bins of 5 bits for each channel.
const BIN_BITS: u32 = 5;
const BIN_COUNT: usize = 1 << (3 * BIN_BITS);

/// The chroma of the accent colour is the chroma of the source colour inside these limits.
const ACCENT_MIN_CHROMA: f64 = 40.0;
const ACCENT_MAX_CHROMA: f64 = 70.0;
/// The chroma of the surfaces (the weak tint) and of the text.
const SURFACE_CHROMA: f64 = 8.0;
const VIEW_CHROMA: f64 = 6.0;
const TEXT_CHROMA: f64 = 6.0;
const TERTIARY_CHROMA: f64 = 36.0;
const TERTIARY_HUE_SHIFT: f64 = 60.0;
/// The hue and the chroma of the colours for an error, a warning, and a success.
const NEGATIVE_HUE: f64 = 25.0;
const NEUTRAL_HUE: f64 = 60.0;
const POSITIVE_HUE: f64 = 145.0;
const STATUS_CHROMA: f64 = 70.0;
/// Main text gets a larger contrast than the limit.
const PREFERRED_TEXT_CONTRAST: f64 = 7.0;
/// The step of the search for the fade of disabled text.
const FADE_STEP: f64 = 0.05;

/// The tones of the text colours of a colour set.
struct TextTones {
    text: f64,
    secondary: f64,
    /// The tone of links, status colours, and the accent.
    accent: f64,
}

/// The tones of the surfaces of a colour set: the background and the alternate background.
struct SurfaceTones {
    background: f64,
    alternate: f64,
}

struct SchemeTones {
    window: SurfaceTones,
    view: SurfaceTones,
    button: SurfaceTones,
    header: SurfaceTones,
    tooltip: SurfaceTones,
    /// For window, view, button, and header.
    text: TextTones,
    tooltip_text: TextTones,
    /// The tone of text on the accent colour.
    on_accent: f64,
}

const fn surface(background: f64, alternate: f64) -> SurfaceTones {
    SurfaceTones {
        background,
        alternate,
    }
}

const fn text_tones(text: f64, secondary: f64, accent: f64) -> TextTones {
    TextTones {
        text,
        secondary,
        accent,
    }
}

const LIGHT_TONES: SchemeTones = SchemeTones {
    window: surface(96.0, 91.0),
    view: surface(99.0, 95.0),
    button: surface(90.0, 85.0),
    header: surface(93.0, 89.0),
    tooltip: surface(20.0, 25.0),
    text: text_tones(10.0, 35.0, 40.0),
    tooltip_text: text_tones(95.0, 75.0, 80.0),
    on_accent: 100.0,
};

const DARK_TONES: SchemeTones = SchemeTones {
    window: surface(8.0, 13.0),
    view: surface(5.0, 10.0),
    button: surface(18.0, 23.0),
    header: surface(12.0, 16.0),
    tooltip: surface(90.0, 85.0),
    text: text_tones(90.0, 70.0, 80.0),
    tooltip_text: text_tones(10.0, 35.0, 40.0),
    on_accent: 20.0,
};

/// The colour with the given hue and chroma whose contrast to every background meets `ratio`. The tone
/// starts at `start_tone` and moves away from the backgrounds, one step at a time, until the limit is
/// met. `None` when no tone meets it.
fn with_contrast(
    hue: f64,
    chroma: f64,
    start_tone: f64,
    backgrounds: &[u32],
    ratio: f64,
) -> Option<u32> {
    let background_tone: f64 =
        backgrounds.iter().map(|c| tone_of(*c)).sum::<f64>() / backgrounds.len() as f64;
    let direction = if background_tone < 50.0 { 1.0 } else { -1.0 };
    let mut tone = start_tone;
    while (0.0..=100.0).contains(&tone) {
        let colour = rgb_from_hct(hue, chroma, tone);
        if backgrounds
            .iter()
            .all(|background| contrast_ratio(colour, *background) >= ratio)
        {
            return Some(colour);
        }
        tone += direction;
    }
    None
}

/// A colour set with the given surfaces. The text colours get their contrast against both surfaces.
fn build_set(
    hue: f64,
    accent_chroma: f64,
    background: u32,
    alternate: u32,
    tones: &TextTones,
) -> Option<ColorSet> {
    let surfaces = [background, alternate];
    let status = |status_hue: f64| {
        with_contrast(
            status_hue,
            STATUS_CHROMA,
            tones.accent,
            &surfaces,
            TEXT_CONTRAST,
        )
    };
    Some(ColorSet {
        background,
        alternate_background: alternate,
        text: with_contrast(
            hue,
            TEXT_CHROMA,
            tones.text,
            &surfaces,
            PREFERRED_TEXT_CONTRAST,
        )?,
        secondary_text: with_contrast(hue, TEXT_CHROMA, tones.secondary, &surfaces, TEXT_CONTRAST)?,
        link: with_contrast(hue, accent_chroma, tones.accent, &surfaces, TEXT_CONTRAST)?,
        visited_link: with_contrast(
            hue + TERTIARY_HUE_SHIFT,
            TERTIARY_CHROMA,
            tones.accent,
            &surfaces,
            TEXT_CONTRAST,
        )?,
        negative_text: status(NEGATIVE_HUE)?,
        neutral_text: status(NEUTRAL_HUE)?,
        positive_text: status(POSITIVE_HUE)?,
        accent: with_contrast(
            hue,
            accent_chroma,
            tones.accent,
            &surfaces,
            CONTROL_CONTRAST,
        )?,
    })
}

fn sets_of(scheme: &Scheme) -> [&ColorSet; 6] {
    [
        &scheme.window,
        &scheme.view,
        &scheme.button,
        &scheme.header,
        &scheme.selection,
        &scheme.tooltip,
    ]
}

/// The largest fade, at most [`MAX_DISABLED_FADE`], that keeps the contrast of disabled text in every
/// colour set. `None` when no fade does.
fn disabled_fade_for(scheme: &Scheme) -> Option<f64> {
    let mut fade = MAX_DISABLED_FADE;
    while fade > 0.0 {
        if sets_of(scheme).iter().all(|set| fade_is_good(set, fade)) {
            return Some(fade);
        }
        fade -= FADE_STEP;
    }
    None
}

fn fade_is_good(set: &ColorSet, fade: f64) -> bool {
    contrast_ratio(faded_text(set.text, set.background, fade), set.background) >= CONTROL_CONTRAST
        && contrast_ratio(
            faded_text(set.text, set.alternate_background, fade),
            set.alternate_background,
        ) >= CONTROL_CONTRAST
}

fn build_scheme(tones: &SchemeTones, hue: f64, accent_chroma: f64) -> Option<Scheme> {
    let surface_of = |chroma: f64, tone: f64| rgb_from_hct(hue, chroma, tone);
    let window_background = surface_of(SURFACE_CHROMA, tones.window.background);
    let window_alternate = surface_of(SURFACE_CHROMA, tones.window.alternate);
    let view_background = surface_of(VIEW_CHROMA, tones.view.background);
    let view_alternate = surface_of(VIEW_CHROMA, tones.view.alternate);
    let button_background = surface_of(SURFACE_CHROMA, tones.button.background);
    let button_alternate = surface_of(SURFACE_CHROMA, tones.button.alternate);
    let header_background = surface_of(SURFACE_CHROMA, tones.header.background);
    let header_alternate = surface_of(SURFACE_CHROMA, tones.header.alternate);
    let tooltip_background = surface_of(SURFACE_CHROMA, tones.tooltip.background);
    let tooltip_alternate = surface_of(SURFACE_CHROMA, tones.tooltip.alternate);

    let window = build_set(
        hue,
        accent_chroma,
        window_background,
        window_alternate,
        &tones.text,
    )?;
    let view = build_set(
        hue,
        accent_chroma,
        view_background,
        view_alternate,
        &tones.text,
    )?;
    let button = build_set(
        hue,
        accent_chroma,
        button_background,
        button_alternate,
        &tones.text,
    )?;
    let header = build_set(
        hue,
        accent_chroma,
        header_background,
        header_alternate,
        &tones.text,
    )?;
    let tooltip = build_set(
        hue,
        accent_chroma,
        tooltip_background,
        tooltip_alternate,
        &tones.tooltip_text,
    )?;
    // The accent fill must stand out from every surface of the window.
    let accent = with_contrast(
        hue,
        accent_chroma,
        tones.text.accent,
        &[
            window_background,
            window_alternate,
            view_background,
            view_alternate,
            button_background,
            button_alternate,
            header_background,
            header_alternate,
        ],
        CONTROL_CONTRAST,
    )?;
    let on_accent = with_contrast(hue, TEXT_CHROMA, tones.on_accent, &[accent], TEXT_CONTRAST)?;
    // On the accent fill, every text colour is the colour for text on the accent.
    let selection = ColorSet {
        background: accent,
        alternate_background: accent,
        text: on_accent,
        secondary_text: on_accent,
        link: on_accent,
        visited_link: on_accent,
        negative_text: on_accent,
        neutral_text: on_accent,
        positive_text: on_accent,
        accent: on_accent,
    };
    let mut scheme = Scheme {
        window,
        view,
        button,
        header,
        selection,
        tooltip,
        disabled_fade: 0.0,
    };
    scheme.disabled_fade = disabled_fade_for(&scheme)?;
    meets_contrast(&scheme).then_some(scheme)
}

#[derive(Clone, Copy, Default)]
struct Bin {
    count: u32,
    red: u64,
    green: u64,
    blue: u64,
}

struct Candidate {
    colour: u32,
    hue: f64,
    chroma: f64,
}

fn hue_index(hue: f64) -> usize {
    (hue.floor() as usize) % 360
}

/// The source colour of an image of RGBA pixels (4 bytes for each pixel: red, green, blue, alpha; not
/// premultiplied), row by row. `None` for an image with no clear colour, or when the length of the data
/// does not fit the size.
pub fn source_colour(rgba: &[u8], width: usize, height: usize) -> Option<u32> {
    if width.checked_mul(height)?.checked_mul(4)? != rgba.len() {
        return None;
    }
    let mut bins = vec![Bin::default(); BIN_COUNT];
    let mut opaque: u64 = 0;
    let shift = 8 - BIN_BITS;
    for pixel in rgba.as_chunks::<4>().0 {
        if pixel[3] < MIN_ALPHA {
            continue;
        }
        let key = ((usize::from(pixel[0]) >> shift) << (2 * BIN_BITS))
            | ((usize::from(pixel[1]) >> shift) << BIN_BITS)
            | (usize::from(pixel[2]) >> shift);
        let bin = &mut bins[key];
        bin.count += 1;
        bin.red += u64::from(pixel[0]);
        bin.green += u64::from(pixel[1]);
        bin.blue += u64::from(pixel[2]);
        opaque += 1;
    }
    if opaque == 0 {
        return None;
    }

    let mut candidates = Vec::new();
    let mut hue_share = [0.0_f64; 360];
    for bin in bins.iter().filter(|bin| bin.count != 0) {
        let count = u64::from(bin.count);
        let colour = rgb(
            (bin.red / count) as i32,
            (bin.green / count) as i32,
            (bin.blue / count) as i32,
        );
        let hct = hct_from_rgb(colour);
        hue_share[hue_index(hct.hue)] += f64::from(bin.count) / opaque as f64;
        candidates.push(Candidate {
            colour,
            hue: hct.hue,
            chroma: hct.chroma,
        });
    }
    // The share of a hue includes the hues around it.
    let mut smoothed = [0.0_f64; 360];
    for (hue, share) in hue_share.iter().enumerate() {
        for offset in -HUE_SMOOTHING_BEFORE..HUE_SMOOTHING_AFTER {
            smoothed[(hue as i32 + offset + 360) as usize % 360] += share;
        }
    }

    let mut best: Option<u32> = None;
    let mut best_score = 0.0;
    for candidate in &candidates {
        let share = smoothed[hue_index(candidate.hue)];
        if candidate.chroma < MIN_SOURCE_CHROMA || share <= MIN_HUE_SHARE {
            continue;
        }
        let chroma_weight = if candidate.chroma < TARGET_CHROMA {
            0.1
        } else {
            0.3
        };
        let score =
            share * 100.0 * SHARE_WEIGHT + (candidate.chroma - TARGET_CHROMA) * chroma_weight;
        if best.is_none() || score > best_score {
            best = Some(candidate.colour);
            best_score = score;
        }
    }
    best
}

/// The schemes for a source colour. `None` when a scheme cannot meet the contrast limits.
pub fn palette_from_source(source: u32) -> Option<Palette> {
    let hct = hct_from_rgb(source);
    if hct.chroma < MIN_SOURCE_CHROMA {
        return None;
    }
    let accent_chroma = hct.chroma.clamp(ACCENT_MIN_CHROMA, ACCENT_MAX_CHROMA);
    Some(Palette {
        source: source | 0xff00_0000,
        light: build_scheme(&LIGHT_TONES, hct.hue, accent_chroma)?,
        dark: build_scheme(&DARK_TONES, hct.hue, accent_chroma)?,
    })
}

/// The schemes of an image: [`source_colour`] and then [`palette_from_source`].
pub fn palette_from_image(rgba: &[u8], width: usize, height: usize) -> Option<Palette> {
    palette_from_source(source_colour(rgba, width, height)?)
}

/// True when every pair of text and background of the scheme meets its limit of the contrast ratio.
pub fn meets_contrast(scheme: &Scheme) -> bool {
    let set_is_good = |set: &ColorSet| {
        let on_both = |foreground: u32, limit: f64| {
            contrast_ratio(foreground, set.background) >= limit
                && contrast_ratio(foreground, set.alternate_background) >= limit
        };
        [
            set.text,
            set.secondary_text,
            set.link,
            set.visited_link,
            set.negative_text,
            set.neutral_text,
            set.positive_text,
        ]
        .iter()
        .all(|foreground| on_both(*foreground, TEXT_CONTRAST))
            && on_both(set.accent, CONTROL_CONTRAST)
    };
    if scheme.disabled_fade < 0.0 || scheme.disabled_fade > MAX_DISABLED_FADE {
        return false;
    }
    let sets = sets_of(scheme);
    let all_good = sets
        .iter()
        .all(|set| set_is_good(set) && fade_is_good(set, scheme.disabled_fade));
    // The accent fill must also stand out from the surfaces of the window.
    let fill = scheme.selection.background;
    let fill_stands_out = sets[..4].iter().all(|set| {
        contrast_ratio(fill, set.background) >= CONTROL_CONTRAST
            && contrast_ratio(fill, set.alternate_background) >= CONTROL_CONTRAST
    });
    all_good && fill_stands_out
}

/// The colour of disabled text: the text colour mixed with the background colour. `fade` is the share
/// of the background. This is the "fade" contrast effect of the colour schemes of KDE with all other
/// effects off.
pub fn faded_text(text: u32, background: u32, fade: f64) -> u32 {
    let mix = |from: i32, to: i32| (f64::from(from) + f64::from(to - from) * fade).round() as i32;
    rgb(
        mix(red(text), red(background)),
        mix(green(text), green(background)),
        mix(blue(text), blue(background)),
    )
}
