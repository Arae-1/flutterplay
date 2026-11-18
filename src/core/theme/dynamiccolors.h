// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QImage>
#include <QRgb>

#include <optional>

namespace Araeplay
{
/// Calculates the colours of the windows from a cover image, in the style of Material 3 dynamic colour.
/// All functions are pure: the same input gives the same output, and the class has no state.
///
/// Method:
///  1. sourceColour() reads the image. It scales the image down, groups the pixels into colour bins, and scores each bin with the
///     population of its hue and its chroma (the scoring of the Material colour utilities). The best bin is the source colour.
///     A cover with no colour (grey, black, white) or with no opaque pixel has no source colour.
///  2. fromSource() keeps only the hue and the chroma of the source colour. It takes colours with fixed tones in the HCT colour space
///     (see Hct), for a light scheme and for a dark scheme. The accent has a strong chroma. The surfaces have a small chroma of the
///     same hue, so they carry a weak tint.
///  3. A source colour that is too dark or too light does not matter, because only the hue and the chroma stay.
///
/// The colours are grouped like the colour sets of KDE and Kirigami (Window, View, Button, Header, Selection, Tooltip), so that each
/// part of the interface gets the colours of its own set.
///
/// Contrast: for each colour set, the function checks each pair of text and background against the limits in "Contrast". It moves the
/// tone of a text colour (hue and chroma stay) until the limit is met. When no tone meets a limit, or the check of the end result
/// fails, the function gives no scheme, and the application uses the colours of the system.
class DynamicColors
{
public:
    /// The colours of one colour set. Each colour is opaque.
    struct ColorSet {
        QRgb background = 0;
        QRgb alternateBackground = 0; ///< A second level: alternate rows, covers without an image.
        QRgb text = 0; ///< The normal text on both backgrounds.
        QRgb secondaryText = 0; ///< Text that is less important, on both backgrounds.
        QRgb link = 0;
        QRgb visitedLink = 0;
        QRgb negativeText = 0; ///< An error (red).
        QRgb neutralText = 0; ///< A warning (orange).
        QRgb positiveText = 0; ///< A success (green).
        QRgb accent = 0; ///< The focus mark and the hover mark, on both backgrounds.

        bool operator==(const ColorSet &other) const = default;
    };

    /// The colours of one scheme (light or dark).
    struct Scheme {
        ColorSet window; ///< Windows and pages.
        ColorSet view; ///< Lists, text fields, and the content area.
        ColorSet button; ///< Buttons and the controls that look like buttons.
        ColorSet header; ///< Tool bars and the header of a page.
        ColorSet selection; ///< The selected item and the accent fill (a slider, a switch that is on). "background" is the accent colour.
        ColorSet tooltip; ///< Tooltips and passive messages. It has the opposite lightness of the window.
        /// How much the text of a disabled item fades toward its background, from 0 up to 1 (see fadedText()). The amount is as small as
        /// needed to keep the contrast of disabled text, at most "kMaxDisabledFade".
        double disabledFade = 0.0;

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
    /// The most that disabled text fades (the value of the default scheme of KDE).
    static constexpr double kMaxDisabledFade = 0.65;

    /// The source colour of an image, or nothing for an image with no clear colour.
    static std::optional<QRgb> sourceColour(const QImage &image);

    /// The schemes for a source colour. Nothing when a scheme cannot meet the contrast limits.
    static std::optional<Palette> fromSource(QRgb source);

    /// The schemes of an image: sourceColour() and then fromSource().
    static std::optional<Palette> fromImage(const QImage &image);

    /// True when every pair of text and background of the scheme meets its limit of the contrast ratio.
    static bool meetsContrast(const Scheme &scheme);

    /// The colour of disabled text: the text colour mixed with the background colour, "fade" is the share of the background.
    /// This is the "fade" contrast effect of the colour schemes of KDE with all other effects off.
    static QRgb fadedText(QRgb text, QRgb background, double fade);
};
} // namespace Araeplay
