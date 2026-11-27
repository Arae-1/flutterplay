// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/trianglenode.h"

#include <QSGGeometryNode>
#include <QSGVertexColorMaterial>

namespace Flutterplay::Shim
{
QSGNode *updateTriangleNode(QSGNode *oldNode, const float *positions, const std::uint8_t *colours, int count)
{
    auto *node = static_cast<QSGGeometryNode *>(oldNode);
    if (!node) {
        node = new QSGGeometryNode;
        auto *geometry = new QSGGeometry(QSGGeometry::defaultAttributes_ColoredPoint2D(), 0);
        geometry->setDrawingMode(QSGGeometry::DrawTriangles);
        node->setGeometry(geometry);
        node->setFlag(QSGNode::OwnsGeometry);
        node->setMaterial(new QSGVertexColorMaterial);
        node->setFlag(QSGNode::OwnsMaterial);
    }
    QSGGeometry *geometry = node->geometry();
    geometry->allocate(count);
    QSGGeometry::ColoredPoint2D *points = geometry->vertexDataAsColoredPoint2D();
    for (int index = 0; index < count; ++index) {
        points[index].set(positions[index * 2], positions[index * 2 + 1], colours[index * 4], colours[index * 4 + 1], colours[index * 4 + 2], colours[index * 4 + 3]);
    }
    node->markDirty(QSGNode::DirtyGeometry);
    return node;
}
} // namespace Flutterplay::Shim
