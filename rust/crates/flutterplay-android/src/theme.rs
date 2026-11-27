// SPDX-License-Identifier: GPL-3.0-or-later
//! The Material 3 colour roles for the seed colour source and the album art colour source.
//! The functions of `flutterplay_theme` do the work. This module only exports them.

use flutterplay_theme::{MaterialPalette, MaterialScheme};

/// The colour roles of one scheme. Each colour is opaque, in the layout 0xAARRGGBB.
#[uniffi::remote(Record)]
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

/// The light scheme and the dark scheme of one source colour.
#[uniffi::remote(Record)]
pub struct MaterialPalette {
    pub source: u32,
    pub light: MaterialScheme,
    pub dark: MaterialScheme,
}

/// The colour roles for a seed colour (0xAARRGGBB, the alpha value is ignored).
#[uniffi::export]
pub fn material_palette_from_seed(seed: u32) -> MaterialPalette {
    flutterplay_theme::material_from_source(seed)
}

/// The colour roles for an image of RGBA pixels (4 bytes for each pixel, not premultiplied, row by row).
/// `None` when the length of the data does not fit the width and the height.
#[uniffi::export]
pub fn material_palette_from_image(
    rgba: Vec<u8>,
    width: u32,
    height: u32,
) -> Option<MaterialPalette> {
    flutterplay_theme::material_from_image(&rgba, width as usize, height as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seed_gives_two_schemes() {
        let palette = material_palette_from_seed(0xff67_50a4);
        assert_eq!(palette.source, 0xff67_50a4);
        assert_ne!(palette.light.surface, palette.dark.surface);
    }

    #[test]
    fn an_image_of_the_wrong_length_gives_nothing() {
        assert!(material_palette_from_image(vec![0; 7], 2, 2).is_none());
        assert!(material_palette_from_image([200, 80, 20, 255].repeat(4), 2, 2).is_some());
    }
}
