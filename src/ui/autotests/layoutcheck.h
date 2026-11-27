// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QQuickItem>
#include <QRectF>
#include <QStringList>

namespace Flutterplay::LayoutCheck
{
/// The visible items that draw something below an item and reach beyond the left or right edge of the window, or beyond an edge
/// of an item that clips them. An item that is wholly outside of such a clip rectangle (a delegate of a list that is far
/// below the view) is not visible, so the check skips it. The result describes the items.
inline QStringList clippedItems(QQuickItem *item, QRectF clipRect)
{
    QStringList result;
    if (!item->isVisible() || item->opacity() == 0) {
        return result;
    }
    const QRectF rect = item->mapRectToScene(QRectF(0, 0, item->width(), item->height()));
    if (item->width() > 0 && item->height() > 0) {
        if (!rect.intersects(clipRect)) {
            return result;
        }
        // Only an item that draws something can be clipped in a way that the user sees. A container without content of its own
        // may lie beyond an edge (the header and the footer of the window do so on purpose, and the list of a view may be wider
        // than its page until it follows a resize). Its drawing children are checked one by one.
        const bool beyond = rect.right() > clipRect.right() + 1 || rect.left() < clipRect.left() - 1;
        if ((item->flags() & QQuickItem::ItemHasContents) && beyond) {
            // The chain of the parents tells which item it is.
            QStringList chain;
            for (const QQuickItem *parent = item->parentItem(); parent && chain.size() < 5; parent = parent->parentItem()) {
                chain << QString::fromLatin1(parent->metaObject()->className()) + QLatin1Char(' ') + parent->objectName();
            }
            result << QStringLiteral("%1 %2 at %3,%4 size %5 right edge %6 left edge %7, parents: %8")
                          .arg(QString::fromLatin1(item->metaObject()->className()), item->objectName())
                          .arg(rect.x())
                          .arg(rect.y())
                          .arg(rect.width())
                          .arg(rect.right())
                          .arg(rect.left())
                          .arg(chain.join(QLatin1String(" < ")));
        }
    }
    // A view that scrolls sideways (the tabs of a narrow bar) shows its content in parts on purpose.
    if (item->property("contentWidth").toReal() > item->width() + 1) {
        return result;
    }
    if (item->clip()) {
        clipRect = clipRect.intersected(rect);
    }
    const auto children = item->childItems();
    for (QQuickItem *child : children) {
        result << clippedItems(child, clipRect);
    }
    return result;
}
} // namespace Flutterplay::LayoutCheck
