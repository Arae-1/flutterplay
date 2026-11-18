// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/theme/dynamiccolors.h"

#include "core/theme/hct.h"

#include <QPainter>
#include <QTest>

#include <cmath>
#include <string>

using namespace Araeplay;
using Contrast = DynamicColors::Contrast;

namespace
{
QImage solid(QRgb colour, int side = 64, QImage::Format format = QImage::Format_ARGB32)
{
    QImage image(side, side, format);
    image.fill(colour);
    return image;
}

double angleBetween(double first, double second)
{
    return std::abs(std::fmod(first - second + 540.0, 360.0) - 180.0);
}

/// The pairs of text and background of a scheme, with their limits. The test does not use the check of the class.
bool checkSet(const char *setName, const DynamicColors::ColorSet &s, double fade, QString *failure)
{
    struct Pair {
        const char *name;
        QRgb foreground;
        double limit;
    };
    const Pair pairs[] = {
        {"text", s.text, Contrast::kText},
        {"secondary text", s.secondaryText, Contrast::kText},
        {"link", s.link, Contrast::kText},
        {"visited link", s.visitedLink, Contrast::kText},
        {"negative", s.negativeText, Contrast::kText},
        {"neutral", s.neutralText, Contrast::kText},
        {"positive", s.positiveText, Contrast::kText},
        {"accent", s.accent, Contrast::kLargeOrControl},
        {"disabled text", DynamicColors::fadedText(s.text, s.background, fade), Contrast::kLargeOrControl},
    };
    for (const Pair &pair : pairs) {
        for (QRgb background : {s.background, s.alternateBackground}) {
            // The disabled text is the faded text on the background that it fades toward.
            const QRgb foreground = std::string(pair.name) == "disabled text" ? DynamicColors::fadedText(s.text, background, fade) : pair.foreground;
            const double ratio = ColorScience::contrastRatio(foreground, background);
            if (ratio < pair.limit) {
                *failure = QStringLiteral("%1, %2 on %3: %4 is below %5").arg(QLatin1String(setName), QLatin1String(pair.name)).arg(background, 0, 16).arg(ratio).arg(pair.limit);
                return false;
            }
        }
    }
    return true;
}

bool checkScheme(const DynamicColors::Scheme &s, QString *failure)
{
    if (s.disabledFade <= 0.0 || s.disabledFade > DynamicColors::kMaxDisabledFade) {
        *failure = QStringLiteral("the fade %1 is out of range").arg(s.disabledFade);
        return false;
    }
    const struct {
        const char *name;
        const DynamicColors::ColorSet *set;
    } sets[] = {{"window", &s.window}, {"view", &s.view}, {"button", &s.button}, {"header", &s.header}, {"selection", &s.selection}, {"tooltip", &s.tooltip}};
    for (const auto &entry : sets) {
        if (!checkSet(entry.name, *entry.set, s.disabledFade, failure)) {
            return false;
        }
    }
    // The accent fill (a slider, a selected row, the focus) stands out from the surfaces of the window.
    for (const auto *set : {&s.window, &s.view, &s.button, &s.header}) {
        for (QRgb background : {set->background, set->alternateBackground}) {
            if (ColorScience::contrastRatio(s.selection.background, background) < Contrast::kLargeOrControl) {
                *failure = QStringLiteral("the accent fill is too close to %1").arg(background, 0, 16);
                return false;
            }
        }
    }
    return true;
}

bool paletteIsGood(const DynamicColors::Palette &palette, QString *failure)
{
    return checkScheme(palette.light, failure) && checkScheme(palette.dark, failure) && DynamicColors::meetsContrast(palette.light)
        && DynamicColors::meetsContrast(palette.dark);
}
} // namespace

