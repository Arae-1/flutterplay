// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_visualisergeometry.cpp to the Rust rules (crate flutterplay_desktop, module visualiser_geometry; the
// rules are in flutterplay_desktop_logic::visualiser_geometry). The case names are the names of the C++ test. The colours are compared as
// QColor, with 16 bits for each channel as in the C++ code.
#include "flutterplay_desktop/src/visualiser_geometry.cxxqt.h"

#include <QColor>
#include <QList>
#include <QSizeF>
#include <QTest>

#include <algorithm>
#include <array>
#include <vector>

using namespace Flutterplay::VisualiserRules;

namespace
{
constexpr int kBars = 32;
constexpr int kColumns = 64;
constexpr float kMinimumThickness = 1.0F;

const QSizeF kSize(128.0, 20.0);

Colour16 colourOf(const QColor &colour)
{
    const QRgba64 rgba = colour.rgba64();
    return {rgba.red(), rgba.green(), rgba.blue(), rgba.alpha()};
}

QColor qcolourOf(const Colour16 &colour)
{
    return QColor::fromRgba64(colour.red, colour.green, colour.blue, colour.alpha);
}

struct Colours {
    QColor base;
    QColor tip;
};

const Colours kPlain{QColor(Qt::red), QColor(Qt::red)};
const Colours kGradient{QColor(Qt::blue), QColor(Qt::yellow)};

using Triangles = ::rust::Vec<Vertex16>;

std::array<float, kBars> uniform(float height)
{
    std::array<float, kBars> heights{};
    heights.fill(height);
    return heights;
}

Triangles bars(const std::array<float, kBars> &heights, const QSizeF &size, const Colours &colours)
{
    return bar_triangles(::rust::Slice<const float>(heights.data(), heights.size()), size.width(), size.height(), colourOf(colours.base), colourOf(colours.tip));
}

Triangles mirroredBars(const std::array<float, kBars> &heights, const QSizeF &size, const Colours &colours)
{
    return mirrored_bar_triangles(::rust::Slice<const float>(heights.data(), heights.size()), size.width(), size.height(), colourOf(colours.base), colourOf(colours.tip));
}

/// The columns as pairs of the minimum and the maximum.
Triangles waveform(const std::vector<float> &columns, const QSizeF &size, const Colours &colours)
{
    return waveform_triangles(::rust::Slice<const float>(columns.data(), columns.size()), size.width(), size.height(), colourOf(colours.base), colourOf(colours.tip));
}

std::vector<float> columnsWith(float minimum, float maximum)
{
    std::vector<float> columns;
    for (int index = 0; index < kColumns; ++index) {
        columns.push_back(minimum);
        columns.push_back(maximum);
    }
    return columns;
}

bool inside(const Triangles &triangles, const QSizeF &size)
{
    return std::all_of(triangles.begin(), triangles.end(), [&size](const Vertex16 &vertex) {
        return vertex.x >= 0.0F && vertex.x <= size.width() && vertex.y >= 0.0F && vertex.y <= size.height();
    });
}

float lowest(const Triangles &triangles)
{
    return std::min_element(triangles.begin(), triangles.end(), [](const Vertex16 &a, const Vertex16 &b) { return a.y < b.y; })->y;
}

float highest(const Triangles &triangles)
{
    return std::max_element(triangles.begin(), triangles.end(), [](const Vertex16 &a, const Vertex16 &b) { return a.y < b.y; })->y;
}
} // namespace

