// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/player/barlevels.h"
#include "core/player/waveformhistory.h"

#include <QColor>
#include <QList>
#include <QSizeF>

#include <array>
#include <vector>

namespace Araeplay
{
/// The styles of the visualiser. The number is the value that the settings store.
enum class VisualiserStyle {
    Bars,
    Waveform,
    MirroredBars,
};
constexpr int kVisualiserStyleCount = 3;

/// The triangles of one picture of the visualiser. The functions have no scene graph and no state, so a test can check them.
/// Every point is inside the rectangle from (0, 0) to the size. The colours are the final colours of the points
/// (the item must not blend them again): the colour at the base of a shape and the colour at its tip. A shape that is low has
/// mostly the colour of the base, so the colour follows the height of the shape and not the size of the item.
namespace VisualiserGeometry
{
struct Vertex {
    float x = 0.0F;
    float y = 0.0F;
    QColor color;
};
using Triangles = std::vector<Vertex>; ///< Three points for each triangle.

struct Colors {
    QColor base; ///< The colour at the root of a bar, and at the centre line.
    QColor tip; ///< The colour at the full height. The same as base: no gradient.
};

/// The height of the thinnest shape in pixels. A bar of silence is a line of this height, so the strip is never empty.
constexpr float kMinimumThickness = 1.0F;

/// The bars stand on the lower edge and go up.
Triangles bars(const std::array<float, BarLevels::kBars> &heights, const QSizeF &size, const Colors &colors);
/// The bars go from the centre line up and down by the same height.
Triangles mirroredBars(const std::array<float, BarLevels::kBars> &heights, const QSizeF &size, const Colors &colors);
/// The newest column is on the right. Each half of the shape goes from the centre line to the extreme sample.
Triangles waveform(const QList<WaveformHistory::Column> &columns, const QSizeF &size, const Colors &colors);

/// The colour between two colours. @p position is from 0 (base) to 1 (tip).
QColor mix(const QColor &base, const QColor &tip, float position);
} // namespace VisualiserGeometry
} // namespace Araeplay