class TestDynamicColors : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void greyBlackWhiteAndNullImagesGiveNoPalette_data()
    {
        QTest::addColumn<QImage>("image");
        QTest::newRow("mid grey") << solid(qRgb(128, 128, 128));
        QTest::newRow("light grey") << solid(qRgb(220, 220, 220));
        QTest::newRow("black") << solid(qRgb(0, 0, 0));
        QTest::newRow("white") << solid(qRgb(255, 255, 255));
        QTest::newRow("almost grey") << solid(qRgb(130, 128, 128));
        QTest::newRow("transparent") << solid(qRgba(255, 0, 0, 0));
        QTest::newRow("nearly transparent") << solid(qRgba(255, 0, 0, 100));
        QTest::newRow("null image") << QImage();
    }

    void greyBlackWhiteAndNullImagesGiveNoPalette()
    {
        QFETCH(QImage, image);
        QVERIFY(!DynamicColors::sourceColour(image).has_value());
        QVERIFY(!DynamicColors::fromImage(image).has_value());
    }

    void saturatedColoursGiveGoodPalettes_data()
    {
        QTest::addColumn<QRgb>("colour");
        QTest::newRow("red") << qRgb(255, 0, 0);
        QTest::newRow("green") << qRgb(0, 255, 0);
        QTest::newRow("blue") << qRgb(0, 0, 255);
        QTest::newRow("yellow") << qRgb(255, 255, 0);
        QTest::newRow("cyan") << qRgb(0, 255, 255);
        QTest::newRow("magenta") << qRgb(255, 0, 255);
        QTest::newRow("orange") << qRgb(255, 140, 0);
        QTest::newRow("dark blue") << qRgb(10, 10, 80);
        QTest::newRow("dark red") << qRgb(70, 5, 5);
        QTest::newRow("pale yellow") << qRgb(255, 250, 200);
        QTest::newRow("pale pink") << qRgb(255, 215, 225);
    }

    void saturatedColoursGiveGoodPalettes()
    {
        QFETCH(QRgb, colour);
        const auto palette = DynamicColors::fromImage(solid(colour));
        QVERIFY(palette.has_value());
        QString failure;
        QVERIFY2(paletteIsGood(*palette, &failure), qPrintable(failure));
    }

    void tooDarkOrTooLightSourcesKeepTheContrast()
    {
        // Every source colour of a grid of hue, chroma, and tone gives a palette that meets the limits, or no palette.
        int made = 0;
        int refused = 0;
        for (double hue = 0.0; hue < 360.0; hue += 9.0) {
            for (double chroma : {4.0, 12.0, 30.0, 60.0, 100.0}) {
                for (double tone : {2.0, 10.0, 30.0, 50.0, 70.0, 90.0, 98.0}) {
                    const QRgb source = ColorScience::rgbFromHct(hue, chroma, tone);
                    const auto palette = DynamicColors::fromSource(source);
                    if (!palette) {
                        // Only a source that is nearly grey has no palette.
                        QVERIFY2(ColorScience::hctFromRgb(source).chroma < 10.0,
                                 qPrintable(QStringLiteral("hue %1 chroma %2 tone %3 has no palette").arg(hue).arg(chroma).arg(tone)));
                        ++refused;
                        continue;
                    }
                    ++made;
                    QString failure;
                    QVERIFY2(paletteIsGood(*palette, &failure), qPrintable(QStringLiteral("hue %1 chroma %2 tone %3: %4").arg(hue).arg(chroma).arg(tone).arg(failure)));
                }
            }
        }
        QVERIFY(made > 0);
        QVERIFY(refused > 0);
    }

    void paletteKeepsTheHueAndTintsTheWindowWeakly()
    {
        for (QRgb colour : {qRgb(220, 40, 40), qRgb(40, 160, 70), qRgb(50, 80, 220), qRgb(230, 160, 20)}) {
            const auto palette = DynamicColors::fromSource(colour);
            QVERIFY(palette.has_value());
            const Hct source = ColorScience::hctFromRgb(colour);
            for (const DynamicColors::Scheme *scheme : {&palette->light, &palette->dark}) {
                const Hct accent = ColorScience::hctFromRgb(scheme->selection.background);
                const Hct window = ColorScience::hctFromRgb(scheme->window.background);
                QVERIFY2(angleBetween(accent.hue, source.hue) < 12.0, qPrintable(QString::number(accent.hue)));
                QVERIFY2(angleBetween(window.hue, source.hue) < 25.0, qPrintable(QString::number(window.hue)));
                // The accent is strong, and the window has a weak tint.
                QVERIFY2(accent.chroma > 25.0, qPrintable(QString::number(accent.chroma)));
                QVERIFY2(window.chroma < 12.0, qPrintable(QString::number(window.chroma)));
                QVERIFY(window.chroma < accent.chroma / 2.0);
            }
            // The light scheme is light, and the dark scheme is dark.
            QVERIFY(ColorScience::toneOf(palette->light.window.background) > 90.0);
            QVERIFY(ColorScience::toneOf(palette->dark.window.background) < 15.0);
            // The tooltip has the opposite lightness of the window.
            QVERIFY(ColorScience::toneOf(palette->light.tooltip.background) < 40.0);
            QVERIFY(ColorScience::toneOf(palette->dark.tooltip.background) > 60.0);
        }
    }

    void colourfulCoverPicksTheDominantColour()
    {
        QImage image(200, 200, QImage::Format_ARGB32);
        image.fill(qRgb(30, 150, 160)); // Teal, the main colour.
        QPainter painter(&image);
        painter.fillRect(0, 0, 200, 40, qRgb(235, 120, 20)); // An orange strip.
        painter.fillRect(0, 170, 200, 30, qRgb(245, 245, 245)); // A white strip.
        painter.end();
        const auto source = DynamicColors::sourceColour(image);
        QVERIFY(source.has_value());
        const Hct hct = ColorScience::hctFromRgb(*source);
        const Hct teal = ColorScience::hctFromRgb(qRgb(30, 150, 160));
        QVERIFY2(angleBetween(hct.hue, teal.hue) < 8.0, qPrintable(QString::number(hct.hue)));
        const auto palette = DynamicColors::fromImage(image);
        QVERIFY(palette.has_value());
        QString failure;
        QVERIFY2(paletteIsGood(*palette, &failure), qPrintable(failure));
    }

    void aGreyCoverWithOneColourPicksThatColour()
    {
        QImage image = solid(qRgb(120, 120, 120), 100);
        QPainter painter(&image);
        painter.fillRect(0, 0, 40, 100, qRgb(200, 30, 30));
        painter.end();
        const auto source = DynamicColors::sourceColour(image);
        QVERIFY(source.has_value());
        QVERIFY(angleBetween(ColorScience::hctFromRgb(*source).hue, ColorScience::hctFromRgb(qRgb(200, 30, 30)).hue) < 8.0);
    }

    void transparentPixelsDoNotCount()
    {
        QImage image = solid(qRgba(0, 0, 255, 0), 100, QImage::Format_ARGB32);
        QPainter painter(&image);
        painter.setCompositionMode(QPainter::CompositionMode_Source);
        painter.fillRect(0, 0, 30, 100, qRgb(220, 30, 30));
        painter.end();
        const auto source = DynamicColors::sourceColour(image);
        QVERIFY(source.has_value());
        QVERIFY(angleBetween(ColorScience::hctFromRgb(*source).hue, ColorScience::hctFromRgb(qRgb(220, 30, 30)).hue) < 8.0);
    }

    void otherFormatsAndBigImagesWork()
    {
        const auto small = DynamicColors::fromImage(solid(qRgb(30, 90, 200), 32, QImage::Format_RGB32));
        const auto big = DynamicColors::fromImage(solid(qRgb(30, 90, 200), 700, QImage::Format_RGB888));
        QVERIFY(small.has_value());
        QVERIFY(big.has_value());
        QCOMPARE(small->source, big->source);
    }

    void sameInputGivesSameOutput()
    {
        QImage image(120, 90, QImage::Format_ARGB32);
        for (int y = 0; y < image.height(); ++y) {
            for (int x = 0; x < image.width(); ++x) {
                image.setPixel(x, y, qRgb((x * 37 + y * 11) % 256, (x * 5 + y * 71) % 256, (x * 13 + y * 29) % 256));
            }
        }
        const auto first = DynamicColors::fromImage(image);
        const auto second = DynamicColors::fromImage(image);
        QCOMPARE(first.has_value(), second.has_value());
        if (first) {
            QVERIFY(*first == *second);
        }
        QVERIFY(DynamicColors::fromSource(qRgb(10, 200, 90)) == DynamicColors::fromSource(qRgb(10, 200, 90)));
    }

    void colourfulNoiseGivesGoodPaletteOrNone()
    {
        for (int seed = 1; seed <= 12; ++seed) {
            QImage image(96, 96, QImage::Format_ARGB32);
            for (int y = 0; y < image.height(); ++y) {
                for (int x = 0; x < image.width(); ++x) {
                    const int value = (x * 131 + y * 71 + seed * 977) * 2654435761U % 4096;
                    image.setPixel(x, y, qRgb((value * 7 + seed * 20) % 256, (value * 13 + seed * 40) % 256, (value * 29 + seed * 60) % 256));
                }
            }
            const auto palette = DynamicColors::fromImage(image);
            if (palette) {
                QString failure;
                QVERIFY2(paletteIsGood(*palette, &failure), qPrintable(failure));
            }
        }
    }

    void aBrokenSchemeFailsTheCheck()
    {
        auto palette = DynamicColors::fromSource(qRgb(200, 40, 40));
        QVERIFY(palette.has_value());
        QVERIFY(DynamicColors::meetsContrast(palette->dark));
        DynamicColors::Scheme broken = palette->dark;
        broken.view.text = broken.view.background;
        QVERIFY(!DynamicColors::meetsContrast(broken));
        broken = palette->light;
        broken.header.link = broken.header.background;
        QVERIFY(!DynamicColors::meetsContrast(broken));
        broken = palette->light;
        broken.disabledFade = 0.0;
        broken.window.text = broken.window.background;
        QVERIFY(!DynamicColors::meetsContrast(broken));
    }
};

QTEST_APPLESS_MAIN(TestDynamicColors)
#include "tst_dynamiccolors.moc"
