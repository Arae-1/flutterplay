// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests of the Material 3 colour roles: the contrast rule for many source colours.

use flutterplay_theme::dynamic::{CONTROL_CONTRAST, TEXT_CONTRAST};
use flutterplay_theme::hct::rgb;
use flutterplay_theme::{
    MaterialPalette, MaterialScheme, contrast_ratio, hct_from_rgb, material_from_image,
    material_from_source, rgb_from_hct, tone_of,
};

/// The six preset seed colours of the app (`SeedPresets` in the Android project), then extra colours.
const PRESETS: [u32; 10] = [
    0xff67_2eb8,
    0xffb8_2e5c,
    0xffb8_572e,
    0xffb8_952e,
    0xff2e_b867,
    0xff2e_7eb8,
    0xff67_50a4,
    0xff1b_6ef3,
    0xffb3_261e,
    0xffe8_6a1c,
];

fn surfaces(scheme: &MaterialScheme) -> [(&'static str, u32); 8] {
    [
        ("surface", scheme.surface),
        ("surface_dim", scheme.surface_dim),
        ("surface_bright", scheme.surface_bright),
        ("surface_container_lowest", scheme.surface_container_lowest),
        ("surface_container_low", scheme.surface_container_low),
        ("surface_container", scheme.surface_container),
        ("surface_container_high", scheme.surface_container_high),
        (
            "surface_container_highest",
            scheme.surface_container_highest,
        ),
    ]
}

/// The failures of the contrast rule in one scheme.
fn failures(scheme: &MaterialScheme) -> Vec<String> {
    let mut found = Vec::new();
    let mut check = |name: &str, foreground: u32, background: u32, limit: f64| {
        let ratio = contrast_ratio(foreground, background);
        if ratio < limit {
            found.push(format!("{name}: {ratio:.2} (limit {limit})"));
        }
    };
    for (name, background) in surfaces(scheme) {
        check(
            &format!("on_surface on {name}"),
            scheme.on_surface,
            background,
            TEXT_CONTRAST,
        );
        check(
            &format!("on_surface_variant on {name}"),
            scheme.on_surface_variant,
            background,
            TEXT_CONTRAST,
        );
        check(
            &format!("primary on {name}"),
            scheme.primary,
            background,
            TEXT_CONTRAST,
        );
        check(
            &format!("error on {name}"),
            scheme.error,
            background,
            TEXT_CONTRAST,
        );
        check(
            &format!("outline on {name}"),
            scheme.outline,
            background,
            CONTROL_CONTRAST,
        );
    }
    for (name, foreground, background) in [
        (
            "on_background on background",
            scheme.on_background,
            scheme.background,
        ),
        ("on_primary on primary", scheme.on_primary, scheme.primary),
        (
            "on_primary_container on primary_container",
            scheme.on_primary_container,
            scheme.primary_container,
        ),
        (
            "on_secondary on secondary",
            scheme.on_secondary,
            scheme.secondary,
        ),
        (
            "on_secondary_container on secondary_container",
            scheme.on_secondary_container,
            scheme.secondary_container,
        ),
        (
            "on_tertiary on tertiary",
            scheme.on_tertiary,
            scheme.tertiary,
        ),
        (
            "on_tertiary_container on tertiary_container",
            scheme.on_tertiary_container,
            scheme.tertiary_container,
        ),
        ("on_error on error", scheme.on_error, scheme.error),
        (
            "on_error_container on error_container",
            scheme.on_error_container,
            scheme.error_container,
        ),
        (
            "inverse_on_surface on inverse_surface",
            scheme.inverse_on_surface,
            scheme.inverse_surface,
        ),
        (
            "inverse_primary on inverse_surface",
            scheme.inverse_primary,
            scheme.inverse_surface,
        ),
        (
            "on_surface_variant on surface_variant",
            scheme.on_surface_variant,
            scheme.surface_variant,
        ),
    ] {
        check(name, foreground, background, TEXT_CONTRAST);
    }
    found
}

fn assert_good(palette: &MaterialPalette, label: &str) {
    for (mode, scheme) in [("light", &palette.light), ("dark", &palette.dark)] {
        let found = failures(scheme);
        assert!(found.is_empty(), "{label}, {mode}: {found:?}");
    }
}

fn solid(colour: [u8; 4], side: usize) -> Vec<u8> {
    colour
        .iter()
        .copied()
        .cycle()
        .take(side * side * 4)
        .collect()
}

#[test]
fn presets_meet_the_contrast_rule() {
    for source in PRESETS {
        assert_good(&material_from_source(source), &format!("{source:08x}"));
    }
}

#[test]
fn many_source_colours_meet_the_contrast_rule() {
    let mut count = 0;
    for hue in (0..360).step_by(5) {
        for chroma in [0.0, 6.0, 20.0, 48.0, 80.0, 120.0] {
            for tone in [3.0, 15.0, 30.0, 50.0, 70.0, 85.0, 97.0] {
                let source = rgb_from_hct(f64::from(hue), chroma, tone);
                assert_good(
                    &material_from_source(source),
                    &format!("hue {hue} chroma {chroma} tone {tone}"),
                );
                count += 1;
            }
        }
    }
    assert!(count > 2000);
}

#[test]
fn black_white_and_grey_sources_meet_the_contrast_rule() {
    for value in [0, 1, 64, 128, 200, 254, 255] {
        assert_good(
            &material_from_source(rgb(value, value, value)),
            &format!("grey {value}"),
        );
    }
}

#[test]
fn the_alpha_value_of_the_source_is_ignored() {
    assert_eq!(
        material_from_source(0x0067_50a4),
        material_from_source(0xff67_50a4)
    );
    assert_eq!(material_from_source(0x0067_50a4).source, 0xff67_50a4);
}

#[test]
fn every_colour_is_opaque() {
    let palette = material_from_source(0xff67_50a4);
    for scheme in [palette.light, palette.dark] {
        for (_, colour) in surfaces(&scheme) {
            assert_eq!(colour >> 24, 0xff);
        }
        assert_eq!(scheme.primary >> 24, 0xff);
        assert_eq!(scheme.scrim, 0xff00_0000);
    }
}

#[test]
fn the_roles_keep_the_hue_of_the_source() {
    let source = 0xff67_50a4;
    let hue = hct_from_rgb(source).hue;
    let palette = material_from_source(source);
    for scheme in [palette.light, palette.dark] {
        let found = hct_from_rgb(scheme.primary);
        assert!(
            ((found.hue - hue + 540.0) % 360.0 - 180.0).abs() < 8.0,
            "hue {}",
            found.hue
        );
        assert!(found.chroma > 30.0, "chroma {}", found.chroma);
    }
}

#[test]
fn the_surface_ladder_has_the_right_order() {
    for source in PRESETS {
        let palette = material_from_source(source);
        let light = &palette.light;
        let light_tones = [
            light.surface_container_lowest,
            light.surface_container_low,
            light.surface_container,
            light.surface_container_high,
            light.surface_container_highest,
        ]
        .map(tone_of);
        assert!(
            light_tones.windows(2).all(|pair| pair[0] > pair[1]),
            "{light_tones:?}"
        );
        let dark = &palette.dark;
        let dark_tones = [
            dark.surface_container_lowest,
            dark.surface_container_low,
            dark.surface_container,
            dark.surface_container_high,
            dark.surface_container_highest,
        ]
        .map(tone_of);
        assert!(
            dark_tones.windows(2).all(|pair| pair[0] < pair[1]),
            "{dark_tones:?}"
        );
        assert!(tone_of(light.surface) > 90.0);
        assert!(tone_of(dark.surface) < 10.0);
    }
}

#[test]
fn light_and_dark_use_different_colours() {
    let palette = material_from_source(0xff67_50a4);
    assert_ne!(palette.light.primary, palette.dark.primary);
    assert!(tone_of(palette.light.primary) < tone_of(palette.dark.primary));
}

#[test]
fn a_grey_source_gives_a_neutral_scheme() {
    let palette = material_from_source(rgb(128, 128, 128));
    for colour in [
        palette.light.primary,
        palette.light.surface,
        palette.dark.surface,
    ] {
        assert!(hct_from_rgb(colour).chroma < 3.0);
    }
}

#[test]
fn the_same_input_gives_the_same_output() {
    assert_eq!(
        material_from_source(0xff1b_6ef3),
        material_from_source(0xff1b_6ef3)
    );
}

#[test]
fn an_image_gives_the_scheme_of_its_source_colour() {
    let palette = material_from_image(&solid([200, 80, 20, 255], 16), 16, 16).unwrap();
    assert_good(&palette, "orange image");
    let hue = hct_from_rgb(palette.source).hue;
    assert!(
        (hue - hct_from_rgb(rgb(200, 80, 20)).hue).abs() < 8.0,
        "hue {hue}"
    );
}

#[test]
fn images_of_many_colours_meet_the_contrast_rule() {
    for hue in (0..360).step_by(15) {
        let colour = rgb_from_hct(f64::from(hue), 60.0, 50.0);
        let pixel = [
            ((colour >> 16) & 0xff) as u8,
            ((colour >> 8) & 0xff) as u8,
            (colour & 0xff) as u8,
            255,
        ];
        let palette = material_from_image(&solid(pixel, 8), 8, 8).unwrap();
        assert_good(&palette, &format!("image hue {hue}"));
    }
}

#[test]
fn an_image_with_no_clear_colour_gives_a_neutral_scheme() {
    for pixel in [
        [0, 0, 0, 255],
        [255, 255, 255, 255],
        [90, 90, 90, 255],
        [200, 50, 50, 0],
    ] {
        let palette = material_from_image(&solid(pixel, 8), 8, 8).unwrap();
        assert_good(&palette, "no colour");
        assert!(hct_from_rgb(palette.light.surface).chroma < 3.0);
    }
}

#[test]
fn an_image_with_a_wrong_data_length_gives_nothing() {
    assert!(material_from_image(&[0; 10], 2, 2).is_none());
    assert!(material_from_image(&[], 0, 0).is_some());
    assert!(material_from_image(&[0; 16], usize::MAX, 2).is_none());
}
