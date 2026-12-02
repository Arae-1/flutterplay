// SPDX-License-Identifier: GPL-3.0-or-later
//! Audio analysis filter graph and metadata parser. The file matches `audioanalysis.*` of the C++ code.

use std::collections::HashMap;
use std::hash::BuildHasher;

pub use flutterplay_platform::AnalysisFrame;

const QUALITY: i32 = 6;
const ANALYSIS_RATE: i32 = 48000;
const BLOCK_SAMPLES: i32 = 1600;
const MEASURED_CHANNELS: usize = AnalysisFrame::BANDS + 1;

/// Metadata key-value map. The `astats` audio filter emits it.
pub type AnalysisMetadata = HashMap<String, String>;

/// Return the centre frequency of `band` in hertz.
pub fn band_frequency(band: usize) -> f64 {
    AnalysisFrame::LOW_HZ
        * (AnalysisFrame::HIGH_HZ / AnalysisFrame::LOW_HZ)
            .powf((band as f64 + 0.5) / AnalysisFrame::BANDS as f64)
}

/// Extension methods on [`AnalysisFrame`]. They match the C++ `AnalysisFrame` helpers.
pub trait AnalysisFrameExt {
    fn band_frequency(band: usize) -> f64;
}

impl AnalysisFrameExt for AnalysisFrame {
    fn band_frequency(band: usize) -> f64 {
        band_frequency(band)
    }
}

/// Return the label of the analysis filter entry in the player filter chain.
pub fn analysis_filter_label() -> &'static str {
    "viz"
}

/// Return the property name that holds the analysis filter metadata.
pub fn analysis_property() -> String {
    format!("af-metadata/{}", analysis_filter_label())
}

/// Build the FFmpeg filter graph entry. It measures 32 frequency bands and the overall peaks.
pub fn analysis_filter_spec() -> String {
    let bands = AnalysisFrame::BANDS;
    let mut graph = Vec::with_capacity(bands + 4);
    graph.push(format!(
        "aresample={ANALYSIS_RATE},aformat=sample_fmts=fltp:channel_layouts=stereo,asplit=2[main][an]"
    ));

    let mut outputs = String::from("[w]");
    let mut split = format!("[an]pan=mono|c0=0.5*c0+0.5*c1,asplit={MEASURED_CHANNELS}[w]");
    for band in 0..bands {
        split.push_str(&format!("[s{band}]"));
        outputs.push_str(&format!("[b{band}]"));
    }
    graph.push(split);

    for band in 0..bands {
        let freq = format!("{:.1}", band_frequency(band));
        let filter = format!("bandpass=f={freq}:width_type=q:w={QUALITY}");
        graph.push(format!("[s{band}]{filter},{filter}[b{band}]"));
    }
    graph.push(format!("{outputs}amerge=inputs={MEASURED_CHANNELS}[bands]"));

    graph.push(format!(
        "[bands][main]amerge=inputs=2,asetnsamples=n={BLOCK_SAMPLES}:p=0,\
         astats=metadata=1:reset=1:measure_overall=none:measure_perchannel=RMS_level+Min_level+Max_level,\
         pan=stereo|c0=c{MEASURED_CHANNELS}|c1=c{}",
        MEASURED_CHANNELS + 1
    ));

    format!("@{}:lavfi=[{}]", analysis_filter_label(), graph.join(";"))
}

fn read_value<S: BuildHasher>(
    metadata: &HashMap<String, String, S>,
    channel: usize,
    name: &str,
) -> Option<f32> {
    let key = format!("lavfi.astats.{channel}.{name}");
    let raw = metadata.get(&key)?;
    let value: f64 = raw.trim().parse().ok()?;
    if value.is_nan() {
        return None;
    }
    Some(value as f32)
}

/// Parse one block of `astats` metadata into an [`AnalysisFrame`].
///
/// Return `None` when a band or a peak bound is missing or invalid.
pub fn parse_analysis<S: BuildHasher>(
    metadata: &HashMap<String, String, S>,
) -> Option<AnalysisFrame> {
    let mut frame = AnalysisFrame::default();
    for (band, slot) in frame.band_db.iter_mut().enumerate() {
        // Channel 1 is the whole signal. The bands start at channel 2.
        let level = read_value(metadata, band + 2, "RMS_level")?;
        *slot = if level.is_finite() {
            level.max(AnalysisFrame::SILENCE_DB)
        } else {
            AnalysisFrame::SILENCE_DB
        };
    }
    let minimum = read_value(metadata, 1, "Min_level")?;
    let maximum = read_value(metadata, 1, "Max_level")?;
    frame.minimum = minimum.clamp(-1.0, 1.0);
    frame.maximum = maximum.clamp(-1.0, 1.0);
    // Channels 34 and 35 are the merged stereo [main] L/R channels (1-based).
    // Default to silence if absent so older metadata fixtures still parse.
    let read_optional_db = |channel: usize| {
        read_value(metadata, channel, "RMS_level")
            .filter(|v| v.is_finite())
            .map_or(AnalysisFrame::SILENCE_DB, |v| {
                v.max(AnalysisFrame::SILENCE_DB)
            })
    };
    frame.left_db = read_optional_db(MEASURED_CHANNELS + 1);
    frame.right_db = read_optional_db(MEASURED_CHANNELS + 2);
    Some(frame)
}
