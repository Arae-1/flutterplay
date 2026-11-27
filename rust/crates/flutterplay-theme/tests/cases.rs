//! The test cases of the C++ tests `tst_hct` and `tst_dynamiccolors`, ported to Rust.
//! The C++ tests stay and call the same code through cxx.

use std::collections::HashMap;

use flutterplay_theme::dynamic::{CONTROL_CONTRAST, MAX_DISABLED_FADE, TEXT_CONTRAST};
use flutterplay_theme::hct::{blue, green, red, rgb};
use flutterplay_theme::{ColorSet, Scheme};
use flutterplay_theme::{
    contrast_ratio, faded_text, hct_from_rgb, kde_file_content, kde_palette, meets_contrast,
    palette_from_image, palette_from_source, relative_luminance, rgb_from_hct, source_colour,
    tone_of, with_contrast,
};

fn angle_between(first: f64, second: f64) -> f64 {
    ((first - second + 540.0) % 360.0 - 180.0).abs()
}

// tst_hct

#[test]
fn known_colours() {
    // The values of the Material colour utilities for the primary colours.
    for (colour, hue, chroma, tone) in [
        (rgb(255, 0, 0), 27.4, 113.4, 53.2),
        (rgb(0, 255, 0), 142.1, 108.4, 87.7),
        (rgb(0, 0, 255), 282.8, 87.2, 32.3),
    ] {
        let hct = hct_from_rgb(colour);
        assert!((hct.hue - hue).abs() < 1.0, "hue {}", hct.hue);
        assert!((hct.chroma - chroma).abs() < 1.5, "chroma {}", hct.chroma);
        assert!((hct.tone - tone).abs() < 0.5, "tone {}", hct.tone);
    }
}

#[test]
fn grey_has_no_chroma() {
    for value in [0, 40, 128, 200, 255] {
        let hct = hct_from_rgb(rgb(value, value, value));
        assert!(hct.chroma < 3.0, "chroma {}", hct.chroma);
    }
    assert_eq!(hct_from_rgb(rgb(255, 255, 255)).tone, 100.0);
    assert_eq!(hct_from_rgb(rgb(0, 0, 0)).tone, 0.0);
}

#[test]
fn round_trip_keeps_the_colour() {
    for colour in [
        rgb(200, 60, 40),
        rgb(30, 120, 200),
        rgb(90, 160, 70),
        rgb(250, 220, 20),
        rgb(120, 40, 160),
        rgb(20, 20, 60),
    ] {
        let hct = hct_from_rgb(colour);
        let back = rgb_from_hct(hct.hue, hct.chroma, hct.tone);
        assert!(
            (red(back) - red(colour)).abs() <= 3
                && (green(back) - green(colour)).abs() <= 3
                && (blue(back) - blue(colour)).abs() <= 3,
            "{colour:x} became {back:x}"
        );
    }
}

#[test]
fn tone_is_kept_when_the_chroma_does_not_fit() {
    for tone in [5.0, 20.0, 50.0, 80.0, 95.0] {
        let colour = rgb_from_hct(150.0, 200.0, tone);
        assert!((tone_of(colour) - tone).abs() < 1.0, "tone {tone}");
        assert!(hct_from_rgb(colour).chroma <= 140.0);
    }
}

#[test]
fn hue_is_kept() {
    let mut hue = 0.0;
    while hue < 360.0 {
        let found = hct_from_rgb(rgb_from_hct(hue, 40.0, 60.0)).hue;
        assert!(angle_between(found, hue) < 4.0, "hue {hue} became {found}");
        hue += 30.0;
    }
}

#[test]
fn zero_chroma_gives_grey() {
    let grey = rgb_from_hct(90.0, 0.0, 50.0);
    assert_eq!(red(grey), green(grey));
    assert_eq!(green(grey), blue(grey));
    assert_eq!(rgb_from_hct(10.0, 50.0, 0.0), rgb(0, 0, 0));
    assert_eq!(rgb_from_hct(10.0, 50.0, 100.0), rgb(255, 255, 255));
}

#[test]
fn with_contrast_keeps_a_colour_that_has_the_contrast() {
    let colour = rgb(61, 174, 233);
    assert_eq!(with_contrast(colour, rgb(0, 0, 0), 3.0), colour);
}

#[test]
fn with_contrast_moves_the_tone_away_from_the_background() {
    let accent = rgb(61, 174, 233);
    let on_light = with_contrast(accent, rgb(250, 250, 250), 3.0);
    assert!(contrast_ratio(on_light, rgb(250, 250, 250)) >= 3.0);
    assert!(tone_of(on_light) < tone_of(accent));
    let dark = rgb(30, 40, 60);
    let near_dark = rgb(40, 55, 80);
    let on_dark = with_contrast(near_dark, dark, 3.0);
    assert!(contrast_ratio(on_dark, dark) >= 3.0);
    assert!(tone_of(on_dark) > tone_of(near_dark));
}

