// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/visualisergeometry.h"

#include <algorithm>
#include <cmath>

namespace Araeplay::VisualiserGeometry
{
namespace
{
/// The share of the pitch of the bars that is gap. The gap is at least one pixel when the bars have room.
constexpr float kGapShare = 0.28F;

/// One rectangle as two triangles. The corners: lower left, lower right, upper right, upper left.
void addQuad(Triangles &out, const Vertex &lowerLeft, const Vertex &lowerRight, const Vertex &upperRight, const Vertex &upperLeft)
{
    out.push_back(lowerLeft);
    out.push_back(lowerRight);
    out.push_back(upperRight);
    out.push_back(lowerLeft);
    out.push_back(upperRight);
    out.push_back(upperLeft);
}

float clampedHeight(float level, float limit)
{
    return std::clamp(level * limit, std::min(kMinimumThickness, limit), limit);
}

struct BarSlot {
    float left;
    float right;
};

BarSlot slot(int index, int count, float width)
{
    const float pitch = width / static_cast<float>(count);
    const float gap = std::min(std::max(1.0F, pitch * kGapShare), pitch * 0.5F);
    const float left = index * pitch + gap * 0.5F;
    return {left, left + pitch - gap};
}
} // namespace

QColor mix(const QColor &base, const QColor &tip, float position)
{
    const float t = std::clamp(position, 0.0F, 1.0F);
    return QColor::fromRgbF(base.redF() + (tip.redF() - base.redF()) * t,
                            base.greenF() + (tip.greenF() - base.greenF()) * t,
                            base.blueF() + (tip.blueF() - base.blueF()) * t,
                            base.alphaF() + (tip.alphaF() - base.alphaF()) * t);
}

Triangles bars(const std::array<float, BarLevels::kBars> &heights, const QSizeF &size, const Colors &colors)
{
    Triangles out;
    const auto width = static_cast<float>(size.width());
    const auto height = static_cast<float>(size.height());
    if (width <= 0.0F || height <= 0.0F) {
        return out;
    }
    out.reserve(heights.size() * 6);
    for (int index = 0; index < BarLevels::kBars; ++index) {
        const auto [left, right] = slot(index, BarLevels::kBars, width);
        const float top = height - clampedHeight(heights[index], height);
        const QColor tipColor = mix(colors.base, colors.tip, (height - top) / height);
        addQuad(out, {left, height, colors.base}, {right, height, colors.base}, {right, top, tipColor}, {left, top, tipColor});
    }
    return out;
}

Triangles mirroredBars(const std::array<float, BarLevels::kBars> &heights, const QSizeF &size, const Colors &colors)
{
    Triangles out;
    const auto width = static_cast<float>(size.width());
    const auto height = static_cast<float>(size.height());
    if (width <= 0.0F || height <= 0.0F) {
        return out;
    }
    const float centre = height * 0.5F;
    out.reserve(heights.size() * 12);
    for (int index = 0; index < BarLevels::kBars; ++index) {
        const auto [left, right] = slot(index, BarLevels::kBars, width);
        // Each half has at least half of the minimum thickness, so the whole bar has the minimum thickness.
        const float half = std::clamp(heights[index] * centre, kMinimumThickness * 0.5F, centre);
        const QColor tipColor = mix(colors.base, colors.tip, half / centre);
        addQuad(out, {left, centre, colors.base}, {right, centre, colors.base}, {right, centre - half, tipColor}, {left, centre - half, tipColor});
        addQuad(out, {left, centre + half, tipColor}, {right, centre + half, tipColor}, {right, centre, colors.base}, {left, centre, colors.base});
    }
    return out;
}

Triangles waveform(const QList<WaveformHistory::Column> &columns, const QSizeF &size, const Colors &colors)
{
    Triangles out;
    const auto width = static_cast<float>(size.width());
    const auto height = static_cast<float>(size.height());
    const auto count = static_cast<int>(columns.size());
    if (width <= 0.0F || height <= 0.0F || count < 2) {
        return out;
    }
    const float centre = height * 0.5F;
    const float step = width / static_cast<float>(count - 1);
    // The upper and the lower point of each column, with the colour of its distance from the centre line.
    struct Edge {
        float x;
        float top;
        float bottom;
        QColor topColor;
        QColor bottomColor;
    };
    std::vector<Edge> edges;
    edges.reserve(count);
    for (int index = 0; index < count; ++index) {
        const float up = std::clamp(columns[index].maximum * centre, kMinimumThickness * 0.5F, centre);
        const float down = std::clamp(-columns[index].minimum * centre, kMinimumThickness * 0.5F, centre);
        edges.push_back({index * step, centre - up, centre + down, mix(colors.base, colors.tip, up / centre), mix(colors.base, colors.tip, down / centre)});
    }
    out.reserve((count - 1) * 12);
    for (int index = 0; index + 1 < count; ++index) {
        const Edge &a = edges[index];
        const Edge &b = edges[index + 1];
        addQuad(out, {a.x, centre, colors.base}, {b.x, centre, colors.base}, {b.x, b.top, b.topColor}, {a.x, a.top, a.topColor});
        addQuad(out, {a.x, a.bottom, a.bottomColor}, {b.x, b.bottom, b.bottomColor}, {b.x, centre, colors.base}, {a.x, centre, colors.base});
    }
    return out;
}
} // namespace Araeplay::VisualiserGeometry
