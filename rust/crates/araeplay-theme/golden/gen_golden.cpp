// SPDX-License-Identifier: GPL-3.0-or-later
// Makes golden.txt: reference values of the C++ theme code (src/core/theme before the Rust port).
// Build this file against the C++ sources of commit d2d4260 (git show d2d4260:src/core/theme/hct.cpp and dynamiccolors.cpp).
// Command, from the repository root, after "git checkout d2d4260 -- src/core/theme":
//   g++ -std=c++20 -O1 -fPIC $(pkg-config --cflags Qt6Gui) -Isrc rust/crates/araeplay-theme/golden/gen_golden.cpp \
//       src/core/theme/hct.cpp src/core/theme/dynamiccolors.cpp $(pkg-config --libs Qt6Gui) -o gen && ./gen > golden.txt
#include "core/theme/dynamiccolors.h"
#include "core/theme/hct.h"

#include <QImage>

#include <cstdint>
#include <cstdio>

using namespace Araeplay;

namespace
{
/// The same linear congruential generator as in tests/golden.rs.
struct Lcg {
    uint32_t state;
    explicit Lcg(uint32_t seed)
        : state(seed * 2654435761U + 12345U)
    {
    }
    uint32_t next()
    {
        state = state * 1664525U + 1013904223U;
        return state >> 8;
    }
};

void printColour(QRgb c)
{
    std::printf("%d %d %d", qRed(c), qGreen(c), qBlue(c));
}

void printSet(const DynamicColors::ColorSet &s)
{
    for (QRgb c : {s.background, s.alternateBackground, s.text, s.secondaryText, s.link, s.visitedLink, s.negativeText, s.neutralText, s.positiveText, s.accent}) {
        std::printf(" %u", c);
    }
}

void printScheme(const DynamicColors::Scheme &s)
{
    for (const auto *set : {&s.window, &s.view, &s.button, &s.header, &s.selection, &s.tooltip}) {
        printSet(*set);
    }
    std::printf(" %.17g", s.disabledFade);
}

QImage makeImage(int kind, uint32_t seed)
{
    Lcg rng(seed);
    const int width = kind == 3 ? 128 : 48;
    const int height = kind == 3 ? 100 : 40;
    QImage image(width, height, QImage::Format_ARGB32);
    const QRgb base = 0xff000000U | rng.next();
    const QRgb stripA = 0xff000000U | rng.next();
    const QRgb stripB = 0xff000000U | rng.next();
    const int grey = static_cast<int>(rng.next() % 256);
    for (int y = 0; y < height; ++y) {
        for (int x = 0; x < width; ++x) {
            QRgb pixel = 0;
            switch (kind) {
            case 0:
                pixel = 0xff000000U | rng.next();
                break;
            case 1:
                pixel = x < width / 3 ? stripA : (y > height * 2 / 3 ? stripB : base);
                break;
            case 2:
                pixel = x < width / 4 ? stripA : qRgb(grey, grey, grey);
                if ((x + y) % 5 == 0) {
                    pixel = qRgba(qRed(pixel), qGreen(pixel), qBlue(pixel), 0);
                }
                break;
            default: {
                const uint32_t value = rng.next();
                pixel = qRgb(100 + static_cast<int>(value % 40), 100 + static_cast<int>((value >> 6) % 40), 100 + static_cast<int>((value >> 12) % 40));
                break;
            }
            }
            image.setPixel(x, y, pixel);
        }
    }
    return image;
}
} // namespace