#[test]
fn with_contrast_keeps_the_hue() {
    let accent = rgb(233, 80, 61);
    let moved = with_contrast(accent, rgb(235, 235, 235), 4.5);
    assert!(angle_between(hct_from_rgb(moved).hue, hct_from_rgb(accent).hue) < 6.0);
}

#[test]
fn with_contrast_gives_black_or_white_when_nothing_else_helps() {
    let grey = rgb(128, 128, 128);
    let result = with_contrast(grey, grey, 30.0); // The ratio 30 is not possible.
    assert!(tone_of(result) < 1.0 || tone_of(result) > 99.0);
}

#[test]
fn contrast_ratio_of_wcag() {
    assert!((contrast_ratio(rgb(0, 0, 0), rgb(255, 255, 255)) - 21.0).abs() < 0.001);
    assert!((contrast_ratio(rgb(255, 255, 255), rgb(0, 0, 0)) - 21.0).abs() < 0.001);
    assert!((contrast_ratio(rgb(90, 90, 90), rgb(90, 90, 90)) - 1.0).abs() < 0.001);
    // The known value for #767676 on white: 4.54.
    assert!((contrast_ratio(rgb(0x76, 0x76, 0x76), rgb(255, 255, 255)) - 4.54).abs() < 0.01);
    assert!(relative_luminance(rgb(255, 255, 255)) > 0.999);
}

// tst_dynamiccolors

/// An image of one colour, as RGBA bytes.
fn solid(colour: [u8; 4], side: usize) -> (Vec<u8>, usize, usize) {
    (
        colour
            .iter()
            .copied()
            .cycle()
            .take(side * side * 4)
            .collect(),
        side,
        side,
    )
}

fn fill_rect(
    image: &mut (Vec<u8>, usize, usize),
    (x0, y0, x1, y1): (usize, usize, usize, usize),
    colour: [u8; 4],
) {
    let width = image.1;
    for y in y0..y1 {
        for x in x0..x1 {
            image.0[(y * width + x) * 4..][..4].copy_from_slice(&colour);
        }
    }
}

fn check_set(name: &str, set: &ColorSet, fade: f64) -> Result<(), String> {
    let pairs = [
        ("text", set.text, TEXT_CONTRAST),
        ("secondary text", set.secondary_text, TEXT_CONTRAST),
        ("link", set.link, TEXT_CONTRAST),
        ("visited link", set.visited_link, TEXT_CONTRAST),
        ("negative", set.negative_text, TEXT_CONTRAST),
        ("neutral", set.neutral_text, TEXT_CONTRAST),
        ("positive", set.positive_text, TEXT_CONTRAST),
        ("accent", set.accent, CONTROL_CONTRAST),
        ("disabled text", set.text, CONTROL_CONTRAST),
    ];
    for (pair, foreground, limit) in pairs {
        for background in [set.background, set.alternate_background] {
            let foreground = if pair == "disabled text" {
                faded_text(set.text, background, fade)
            } else {
                foreground
            };
            let ratio = contrast_ratio(foreground, background);
            if ratio < limit {
                return Err(format!(
                    "{name}, {pair} on {background:x}: {ratio} is below {limit}"
                ));
            }
        }
    }
    Ok(())
}

/// The check of the test. It does not use `meets_contrast`.
fn check_scheme(scheme: &Scheme) -> Result<(), String> {
    if scheme.disabled_fade <= 0.0 || scheme.disabled_fade > MAX_DISABLED_FADE {
        return Err(format!("the fade {} is out of range", scheme.disabled_fade));
    }
    for (name, set) in [
        ("window", &scheme.window),
        ("view", &scheme.view),
        ("button", &scheme.button),
        ("header", &scheme.header),
        ("selection", &scheme.selection),
        ("tooltip", &scheme.tooltip),
    ] {
        check_set(name, set, scheme.disabled_fade)?;
    }
    for set in [&scheme.window, &scheme.view, &scheme.button, &scheme.header] {
        for background in [set.background, set.alternate_background] {
            if contrast_ratio(scheme.selection.background, background) < CONTROL_CONTRAST {
                return Err(format!("the accent fill is too close to {background:x}"));
            }
        }
    }
    Ok(())
}

