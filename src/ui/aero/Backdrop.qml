// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Effects

/// The background of the window: a sky gradient, soft blurred light spots, and a few bubbles.
/// The blur needs shader effects. The software backend of the scene graph cannot draw them,
/// so the light spots are not drawn there and the gradient stays.
Item {
    id: root

    readonly property bool effectsAvailable: GraphicsInfo.api !== GraphicsInfo.Software

    Rectangle {
        anchors.fill: parent
        gradient: Gradient {
            GradientStop {
                position: 0
                color: Theme.skyTop
            }
            GradientStop {
                position: 0.45
                color: Theme.skyMiddle
            }
            GradientStop {
                position: 1
                color: Theme.skyBottom
            }
        }
    }

    Item {
        id: spots
        anchors.fill: parent
        visible: root.effectsAvailable
        layer.enabled: root.effectsAvailable
        layer.effect: MultiEffect {
            blurEnabled: true
            blurMax: 64
            blur: 1.0
        }

        Rectangle {
            x: root.width * 0.55
            y: -root.height * 0.25
            width: root.width * 0.55
            height: width
            radius: width / 2
            color: Theme.bokehWhite
            opacity: 0.4
        }
        Rectangle {
            x: -root.width * 0.15
            y: root.height * 0.45
            width: root.width * 0.5
            height: width
            radius: width / 2
            color: Theme.bokehCyan
            opacity: 0.5
        }
        Rectangle {
            x: root.width * 0.6
            y: root.height * 0.55
            width: root.width * 0.55
            height: width
            radius: width / 2
            color: Theme.bokehGreen
            opacity: 0.55
        }
        Rectangle {
            x: root.width * 0.1
            y: -root.height * 0.2
            width: root.width * 0.35
            height: width
            radius: width / 2
            color: Theme.bokehBlue
            opacity: 0.4
        }
    }

    Repeater {
        model: [
            {fx: 0.88, fy: 0.12, size: 120},
            {fx: 0.07, fy: 0.78, size: 84},
            {fx: 0.52, fy: 0.9, size: 56}
        ]

        delegate: Rectangle {
            id: bubble

            required property var modelData

            x: root.width * modelData.fx - width / 2
            y: root.height * modelData.fy - height / 2
            width: modelData.size
            height: width
            radius: width / 2
            color: Theme.bubbleFill
            border.width: 2
            border.color: Theme.bubbleRim
        }
    }
}
