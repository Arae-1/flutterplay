// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick

/// A translucent panel with a light inner border, a gloss on the upper part, and a soft shadow.
/// The children go inside the panel.
Item {
    id: root

    property real radius: Theme.radiusPanel
    /// The colour at the top and at the bottom of the glass.
    property color topColor: Theme.glassTop
    property color bottomColor: Theme.glassBottom
    property color borderColor: Theme.glassBorder
    property bool shadowVisible: true
    property bool glossVisible: true
    default property alias content: contentItem.data

    /// The shadow is a set of rings around the panel. The rings are fainter with each step outward.
    /// Rings (and not a filled shadow) keep the inside of the glass clear.
    Repeater {
        model: root.shadowVisible ? 8 : 0

        delegate: Rectangle {
            id: ring

            required property int index

            anchors.fill: parent
            anchors.leftMargin: -(index + 1)
            anchors.rightMargin: -(index + 1)
            anchors.topMargin: -index
            anchors.bottomMargin: -(index + 2)
            radius: root.radius + index + 1
            color: "transparent"
            border.width: 1
            border.color: Theme.shadow
            opacity: Math.pow(1 - index / 8, 2.2)
        }
    }

    Rectangle {
        anchors.fill: parent
        radius: root.radius
        border.width: 1
        border.color: root.borderColor
        gradient: Gradient {
            GradientStop {
                position: 0
                color: root.topColor
            }
            GradientStop {
                position: 1
                color: root.bottomColor
            }
        }
    }

    Rectangle {
        anchors.fill: parent
        anchors.margins: 1
        radius: Math.max(0, root.radius - 1)
        color: "transparent"
        border.width: 1
        border.color: Theme.glassInner
    }

    Rectangle {
        visible: root.glossVisible
        anchors.fill: parent
        anchors.margins: 2
        radius: Math.max(0, root.radius - 2)
        gradient: Gradient {
            GradientStop {
                position: 0
                color: Theme.glassGlossTop
            }
            GradientStop {
                position: 0.45
                color: Theme.glassGlossMiddle
            }
            GradientStop {
                position: 0.46
                color: Theme.glassGlossEnd
            }
            GradientStop {
                position: 1
                color: Theme.glassGlossEnd
            }
        }
    }

    Item {
        id: contentItem
        anchors.fill: parent
    }
}
