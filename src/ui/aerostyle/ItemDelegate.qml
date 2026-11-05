// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls.impl
import QtQuick.Templates as T
import Aero

/// A row of a list. "highlighted" marks the selected row.
T.ItemDelegate {
    id: control

    hoverEnabled: true

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             implicitContentHeight + topPadding + bottomPadding)

    padding: Theme.spacingMedium
    horizontalPadding: Theme.spacingLarge
    spacing: Theme.spacingMedium
    icon.width: Theme.iconSmall
    icon.height: Theme.iconSmall

    contentItem: IconLabel {
        spacing: control.spacing
        mirrored: control.mirrored
        display: control.display
        alignment: control.display === IconLabel.IconOnly || control.display === IconLabel.TextUnderIcon ? Qt.AlignCenter : Qt.AlignLeft
        icon: control.icon
        text: control.text
        font: control.font
        defaultIconColor: control.enabled ? Theme.text : Theme.textDisabled
        color: defaultIconColor
    }

    background: Item {
        implicitWidth: 100
        implicitHeight: Theme.rowHeight

        GlossRect {
            anchors.fill: parent
            anchors.margins: 1
            skin: control.highlighted ? (control.hovered ? Theme.skinRowSelectedHover : Theme.skinRowSelected) : (control.down ? Theme.skinRowSelected : Theme.skinRowHover)
            opacity: control.enabled && (control.highlighted || control.down || control.hovered) ? 1 : 0
            Behavior on opacity {
                NumberAnimation {
                    duration: Theme.durationFast
                }
            }
        }
    }
}
