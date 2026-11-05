// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls.impl
import QtQuick.Templates as T
import Aero

/// A glossy button. A button with "highlighted" is the main action of its page.
T.Button {
    id: control

    hoverEnabled: true

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             implicitContentHeight + topPadding + bottomPadding)

    topPadding: 4
    bottomPadding: 4
    horizontalPadding: Theme.spacingLarge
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
        defaultIconColor: !control.enabled ? Theme.textDisabled : control.highlighted ? Theme.textOnAccent : Theme.text
        color: defaultIconColor
    }

    background: Item {
        implicitWidth: 80
        implicitHeight: Theme.controlHeight

        GlossRect {
            anchors.fill: parent
            skin: !control.enabled ? Theme.skinButtonOff : control.highlighted ? Theme.skinAccent : Theme.skinButton
        }
        GlossRect {
            anchors.fill: parent
            skin: control.down ? (control.highlighted ? Theme.skinAccentDown : Theme.skinButtonDown) : (control.highlighted ? Theme.skinAccentHover : Theme.skinButtonHover)
            opacity: control.enabled && (control.down || control.hovered || control.visualFocus) ? 1 : 0
            Behavior on opacity {
                NumberAnimation {
                    duration: Theme.durationFast
                }
            }
        }
    }
}
