//! HCT colour space, source colour scoring, and light and dark colour schemes.
//!
//! The crate has no Qt types. Input is plain data (colours as `u32` in the layout 0xAARRGGBB, or RGBA
//! bytes with a width and a height). Output is plain structs. All logic is plain Rust.
//!
//! The cargo feature `cxx` (on by default) adds the module `ffi`. It is the cxx bridge for C++. It holds
//! copies of the types and converts them. Switch it off for targets with no Qt, such as Android.

// Links the crate that gives all cxx bridges the same build of cxx. See its Cargo.toml.
#[cfg(feature = "cxx")]
use flutterplay_cxx_unify as _;

pub mod dynamic;
pub mod hct;
pub mod kde;
pub mod material;
pub mod types;

pub use dynamic::{
    faded_text, meets_contrast, palette_from_image, palette_from_source, source_colour,
};
pub use hct::{
    contrast_ratio, hct_from_rgb, relative_luminance, rgb_from_hct, tone_of, with_contrast,
};
pub use kde::{file_content as kde_file_content, palette as kde_palette};
pub use material::{MaterialPalette, MaterialScheme, material_from_image, material_from_source};
pub use types::{ColorSet, Hct, Palette, QtPalette, Scheme};

#[cfg(feature = "cxx")]
mod bridge;
#[cfg(feature = "cxx")]
pub use bridge::ffi;
