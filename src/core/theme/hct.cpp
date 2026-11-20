// SPDX-License-Identifier: GPL-3.0-or-later
// The colour science is in the Rust crate araeplay_theme (rust/crates/araeplay-theme). This file only calls it.
#include "core/theme/hct.h"

#include "araeplay_theme/src/lib.cxx.h"

namespace Araeplay::ColorScience
{
Hct hctFromRgb(QRgb rgb)
{
    const araeplay::theme::Hct hct = araeplay::theme::hct_from_rgb(rgb);
    return {hct.hue, hct.chroma, hct.tone};
}

QRgb rgbFromHct(double hue, double chroma, double tone)
{
    return araeplay::theme::rgb_from_hct(hue, chroma, tone);
}

double toneOf(QRgb rgb)
{
    return araeplay::theme::tone_of(rgb);
}

double relativeLuminance(QRgb rgb)
{
    return araeplay::theme::relative_luminance(rgb);
}

double contrastRatio(QRgb first, QRgb second)
{
    return araeplay::theme::contrast_ratio(first, second);
}

QRgb withContrast(QRgb colour, QRgb background, double minimumRatio)
{
    return araeplay::theme::with_contrast(colour, background, minimumRatio);
}
} // namespace Araeplay::ColorScience
