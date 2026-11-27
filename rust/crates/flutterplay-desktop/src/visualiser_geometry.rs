//! The triangles of the pictures of the visualiser, for C++. The rules are in `flutterplay_desktop_logic::visualiser_geometry`. The C++
//! tests (`tst_visualisergeometry`) call these functions. The item `VisualiserItem` calls the rules itself.
//!
//! A colour has 16 bits for each channel, as `QColor::rgba64()` gives it. The bars come as a list of 32 heights. The waveform comes as a
//! list of pairs: the minimum and the maximum of each column, from the oldest to the newest.

use flutterplay_desktop_logic::visualiser::WaveformColumn;
use flutterplay_desktop_logic::visualiser_geometry::{self as geometry, BARS, Colour, Colours};

#[cxx_qt::bridge]
mod ffi {
    /// A colour with 16 bits for each channel.
    #[namespace = "Flutterplay::VisualiserRules"]
    #[derive(Clone, Copy)]
    struct Colour16 {
        red: u16,
        green: u16,
        blue: u16,
        alpha: u16,
    }

    /// One point of a triangle.
    #[namespace = "Flutterplay::VisualiserRules"]
    #[derive(Clone, Copy)]
    struct Vertex16 {
        x: f32,
        y: f32,
        colour: Colour16,
    }

    #[namespace = "Flutterplay::VisualiserRules"]
    extern "Rust" {
        /// The bars stand on the lower edge and go up. The function fills a list of heights that is shorter than 32 with zeros.
        fn bar_triangles(
            heights: &[f32],
            width: f64,
            height: f64,
            base: Colour16,
            tip: Colour16,
        ) -> Vec<Vertex16>;
        /// The bars go from the centre line up and down by the same height.
        fn mirrored_bar_triangles(
            heights: &[f32],
            width: f64,
            height: f64,
            base: Colour16,
            tip: Colour16,
        ) -> Vec<Vertex16>;
        /// The newest column is on the right. `columns` has the minimum and the maximum of each column.
        fn waveform_triangles(
            columns: &[f32],
            width: f64,
            height: f64,
            base: Colour16,
            tip: Colour16,
        ) -> Vec<Vertex16>;
        /// The colour between two colours. `position` is from 0 (base) to 1 (tip).
        fn mix_colours(base: Colour16, tip: Colour16, position: f32) -> Colour16;
    }
}

pub use ffi::{Colour16, Vertex16};

fn colour_of(colour: Colour16) -> Colour {
    Colour {
        red: colour.red,
        green: colour.green,
        blue: colour.blue,
        alpha: colour.alpha,
    }
}

fn colour16_of(colour: Colour) -> Colour16 {
    Colour16 {
        red: colour.red,
        green: colour.green,
        blue: colour.blue,
        alpha: colour.alpha,
    }
}

fn vertices_of(vertices: Vec<geometry::Vertex>) -> Vec<Vertex16> {
    vertices
        .into_iter()
        .map(|vertex| Vertex16 {
            x: vertex.x,
            y: vertex.y,
            colour: colour16_of(vertex.colour),
        })
        .collect()
}

fn bars_of(heights: &[f32]) -> [f32; BARS] {
    let mut bars = [0.0; BARS];
    for (bar, height) in bars.iter_mut().zip(heights) {
        *bar = *height;
    }
    bars
}

fn colours_of(base: Colour16, tip: Colour16) -> Colours {
    Colours {
        base: colour_of(base),
        tip: colour_of(tip),
    }
}

fn bar_triangles(
    heights: &[f32],
    width: f64,
    height: f64,
    base: Colour16,
    tip: Colour16,
) -> Vec<Vertex16> {
    vertices_of(geometry::bars(
        &bars_of(heights),
        width,
        height,
        &colours_of(base, tip),
    ))
}

fn mirrored_bar_triangles(
    heights: &[f32],
    width: f64,
    height: f64,
    base: Colour16,
    tip: Colour16,
) -> Vec<Vertex16> {
    vertices_of(geometry::mirrored_bars(
        &bars_of(heights),
        width,
        height,
        &colours_of(base, tip),
    ))
}

fn waveform_triangles(
    columns: &[f32],
    width: f64,
    height: f64,
    base: Colour16,
    tip: Colour16,
) -> Vec<Vertex16> {
    let columns: Vec<WaveformColumn> = columns
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| WaveformColumn {
            minimum: pair[0],
            maximum: pair[1],
        })
        .collect();
    vertices_of(geometry::waveform(
        &columns,
        width,
        height,
        &colours_of(base, tip),
    ))
}

fn mix_colours(base: Colour16, tip: Colour16, position: f32) -> Colour16 {
    colour16_of(geometry::mix(colour_of(base), colour_of(tip), position))
}
