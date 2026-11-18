// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/theme/dynamiccolors.h"

#include "core/theme/hct.h"

#include <algorithm>
#include <array>
#include <cmath>
#include <vector>

namespace Araeplay
{
namespace
{
using ColorScience::contrastRatio;
using ColorScience::hctFromRgb;
using ColorScience::rgbFromHct;
using ColorScience::toneOf;

/// A source colour needs at least this chroma. A cover with less chroma is grey for the application.
constexpr double kMinSourceChroma = 10.0;
/// The hue of a colour needs at least this share of the opaque pixels (after the smoothing over the hues).
constexpr double kMinHueShare = 0.02;
/// The scoring of the Material colour utilities: the weight of the share of the hue, and the chroma that a good colour has.
constexpr double kShareWeight = 0.7;
constexpr double kTargetChroma = 48.0;
/// A pixel with less alpha than this value does not count. The smoothing of the hue share covers this many degrees around a hue.
constexpr int kMinAlpha = 128;
constexpr int kHueSmoothingBefore = 14;
constexpr int kHueSmoothingAfter = 15;
/// The pixels go into bins of 5 bits for each channel.
constexpr int kBinBits = 5;
constexpr int kBinCount = 1 << (3 * kBinBits);

/// The chroma of the accent colour is the chroma of the source colour inside these limits.
constexpr double kAccentMinChroma = 40.0;
constexpr double kAccentMaxChroma = 70.0;
/// The chroma of the surfaces of the window (the weak tint) and of the text.
constexpr double kWindowChroma = 8.0;
constexpr double kAlternateChroma = 10.0;
constexpr double kTextChroma = 6.0;
constexpr double kDisabledChroma = 8.0;
constexpr double kTertiaryChroma = 36.0;
constexpr double kTertiaryHueShift = 60.0;
/// The hue and the chroma of the error colour of the Material palettes.
constexpr double kNegativeHue = 25.0;
constexpr double kNegativeChroma = 84.0;
/// Main text gets a larger contrast than the limit.
constexpr double kPreferredTextContrast = 7.0;

/// The tones of the colours of a scheme.
struct Tones {
    double window;
    double alternateWindow;
    double text;
    double disabledText;
    double highlight;
    double highlightedText;
    double link;
};

constexpr Tones kLightTones{98.0, 93.0, 10.0, 45.0, 40.0, 100.0, 40.0};
constexpr Tones kDarkTones{6.0, 12.0, 90.0, 65.0, 80.0, 20.0, 80.0};

/// The colour with the given hue and chroma whose contrast to every background meets "ratio". The tone starts at "startTone" and
/// moves away from the backgrounds, one step at a time, until the limit is met. Nothing when no tone meets it.
std::optional<QRgb> withContrast(double hue, double chroma, double startTone, std::initializer_list<QRgb> backgrounds, double ratio)
{
    const auto meets = [&](QRgb colour) {
        return std::all_of(backgrounds.begin(), backgrounds.end(), [&](QRgb background) {
            return contrastRatio(colour, background) >= ratio;
        });
    };
    double backgroundTone = 0.0;
    for (QRgb background : backgrounds) {
        backgroundTone += toneOf(background);
    }
    backgroundTone /= static_cast<double>(backgrounds.size());
    const double direction = backgroundTone < 50.0 ? 1.0 : -1.0;
    for (double tone = startTone; tone >= 0.0 && tone <= 100.0; tone += direction) {
        const QRgb colour = rgbFromHct(hue, chroma, tone);
        if (meets(colour)) {
            return colour;
        }
    }
    return std::nullopt;
}

std::optional<DynamicColors::Scheme> buildScheme(const Tones &tones, double hue, double accentChroma)
{
    using Contrast = DynamicColors::Contrast;
    DynamicColors::Scheme scheme;
    scheme.window = rgbFromHct(hue, kWindowChroma, tones.window);
    scheme.alternateWindow = rgbFromHct(hue, kAlternateChroma, tones.alternateWindow);
    const std::initializer_list<QRgb> surfaces{scheme.window, scheme.alternateWindow};

    const auto text = withContrast(hue, kTextChroma, tones.text, surfaces, kPreferredTextContrast);
    const auto disabled = withContrast(hue, kDisabledChroma, tones.disabledText, {scheme.window}, Contrast::kLargeOrControl);
    const auto highlight = withContrast(hue, accentChroma, tones.highlight, surfaces, Contrast::kLargeOrControl);
    const auto link = withContrast(hue, accentChroma, tones.link, surfaces, Contrast::kText);
    const auto visited = withContrast(hue + kTertiaryHueShift, kTertiaryChroma, tones.link, surfaces, Contrast::kText);
    const auto negative = withContrast(kNegativeHue, kNegativeChroma, tones.link, surfaces, Contrast::kText);
    if (!text || !disabled || !highlight || !link || !visited || !negative) {
        return std::nullopt;
    }
    const auto highlightedText = withContrast(hue, kTextChroma, tones.highlightedText, {*highlight}, Contrast::kText);
    if (!highlightedText) {
        return std::nullopt;
    }
    scheme.text = *text;
    scheme.disabledText = *disabled;
    scheme.highlight = *highlight;
    scheme.highlightedText = *highlightedText;
    scheme.link = *link;
    scheme.visitedLink = *visited;
    scheme.negativeText = *negative;
    return DynamicColors::meetsContrast(scheme) ? std::optional(scheme) : std::nullopt;
}

struct Bin {
    quint32 count = 0;
    quint64 red = 0;
    quint64 green = 0;
    quint64 blue = 0;
};
} // namespace

std::optional<QRgb> DynamicColors::sourceColour(const QImage &image)
{
    if (image.isNull()) {
        return std::nullopt;
    }
    QImage sample = image;
    if (std::max(image.width(), image.height()) > kSampleSide) {
        sample = image.scaled(kSampleSide, kSampleSide, Qt::KeepAspectRatio, Qt::SmoothTransformation);
    }
    sample = sample.convertToFormat(QImage::Format_ARGB32);

    std::vector<Bin> bins(kBinCount);
    quint64 opaque = 0;
    for (int y = 0; y < sample.height(); ++y) {
        const auto *line = reinterpret_cast<const QRgb *>(sample.constScanLine(y));
        for (int x = 0; x < sample.width(); ++x) {
            const QRgb pixel = line[x];
            if (qAlpha(pixel) < kMinAlpha) {
                continue;
            }
            const int shift = 8 - kBinBits;
            const int key = ((qRed(pixel) >> shift) << (2 * kBinBits)) | ((qGreen(pixel) >> shift) << kBinBits) | (qBlue(pixel) >> shift);
            Bin &bin = bins[static_cast<size_t>(key)];
            ++bin.count;
            bin.red += static_cast<quint64>(qRed(pixel));
            bin.green += static_cast<quint64>(qGreen(pixel));
            bin.blue += static_cast<quint64>(qBlue(pixel));
            ++opaque;
        }
    }
    if (opaque == 0) {
        return std::nullopt;
    }

    struct Candidate {
        QRgb colour;
        Hct hct;
        double share;
    };
    std::vector<Candidate> candidates;
    std::array<double, 360> hueShare{};
    for (const Bin &bin : bins) {
        if (bin.count == 0) {
            continue;
        }
        const QRgb colour = qRgb(static_cast<int>(bin.red / bin.count), static_cast<int>(bin.green / bin.count), static_cast<int>(bin.blue / bin.count));
        const Hct hct = hctFromRgb(colour);
        const double share = static_cast<double>(bin.count) / static_cast<double>(opaque);
        hueShare[static_cast<size_t>(std::floor(hct.hue)) % 360] += share;
        candidates.push_back({colour, hct, share});
    }
    // The share of a hue includes the hues around it.
    std::array<double, 360> smoothed{};
    for (int hue = 0; hue < 360; ++hue) {
        for (int offset = -kHueSmoothingBefore; offset < kHueSmoothingAfter; ++offset) {
            smoothed[static_cast<size_t>((hue + offset + 360) % 360)] += hueShare[static_cast<size_t>(hue)];
        }
    }

    std::optional<QRgb> best;
    double bestScore = 0.0;
    for (const Candidate &candidate : candidates) {
        const double share = smoothed[static_cast<size_t>(std::floor(candidate.hct.hue)) % 360];
        if (candidate.hct.chroma < kMinSourceChroma || share <= kMinHueShare) {
            continue;
        }
        const double chromaWeight = candidate.hct.chroma < kTargetChroma ? 0.1 : 0.3;
        const double score = share * 100.0 * kShareWeight + (candidate.hct.chroma - kTargetChroma) * chromaWeight;
        if (!best || score > bestScore) {
            best = candidate.colour;
            bestScore = score;
        }
    }
    return best;
}

std::optional<DynamicColors::Palette> DynamicColors::fromSource(QRgb source)
{
    const Hct hct = hctFromRgb(source);
    if (hct.chroma < kMinSourceChroma) {
        return std::nullopt;
    }
    const double accentChroma = std::clamp(hct.chroma, kAccentMinChroma, kAccentMaxChroma);
    const auto light = buildScheme(kLightTones, hct.hue, accentChroma);
    const auto dark = buildScheme(kDarkTones, hct.hue, accentChroma);
    if (!light || !dark) {
        return std::nullopt;
    }
    Palette palette;
    palette.source = source | 0xff000000U;
    palette.light = *light;
    palette.dark = *dark;
    return palette;
}

std::optional<DynamicColors::Palette> DynamicColors::fromImage(const QImage &image)
{
    const auto source = sourceColour(image);
    return source ? fromSource(*source) : std::nullopt;
}

bool DynamicColors::meetsContrast(const Scheme &scheme)
{
    const auto text = [](QRgb foreground, QRgb background) {
        return contrastRatio(foreground, background) >= Contrast::kText;
    };
    const auto control = [](QRgb foreground, QRgb background) {
        return contrastRatio(foreground, background) >= Contrast::kLargeOrControl;
    };
    return text(scheme.text, scheme.window) && text(scheme.text, scheme.alternateWindow) && control(scheme.disabledText, scheme.window)
        && control(scheme.highlight, scheme.window) && control(scheme.highlight, scheme.alternateWindow)
        && text(scheme.highlightedText, scheme.highlight) && text(scheme.link, scheme.window) && text(scheme.link, scheme.alternateWindow)
        && text(scheme.visitedLink, scheme.window) && text(scheme.visitedLink, scheme.alternateWindow)
        && text(scheme.negativeText, scheme.window) && text(scheme.negativeText, scheme.alternateWindow);
}
} // namespace Araeplay