fn palette_is_good(palette: &flutterplay_theme::Palette) -> Result<(), String> {
    check_scheme(&palette.light)?;
    check_scheme(&palette.dark)?;
    if meets_contrast(&palette.light) && meets_contrast(&palette.dark) {
        Ok(())
    } else {
        Err("meets_contrast is false".into())
    }
}

#[test]
fn grey_black_white_and_empty_images_give_no_palette() {
    for (name, colour) in [
        ("mid grey", [128, 128, 128, 255]),
        ("light grey", [220, 220, 220, 255]),
        ("black", [0, 0, 0, 255]),
        ("white", [255, 255, 255, 255]),
        ("almost grey", [130, 128, 128, 255]),
        ("transparent", [255, 0, 0, 0]),
        ("nearly transparent", [255, 0, 0, 100]),
    ] {
        let (bytes, width, height) = solid(colour, 64);
        assert!(source_colour(&bytes, width, height).is_none(), "{name}");
        assert!(
            palette_from_image(&bytes, width, height).is_none(),
            "{name}"
        );
    }
    // The empty image and data of the wrong length.
    assert!(source_colour(&[], 0, 0).is_none());
    assert!(source_colour(&[255, 0, 0, 255], 2, 2).is_none());
}

#[test]
fn saturated_colours_give_good_palettes() {
    for (name, colour) in [
        ("red", [255, 0, 0]),
        ("green", [0, 255, 0]),
        ("blue", [0, 0, 255]),
        ("yellow", [255, 255, 0]),
        ("cyan", [0, 255, 255]),
        ("magenta", [255, 0, 255]),
        ("orange", [255, 140, 0]),
        ("dark blue", [10, 10, 80]),
        ("dark red", [70, 5, 5]),
        ("pale yellow", [255, 250, 200]),
        ("pale pink", [255, 215, 225]),
    ] {
        let (bytes, width, height) = solid([colour[0], colour[1], colour[2], 255], 64);
        let palette = palette_from_image(&bytes, width, height)
            .unwrap_or_else(|| panic!("{name} has no palette"));
        assert!(palette_is_good(&palette).is_ok(), "{name}");
    }
}

#[test]
fn too_dark_or_too_light_sources_keep_the_contrast() {
    // Every source colour of a grid of hue, chroma, and tone gives a palette that meets the limits, or none.
    let mut made = 0;
    let mut refused = 0;
    let mut hue = 0.0;
    while hue < 360.0 {
        for chroma in [4.0, 12.0, 30.0, 60.0, 100.0] {
            for tone in [2.0, 10.0, 30.0, 50.0, 70.0, 90.0, 98.0] {
                let source = rgb_from_hct(hue, chroma, tone);
                match palette_from_source(source) {
                    None => {
                        // Only a source that is nearly grey has no palette.
                        assert!(
                            hct_from_rgb(source).chroma < 10.0,
                            "hue {hue} chroma {chroma} tone {tone} has no palette"
                        );
                        refused += 1;
                    }
                    Some(palette) => {
                        made += 1;
                        if let Err(failure) = palette_is_good(&palette) {
                            panic!("hue {hue} chroma {chroma} tone {tone}: {failure}");
                        }
                    }
                }
            }
        }
        hue += 9.0;
    }
    assert!(made > 0);
    assert!(refused > 0);
}

#[test]
fn palette_keeps_the_hue_and_tints_the_window_weakly() {
    for colour in [
        rgb(220, 40, 40),
        rgb(40, 160, 70),
        rgb(50, 80, 220),
        rgb(230, 160, 20),
    ] {
        let palette = palette_from_source(colour).expect("a palette");
        let source = hct_from_rgb(colour);
        for scheme in [&palette.light, &palette.dark] {
            let accent = hct_from_rgb(scheme.selection.background);
            let window = hct_from_rgb(scheme.window.background);
            assert!(
                angle_between(accent.hue, source.hue) < 12.0,
                "{}",
                accent.hue
            );
            assert!(
                angle_between(window.hue, source.hue) < 25.0,
                "{}",
                window.hue
            );
            // The accent is strong, and the window has a weak tint.
            assert!(accent.chroma > 25.0, "{}", accent.chroma);
            assert!(window.chroma < 12.0, "{}", window.chroma);
            assert!(window.chroma < accent.chroma / 2.0);
        }
        // The light scheme is light, and the dark scheme is dark.
        assert!(tone_of(palette.light.window.background) > 90.0);
        assert!(tone_of(palette.dark.window.background) < 15.0);
        // The tooltip has the opposite lightness of the window.
        assert!(tone_of(palette.light.tooltip.background) < 40.0);
        assert!(tone_of(palette.dark.tooltip.background) > 60.0);
    }
}

