// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QHash>
#include <QString>

#include <array>
#include <optional>

namespace Araeplay
{
/// The levels that the audio filter of the visualiser measures in one block of audio.
///
/// libmpv gives no access to the samples. But a filter of FFmpeg can write measured values into the metadata of its frames,
/// and mpv gives these values with the property "af-metadata/<label>". The filter in analysisFilterSpec() measures the level
/// of 32 bands and the extreme values of the whole signal. It is one entry of the mpv audio filter chain, after the equalizer.
/// The volume and the gain (ReplayGain) of mpv come after the chain. So the levels do not depend on them.
struct AnalysisFrame {
    static constexpr int kBands = 32;
    /// The centre frequencies of the first and of the last band in Hz. The bands have the same ratio between them.
    static constexpr double kLowHz = 40.0;
    static constexpr double kHighHz = 16000.0;
    /// The level of the value "no sound" in dB.
    static constexpr float kSilenceDb = -120.0F;

    /// The RMS level of each band in dB relative to full scale, from the lowest band. -120 or less means no sound.
    std::array<float, kBands> bandDb{};
    /// The smallest and the largest sample of the whole signal in the block, from -1 to 1.
    float minimum = 0.0F;
    float maximum = 0.0F;

    friend bool operator==(const AnalysisFrame &, const AnalysisFrame &) = default;

    /// The centre frequency of a band in Hz.
    static double bandFrequency(int band);

    /// A frame of silence.
    static AnalysisFrame silent();
};

/// The metadata of a filter as mpv gives it: key and value are text.
using AnalysisMetadata = QHash<QString, QString>;

/// The label of the filter entry in the filter chain of mpv. The property is "af-metadata/<label>".
QString analysisFilterLabel();
/// The name of the property that has the metadata of the filter.
QString analysisProperty();
/// The entry for the filter chain of mpv ("@label:lavfi=[graph]"). The graph:
///  1. It changes the audio to 48 kHz, stereo, with floating point samples, and splits it in two: the sound and the measurement.
///  2. The measurement is a mono signal. A band-pass filter of the fourth order takes each of the 32 bands from it.
///  3. One block has the sound and the 33 measurement channels (the whole signal and the bands). The filter "astats" measures
///     each channel for each block of 1600 samples (30 blocks per second) and writes the values in the metadata.
///  4. A last filter takes the sound out of the block again. The sound is not changed, except for the format of step 1.
QString analysisFilterSpec();

/// Read the metadata of the filter. Nothing when the metadata has not the values of all bands.
std::optional<AnalysisFrame> parseAnalysis(const AnalysisMetadata &metadata);
} // namespace Araeplay
