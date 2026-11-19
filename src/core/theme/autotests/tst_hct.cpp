// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/theme/hct.h"

#include <QTest>

#include <cmath>

using namespace Araeplay;

class TestHct : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void knownColours_data()
    {
        QTest::addColumn<QRgb>("rgb");
        QTest::addColumn<double>("hue");
        QTest::addColumn<double>("chroma");
        QTest::addColumn<double>("tone");
        // The values of the Material colour utilities for the primary colours.
        QTest::newRow("red") << qRgb(255, 0, 0) << 27.4 << 113.4 << 53.2;
        QTest::newRow("green") << qRgb(0, 255, 0) << 142.1 << 108.4 << 87.7;
        QTest::newRow("blue") << qRgb(0, 0, 255) << 282.8 << 87.2 << 32.3;
    }

    void knownColours()
    {
        QFETCH(QRgb, rgb);
        QFETCH(double, hue);
        QFETCH(double, chroma);
        QFETCH(double, tone);
        const Hct hct = ColorScience::hctFromRgb(rgb);
        QVERIFY2(std::abs(hct.hue - hue) < 1.0, qPrintable(QString::number(hct.hue)));
        QVERIFY2(std::abs(hct.chroma - chroma) < 1.5, qPrintable(QString::number(hct.chroma)));
        QVERIFY2(std::abs(hct.tone - tone) < 0.5, qPrintable(QString::number(hct.tone)));
    }

    void greyHasNoChroma()
    {
        for (int value : {0, 40, 128, 200, 255}) {
            const Hct hct = ColorScience::hctFromRgb(qRgb(value, value, value));
            QVERIFY2(hct.chroma < 3.0, qPrintable(QString::number(hct.chroma)));
        }
        QCOMPARE(ColorScience::hctFromRgb(qRgb(255, 255, 255)).tone, 100.0);
        QCOMPARE(ColorScience::hctFromRgb(qRgb(0, 0, 0)).tone, 0.0);
    }

    void roundTripKeepsTheColour()
    {
        const QList<QRgb> colours{qRgb(200, 60, 40), qRgb(30, 120, 200), qRgb(90, 160, 70), qRgb(250, 220, 20), qRgb(120, 40, 160), qRgb(20, 20, 60)};
        for (QRgb colour : colours) {
            const Hct hct = ColorScience::hctFromRgb(colour);
            const QRgb back = ColorScience::rgbFromHct(hct.hue, hct.chroma, hct.tone);
            QVERIFY2(std::abs(qRed(back) - qRed(colour)) <= 3 && std::abs(qGreen(back) - qGreen(colour)) <= 3 && std::abs(qBlue(back) - qBlue(colour)) <= 3,
                     qPrintable(QStringLiteral("%1 became %2").arg(colour, 0, 16).arg(back, 0, 16)));
        }
    }

    void toneIsKeptWhenTheChromaDoesNotFit()
    {
        // No colour of the gamut has this chroma at this tone. The function lowers the chroma and keeps the tone.
        for (double tone : {5.0, 20.0, 50.0, 80.0, 95.0}) {
            const QRgb colour = ColorScience::rgbFromHct(150.0, 200.0, tone);
            QVERIFY2(std::abs(ColorScience::toneOf(colour) - tone) < 1.0, qPrintable(QString::number(tone)));
            QVERIFY(ColorScience::hctFromRgb(colour).chroma <= 140.0);
        }
    }

    void hueIsKept()
    {
        for (double hue = 0.0; hue < 360.0; hue += 30.0) {
            const QRgb colour = ColorScience::rgbFromHct(hue, 40.0, 60.0);
            const double found = ColorScience::hctFromRgb(colour).hue;
            const double difference = std::abs(std::fmod(found - hue + 540.0, 360.0) - 180.0);
            QVERIFY2(difference < 4.0, qPrintable(QStringLiteral("hue %1 became %2").arg(hue).arg(found)));
        }
    }

    void zeroChromaGivesGrey()
    {
        const QRgb grey = ColorScience::rgbFromHct(90.0, 0.0, 50.0);
        QCOMPARE(qRed(grey), qGreen(grey));
        QCOMPARE(qGreen(grey), qBlue(grey));
        QCOMPARE(ColorScience::rgbFromHct(10.0, 50.0, 0.0), qRgb(0, 0, 0));
        QCOMPARE(ColorScience::rgbFromHct(10.0, 50.0, 100.0), qRgb(255, 255, 255));
    }

    void withContrastKeepsAColourThatHasTheContrast()
    {
        const QRgb colour = qRgb(61, 174, 233);
        QCOMPARE(ColorScience::withContrast(colour, qRgb(0, 0, 0), 3.0), colour);
    }

    void withContrastMovesTheToneAwayFromTheBackground()
    {
        const QRgb accent = qRgb(61, 174, 233);
        // A light background needs a darker colour. A dark background needs a lighter colour.
        const QRgb onLight = ColorScience::withContrast(accent, qRgb(250, 250, 250), 3.0);
        QVERIFY(ColorScience::contrastRatio(onLight, qRgb(250, 250, 250)) >= 3.0);
        QVERIFY(ColorScience::toneOf(onLight) < ColorScience::toneOf(accent));
        const QRgb dark = qRgb(30, 40, 60);
        const QRgb nearDark = qRgb(40, 55, 80);
        const QRgb onDark = ColorScience::withContrast(nearDark, dark, 3.0);
        QVERIFY(ColorScience::contrastRatio(onDark, dark) >= 3.0);
        QVERIFY(ColorScience::toneOf(onDark) > ColorScience::toneOf(nearDark));
    }

    void withContrastKeepsTheHue()
    {
        const QRgb accent = qRgb(233, 80, 61);
        const QRgb moved = ColorScience::withContrast(accent, qRgb(235, 235, 235), 4.5);
        const double difference = std::abs(std::fmod(ColorScience::hctFromRgb(moved).hue - ColorScience::hctFromRgb(accent).hue + 540.0, 360.0) - 180.0);
        QVERIFY(difference < 6.0);
    }

    void withContrastGivesBlackOrWhiteWhenNothingElseHelps()
    {
        const QRgb grey = qRgb(128, 128, 128);
        const QRgb result = ColorScience::withContrast(grey, grey, 30.0); // The ratio 30 is not possible.
        // The result is the end of the tone scale: black or white, with a small difference from the rounding of the colour space.
        QVERIFY(ColorScience::toneOf(result) < 1.0 || ColorScience::toneOf(result) > 99.0);
    }

    void contrastRatioOfWcag()
    {
        QVERIFY(std::abs(ColorScience::contrastRatio(qRgb(0, 0, 0), qRgb(255, 255, 255)) - 21.0) < 0.001);
        QVERIFY(std::abs(ColorScience::contrastRatio(qRgb(255, 255, 255), qRgb(0, 0, 0)) - 21.0) < 0.001);
        QVERIFY(std::abs(ColorScience::contrastRatio(qRgb(90, 90, 90), qRgb(90, 90, 90)) - 1.0) < 0.001);
        // The known value for #767676 on white: 4.54.
        QVERIFY(std::abs(ColorScience::contrastRatio(qRgb(0x76, 0x76, 0x76), qRgb(255, 255, 255)) - 4.54) < 0.01);
    }
};

QTEST_APPLESS_MAIN(TestHct)
#include "tst_hct.moc"