#[test]
fn colourful_cover_picks_the_dominant_colour() {
    let mut image = solid([30, 150, 160, 255], 200); // Teal, the main colour.
    fill_rect(&mut image, (0, 0, 200, 40), [235, 120, 20, 255]); // An orange strip.
    fill_rect(&mut image, (0, 170, 200, 200), [245, 245, 245, 255]); // A white strip.
    // The C++ code scales a large image to 128 pixels first. The cover here is small enough to test the scoring.
    let mut small = solid([30, 150, 160, 255], 100);
    fill_rect(&mut small, (0, 0, 100, 20), [235, 120, 20, 255]);
    fill_rect(&mut small, (0, 85, 100, 100), [245, 245, 245, 255]);
    let source = source_colour(&small.0, small.1, small.2).expect("a source colour");
    let teal = hct_from_rgb(rgb(30, 150, 160));
    assert!(angle_between(hct_from_rgb(source).hue, teal.hue) < 8.0);
    let palette = palette_from_image(&small.0, small.1, small.2).expect("a palette");
    assert!(palette_is_good(&palette).is_ok());
    // A large image works too: the function reads every pixel.
    assert!(source_colour(&image.0, image.1, image.2).is_some());
}

#[test]
fn a_grey_cover_with_one_colour_picks_that_colour() {
    let mut image = solid([120, 120, 120, 255], 100);
    fill_rect(&mut image, (0, 0, 40, 100), [200, 30, 30, 255]);
    let source = source_colour(&image.0, image.1, image.2).expect("a source colour");
    assert!(angle_between(hct_from_rgb(source).hue, hct_from_rgb(rgb(200, 30, 30)).hue) < 8.0);
}

#[test]
fn transparent_pixels_do_not_count() {
    let mut image = solid([0, 0, 255, 0], 100);
    fill_rect(&mut image, (0, 0, 30, 100), [220, 30, 30, 255]);
    let source = source_colour(&image.0, image.1, image.2).expect("a source colour");
    assert!(angle_between(hct_from_rgb(source).hue, hct_from_rgb(rgb(220, 30, 30)).hue) < 8.0);
}

#[test]
fn small_and_big_images_of_one_colour_give_the_same_source() {
    let (small, small_width, small_height) = solid([30, 90, 200, 255], 32);
    let (big, big_width, big_height) = solid([30, 90, 200, 255], 700);
    let small = palette_from_image(&small, small_width, small_height).expect("a palette");
    let big = palette_from_image(&big, big_width, big_height).expect("a palette");
    assert_eq!(small.source, big.source);
}

#[test]
fn same_input_gives_same_output() {
    let (width, height) = (120_usize, 90_usize);
    let mut bytes = Vec::new();
    for y in 0..height {
        for x in 0..width {
            bytes.extend_from_slice(&[
                ((x * 37 + y * 11) % 256) as u8,
                ((x * 5 + y * 71) % 256) as u8,
                ((x * 13 + y * 29) % 256) as u8,
                255,
            ]);
        }
    }
    assert_eq!(
        palette_from_image(&bytes, width, height),
        palette_from_image(&bytes, width, height)
    );
    assert_eq!(
        palette_from_source(rgb(10, 200, 90)),
        palette_from_source(rgb(10, 200, 90))
    );
}

#[test]
fn colourful_noise_gives_good_palette_or_none() {
    for seed in 1_u32..=12 {
        let (width, height) = (96_usize, 96_usize);
        let mut bytes = Vec::new();
        for y in 0..height as u32 {
            for x in 0..width as u32 {
                let value = (x * 131 + y * 71 + seed * 977).wrapping_mul(2_654_435_761) % 4096;
                bytes.extend_from_slice(&[
                    ((value * 7 + seed * 20) % 256) as u8,
                    ((value * 13 + seed * 40) % 256) as u8,
                    ((value * 29 + seed * 60) % 256) as u8,
                    255,
                ]);
            }
        }
        if let Some(palette) = palette_from_image(&bytes, width, height) {
            assert!(palette_is_good(&palette).is_ok());
        }
    }
}

#[test]
fn a_broken_scheme_fails_the_check() {
    let palette = palette_from_source(rgb(200, 40, 40)).expect("a palette");
    assert!(meets_contrast(&palette.dark));
    let mut broken = palette.dark;
    broken.view.text = broken.view.background;
    assert!(!meets_contrast(&broken));
    broken = palette.light;
    broken.header.link = broken.header.background;
    assert!(!meets_contrast(&broken));
    broken = palette.light;
    broken.disabled_fade = 0.0;
    broken.window.text = broken.window.background;
    assert!(!meets_contrast(&broken));
}

