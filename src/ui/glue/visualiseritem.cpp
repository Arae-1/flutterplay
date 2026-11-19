// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/visualiseritem.h"

#include "ui/glue/visualisercontroller.h"

#include <QSGGeometryNode>
#include <QSGVertexColorMaterial>

#include <algorithm>

namespace Araeplay
{
namespace
{
/// The material wants the colours with the alpha value multiplied in.
QSGGeometry::ColoredPoint2D toPoint(const VisualiserGeometry::Vertex &vertex)
{
    const float alpha = static_cast<float>(vertex.color.alphaF());
    QSGGeometry::ColoredPoint2D point;
    point.set(vertex.x,
              vertex.y,
              static_cast<uchar>(vertex.color.redF() * alpha * 255.0F + 0.5F),
              static_cast<uchar>(vertex.color.greenF() * alpha * 255.0F + 0.5F),
              static_cast<uchar>(vertex.color.blueF() * alpha * 255.0F + 0.5F),
              static_cast<uchar>(alpha * 255.0F + 0.5F));
    return point;
}
} // namespace

VisualiserItem::VisualiserItem(QQuickItem *parent)
    : QQuickItem(parent)
{
    setFlag(ItemHasContents);
}

void VisualiserItem::setSource(VisualiserController *source)
{
    if (m_source == source) {
        return;
    }
    if (m_source) {
        disconnect(m_source, nullptr, this, nullptr);
    }
    m_source = source;
    if (m_source) {
        connect(m_source, &VisualiserController::frameChanged, this, &QQuickItem::update);
    }
    update();
    Q_EMIT sourceChanged();
}

void VisualiserItem::setStyle(int style)
{
    if (style < 0 || style >= kVisualiserStyleCount || style == this->style()) {
        return;
    }
    m_style = static_cast<VisualiserStyle>(style);
    update();
    Q_EMIT styleChanged();
}

void VisualiserItem::setColor(const QColor &color)
{
    if (m_color == color) {
        return;
    }
    m_color = color;
    update();
    Q_EMIT colorChanged();
}

void VisualiserItem::setTipColor(const QColor &color)
{
    if (m_tipColor == color) {
        return;
    }
    m_tipColor = color;
    update();
    Q_EMIT colorChanged();
}

VisualiserGeometry::Triangles VisualiserItem::triangles() const
{
    if (!m_source) {
        return {};
    }
    const QSizeF size(width(), height());
    const VisualiserGeometry::Colors colors{m_color, m_tipColor};
    switch (m_style) {
    case VisualiserStyle::Bars:
        return VisualiserGeometry::bars(m_source->bars().heights(), size, colors);
    case VisualiserStyle::MirroredBars:
        return VisualiserGeometry::mirroredBars(m_source->bars().heights(), size, colors);
    case VisualiserStyle::Waveform:
        return VisualiserGeometry::waveform(m_source->waveform().columns(), size, colors);
    }
    return {};
}

QSGNode *VisualiserItem::updatePaintNode(QSGNode *oldNode, UpdatePaintNodeData *)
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
    const VisualiserGeometry::Triangles vertices = triangles();
    QSGGeometry *geometry = node->geometry();
    geometry->allocate(static_cast<int>(vertices.size()));
    auto *points = geometry->vertexDataAsColoredPoint2D();
    std::transform(vertices.begin(), vertices.end(), points, toPoint);
    node->markDirty(QSGNode::DirtyGeometry);
    return node;
}
} // namespace Araeplay
