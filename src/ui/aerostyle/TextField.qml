// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls.impl
import QtQuick.Templates as T
import Aero

T.TextField {
    id: control

    hoverEnabled: true

    implicitWidth: implicitBackgroundWidth + leftInset + rightInset
                   || Math.max(contentWidth, placeholder.implicitWidth) + leftPadding + rightPadding
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             contentHeight + topPadding + bottomPadding)

    topPadding: 4
    bottomPadding: 4
    leftPadding: Theme.spacingMedium
    rightPadding: Theme.spacingMedium
    color: control.enabled ? Theme.text : Theme.textDisabled
    selectionColor: Theme.textSelection
    selectedTextColor: Theme.text
    placeholderTextColor: Theme.textMuted
    verticalAlignment: TextInput.AlignVCenter

    PlaceholderText {
        id: placeholder
        x: control.leftPadding
        y: control.topPadding
        width: control.width - (control.leftPadding + control.rightPadding)
        height: control.height - (control.topPadding + control.bottomPadding)
        text: control.placeholderText
        font: control.font
        color: control.placeholderTextColor
        verticalAlignment: control.verticalAlignment
        visible: !control.length && !control.preeditText && (!control.activeFocus || control.horizontalAlignment !== Qt.AlignHCenter)
        elide: Text.ElideRight
        renderType: control.renderType
    }

    background: Item {
        implicitWidth: 200
        implicitHeight: Theme.controlHeight

        Rectangle {
            anchors.fill: parent
            anchors.margins: -2
            radius: Theme.radiusSmall + 2
            color: "transparent"
            border.width: 2
            border.color: Theme.fieldGlow
            opacity: control.activeFocus ? 1 : 0
            Behavior on opacity {
                NumberAnimation {
                    duration: Theme.durationFast
                }
            }
        }
        Rectangle {
            anchors.fill: parent
            radius: Theme.radiusSmall
            color: control.enabled ? Theme.fieldFill : Theme.fieldFillOff
            border.width: 1
            border.color: control.activeFocus ? Theme.fieldBorderFocus : control.hovered ? Theme.fieldBorderHover : Theme.fieldBorder
        }
        Rectangle {
            x: 2
            y: 1
            width: parent.width - 4
            height: 2
            color: Theme.fieldShade
            opacity: 0.4
        }
    }
}
