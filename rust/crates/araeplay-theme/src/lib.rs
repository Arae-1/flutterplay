//! HCT colour space, source colour scoring, and light and dark colour schemes.
//!
//! The crate has no Qt types. Input is plain data (colours as `u32` in the layout 0xAARRGGBB, or RGBA
//! bytes with a width and a height). Output is plain structs. The module `ffi` is the cxx bridge for C++.

// Links the crate that gives all cxx bridges the same build of cxx. See its Cargo.toml.
use araeplay_cxx_unify as _;

pub mod dynamic;
pub mod hct;
pub mod kde;

pub use dynamic::{
    faded_text, meets_contrast, palette_from_image, palette_from_source, source_colour,
};
pub use hct::{
    contrast_ratio, hct_from_rgb, relative_luminance, rgb_from_hct, tone_of, with_contrast,
};
pub use kde::{file_content as kde_file_content, palette as kde_palette};

#[cxx::bridge(namespace = "araeplay::theme")]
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
        fn hct_from_rgb(rgb: u32) -> Hct;
        fn rgb_from_hct(hue: f64, chroma: f64, tone: f64) -> u32;
        fn tone_of(rgb: u32) -> f64;
        fn relative_luminance(rgb: u32) -> f64;
        fn contrast_ratio(first: u32, second: u32) -> f64;
        fn with_contrast(colour: u32, background: u32, minimum_ratio: f64) -> u32;
        fn faded_text(text: u32, background: u32, fade: f64) -> u32;
        fn meets_contrast(scheme: &Scheme) -> bool;
        fn kde_file_content(scheme: &Scheme, name: &str) -> String;
        fn kde_palette(scheme: &Scheme) -> QtPalette;
        /// Fill `palette` and return true, or return false when the source has no palette.
        fn palette_from_source_into(source: u32, palette: &mut Palette) -> bool;
        /// Fill `source` and return true, or return false when the image has no source colour.
        /// `rgba` has 4 bytes for each pixel (red, green, blue, alpha; not premultiplied).
        fn source_colour_into(rgba: &[u8], width: u32, height: u32, source: &mut u32) -> bool;
    }
}

use ffi::Palette;

fn palette_from_source_into(source: u32, palette: &mut Palette) -> bool {
    match dynamic::palette_from_source(source) {
        Some(found) => {
            *palette = found;
            true
        }
        None => false,
    }
}

fn source_colour_into(rgba: &[u8], width: u32, height: u32, source: &mut u32) -> bool {
    match dynamic::source_colour(rgba, width as usize, height as usize) {
        Some(found) => {
            *source = found;
            true
        }
        None => false,
    }
}
