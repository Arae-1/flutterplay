// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QtQuick/QQuickItem>

// The names of two nested types of QQuickItem, as names without "::". A cxx bridge cannot write "QQuickItem::Flag".
using QQuickItemFlag = QQuickItem::Flag;
using QQuickItemUpdatePaintNodeData = QQuickItem::UpdatePaintNodeData;
