// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "ui/glue/visualisergeometry.h"

#include <QColor>
#include <QPointer>
#include <QQuickItem>

namespace Araeplay
{
class VisualiserController;

/// Draws the picture of the visualiser with the scene graph. The item has one geometry node with one vertex colour material:
/// no texture, no shader of its own, and no work on the render thread except the copy of the vertices. A Canvas would
/// draw with the CPU into a texture for each picture. The same item is the drawing of a large view later: only the size changes.
///
/// The data comes from a VisualiserController. The item draws again when the controller sends frameChanged().
/// The item has no data of its own, so it draws nothing without a source.
class VisualiserItem : public QQuickItem
{
    Q_OBJECT
    Q_PROPERTY(Araeplay::VisualiserController *source READ source WRITE setSource NOTIFY sourceChanged)
    /// A VisualiserStyle. The default is the style of the source.
    Q_PROPERTY(int style READ style WRITE setStyle NOTIFY styleChanged)
    /// The colour of the base of the shapes.
    Q_PROPERTY(QColor color READ color WRITE setColor NOTIFY colorChanged)
    /// The colour of the tips of the shapes. The same as "color" for a picture without a gradient.
    Q_PROPERTY(QColor tipColor READ tipColor WRITE setTipColor NOTIFY colorChanged)

public:
    explicit VisualiserItem(QQuickItem *parent = nullptr);

    VisualiserController *source() const
    {
        return m_source;
    }
    void setSource(VisualiserController *source);
    int style() const
    {
        return static_cast<int>(m_style);
    }
    void setStyle(int style);
    QColor color() const
    {
        return m_color;
    }
    void setColor(const QColor &color);
    QColor tipColor() const
    {
        return m_tipColor;
    }
    void setTipColor(const QColor &color);

    /// The triangles of the picture now. This is what updatePaintNode() puts in the scene graph.
    VisualiserGeometry::Triangles triangles() const;

Q_SIGNALS:
    void sourceChanged();
    void styleChanged();
    void colorChanged();

protected:
    QSGNode *updatePaintNode(QSGNode *oldNode, UpdatePaintNodeData *data) override;

private:
    QPointer<VisualiserController> m_source;
    VisualiserStyle m_style = VisualiserStyle::Bars;
    QColor m_color{Qt::white};
    QColor m_tipColor{Qt::white};
};
} // namespace Araeplay
