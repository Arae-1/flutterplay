// SPDX-License-Identifier: GPL-3.0-or-later
//! The plain data types of the crate. Colours are `u32` in the layout 0xAARRGGBB.
//!
//! These types are the single source of truth. The cxx bridge (feature `cxx`) holds copies and
//! converts to and from these types.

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
