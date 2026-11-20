// SPDX-License-Identifier: GPL-3.0-or-later
// The calculation is in the Rust crate araeplay_theme (rust/crates/araeplay-theme). This file scales the image with Qt and converts
// the data between the Qt types and the plain structs of the crate.
#include "core/theme/dynamiccolors.h"

#include "araeplay_theme/src/lib.cxx.h"

#include <algorithm>
#include <cstdint>

namespace Araeplay
{
namespace
{
DynamicColors::ColorSet toColorSet(const araeplay::theme::ColorSet &set)
{
    return {set.background, set.alternate_background, set.text, set.secondary_text, set.link, set.visited_link, set.negative_text, set.neutral_text, set.positive_text, set.accent};
}

araeplay::theme::ColorSet fromColorSet(const DynamicColors::ColorSet &set)
{
    return {set.background, set.alternateBackground, set.text, set.secondaryText, set.link, set.visitedLink, set.negativeText, set.neutralText, set.positiveText, set.accent};
}

DynamicColors::Scheme toScheme(const araeplay::theme::Scheme &scheme)
{
    return {toColorSet(scheme.window), toColorSet(scheme.view), toColorSet(scheme.button), toColorSet(scheme.header), toColorSet(scheme.selection), toColorSet(scheme.tooltip), scheme.disabled_fade};
}

araeplay::theme::Scheme fromScheme(const DynamicColors::Scheme &scheme)
{
    return {fromColorSet(scheme.window), fromColorSet(scheme.view), fromColorSet(scheme.button), fromColorSet(scheme.header), fromColorSet(scheme.selection), fromColorSet(scheme.tooltip), scheme.disabledFade};
}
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
    // Bytes in the order red, green, blue, alpha, not premultiplied. A line of this format has no padding.
    sample = sample.convertToFormat(QImage::Format_RGBA8888);
    const auto width = static_cast<uint32_t>(sample.width());
    const auto height = static_cast<uint32_t>(sample.height());
    const auto size = static_cast<size_t>(width) * height * 4;
    if (sample.sizeInBytes() != static_cast<qsizetype>(size)) {
        return std::nullopt;
    }
    uint32_t source = 0;
    if (!araeplay::theme::source_colour_into(rust::Slice<const uint8_t>(sample.constBits(), size), width, height, source)) {
        return std::nullopt;
    }
    return source;
}

std::optional<DynamicColors::Palette> DynamicColors::fromSource(QRgb source)
{
    araeplay::theme::Palette palette;
    if (!araeplay::theme::palette_from_source_into(source, palette)) {
        return std::nullopt;
    }
    return Palette{palette.source, toScheme(palette.light), toScheme(palette.dark)};
}

std::optional<DynamicColors::Palette> DynamicColors::fromImage(const QImage &image)
{
    const auto source = sourceColour(image);
    return source ? fromSource(*source) : std::nullopt;
}

bool DynamicColors::meetsContrast(const Scheme &scheme)
{
    return araeplay::theme::meets_contrast(fromScheme(scheme));
}

QRgb DynamicColors::fadedText(QRgb text, QRgb background, double fade)
{
    return araeplay::theme::faded_text(text, background, fade);
}
} // namespace Araeplay
