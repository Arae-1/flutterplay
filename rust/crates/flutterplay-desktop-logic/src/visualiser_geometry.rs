//! The triangles of one picture of the visualiser. It is the Rust port of `src/ui/glue/visualisergeometry.cpp`. The functions have no
//! scene graph and no state, so a test can check them.
//!
//! Every point is inside the rectangle from (0, 0) to the size. The colours are the final colours of the points (the item must not
//! blend them again): the colour at the base of a shape and the colour at its tip. A shape that is low has mostly the colour of the
//! base, so the colour follows the height of the shape and not the size of the item.
//!
//! The arithmetic follows the C++ code step by step (single precision, the same order). A colour has 16 bits for each channel, as a
//! `QColor` has, so the C++ tests and the Rust tests see the same values.

use flutterplay_playback::WaveformColumn;

/// The number of bars of the picture.
pub const BARS: usize = flutterplay_playback::BarLevels::BARS;

/// The height of the thinnest shape in pixels. A bar of silence is a line of this height, so the strip is never empty.
pub const MINIMUM_THICKNESS: f32 = 1.0;

/// The share of the pitch of the bars that is gap. The gap is at least one pixel when the bars have room.
const GAP_SHARE: f32 = 0.28;

/// A colour with 16 bits for each channel (not premultiplied), as `QColor::rgba64()` gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Colour {
    pub red: u16,
    pub green: u16,
    pub blue: u16,
    pub alpha: u16,
}

impl Colour {
    /// A colour of channels that have 8 bits each.
    pub fn from_bytes(red: u8, green: u8, blue: u8, alpha: u8) -> Self {
        let wide = |value: u8| u16::from(value) * 257;
        Self {
            red: wide(red),
            green: wide(green),
            blue: wide(blue),
            alpha: wide(alpha),
        }
    }

    /// A colour of channels from 0 to 1, rounded to 16 bits as `QColor::fromRgbF` does.
    pub fn from_floats(red: f32, green: f32, blue: f32, alpha: f32) -> Self {
        let narrow = |value: f32| (value * 65535.0).round() as u16;
        Self {
            red: narrow(red),
            green: narrow(green),
            blue: narrow(blue),
            alpha: narrow(alpha),
        }
    }

    pub fn red_f(self) -> f32 {
        f32::from(self.red) / 65535.0
    }

    pub fn green_f(self) -> f32 {
        f32::from(self.green) / 65535.0
    }

    pub fn blue_f(self) -> f32 {
        f32::from(self.blue) / 65535.0
    }

    pub fn alpha_f(self) -> f32 {
        f32::from(self.alpha) / 65535.0
    }
}

/// One point of a triangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex {
    pub x: f32,
    pub y: f32,
    pub colour: Colour,
}

/// The colours of a picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colours {
    /// The colour at the root of a bar, and at the centre line.
    pub base: Colour,
    /// The colour at the full height. The same as `base`: no gradient.
    pub tip: Colour,
}

/// The colour between two colours. `position` is from 0 (base) to 1 (tip).
pub fn mix(base: Colour, tip: Colour, position: f32) -> Colour {
    let t = clamp(position, 0.0, 1.0);
    let channel = |from: f32, to: f32| from + (to - from) * t;
    Colour::from_floats(
        channel(base.red_f(), tip.red_f()),
        channel(base.green_f(), tip.green_f()),
        channel(base.blue_f(), tip.blue_f()),
        channel(base.alpha_f(), tip.alpha_f()),
    )
}

/// `std::clamp` of C++: no panic when the limits are in the wrong order.
fn clamp(value: f32, low: f32, high: f32) -> f32 {
    if value < low {
        low
    } else if high < value {
        high
    } else {
        value
    }
}

fn clamped_height(level: f32, limit: f32) -> f32 {
    clamp(level * limit, MINIMUM_THICKNESS.min(limit), limit)
}

