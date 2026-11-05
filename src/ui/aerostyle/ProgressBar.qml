// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Templates as T
import Aero

T.ProgressBar {
    id: control

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             implicitContentHeight + topPadding + bottomPadding)

    contentItem: Item {
        implicitWidth: 200
        implicitHeight: 12
        clip: true

        GlossRect {
            width: control.indeterminate ? parent.width * 0.3 : Math.max(parent.height, control.visualPosition * parent.width)
            height: parent.height
            radius: height / 2
            skin: ({stops: Theme.fillStops, border: Theme.fillBorder, inner: Theme.glassGlossTop})

            XAnimator on x {
                running: control.indeterminate && control.visible
                from: -width
                to: control.width
                loops: Animation.Infinite
                duration: Theme.durationSlow * 3
            }
        }
    }

    background: Rectangle {
        implicitWidth: 200
        implicitHeight: 12
        radius: height / 2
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
}
