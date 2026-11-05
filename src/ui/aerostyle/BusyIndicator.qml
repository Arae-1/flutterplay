// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Templates as T
import Aero

T.BusyIndicator {
    id: control

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             implicitContentHeight + topPadding + bottomPadding)

    contentItem: Item {
        implicitWidth: 20
        implicitHeight: 20
        opacity: control.running ? 1 : 0

        Behavior on opacity {
            OpacityAnimator {
                duration: Theme.durationNormal
            }
        }

        Item {
            id: ring
            anchors.centerIn: parent
            width: Math.min(parent.width, parent.height)
            height: width

            RotationAnimator on rotation {
                running: control.running && control.visible
                from: 0
                to: 360
                loops: Animation.Infinite
                duration: Theme.durationSlow * 2
            }

            Repeater {
                model: 8

                delegate: Rectangle {
                    id: dot

                    required property int index

                    x: ring.width / 2 - width / 2
                    y: 0
                    width: ring.width * 0.2
                    height: width
                    radius: width / 2
                    color: Theme.busyDot
                    opacity: 0.15 + 0.85 * index / 8
                    transform: Rotation {
                        angle: dot.index * 45
                        origin.x: dot.width / 2
                        origin.y: ring.height / 2
                    }
                }
            }
        }
    }
}