/// The left and the right edge of a bar.
fn slot(index: usize, count: usize, width: f32) -> (f32, f32) {
    let pitch = width / count as f32;
    let gap = 1.0_f32.max(pitch * GAP_SHARE).min(pitch * 0.5);
    let left = index as f32 * pitch + gap * 0.5;
    (left, left + pitch - gap)
}

/// One rectangle as two triangles. The corners: lower left, lower right, upper right, upper left.
fn add_quad(
    out: &mut Vec<Vertex>,
    lower_left: Vertex,
    lower_right: Vertex,
    upper_right: Vertex,
    upper_left: Vertex,
) {
    out.extend([
        lower_left,
        lower_right,
        upper_right,
        lower_left,
        upper_right,
        upper_left,
    ]);
}

fn vertex(x: f32, y: f32, colour: Colour) -> Vertex {
    Vertex { x, y, colour }
}

/// The bars stand on the lower edge and go up. A size without area gives no triangles.
pub fn bars(heights: &[f32; BARS], width: f64, height: f64, colours: &Colours) -> Vec<Vertex> {
    let (width, height) = (width as f32, height as f32);
    let mut out = Vec::new();
    if width <= 0.0 || height <= 0.0 {
        return out;
    }
    out.reserve(BARS * 6);
    for (index, level) in heights.iter().enumerate() {
        let (left, right) = slot(index, BARS, width);
        let top = height - clamped_height(*level, height);
        let tip = mix(colours.base, colours.tip, (height - top) / height);
        add_quad(
            &mut out,
            vertex(left, height, colours.base),
            vertex(right, height, colours.base),
            vertex(right, top, tip),
            vertex(left, top, tip),
        );
    }
    out
}

/// The bars go from the centre line up and down by the same height.
pub fn mirrored_bars(
    heights: &[f32; BARS],
    width: f64,
    height: f64,
    colours: &Colours,
) -> Vec<Vertex> {
    let (width, height) = (width as f32, height as f32);
    let mut out = Vec::new();
    if width <= 0.0 || height <= 0.0 {
        return out;
    }
    let centre = height * 0.5;
    out.reserve(BARS * 12);
    for (index, level) in heights.iter().enumerate() {
        let (left, right) = slot(index, BARS, width);
        // Each half has at least half of the minimum thickness, so the whole bar has the minimum thickness.
        let half = clamp(*level * centre, MINIMUM_THICKNESS * 0.5, centre);
        let tip = mix(colours.base, colours.tip, half / centre);
        add_quad(
            &mut out,
            vertex(left, centre, colours.base),
            vertex(right, centre, colours.base),
            vertex(right, centre - half, tip),
            vertex(left, centre - half, tip),
        );
        add_quad(
            &mut out,
            vertex(left, centre + half, tip),
            vertex(right, centre + half, tip),
            vertex(right, centre, colours.base),
            vertex(left, centre, colours.base),
        );
    }
    out
}

/// The newest column is on the right. Each half of the shape goes from the centre line to the extreme sample.
pub fn waveform(
    columns: &[WaveformColumn],
    width: f64,
    height: f64,
    colours: &Colours,
) -> Vec<Vertex> {
    let (width, height) = (width as f32, height as f32);
    let count = columns.len();
    let mut out = Vec::new();
    if width <= 0.0 || height <= 0.0 || count < 2 {
        return out;
    }
    let centre = height * 0.5;
    let step = width / (count - 1) as f32;
    // The upper and the lower point of each column, with the colour of its distance from the centre line.
    struct Edge {
        x: f32,
        top: f32,
        bottom: f32,
        top_colour: Colour,
        bottom_colour: Colour,
    }
    let edges: Vec<Edge> = columns
        .iter()
        .enumerate()
        .map(|(index, column)| {
            let up = clamp(column.maximum * centre, MINIMUM_THICKNESS * 0.5, centre);
            let down = clamp(-column.minimum * centre, MINIMUM_THICKNESS * 0.5, centre);
            Edge {
                x: index as f32 * step,
                top: centre - up,
                bottom: centre + down,
                top_colour: mix(colours.base, colours.tip, up / centre),
                bottom_colour: mix(colours.base, colours.tip, down / centre),
            }
        })
        .collect();
    out.reserve((count - 1) * 12);
    for pair in edges.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        add_quad(
            &mut out,
            vertex(a.x, centre, colours.base),
            vertex(b.x, centre, colours.base),
            vertex(b.x, b.top, b.top_colour),
            vertex(a.x, a.top, a.top_colour),
        );
        add_quad(
            &mut out,
            vertex(a.x, a.bottom, a.bottom_colour),
            vertex(b.x, b.bottom, b.bottom_colour),
            vertex(b.x, centre, colours.base),
            vertex(a.x, centre, colours.base),
        );
    }
    out
}