class TestVisualiserGeometryRs : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void barsHaveTwoTrianglesEach()
    {
        const auto triangles = bars(uniform(0.5F), kSize, kPlain);
        QCOMPARE(triangles.size(), static_cast<size_t>(kBars * 6));
    }

    void aFullBarTouchesTheTopAndTheBottom()
    {
        const auto triangles = bars(uniform(1.0F), kSize, kPlain);
        QCOMPARE(lowest(triangles), 0.0F);
        QCOMPARE(highest(triangles), static_cast<float>(kSize.height()));
        QVERIFY(inside(triangles, kSize));
    }

    void silentBarsStayAsAThinLine()
    {
        const auto triangles = bars(uniform(0.0F), kSize, kPlain);
        QVERIFY(!triangles.empty());
        QCOMPARE(highest(triangles) - lowest(triangles), kMinimumThickness);
        QVERIFY(inside(triangles, kSize));
    }

    void aLevelAboveOneStaysInsideTheItem()
    {
        QVERIFY(inside(bars(uniform(7.0F), kSize, kPlain), kSize));
        QVERIFY(inside(mirroredBars(uniform(7.0F), kSize, kPlain), kSize));
        QVERIFY(inside(bars(uniform(-3.0F), kSize, kPlain), kSize));
        QVERIFY(inside(waveform(columnsWith(-9.0F, 9.0F), kSize, kPlain), kSize));
    }

    void theBarsDoNotTouchEachOther()
    {
        const auto triangles = bars(uniform(1.0F), kSize, kPlain);
        // The bars are in order from the left. The right edge of a bar is left of the left edge of the next bar.
        for (int bar = 0; bar + 1 < kBars; ++bar) {
            const float right = triangles[bar * 6 + 1].x;
            const float nextLeft = triangles[(bar + 1) * 6].x;
            QVERIFY(right < nextLeft);
        }
    }

    void theGradientGoesFromTheBaseToTheTip()
    {
        const auto triangles = bars(uniform(1.0F), kSize, kGradient);
        QCOMPARE(qcolourOf(triangles[0].colour), kGradient.base); // Lower left corner.
        QCOMPARE(qcolourOf(triangles[2].colour), kGradient.tip); // Upper right corner.
        const auto low = bars(uniform(0.25F), kSize, kGradient);
        // A low bar shows mostly the colour of the base.
        QVERIFY(qcolourOf(low[2].colour).blueF() > 0.6F);
    }

    void withoutAGradientAllPointsHaveOneColour()
    {
        for (const Vertex16 &vertex : bars(uniform(0.7F), kSize, kPlain)) {
            QCOMPARE(qcolourOf(vertex.colour), QColor(Qt::red));
        }
    }

    void mirroredBarsAreSymmetricAboutTheCentreLine()
    {
        std::array<float, kBars> heights{};
        for (int bar = 0; bar < kBars; ++bar) {
            heights[bar] = static_cast<float>(bar) / kBars;
        }
        const auto triangles = mirroredBars(heights, kSize, kPlain);
        QCOMPARE(triangles.size(), static_cast<size_t>(kBars * 12));
        const float centre = static_cast<float>(kSize.height()) / 2.0F;
        QVERIFY(inside(triangles, kSize));
        QVERIFY(std::abs((lowest(triangles) + highest(triangles)) / 2.0F - centre) < 0.001F);
        for (int bar = 0; bar < kBars; ++bar) {
            float up = 0.0F;
            float down = 0.0F;
            for (int index = 0; index < 12; ++index) {
                const float y = triangles[bar * 12 + index].y;
                up = std::max(up, centre - y);
                down = std::max(down, y - centre);
            }
            QVERIFY(std::abs(up - down) < 0.001F);
        }
    }

    void theWaveformCoversTheWholeWidth()
    {
        const auto triangles = waveform(columnsWith(-0.5F, 0.5F), kSize, kPlain);
        QCOMPARE(triangles.size(), static_cast<size_t>((kColumns - 1) * 12));
        const auto [first, last] = std::minmax_element(triangles.begin(), triangles.end(), [](const Vertex16 &a, const Vertex16 &b) { return a.x < b.x; });
        QCOMPARE(first->x, 0.0F);
        QCOMPARE(last->x, static_cast<float>(kSize.width()));
        // The extreme samples +-0.5 fill half of the height.
        QVERIFY(std::abs((highest(triangles) - lowest(triangles)) - static_cast<float>(kSize.height()) / 2.0F) < 0.001F);
    }

    void aSilentWaveformIsAThinLineAtTheCentre()
    {
        const auto triangles = waveform(columnsWith(0.0F, 0.0F), kSize, kPlain);
        QVERIFY(!triangles.empty());
        QCOMPARE(highest(triangles) - lowest(triangles), kMinimumThickness);
        QVERIFY(std::abs((highest(triangles) + lowest(triangles)) / 2.0F - static_cast<float>(kSize.height()) / 2.0F) < 0.001F);
    }

    void aWaveformWithOneSidedSamplesKeepsTheCentre()
    {
        const auto triangles = waveform(columnsWith(0.0F, 1.0F), kSize, kPlain);
        QVERIFY(inside(triangles, kSize));
        QCOMPARE(lowest(triangles), 0.0F);
    }

    void aSizeWithoutAreaGivesNothing()
    {
        QVERIFY(bars(uniform(1.0F), QSizeF(0, 10), kPlain).empty());
        QVERIFY(mirroredBars(uniform(1.0F), QSizeF(10, 0), kPlain).empty());
        QVERIFY(waveform(columnsWith(-1.0F, 1.0F), QSizeF(-1, -1), kPlain).empty());
        QVERIFY(waveform({}, kSize, kPlain).empty());
    }

    void aTinyItemStaysInside()
    {
        const QSizeF tiny(20.0, 3.0);
        QVERIFY(inside(bars(uniform(1.0F), tiny, kGradient), tiny));
        QVERIFY(inside(mirroredBars(uniform(0.0F), tiny, kGradient), tiny));
        QVERIFY(inside(waveform(columnsWith(-1.0F, 1.0F), tiny, kGradient), tiny));
    }

    void mixKeepsTheEndsAndClampsThePosition()
    {
        const auto mix = [](const QColor &base, const QColor &tip, float position) {
            return qcolourOf(mix_colours(colourOf(base), colourOf(tip), position));
        };
        QCOMPARE(mix(Qt::black, Qt::white, 0.0F), QColor(Qt::black));
        QCOMPARE(mix(Qt::black, Qt::white, 1.0F), QColor(Qt::white));
        QCOMPARE(mix(Qt::black, Qt::white, 5.0F), QColor(Qt::white));
        QCOMPARE(mix(Qt::black, Qt::white, -5.0F), QColor(Qt::black));
    }
};

QTEST_APPLESS_MAIN(TestVisualiserGeometryRs)
#include "tst_visualisergeometry.moc"
