// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls.impl
import QtQuick.Templates as T
import Aero

/// A button without a frame. The frame shows when the pointer is over the button.
T.ToolButton {
    id: control

    hoverEnabled: true

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             implicitContentHeight + topPadding + bottomPadding)

    padding: 4
    horizontalPadding: Theme.spacingMedium
    spacing: Theme.spacingMedium
    icon.width: Theme.iconSmall
    icon.height: Theme.iconSmall

    contentItem: IconLabel {
        spacing: control.spacing
        mirrored: control.mirrored
        display: control.display
        icon: control.icon
        text: control.text
        font: control.font
        defaultIconColor: control.enabled ? Theme.text : Theme.textDisabled
        color: defaultIconColor
    }

    background: Item {
        implicitWidth: Theme.controlHeight + 2
        implicitHeight: Theme.controlHeight + 2

        GlossRect {
            anchors.fill: parent
            skin: control.down || control.checked ? Theme.skinButtonDown : Theme.skinButtonHover
            opacity: control.enabled && (control.down || control.checked || control.hovered || control.visualFocus) ? 1 : 0
            Behavior on opacity {
                NumberAnimation {
                    duration: Theme.durationFast
                }
            }
        }
    }
}