// tst_kdecolorscheme

fn parse_ini(text: &str) -> HashMap<String, HashMap<String, String>> {
    let mut sections: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut current = String::new();
    for line in text.lines() {
        if line.is_empty() {
            continue;
        }
        if let Some(group) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            current = group.to_owned();
            sections.entry(current.clone()).or_default();
        } else if let Some((key, value)) = line.split_once('=') {
            sections
                .entry(current.clone())
                .or_default()
                .insert(key.to_owned(), value.to_owned());
        }
    }
    sections
}

#[test]
fn file_has_every_set_and_the_effects() {
    let palette = palette_from_source(rgb(200, 60, 40)).expect("a palette");
    let content = kde_file_content(&palette.dark, "test");
    let sections = parse_ini(&content);

    let general = sections.get("General").expect("[General]");
    assert_eq!(general.get("ColorScheme").map(String::as_str), Some("test"));
    assert_eq!(general.get("Name").map(String::as_str), Some("test"));

    for set in [
        "View",
        "Window",
        "Button",
        "Selection",
        "Tooltip",
        "Complementary",
        "Header",
    ] {
        let group = format!("Colors:{set}");
        let entries = sections
            .get(&group)
            .unwrap_or_else(|| panic!("missing {group}"));
        for key in [
            "BackgroundNormal",
            "BackgroundAlternate",
            "BackgroundActive",
            "BackgroundLink",
            "BackgroundVisited",
            "BackgroundNegative",
            "BackgroundNeutral",
            "BackgroundPositive",
            "ForegroundNormal",
            "ForegroundInactive",
            "ForegroundActive",
            "ForegroundLink",
            "ForegroundVisited",
            "ForegroundNegative",
            "ForegroundNeutral",
            "ForegroundPositive",
            "DecorationFocus",
            "DecorationHover",
        ] {
            assert!(entries.contains_key(key), "{set} missing {key}");
        }
    }

    let expected = palette.dark.window.background;
    let expected_rgb = format!("{},{},{}", red(expected), green(expected), blue(expected));
    assert_eq!(
        sections["Colors:Window"]
            .get("BackgroundNormal")
            .map(String::as_str),
        Some(expected_rgb.as_str())
    );
    let contrast_amount: f64 = sections["ColorEffects:Disabled"]["ContrastAmount"]
        .parse()
        .expect("ContrastAmount is a float");
    assert!(contrast_amount > 0.0);
    assert_eq!(
        sections["ColorEffects:Inactive"]
            .get("Enable")
            .map(String::as_str),
        Some("false")
    );
}

#[test]
fn same_scheme_gives_same_file() {
    let palette = palette_from_source(rgb(30, 120, 200)).expect("a palette");
    assert_eq!(
        kde_file_content(&palette.light, "a"),
        kde_file_content(&palette.light, "a")
    );
    assert_ne!(
        kde_file_content(&palette.light, "a"),
        kde_file_content(&palette.dark, "a")
    );
}

#[test]
fn palette_follows_the_scheme() {
    let palette = palette_from_source(rgb(30, 120, 200)).expect("a palette");
    let result = kde_palette(&palette.dark);
    assert_eq!(result.window, palette.dark.window.background);
    assert_eq!(result.window_text, palette.dark.window.text);
    assert_eq!(result.base, palette.dark.view.background);
    assert_eq!(
        result.alternate_base,
        palette.dark.view.alternate_background
    );
    assert_eq!(result.text, palette.dark.view.text);
    assert_eq!(result.placeholder_text, palette.dark.view.secondary_text);
    assert_eq!(result.button, palette.dark.button.background);
    assert_eq!(result.button_text, palette.dark.button.text);
    assert_eq!(result.highlight, palette.dark.selection.background);
    assert_eq!(result.highlighted_text, palette.dark.selection.text);
    assert_eq!(result.link, palette.dark.window.link);
    assert_eq!(result.link_visited, palette.dark.window.visited_link);
    assert_eq!(result.tooltip_base, palette.dark.tooltip.background);
    assert_eq!(result.tooltip_text, palette.dark.tooltip.text);
    assert_eq!(result.bright_text, palette.dark.window.text);
    assert_ne!(result.disabled_window_text, result.window_text);
    assert_ne!(result.disabled_text, result.text);
    assert_ne!(result.disabled_button_text, result.button_text);
    assert_eq!(
        result.disabled_window_text,
        faded_text(
            palette.dark.window.text,
            palette.dark.window.background,
            palette.dark.disabled_fade
        )
    );
    assert_eq!(result.to_array().len(), 18);
}
