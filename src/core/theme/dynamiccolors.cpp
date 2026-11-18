// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/theme/dynamiccolors.h"

#include "core/theme/hct.h"

#include <QList>

#include <algorithm>
#include <array>
#include <iterator>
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
/// The chroma of the surfaces (the weak tint) and of the text.
constexpr double kSurfaceChroma = 8.0;
constexpr double kViewChroma = 6.0;
constexpr double kTextChroma = 6.0;
constexpr double kTertiaryChroma = 36.0;
constexpr double kTertiaryHueShift = 60.0;
/// The hue and the chroma of the colours for an error, a warning, and a success.
constexpr double kNegativeHue = 25.0;
constexpr double kNeutralHue = 60.0;
constexpr double kPositiveHue = 145.0;
constexpr double kStatusChroma = 70.0;
/// Main text gets a larger contrast than the limit.
constexpr double kPreferredTextContrast = 7.0;
/// The step of the search for the fade of disabled text.
constexpr double kFadeStep = 0.05;

/// The tones of the text colours of a colour set.
struct TextTones {
    double text;
    double secondary;
    double accent; ///< The tone of links, status colours, and the accent.
};

/// The tones of the surfaces of the colour sets: the background and the alternate background.
struct SurfaceTones {
    double background;
    double alternate;
};

struct SchemeTones {
    SurfaceTones window;
    SurfaceTones view;
    SurfaceTones button;
    SurfaceTones header;
    SurfaceTones tooltip;
    TextTones text; ///< For window, view, button, and header.
    TextTones tooltipText;
    double onAccent; ///< The tone of text on the accent colour.
};

constexpr SchemeTones kLightTones{{96.0, 91.0}, {99.0, 95.0}, {90.0, 85.0}, {93.0, 89.0}, {20.0, 25.0}, {10.0, 35.0, 40.0}, {95.0, 75.0, 80.0}, 100.0};
constexpr SchemeTones kDarkTones{{8.0, 13.0}, {5.0, 10.0}, {18.0, 23.0}, {12.0, 16.0}, {90.0, 85.0}, {90.0, 70.0, 80.0}, {10.0, 35.0, 40.0}, 20.0};

/// The colour with the given hue and chroma whose contrast to every background meets "ratio". The tone starts at "startTone" and
/// moves away from the backgrounds, one step at a time, until the limit is met. Nothing when no tone meets it.
std::optional<QRgb> withContrast(double hue, double chroma, double startTone, const QList<QRgb> &backgrounds, double ratio)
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

/// A colour set with the given surfaces. The text colours get their contrast against both surfaces.
std::optional<DynamicColors::ColorSet> buildSet(double hue, double accentChroma, QRgb background, QRgb alternate, const TextTones &tones)
{
    using Contrast = DynamicColors::Contrast;
    const QList<QRgb> surfaces{background, alternate};
    DynamicColors::ColorSet set;
    set.background = background;
    set.alternateBackground = alternate;
    const auto text = withContrast(hue, kTextChroma, tones.text, surfaces, kPreferredTextContrast);
    const auto secondary = withContrast(hue, kTextChroma, tones.secondary, surfaces, Contrast::kText);
    const auto link = withContrast(hue, accentChroma, tones.accent, surfaces, Contrast::kText);
    const auto visited = withContrast(hue + kTertiaryHueShift, kTertiaryChroma, tones.accent, surfaces, Contrast::kText);
    const auto negative = withContrast(kNegativeHue, kStatusChroma, tones.accent, surfaces, Contrast::kText);
    const auto neutral = withContrast(kNeutralHue, kStatusChroma, tones.accent, surfaces, Contrast::kText);
    const auto positive = withContrast(kPositiveHue, kStatusChroma, tones.accent, surfaces, Contrast::kText);
    const auto accent = withContrast(hue, accentChroma, tones.accent, surfaces, Contrast::kLargeOrControl);
    if (!text || !secondary || !link || !visited || !negative || !neutral || !positive || !accent) {
        return std::nullopt;
    }
    set.text = *text;
    set.secondaryText = *secondary;
    set.link = *link;
    set.visitedLink = *visited;
    set.negativeText = *negative;
    set.neutralText = *neutral;
    set.positiveText = *positive;
    set.accent = *accent;
    return set;
}

QRgb surface(double hue, double chroma, double tone)
{
    return rgbFromHct(hue, chroma, tone);
}

/// The largest fade, at most kMaxDisabledFade, that keeps the contrast of disabled text in every colour set. Nothing when no fade does.
std::optional<double> disabledFadeFor(const DynamicColors::Scheme &scheme)
{
    const DynamicColors::ColorSet *sets[] = {&scheme.window, &scheme.view, &scheme.button, &scheme.header, &scheme.selection, &scheme.tooltip};
    for (double fade = DynamicColors::kMaxDisabledFade; fade > 0.0; fade -= kFadeStep) {
        const bool good = std::all_of(std::begin(sets), std::end(sets), [fade](const DynamicColors::ColorSet *set) {
            return contrastRatio(DynamicColors::fadedText(set->text, set->background, fade), set->background) >= DynamicColors::Contrast::kLargeOrControl
                && contrastRatio(DynamicColors::fadedText(set->text, set->alternateBackground, fade), set->alternateBackground) >= DynamicColors::Contrast::kLargeOrControl;
        });
        if (good) {
            return fade;
        }
    }
    return std::nullopt;
}