int main()
{
    std::printf("# araeplay_theme golden file. Values of the C++ code of commit d2d4260 (src/core/theme).\n");
    std::printf("# Generator: rust/crates/araeplay-theme/golden/gen_golden.cpp. Colours are 8 bit channels or ARGB32 integers.\n");
    std::printf("# Doubles have 17 significant digits.\n");

    // hct R G B -> hue chroma tone
    std::vector<QRgb> colours;
    for (int r = 0; r < 256; r += 51) {
        for (int g = 0; g < 256; g += 51) {
            for (int b = 0; b < 256; b += 51) {
                colours.push_back(qRgb(r, g, b));
            }
        }
    }
    Lcg colourRng(1);
    for (int i = 0; i < 900; ++i) {
        colours.push_back(0xff000000U | colourRng.next());
    }
    for (QRgb c : colours) {
        const Hct h = ColorScience::hctFromRgb(c);
        std::printf("hct ");
        printColour(c);
        std::printf(" %.17g %.17g %.17g\n", h.hue, h.chroma, h.tone);
    }

    // rgbfromhct hue chroma tone -> R G B
    int count = 0;
    for (double hue = -30.0; hue < 400.0; hue += 15.0) {
        for (double chroma : {-5.0, 0.0, 5.0, 20.0, 50.0, 90.0, 150.0, 250.0}) {
            for (double tone : {-3.0, 0.0, 3.0, 15.0, 40.0, 65.0, 85.0, 97.0, 100.0, 104.0}) {
                std::printf("rgbfromhct %.17g %.17g %.17g ", hue, chroma, tone);
                printColour(ColorScience::rgbFromHct(hue, chroma, tone));
                std::printf("\n");
                ++count;
            }
        }
    }
    Lcg hctRng(2);
    for (int i = 0; i < 400; ++i) {
        const double hue = hctRng.next() % 36000 / 100.0;
        const double chroma = hctRng.next() % 12000 / 100.0;
        const double tone = hctRng.next() % 10000 / 100.0;
        std::printf("rgbfromhct %.17g %.17g %.17g ", hue, chroma, tone);
        printColour(ColorScience::rgbFromHct(hue, chroma, tone));
        std::printf("\n");
    }

    // contrast R G B R G B -> luminance(first) tone(first) ratio
    Lcg pairRng(3);
    for (int i = 0; i < 300; ++i) {
        const QRgb a = 0xff000000U | pairRng.next();
        const QRgb b = 0xff000000U | pairRng.next();
        std::printf("contrast ");
        printColour(a);
        std::printf(" ");
        printColour(b);
        std::printf(" %.17g %.17g %.17g\n", ColorScience::relativeLuminance(a), ColorScience::toneOf(a), ColorScience::contrastRatio(a, b));
    }

    // withcontrast R G B R G B ratio -> R G B
    Lcg contrastRng(4);
    const double ratios[] = {1.5, 3.0, 4.5, 7.0, 12.0, 30.0};
    for (int i = 0; i < 300; ++i) {
        const QRgb a = 0xff000000U | contrastRng.next();
        const QRgb b = i % 3 == 0 ? qRgb(20, 25, 40) : (i % 3 == 1 ? qRgb(245, 245, 245) : (0xff000000U | contrastRng.next()));
        const double ratio = ratios[i % 6];
        std::printf("withcontrast ");
        printColour(a);
        std::printf(" ");
        printColour(b);
        std::printf(" %.17g ", ratio);
        printColour(ColorScience::withContrast(a, b, ratio));
        std::printf("\n");
    }

    // fadedtext R G B R G B fade -> R G B
    Lcg fadeRng(5);
    for (int i = 0; i < 50; ++i) {
        const QRgb a = 0xff000000U | fadeRng.next();
        const QRgb b = 0xff000000U | fadeRng.next();
        const double fade = (fadeRng.next() % 101) / 100.0;
        std::printf("fadedtext ");
        printColour(a);
        std::printf(" ");
        printColour(b);
        std::printf(" %.17g ", fade);
        printColour(DynamicColors::fadedText(a, b, fade));
        std::printf("\n");
    }

    // palette ARGB-source -> none | source then light scheme then dark scheme
    Lcg sourceRng(6);
    std::vector<QRgb> sources{qRgb(255, 0, 0), qRgb(0, 255, 0), qRgb(0, 0, 255), qRgb(255, 255, 0), qRgb(255, 250, 200), qRgb(10, 10, 80), qRgb(128, 128, 128), qRgb(0, 0, 0), qRgb(255, 255, 255)};
    for (int i = 0; i < 300; ++i) {
        sources.push_back(0xff000000U | sourceRng.next());
    }
    for (QRgb source : sources) {
        const auto palette = DynamicColors::fromSource(source);
        if (!palette) {
            std::printf("palette %u none\n", source);
            continue;
        }
        std::printf("palette %u some %u", source, palette->source);
        printScheme(palette->light);
        printScheme(palette->dark);
        std::printf("\n");
    }

    // source kind seed -> none | R G B
    for (int kind = 0; kind < 4; ++kind) {
        for (uint32_t seed = 1; seed <= 12; ++seed) {
            const auto source = DynamicColors::sourceColour(makeImage(kind, seed));
            std::printf("source %d %u ", kind, seed);
            if (source) {
                std::printf("some ");
                printColour(*source);
            } else {
                std::printf("none");
            }
            std::printf("\n");
        }
    }
    (void)count;
    return 0;
}
