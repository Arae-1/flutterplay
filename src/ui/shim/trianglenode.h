// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The scene graph node of the Rust item VisualiserItem. cxx-qt-lib has no bindings for the scene graph, so this one function makes
// the node and gives it the points. The function has no logic: the triangles come from flutterplay_desktop_logic::visualiser_geometry.

#include <QtQuick/QSGNode>

#include <cstdint>

namespace Flutterplay::Shim
{
/// Give the points to the node of an item, and make the node when `oldNode` is null. The node draws triangles with one colour for each
/// point, without a texture. `positions` has two floats for each point (x and y). `colours` has four bytes for each point (red, green, blue,
/// and alpha, with the alpha value multiplied in). `count` is the number of points. The node belongs to the scene graph.
QSGNode *updateTriangleNode(QSGNode *oldNode, const float *positions, const std::uint8_t *colours, int count);
} // namespace Flutterplay::Shim
