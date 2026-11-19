// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QRgb>

namespace Araeplay
{
/// A colour in the HCT colour space: the hue and the chroma of the CAM16 appearance model, and the tone of CIELAB (L*, 0 to 100).
/// The tone is the lightness that the contrast ratio of WCAG follows. A tone difference of 40 gives a contrast of at least 3:1,
/// and a difference of 50 gives at least 4.5:1. This is the colour space of the Material colour utilities.
/// The functions are pure. The code is an own implementation of the published CAM16 equations. It has no code of the Material library.
struct Hct {
    double hue = 0.0; ///< Degrees, 0 up to 360.
    double chroma = 0.0; ///< 0 is grey. Real colours of the sRGB gamut stay below about 120.
    double tone = 0.0; ///< 0 is black, 100 is white.
};

namespace ColorScience
{
/// The HCT value of an sRGB colour. The alpha value is ignored.
Hct hctFromRgb(QRgb rgb);

/// The sRGB colour for a hue, a chroma, and a tone. The tone is kept. The hue is kept. When the sRGB gamut has no colour with this
/// chroma, the function gives the colour with the largest chroma that fits. Result: opaque.
QRgb rgbFromHct(double hue, double chroma, double tone);

/// The tone (L*) of an sRGB colour.
double toneOf(QRgb rgb);

/// The relative luminance of WCAG 2.x for an sRGB colour: 0 for black, 1 for white.
double relativeLuminance(QRgb rgb);

/// The contrast ratio of WCAG 2.x of two colours: 1 up to 21. The order of the colours does not matter.
double contrastRatio(QRgb first, QRgb second);

/// The colour with the hue and the chroma of @p colour whose contrast ratio to @p background is at least @p minimumRatio.
/// The function changes only the tone: lighter on a dark background, darker on a light background. A colour that has the contrast
/// already stays as it is. When even black or white is not enough, the result is the one of the two with the larger contrast.
QRgb withContrast(QRgb colour, QRgb background, double minimumRatio);
} // namespace ColorScience
} // namespace Araeplay