std::optional<DynamicColors::Scheme> buildScheme(const SchemeTones &tones, double hue, double accentChroma)
{
    using Contrast = DynamicColors::Contrast;
    DynamicColors::Scheme scheme;
    const QRgb windowBackground = surface(hue, kSurfaceChroma, tones.window.background);
    const QRgb windowAlternate = surface(hue, kSurfaceChroma, tones.window.alternate);
    const QRgb viewBackground = surface(hue, kViewChroma, tones.view.background);
    const QRgb viewAlternate = surface(hue, kViewChroma, tones.view.alternate);
    const QRgb buttonBackground = surface(hue, kSurfaceChroma, tones.button.background);
    const QRgb buttonAlternate = surface(hue, kSurfaceChroma, tones.button.alternate);
    const QRgb headerBackground = surface(hue, kSurfaceChroma, tones.header.background);
    const QRgb headerAlternate = surface(hue, kSurfaceChroma, tones.header.alternate);
    const QRgb tooltipBackground = surface(hue, kSurfaceChroma, tones.tooltip.background);
    const QRgb tooltipAlternate = surface(hue, kSurfaceChroma, tones.tooltip.alternate);

    const auto window = buildSet(hue, accentChroma, windowBackground, windowAlternate, tones.text);
    const auto view = buildSet(hue, accentChroma, viewBackground, viewAlternate, tones.text);
    const auto button = buildSet(hue, accentChroma, buttonBackground, buttonAlternate, tones.text);
    const auto header = buildSet(hue, accentChroma, headerBackground, headerAlternate, tones.text);
    const auto tooltip = buildSet(hue, accentChroma, tooltipBackground, tooltipAlternate, tones.tooltipText);
    // The accent fill must stand out from every surface of the window.
    const auto accent = withContrast(hue,
                                     accentChroma,
                                     tones.text.accent,
                                     {windowBackground, windowAlternate, viewBackground, viewAlternate, buttonBackground, buttonAlternate, headerBackground, headerAlternate},
                                     Contrast::kLargeOrControl);
    if (!window || !view || !button || !header || !tooltip || !accent) {
        return std::nullopt;
    }
    const auto onAccent = withContrast(hue, kTextChroma, tones.onAccent, {*accent}, Contrast::kText);
    if (!onAccent) {
        return std::nullopt;
    }
    scheme.window = *window;
    scheme.view = *view;
    scheme.button = *button;
    scheme.header = *header;
    scheme.tooltip = *tooltip;
    // On the accent fill, every text colour is the colour for text on the accent.
    DynamicColors::ColorSet &selection = scheme.selection;
    selection.background = *accent;
    selection.alternateBackground = *accent;
    selection.text = selection.secondaryText = selection.link = selection.visitedLink = *onAccent;
    selection.negativeText = selection.neutralText = selection.positiveText = selection.accent = *onAccent;
    const auto fade = disabledFadeFor(scheme);
    if (!fade) {
        return std::nullopt;
    }
    scheme.disabledFade = *fade;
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
    const auto setIsGood = [](const ColorSet &set) {
        const auto text = [&set](QRgb foreground) {
            return contrastRatio(foreground, set.background) >= Contrast::kText && contrastRatio(foreground, set.alternateBackground) >= Contrast::kText;
        };
        const auto control = [&set](QRgb foreground) {
            return contrastRatio(foreground, set.background) >= Contrast::kLargeOrControl
                && contrastRatio(foreground, set.alternateBackground) >= Contrast::kLargeOrControl;
        };
        return text(set.text) && text(set.secondaryText) && text(set.link) && text(set.visitedLink) && text(set.negativeText) && text(set.neutralText)
            && text(set.positiveText) && control(set.accent);
    };
    const auto fadeIsGood = [&scheme](const ColorSet &set) {
        return contrastRatio(fadedText(set.text, set.background, scheme.disabledFade), set.background) >= Contrast::kLargeOrControl
            && contrastRatio(fadedText(set.text, set.alternateBackground, scheme.disabledFade), set.alternateBackground) >= Contrast::kLargeOrControl;
    };
    const ColorSet *sets[] = {&scheme.window, &scheme.view, &scheme.button, &scheme.header, &scheme.selection, &scheme.tooltip};
    if (scheme.disabledFade < 0.0 || scheme.disabledFade > kMaxDisabledFade) {
        return false;
    }
    const bool allGood = std::all_of(std::begin(sets), std::end(sets), [&](const ColorSet *set) {
        return setIsGood(*set) && fadeIsGood(*set);
    });
    // The accent fill must also stand out from the surfaces of the window.
    const QRgb fill = scheme.selection.background;
    const bool fillStandsOut = std::all_of(std::begin(sets), std::begin(sets) + 4, [fill](const ColorSet *set) {
        return contrastRatio(fill, set->background) >= Contrast::kLargeOrControl && contrastRatio(fill, set->alternateBackground) >= Contrast::kLargeOrControl;
    });
    return allGood && fillStandsOut;
}

QRgb DynamicColors::fadedText(QRgb text, QRgb background, double fade)
{
    const auto mix = [fade](int from, int to) {
        return static_cast<int>(std::lround(from + (to - from) * fade));
    };
    return qRgb(mix(qRed(text), qRed(background)), mix(qGreen(text), qGreen(background)), mix(qBlue(text), qBlue(background)));
}
} // namespace Araeplay
