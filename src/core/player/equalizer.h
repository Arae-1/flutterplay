// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QList>
#include <QString>

#include <array>

namespace Araeplay
{
/// The values of the graphic equalizer: ten bands, a preamp, and the switches.
///
/// The player turns the values into an mpv audio filter (see filterSpec()). One band is one peaking filter of FFmpeg
/// (the filter "equalizer", one octave wide). A volume filter in front of the bands applies the preamp and the headroom.
struct EqualizerSettings {
    static constexpr int kBands = 10;
    static constexpr double kMinGainDb = -12.0;
    static constexpr double kMaxGainDb = 12.0;
    static constexpr double kMinPreampDb = -12.0;
    static constexpr double kMaxPreampDb = 12.0;
    /// The centre frequencies of the bands in Hz: the octaves from 31.25 Hz to 16 kHz.
    static constexpr std::array<double, kBands> kFrequenciesHz{31.25, 62.5, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0};
    /// The number of values that the live filters hold: the bands and the volume filter.
    static constexpr int kValues = kBands + 1;

    bool enabled = false;
    /// Lower the gain of the whole chain by the highest boost of the curve, so that a boost cannot clip (see headroomDb()).
    bool autoHeadroom = true;
    double preampDb = 0.0;
    std::array<double, kBands> gainsDb{};

    friend bool operator==(const EqualizerSettings &, const EqualizerSettings &) = default;

    /// The values of the sliders, each one in its range. A value that is out of range is moved to the range.
    EqualizerSettings clamped() const;
    /// True when all gains and the preamp are 0.
    bool isFlat() const;

    /// The highest boost of the curve in dB, 0 or more. It is the peak of the sum of the responses of all bands, so it is
    /// larger than the highest single gain when boosted bands are next to each other. The response of the bands is computed
    /// for a sample rate of 48 kHz.
    double headroomDb() const;
    /// The gain of the volume filter in front of the bands: the preamp, minus the headroom when autoHeadroom is on.
    double outputGainDb() const;

    /// The values that the filters have. First the gains of the bands, then the gain of the volume filter. All are 0 when
    /// the equalizer is off, so that a live filter does nothing then.
    std::array<double, kValues> filterValues() const;
    /// The value for the mpv option "af" that makes the filter chain with filterValues(). Empty when the equalizer is off.
    QString filterSpec() const;

    /// The label of the mpv filter, and the names of the filters in it. The player sends live changes to these names.
    static QString filterLabel();
    static QString bandFilterName(int band);
    static QString volumeFilterName();
};

/// A set of gains with a name. The built-in presets have a fixed id and the user presets have the id "user:<name>".
struct EqualizerPreset {
    QString id;
    QString name; ///< The name that a user preset has. A built-in preset has no name. The user interface translates its id.
    double preampDb = 0.0;
    std::array<double, EqualizerSettings::kBands> gainsDb{};

    bool isBuiltIn() const
    {
        return !id.startsWith(QLatin1String("user:"));
    }
    friend bool operator==(const EqualizerPreset &, const EqualizerPreset &) = default;
};

/// The presets that the program has: flat, and some common curves. The first one is flat.
const QList<EqualizerPreset> &builtInEqualizerPresets();
} // namespace Araeplay
