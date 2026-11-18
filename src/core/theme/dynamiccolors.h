// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QImage>
#include <QRgb>

#include <optional>

namespace Araeplay
{
/// Calculates the colours of the window from a cover image, in the style of Material 3 dynamic colour.
/// All functions are pure: the same input gives the same output, and the class has no state.
///
/// Method:
///  1. sourceColour() reads the image. It scales the image down, groups the pixels into colour bins, and scores each bin with the
///     population of its hue and its chroma (the scoring of the Material colour utilities). The best bin is the source colour.
///     A cover with no colour (grey, black, white) or with no opaque pixel has no source colour.
///  2. fromSource() keeps only the hue and the chroma of the source colour. It makes tonal palettes in the HCT colour space
///     (see Hct) and takes fixed tones from them, for a light scheme and for a dark scheme. The accent has a strong chroma. The
///     colours of the window have a small chroma of the same hue, so they carry a weak tint.
///  3. A source colour that is too dark or too light does not matter, because only the hue and the chroma stay.
///
/// Contrast: the function checks each pair of text and background of a scheme against the limits below, and it moves the tone of the
/// text colour (hue and chroma stay) until the limit is met. When no tone meets a limit, or the check of the end result fails, the
/// function gives no scheme, and the application uses the colours of the system. The limits are in "Contrast".
class DynamicColors
{
public:
    /// The colours of one scheme. Each colour is opaque. The names follow the Kirigami colour roles that the application sets.
    struct Scheme {
        QRgb window = 0; ///< The background of the window and the pages.
        QRgb alternateWindow = 0; ///< The background of a second level: alternate rows, the covers without an image.
        QRgb text = 0; ///< The text on "window" and on "alternateWindow".
        QRgb disabledText = 0; ///< The text of a disabled item, on "window".
        QRgb highlight = 0; ///< The accent: the selection, the focus mark, the fill of a slider, the hover mark.
        QRgb highlightedText = 0; ///< The text on "highlight".
        QRgb link = 0; ///< A link, on "window" and on "alternateWindow".
        QRgb visitedLink = 0; ///< A visited link. It has the hue of the tertiary colour.
        QRgb negativeText = 0; ///< An error text (red hue), on "window" and on "alternateWindow".

        bool operator==(const Scheme &other) const = default;
    };

    /// The two schemes of one source colour.
    struct Palette {
        QRgb source = 0;
        Scheme light;
        Scheme dark;

        bool operator==(const Palette &other) const = default;
    };

    /// The limits of the contrast ratio of WCAG 2.x that every scheme meets.
    struct Contrast {
        static constexpr double kText = 4.5; ///< Normal text on its background.
        static constexpr double kLargeOrControl = 3.0; ///< Large text, icons, marks of controls, and disabled text.
    };

    /// The side, in pixels, that the function scales an image to before it reads the colours.
    static constexpr int kSampleSide = 128;

    /// The source colour of an image, or nothing for an image with no clear colour.
    static std::optional<QRgb> sourceColour(const QImage &image);

    /// The schemes for a source colour. Nothing when a scheme cannot meet the contrast limits.
    static std::optional<Palette> fromSource(QRgb source);

    /// The schemes of an image: sourceColour() and then fromSource().
    static std::optional<Palette> fromImage(const QImage &image);

    /// True when every pair of text and background of the scheme meets its limit of the contrast ratio.
    static bool meetsContrast(const Scheme &scheme);
};
} // namespace Araeplay
