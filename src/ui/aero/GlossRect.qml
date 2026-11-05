// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

/// A rounded rectangle with a glossy gradient. The gradient has a hard step in the middle.
/// The "skin" comes from Theme (stops, border, inner).
Rectangle {
    id: root

    property var skin: Theme.skinButton
    /// Position of the step between the upper and the lower half.
    property real split: 0.5

    radius: Theme.radiusSmall
    border.width: 1
    border.color: skin.border

    gradient: Gradient {
        GradientStop {
            position: 0
            color: root.skin.stops[0]
        }
        GradientStop {
            position: root.split
            color: root.skin.stops[1]
        }
        GradientStop {
            position: root.split
            color: root.skin.stops[2]
        }
        GradientStop {
            position: 1
            color: root.skin.stops[3]
        }
    }

    /// The light line inside the border.
    Rectangle {
        anchors.fill: parent
        anchors.margins: 1
        radius: Math.max(0, root.radius - 1)
        color: "transparent"
        border.width: 1
        border.color: root.skin.inner
    }
}
