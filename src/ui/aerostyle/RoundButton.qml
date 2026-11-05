// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls.impl
import QtQuick.Templates as T
import Aero

/// A round glass button. A button with "highlighted" is the aqua button for play and pause.
T.RoundButton {
    id: control

    hoverEnabled: true

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             implicitContentHeight + topPadding + bottomPadding)

    padding: 6
    radius: Math.min(width, height) / 2
    icon.width: control.highlighted ? Theme.iconMedium : Theme.iconSmall
    icon.height: control.highlighted ? Theme.iconMedium : Theme.iconSmall

    contentItem: IconLabel {
        spacing: control.spacing
        mirrored: control.mirrored
        display: control.display
        icon: control.icon
        text: control.text
        font: control.font
        defaultIconColor: !control.enabled ? Theme.textDisabled : control.highlighted ? Theme.textOnAccent : Theme.text
        color: defaultIconColor
    }

    background: Item {
        implicitWidth: control.highlighted ? 44 : 32
        implicitHeight: implicitWidth

        GlossRect {
            anchors.fill: parent
            radius: control.radius
            skin: !control.enabled ? Theme.skinButtonOff : control.highlighted ? Theme.skinPlay : Theme.skinButton
        }
        GlossRect {
            anchors.fill: parent
            radius: control.radius
            skin: control.down ? (control.highlighted ? Theme.skinPlayDown : Theme.skinButtonDown) : (control.highlighted ? Theme.skinPlayHover : Theme.skinButtonHover)
            opacity: control.enabled && (control.down || control.hovered || control.visualFocus) ? 1 : 0
            Behavior on opacity {
                NumberAnimation {
                    duration: Theme.durationFast
                }
            }
        }
    }
}
