// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Templates as T
import Aero

/// A slider with a glossy green fill, for the position of the song and for the volume.
T.Slider {
    id: control

    hoverEnabled: true

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            implicitHandleWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             implicitHandleHeight + topPadding + bottomPadding)

    padding: Theme.spacingSmall

    handle: GlossRect {
        x: control.leftPadding + (control.horizontal ? control.visualPosition * (control.availableWidth - width) : (control.availableWidth - width) / 2)
        y: control.topPadding + (control.horizontal ? (control.availableHeight - height) / 2 : control.visualPosition * (control.availableHeight - height))
        implicitWidth: 16
        implicitHeight: 16
        radius: width / 2
        skin: !control.enabled ? Theme.skinButtonOff : control.pressed ? Theme.skinButtonDown : control.hovered || control.visualFocus ? Theme.skinButtonHover : Theme.skinButton
    }

    background: Item {
        x: control.leftPadding + (control.horizontal ? 0 : (control.availableWidth - width) / 2)
        y: control.topPadding + (control.horizontal ? (control.availableHeight - height) / 2 : 0)
        implicitWidth: control.horizontal ? 200 : 8
        implicitHeight: control.horizontal ? 8 : 200
        width: control.horizontal ? control.availableWidth : implicitWidth
        height: control.horizontal ? implicitHeight : control.availableHeight
        opacity: control.enabled ? 1 : 0.55

        Rectangle {
            anchors.fill: parent
            radius: Math.min(width, height) / 2
            border.width: 1
            border.color: Theme.grooveBorder
            gradient: Gradient {
                GradientStop {
                    position: 0
                    color: Theme.grooveTop
                }
                GradientStop {
                    position: 1
                    color: Theme.grooveBottom
                }
            }
        }
        GlossRect {
            x: control.horizontal ? 0 : 0
            y: control.horizontal ? 0 : control.visualPosition * parent.height
            width: control.horizontal ? Math.max(parent.height, control.visualPosition * parent.width) : parent.width
            height: control.horizontal ? parent.height : Math.max(parent.width, parent.height - y)
            visible: control.position > 0
            radius: Math.min(width, height) / 2
            skin: ({stops: Theme.fillStops, border: Theme.fillBorder, inner: Theme.glassGlossTop})
        }
    }
}
