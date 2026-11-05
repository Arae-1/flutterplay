// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/player/equalizer.h"

#include <QStringList>

#include <algorithm>
#include <cmath>
#include <complex>
#include <numbers>

namespace Araeplay
{
namespace
{
/// The sample rate for the response of the bands, which sets the headroom.
constexpr double kReferenceRateHz = 48000.0;
/// The width of every band in octaves.
constexpr double kBandWidthOctaves = 1.0;
constexpr double kMinOutputGainDb = -60.0;
constexpr double kMaxOutputGainDb = 24.0;
/// The sample rates that the chain accepts. A file with another rate (22.05 kHz, 32 kHz, 8 kHz) is resampled to the nearest one.
/// The band at 16 kHz needs a rate of 44.1 kHz or more. FFmpeg v8.1 has two faults for a band at or above half of the sample rate: the band
/// has no valid coefficients at exactly half, and a live "gain" command on a band that is above half the rate makes the filter
/// crash. So no band may meet such a rate.
const QString kAcceptedRates = QStringLiteral("44100|48000|88200|96000|176400|192000");

/// The gain in dB of one peaking filter at the frequency "hz". The filter is the one of the "Audio EQ Cookbook" of Robert
/// Bristow-Johnson, with the width in octaves. The filter "equalizer" of FFmpeg uses the same formulas.
double peakingResponseDb(double centreHz, double gainDb, double hz)
{
    const double omega0 = 2.0 * std::numbers::pi * centreHz / kReferenceRateHz;
    const double amplitude = std::pow(10.0, gainDb / 40.0);
    const double alpha = std::sin(omega0) * std::sinh(std::numbers::ln2 / 2.0 * kBandWidthOctaves * omega0 / std::sin(omega0));
    const double cosine = std::cos(omega0);

    const double omega = 2.0 * std::numbers::pi * hz / kReferenceRateHz;
    const std::complex<double> z1 = std::polar(1.0, -omega);
    const std::complex<double> z2 = std::polar(1.0, -2.0 * omega);
    const std::complex<double> numerator = (1.0 + alpha * amplitude) + (-2.0 * cosine) * z1 + (1.0 - alpha * amplitude) * z2;
    const std::complex<double> denominator = (1.0 + alpha / amplitude) + (-2.0 * cosine) * z1 + (1.0 - alpha / amplitude) * z2;
    return 20.0 * std::log10(std::abs(numerator / denominator));
}

QString decibels(double value)
{
    return QString::number(value, 'f', 2);
}
} // namespace

EqualizerSettings EqualizerSettings::clamped() const
{
    EqualizerSettings result = *this;
    result.preampDb = std::clamp(preampDb, kMinPreampDb, kMaxPreampDb);
    for (double &gain : result.gainsDb) {
        gain = std::clamp(gain, kMinGainDb, kMaxGainDb);
    }
    return result;
}

bool EqualizerSettings::isFlat() const
{
    return preampDb == 0.0 && std::all_of(gainsDb.begin(), gainsDb.end(), [](double gain) {
               return gain == 0.0;
           });
}

double EqualizerSettings::headroomDb() const
{
    if (std::all_of(gainsDb.begin(), gainsDb.end(), [](double gain) {
            return gain <= 0.0;
        })) {
        // No band boosts. The sum of cuts has no peak above 0 dB.
        return 0.0;
    }
    const auto totalDb = [this](double hz) {
        double sum = 0.0;
        for (int band = 0; band < kBands; ++band) {
            sum += peakingResponseDb(kFrequenciesHz[band], gainsDb[band], hz);
        }
        return sum;
    };
    // The peak is between 20 Hz and 20 kHz. The grid has 24 points in an octave, which is fine enough for bands one octave wide.
    double peak = 0.0;
    constexpr double lowHz = 20.0;
    constexpr double highHz = 20000.0;
    const int steps = static_cast<int>(std::ceil(std::log2(highHz / lowHz) * 24.0));
    for (int step = 0; step <= steps; ++step) {
        peak = std::max(peak, totalDb(lowHz * std::pow(highHz / lowHz, static_cast<double>(step) / steps)));
    }
    return peak;
}

double EqualizerSettings::outputGainDb() const
{
    return std::clamp(preampDb - (autoHeadroom ? headroomDb() : 0.0), kMinOutputGainDb, kMaxOutputGainDb);
}

std::array<double, EqualizerSettings::kValues> EqualizerSettings::filterValues() const
{
    std::array<double, kValues> values{};
    if (enabled) {
        std::copy(gainsDb.begin(), gainsDb.end(), values.begin());
        values[kBands] = outputGainDb();
    }
    return values;
}

QString EqualizerSettings::filterSpec() const
{
    if (!enabled) {
        return {};
    }
    const auto values = filterValues();
    QStringList filters;
    filters.append(QStringLiteral("aformat=sample_rates=%1").arg(kAcceptedRates));
    filters.append(QStringLiteral("%1=volume=%2dB").arg(volumeFilterName(), decibels(values[kBands])));
    for (int band = 0; band < kBands; ++band) {
        // t=o and w=1: the width is one octave.
        filters.append(QStringLiteral("%1=f=%2:t=o:w=%3:g=%4").arg(bandFilterName(band), QString::number(kFrequenciesHz[band]), QString::number(kBandWidthOctaves), decibels(values[band])));
    }
    // The brackets keep the commas of the graph out of the list syntax of mpv.
    return QStringLiteral("@%1:lavfi=[%2]").arg(filterLabel(), filters.join(QLatin1Char(',')));
}

QString EqualizerSettings::filterLabel()
{
    return QStringLiteral("eq");
}

QString EqualizerSettings::bandFilterName(int band)
{
    return QStringLiteral("equalizer@b%1").arg(band);
}

QString EqualizerSettings::volumeFilterName()
{
    return QStringLiteral("volume@pre");
}

const QList<EqualizerPreset> &builtInEqualizerPresets()
{
    static const QList<EqualizerPreset> presets = {
        {QStringLiteral("flat"), {}, 0.0, {0, 0, 0, 0, 0, 0, 0, 0, 0, 0}},
        {QStringLiteral("bass-boost"), {}, 0.0, {6, 5, 4, 2, 0, 0, 0, 0, 0, 0}},
        {QStringLiteral("treble-boost"), {}, 0.0, {0, 0, 0, 0, 0, 1, 2, 4, 5, 6}},
        {QStringLiteral("loudness"), {}, 0.0, {5, 4, 2, 0, -1, -1, 0, 2, 4, 5}},
        {QStringLiteral("vocal"), {}, 0.0, {-3, -3, -2, 1, 3, 3, 3, 1, 0, -1}},
        {QStringLiteral("rock"), {}, 0.0, {4, 3, 2, -1, -2, -1, 1, 3, 4, 4}},
        {QStringLiteral("pop"), {}, 0.0, {-1, 1, 3, 4, 3, 0, -1, -1, 1, 2}},
        {QStringLiteral("jazz"), {}, 0.0, {3, 2, 1, 2, -2, -2, 0, 1, 2, 3}},
        {QStringLiteral("classical"), {}, 0.0, {0, 0, 0, 0, 0, 0, -3, -3, -3, -4}},
        {QStringLiteral("electronic"), {}, 0.0, {5, 4, 1, 0, -2, 2, 1, 1, 4, 5}},
    };
    return presets;
}
} // namespace Araeplay
