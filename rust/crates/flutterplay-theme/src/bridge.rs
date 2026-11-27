// SPDX-License-Identifier: GPL-3.0-or-later
//! The cxx bridge for C++ (feature `cxx`).
//!
//! The types in the bridge are copies of the types in [`crate::types`]. The conversions between them are
//! here. The logic stays in the plain Rust functions of the crate. The functions of the bridge only
//! convert and call them.

use crate::types;

#[cxx::bridge(namespace = "flutterplay::theme")]
pub mod ffi {
    /// A colour in the HCT colour space.
    #[derive(Debug, Clone, Copy, Default, PartialEq)]
    pub struct Hct {
        /// Degrees, 0 up to 360.
        pub hue: f64,
        /// 0 is grey. Real colours of the sRGB gamut stay below about 120.
        pub chroma: f64,
        /// 0 is black, 100 is white.
        pub tone: f64,
    }

    /// The colours of one colour set. Each colour is opaque, in the layout 0xAARRGGBB.
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub struct ColorSet {
        pub background: u32,
        pub alternate_background: u32,
        pub text: u32,
        pub secondary_text: u32,
        pub link: u32,
        pub visited_link: u32,
        pub negative_text: u32,
        pub neutral_text: u32,
        pub positive_text: u32,
        pub accent: u32,
    }

    /// The colours of one scheme (light or dark).
    #[derive(Debug, Clone, Copy, Default, PartialEq)]
    pub struct Scheme {
        pub window: ColorSet,
        pub view: ColorSet,
        pub button: ColorSet,
        pub header: ColorSet,
        /// The selected item and the accent fill. `background` is the accent colour.
        pub selection: ColorSet,
        pub tooltip: ColorSet,
        /// How much the text of a disabled item fades toward its background, from 0 up to 1.
        pub disabled_fade: f64,
    }

    /// The two schemes of one source colour.
    #[derive(Debug, Clone, Copy, Default, PartialEq)]
    pub struct Palette {
        pub source: u32,
        pub light: Scheme,
        pub dark: Scheme,
    }

    /// The Qt application palette roles for one scheme, as 0xAARRGGBB values.
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub struct QtPalette {
        pub window: u32,
        pub window_text: u32,
        pub base: u32,
        pub alternate_base: u32,
        pub text: u32,
        pub placeholder_text: u32,
        pub button: u32,
        pub button_text: u32,
        pub highlight: u32,
        pub highlighted_text: u32,
        pub link: u32,
        pub link_visited: u32,
        pub tooltip_base: u32,
        pub tooltip_text: u32,
        pub bright_text: u32,
        pub disabled_window_text: u32,
        pub disabled_text: u32,
        pub disabled_button_text: u32,
    }

    extern "Rust" {
        #[cxx_name = "hct_from_rgb"]
        fn bridge_hct_from_rgb(rgb: u32) -> Hct;
        #[cxx_name = "rgb_from_hct"]
        fn bridge_rgb_from_hct(hue: f64, chroma: f64, tone: f64) -> u32;
        #[cxx_name = "tone_of"]
        fn bridge_tone_of(rgb: u32) -> f64;
        #[cxx_name = "relative_luminance"]
        fn bridge_relative_luminance(rgb: u32) -> f64;
        #[cxx_name = "contrast_ratio"]
        fn bridge_contrast_ratio(first: u32, second: u32) -> f64;
        #[cxx_name = "with_contrast"]
        fn bridge_with_contrast(colour: u32, background: u32, minimum_ratio: f64) -> u32;
        #[cxx_name = "faded_text"]
        fn bridge_faded_text(text: u32, background: u32, fade: f64) -> u32;
        #[cxx_name = "meets_contrast"]
        fn bridge_meets_contrast(scheme: &Scheme) -> bool;
        #[cxx_name = "kde_file_content"]
        fn bridge_kde_file_content(scheme: &Scheme, name: &str) -> String;
        #[cxx_name = "kde_palette"]
        fn bridge_kde_palette(scheme: &Scheme) -> QtPalette;
        /// Fill `palette` and return true, or return false when the source has no palette.
        fn palette_from_source_into(source: u32, palette: &mut Palette) -> bool;
        /// Fill `source` and return true, or return false when the image has no source colour.
        /// `rgba` has 4 bytes for each pixel (red, green, blue, alpha; not premultiplied).
        fn source_colour_into(rgba: &[u8], width: u32, height: u32, source: &mut u32) -> bool;
    }
}

