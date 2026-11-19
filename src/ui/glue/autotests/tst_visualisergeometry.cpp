// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of the triangles that the visualiser draws: the shapes stay inside the item, and each style has the shape that its name says.
#include "ui/glue/visualisergeometry.h"

#include <QTest>

#include <algorithm>

using namespace Araeplay;
using namespace Araeplay::VisualiserGeometry;

namespace
{
const QSizeF kSize(128.0, 20.0);
const Colors kPlain{QColor(Qt::red), QColor(Qt::red)};
const Colors kGradient{QColor(Qt::blue), QColor(Qt::yellow)};

std::array<float, BarLevels::kBars> uniform(float height)
{
    std::array<float, BarLevels::kBars> heights{};
    heights.fill(height);
    return heights;
}

QList<WaveformHistory::Column> columnsWith(float minimum, float maximum)
{
    return QList<WaveformHistory::Column>(WaveformHistory::kColumns, WaveformHistory::Column{minimum, maximum});
}

bool inside(const Triangles &triangles, const QSizeF &size)
{
    return std::all_of(triangles.begin(), triangles.end(), [&size](const Vertex &vertex) {
        return vertex.x >= 0.0F && vertex.x <= size.width() && vertex.y >= 0.0F && vertex.y <= size.height();
    });
}

float lowest(const Triangles &triangles)
{
    return std::min_element(triangles.begin(), triangles.end(), [](const Vertex &a, const Vertex &b) { return a.y < b.y; })->y;
}

float highest(const Triangles &triangles)
{
    return std::max_element(triangles.begin(), triangles.end(), [](const Vertex &a, const Vertex &b) { return a.y < b.y; })->y;
}
} // namespace

class TestVisualiserGeometry : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void barsHaveTwoTrianglesEach()
    {
        const auto triangles = bars(uniform(0.5F), kSize, kPlain);
        QCOMPARE(triangles.size(), static_cast<size_t>(BarLevels::kBars * 6));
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
        for (int bar = 0; bar + 1 < BarLevels::kBars; ++bar) {
            const float right = triangles[bar * 6 + 1].x;
            const float nextLeft = triangles[(bar + 1) * 6].x;
            QVERIFY(right < nextLeft);
        }
    }

    void theGradientGoesFromTheBaseToTheTip()
    {
        const auto triangles = bars(uniform(1.0F), kSize, kGradient);
        QCOMPARE(triangles[0].color, kGradient.base); // Lower left corner.
        QCOMPARE(triangles[2].color, kGradient.tip); // Upper right corner.
        const auto low = bars(uniform(0.25F), kSize, kGradient);
        // A low bar shows mostly the colour of the base.
        QVERIFY(low[2].color.blueF() > 0.6F);
    }

    void withoutAGradientAllPointsHaveOneColour()
    {
        for (const Vertex &vertex : bars(uniform(0.7F), kSize, kPlain)) {
            QCOMPARE(vertex.color, QColor(Qt::red));
        }
    }

    void mirroredBarsAreSymmetricAboutTheCentreLine()
    {
        std::array<float, BarLevels::kBars> heights{};
        for (int bar = 0; bar < BarLevels::kBars; ++bar) {
            heights[bar] = static_cast<float>(bar) / BarLevels::kBars;
        }
        const auto triangles = mirroredBars(heights, kSize, kPlain);
        QCOMPARE(triangles.size(), static_cast<size_t>(BarLevels::kBars * 12));
        const float centre = static_cast<float>(kSize.height()) / 2.0F;
        QVERIFY(inside(triangles, kSize));
        QVERIFY(std::abs((lowest(triangles) + highest(triangles)) / 2.0F - centre) < 0.001F);
        for (int bar = 0; bar < BarLevels::kBars; ++bar) {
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
        QCOMPARE(triangles.size(), static_cast<size_t>((WaveformHistory::kColumns - 1) * 12));
        const auto [first, last] = std::minmax_element(triangles.begin(), triangles.end(), [](const Vertex &a, const Vertex &b) { return a.x < b.x; });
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
        QCOMPARE(mix(Qt::black, Qt::white, 0.0F), QColor(Qt::black));
        QCOMPARE(mix(Qt::black, Qt::white, 1.0F), QColor(Qt::white));
        QCOMPARE(mix(Qt::black, Qt::white, 5.0F), QColor(Qt::white));
        QCOMPARE(mix(Qt::black, Qt::white, -5.0F), QColor(Qt::black));
    }
};

QTEST_APPLESS_MAIN(TestVisualiserGeometry)
#include "tst_visualisergeometry.moc"