/// The points as the scene graph wants them: the positions, and the colours as four bytes for each point with the alpha value
/// multiplied in (premultiplied). The bytes are rounded.
pub fn to_points(vertices: &[Vertex]) -> (Vec<f32>, Vec<u8>) {
    let mut positions = Vec::with_capacity(vertices.len() * 2);
    let mut colours = Vec::with_capacity(vertices.len() * 4);
    for vertex in vertices {
        let alpha = vertex.colour.alpha_f();
        let byte = |value: f32| (value * alpha * 255.0 + 0.5) as u8;
        positions.extend([vertex.x, vertex.y]);
        colours.extend([
            byte(vertex.colour.red_f()),
            byte(vertex.colour.green_f()),
            byte(vertex.colour.blue_f()),
            (alpha * 255.0 + 0.5) as u8,
        ]);
    }
    (positions, colours)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flutterplay_playback::WaveformHistory;

    const WIDTH: f64 = 128.0;
    const HEIGHT: f64 = 20.0;

    const RED: Colour = Colour {
        red: 65535,
        green: 0,
        blue: 0,
        alpha: 65535,
    };
    const BLUE: Colour = Colour {
        red: 0,
        green: 0,
        blue: 65535,
        alpha: 65535,
    };
    const YELLOW: Colour = Colour {
        red: 65535,
        green: 65535,
        blue: 0,
        alpha: 65535,
    };
    const BLACK: Colour = Colour {
        red: 0,
        green: 0,
        blue: 0,
        alpha: 65535,
    };
    const WHITE: Colour = Colour {
        red: 65535,
        green: 65535,
        blue: 65535,
        alpha: 65535,
    };

    const PLAIN: Colours = Colours {
        base: RED,
        tip: RED,
    };
    const GRADIENT: Colours = Colours {
        base: BLUE,
        tip: YELLOW,
    };

    fn uniform(height: f32) -> [f32; BARS] {
        [height; BARS]
    }

    fn columns_with(minimum: f32, maximum: f32) -> Vec<WaveformColumn> {
        vec![WaveformColumn { minimum, maximum }; WaveformHistory::COLUMNS]
    }

    fn inside(triangles: &[Vertex], width: f64, height: f64) -> bool {
        triangles.iter().all(|v| {
            v.x >= 0.0 && f64::from(v.x) <= width && v.y >= 0.0 && f64::from(v.y) <= height
        })
    }

    fn lowest(triangles: &[Vertex]) -> f32 {
        triangles.iter().map(|v| v.y).fold(f32::INFINITY, f32::min)
    }

    fn highest(triangles: &[Vertex]) -> f32 {
        triangles
            .iter()
            .map(|v| v.y)
            .fold(f32::NEG_INFINITY, f32::max)
    }

    #[test]
    fn bars_have_two_triangles_each() {
        assert_eq!(bars(&uniform(0.5), WIDTH, HEIGHT, &PLAIN).len(), BARS * 6);
    }

    #[test]
    fn a_full_bar_touches_the_top_and_the_bottom() {
        let triangles = bars(&uniform(1.0), WIDTH, HEIGHT, &PLAIN);
        assert_eq!(lowest(&triangles), 0.0);
        assert_eq!(highest(&triangles), HEIGHT as f32);
        assert!(inside(&triangles, WIDTH, HEIGHT));
    }

    #[test]
    fn silent_bars_stay_as_a_thin_line() {
        let triangles = bars(&uniform(0.0), WIDTH, HEIGHT, &PLAIN);
        assert!(!triangles.is_empty());
        assert_eq!(highest(&triangles) - lowest(&triangles), MINIMUM_THICKNESS);
        assert!(inside(&triangles, WIDTH, HEIGHT));
    }

    #[test]
    fn a_level_above_one_stays_inside_the_item() {
        assert!(inside(
            &bars(&uniform(7.0), WIDTH, HEIGHT, &PLAIN),
            WIDTH,
            HEIGHT
        ));
        assert!(inside(
            &mirrored_bars(&uniform(7.0), WIDTH, HEIGHT, &PLAIN),
            WIDTH,
            HEIGHT
        ));
        assert!(inside(
            &bars(&uniform(-3.0), WIDTH, HEIGHT, &PLAIN),
            WIDTH,
            HEIGHT
        ));
        assert!(inside(
            &waveform(&columns_with(-9.0, 9.0), WIDTH, HEIGHT, &PLAIN),
            WIDTH,
            HEIGHT
        ));
    }

    #[test]
    fn the_bars_do_not_touch_each_other() {
        let triangles = bars(&uniform(1.0), WIDTH, HEIGHT, &PLAIN);
        for bar in 0..BARS - 1 {
            assert!(triangles[bar * 6 + 1].x < triangles[(bar + 1) * 6].x);
        }
    }

    #[test]
    fn the_gradient_goes_from_the_base_to_the_tip() {
        let triangles = bars(&uniform(1.0), WIDTH, HEIGHT, &GRADIENT);
        assert_eq!(triangles[0].colour, GRADIENT.base);
        assert_eq!(triangles[2].colour, GRADIENT.tip);
        let low = bars(&uniform(0.25), WIDTH, HEIGHT, &GRADIENT);
        // A low bar shows mostly the colour of the base.
        assert!(low[2].colour.blue_f() > 0.6);
    }

    #[test]
    fn without_a_gradient_all_points_have_one_colour() {
        for vertex in bars(&uniform(0.7), WIDTH, HEIGHT, &PLAIN) {
            assert_eq!(vertex.colour, RED);
        }
    }

    #[test]
    fn mirrored_bars_are_symmetric_about_the_centre_line() {
        let mut heights = [0.0; BARS];
        for (bar, height) in heights.iter_mut().enumerate() {
            *height = bar as f32 / BARS as f32;
        }
        let triangles = mirrored_bars(&heights, WIDTH, HEIGHT, &PLAIN);
        assert_eq!(triangles.len(), BARS * 12);
        let centre = HEIGHT as f32 / 2.0;
        assert!(inside(&triangles, WIDTH, HEIGHT));
        assert!(((lowest(&triangles) + highest(&triangles)) / 2.0 - centre).abs() < 0.001);
        for bar in 0..BARS {
            let mut up = 0.0_f32;
            let mut down = 0.0_f32;
            for vertex in &triangles[bar * 12..bar * 12 + 12] {
                up = up.max(centre - vertex.y);
                down = down.max(vertex.y - centre);
            }
            assert!((up - down).abs() < 0.001);
        }
    }

    #[test]
    fn the_waveform_covers_the_whole_width() {
        let triangles = waveform(&columns_with(-0.5, 0.5), WIDTH, HEIGHT, &PLAIN);
        assert_eq!(triangles.len(), (WaveformHistory::COLUMNS - 1) * 12);
        let first = triangles.iter().map(|v| v.x).fold(f32::INFINITY, f32::min);
        let last = triangles
            .iter()
            .map(|v| v.x)
            .fold(f32::NEG_INFINITY, f32::max);
        assert_eq!(first, 0.0);
        assert_eq!(last, WIDTH as f32);
        // The extreme samples +-0.5 fill half of the height.
        assert!(((highest(&triangles) - lowest(&triangles)) - HEIGHT as f32 / 2.0).abs() < 0.001);
    }

    #[test]
    fn a_silent_waveform_is_a_thin_line_at_the_centre() {
        let triangles = waveform(&columns_with(0.0, 0.0), WIDTH, HEIGHT, &PLAIN);
        assert!(!triangles.is_empty());
        assert_eq!(highest(&triangles) - lowest(&triangles), MINIMUM_THICKNESS);
        assert!(
            ((highest(&triangles) + lowest(&triangles)) / 2.0 - HEIGHT as f32 / 2.0).abs() < 0.001
        );
    }

    #[test]
    fn a_waveform_with_one_sided_samples_keeps_the_centre() {
        let triangles = waveform(&columns_with(0.0, 1.0), WIDTH, HEIGHT, &PLAIN);
        assert!(inside(&triangles, WIDTH, HEIGHT));
        assert_eq!(lowest(&triangles), 0.0);
    }

    #[test]
    fn a_size_without_area_gives_nothing() {
        assert!(bars(&uniform(1.0), 0.0, 10.0, &PLAIN).is_empty());
        assert!(mirrored_bars(&uniform(1.0), 10.0, 0.0, &PLAIN).is_empty());
        assert!(waveform(&columns_with(-1.0, 1.0), -1.0, -1.0, &PLAIN).is_empty());
        assert!(waveform(&[], WIDTH, HEIGHT, &PLAIN).is_empty());
    }

    #[test]
    fn a_tiny_item_stays_inside() {
        let (width, height) = (20.0, 3.0);
        assert!(inside(
            &bars(&uniform(1.0), width, height, &GRADIENT),
            width,
            height
        ));
        assert!(inside(
            &mirrored_bars(&uniform(0.0), width, height, &GRADIENT),
            width,
            height
        ));
        assert!(inside(
            &waveform(&columns_with(-1.0, 1.0), width, height, &GRADIENT),
            width,
            height
        ));
    }

    #[test]
    fn an_item_that_is_lower_than_one_pixel_does_not_panic() {
        // The limits of the clamp are in the wrong order here. The C++ code does not stop either.
        let _ = mirrored_bars(&uniform(1.0), 20.0, 0.5, &PLAIN);
        let _ = waveform(&columns_with(-1.0, 1.0), 20.0, 0.5, &PLAIN);
    }

    #[test]
    fn mix_keeps_the_ends_and_clamps_the_position() {
        assert_eq!(mix(BLACK, WHITE, 0.0), BLACK);
        assert_eq!(mix(BLACK, WHITE, 1.0), WHITE);
        assert_eq!(mix(BLACK, WHITE, 5.0), WHITE);
        assert_eq!(mix(BLACK, WHITE, -5.0), BLACK);
    }

    #[test]
    fn the_points_have_the_alpha_value_multiplied_in() {
        let half = Colour::from_bytes(255, 128, 0, 128);
        let (positions, colours) = to_points(&[vertex(1.0, 2.0, half), vertex(3.0, 4.0, RED)]);
        assert_eq!(positions, vec![1.0, 2.0, 3.0, 4.0]);
        // 255 * 0.50196 + 0.5 = 128; 128 * 0.50196 + 0.5 = 64; the alpha byte is 128.
        assert_eq!(&colours[..4], &[128, 64, 0, 128]);
        assert_eq!(&colours[4..], &[255, 0, 0, 255]);
    }
}