/// Implements `From` in both directions for two structs with the same fields. A field that is itself
/// a converted struct is named after `;` inside the braces.
macro_rules! convert {
    ($plain:ty, $copy:ty { $($field:ident),* $(,)? $(; $($nested:ident),* $(,)?)? }) => {
        impl From<$plain> for $copy {
            fn from(value: $plain) -> Self {
                Self {
                    $($field: value.$field,)*
                    $($($nested: value.$nested.into(),)*)?
                }
            }
        }
        impl From<$copy> for $plain {
            fn from(value: $copy) -> Self {
                Self {
                    $($field: value.$field,)*
                    $($($nested: value.$nested.into(),)*)?
                }
            }
        }
    };
}

convert!(types::Hct, ffi::Hct { hue, chroma, tone });
convert!(
    types::ColorSet,
    ffi::ColorSet {
        background,
        alternate_background,
        text,
        secondary_text,
        link,
        visited_link,
        negative_text,
        neutral_text,
        positive_text,
        accent,
    }
);
convert!(
    types::Scheme,
    ffi::Scheme { disabled_fade; window, view, button, header, selection, tooltip }
);
convert!(types::Palette, ffi::Palette { source; light, dark });
convert!(
    types::QtPalette,
    ffi::QtPalette {
        window,
        window_text,
        base,
        alternate_base,
        text,
        placeholder_text,
        button,
        button_text,
        highlight,
        highlighted_text,
        link,
        link_visited,
        tooltip_base,
        tooltip_text,
        bright_text,
        disabled_window_text,
        disabled_text,
        disabled_button_text,
    }
);

fn bridge_hct_from_rgb(rgb: u32) -> ffi::Hct {
    crate::hct_from_rgb(rgb).into()
}

fn bridge_rgb_from_hct(hue: f64, chroma: f64, tone: f64) -> u32 {
    crate::rgb_from_hct(hue, chroma, tone)
}

fn bridge_tone_of(rgb: u32) -> f64 {
    crate::tone_of(rgb)
}

fn bridge_relative_luminance(rgb: u32) -> f64 {
    crate::relative_luminance(rgb)
}

fn bridge_contrast_ratio(first: u32, second: u32) -> f64 {
    crate::contrast_ratio(first, second)
}

fn bridge_with_contrast(colour: u32, background: u32, minimum_ratio: f64) -> u32 {
    crate::with_contrast(colour, background, minimum_ratio)
}

fn bridge_faded_text(text: u32, background: u32, fade: f64) -> u32 {
    crate::faded_text(text, background, fade)
}

fn bridge_meets_contrast(scheme: &ffi::Scheme) -> bool {
    crate::meets_contrast(&(*scheme).into())
}

fn bridge_kde_file_content(scheme: &ffi::Scheme, name: &str) -> String {
    crate::kde_file_content(&(*scheme).into(), name)
}

fn bridge_kde_palette(scheme: &ffi::Scheme) -> ffi::QtPalette {
    crate::kde_palette(&(*scheme).into()).into()
}

fn palette_from_source_into(source: u32, palette: &mut ffi::Palette) -> bool {
    match crate::palette_from_source(source) {
        Some(found) => {
            *palette = found.into();
            true
        }
        None => false,
    }
}

fn source_colour_into(rgba: &[u8], width: u32, height: u32, source: &mut u32) -> bool {
    match crate::source_colour(rgba, width as usize, height as usize) {
        Some(found) => {
            *source = found;
            true
        }
        None => false,
    }
}
