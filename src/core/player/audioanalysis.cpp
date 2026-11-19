// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/player/audioanalysis.h"

#include <QStringList>

#include <algorithm>
#include <cmath>

namespace Araeplay
{
namespace
{
/// The quality factor of one band-pass filter. Two filters in a row give a band of about a quarter of an octave
/// with a steep side (12 dB for each octave).
constexpr int kQuality = 6;
constexpr int kAnalysisRate = 48000;
/// The block of the measurement: 1600 samples are 1/30 s at 48 kHz.
constexpr int kBlockSamples = 1600;
/// The channels of the measurement: the whole signal, then the bands.
constexpr int kMeasuredChannels = AnalysisFrame::kBands + 1;

/// The value of a key of the metadata for a channel (1 is the first channel).
std::optional<float> readValue(const AnalysisMetadata &metadata, int channel, const char *name)
{
    const auto it = metadata.constFind(QStringLiteral("lavfi.astats.%1.%2").arg(channel).arg(QLatin1String(name)));
    if (it == metadata.constEnd()) {
        return std::nullopt;
    }
    bool ok = false;
    const double value = it->toDouble(&ok);
    if (!ok || std::isnan(value)) {
        return std::nullopt;
    }
    return static_cast<float>(value);
}
} // namespace

double AnalysisFrame::bandFrequency(int band)
{
    return kLowHz * std::pow(kHighHz / kLowHz, (band + 0.5) / kBands);
}

AnalysisFrame AnalysisFrame::silent()
{
    AnalysisFrame frame;
    frame.bandDb.fill(kSilenceDb);
    return frame;
}

QString analysisFilterLabel()
{
    return QStringLiteral("viz");
}

QString analysisProperty()
{
    return QStringLiteral("af-metadata/%1").arg(analysisFilterLabel());
}

QString analysisFilterSpec()
{
    const int bands = AnalysisFrame::kBands;
    QStringList graph;
    graph.append(QStringLiteral("aresample=%1,aformat=sample_fmts=fltp:channel_layouts=stereo,asplit=2[main][an]").arg(kAnalysisRate));

    QString outputs = QStringLiteral("[w]");
    QString split = QStringLiteral("[an]pan=mono|c0=0.5*c0+0.5*c1,asplit=%1[w]").arg(kMeasuredChannels);
    for (int band = 0; band < bands; ++band) {
        split += QStringLiteral("[s%1]").arg(band);
        outputs += QStringLiteral("[b%1]").arg(band);
    }
    graph.append(split);

    for (int band = 0; band < bands; ++band) {
        const QString filter = QStringLiteral("bandpass=f=%1:width_type=q:w=%2").arg(QString::number(AnalysisFrame::bandFrequency(band), 'f', 1)).arg(kQuality);
        graph.append(QStringLiteral("[s%1]%2,%2[b%1]").arg(band).arg(filter));
    }
    graph.append(QStringLiteral("%1amerge=inputs=%2[bands]").arg(outputs).arg(kMeasuredChannels));

    // The sound has the channels after the measurement channels.
    graph.append(QStringLiteral("[bands][main]amerge=inputs=2,asetnsamples=n=%1:p=0,"
                                "astats=metadata=1:reset=1:measure_overall=none:measure_perchannel=RMS_level+Min_level+Max_level,"
                                "pan=stereo|c0=c%2|c1=c%3")
                     .arg(kBlockSamples)
                     .arg(kMeasuredChannels)
                     .arg(kMeasuredChannels + 1));
    // The brackets keep the commas and the semicolons of the graph out of the list syntax of mpv.
    return QStringLiteral("@%1:lavfi=[%2]").arg(analysisFilterLabel(), graph.join(QLatin1Char(';')));
}

std::optional<AnalysisFrame> parseAnalysis(const AnalysisMetadata &metadata)
{
    AnalysisFrame frame;
    for (int band = 0; band < AnalysisFrame::kBands; ++band) {
        // Channel 1 is the whole signal. The bands start with channel 2.
        const auto level = readValue(metadata, band + 2, "RMS_level");
        if (!level) {
            return std::nullopt;
        }
        // The filter writes "-inf" for a block of silence.
        frame.bandDb[band] = std::isfinite(*level) ? std::max(*level, AnalysisFrame::kSilenceDb) : AnalysisFrame::kSilenceDb;
    }
    const auto minimum = readValue(metadata, 1, "Min_level");
    const auto maximum = readValue(metadata, 1, "Max_level");
    if (!minimum || !maximum) {
        return std::nullopt;
    }
    frame.minimum = std::clamp(*minimum, -1.0F, 1.0F);
    frame.maximum = std::clamp(*maximum, -1.0F, 1.0F);
    return frame;
}
} // namespace Araeplay
