// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls.impl
import QtQuick.Templates as T
import Aero

T.TabButton {
    id: control

    hoverEnabled: true

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             implicitContentHeight + topPadding + bottomPadding)

    padding: 6
    horizontalPadding: Theme.spacingLarge * 2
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
        implicitHeight: Theme.controlHeight + 4

        GlossRect {
            anchors.fill: parent
            anchors.bottomMargin: -Theme.radiusMedium
            radius: Theme.radiusMedium
            skin: control.checked ? Theme.skinTabSelected : control.hovered || control.down ? Theme.skinTabHover : Theme.skinTab
        }
    }
}
