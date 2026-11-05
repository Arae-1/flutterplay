// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Templates as T
import Aero

T.ScrollBar {
    id: control

    hoverEnabled: true

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             implicitContentHeight + topPadding + bottomPadding)

    padding: 2
    // The track always shows, so the views keep a fixed width for their content.
    visible: control.policy !== T.ScrollBar.AlwaysOff
    minimumSize: orientation === Qt.Horizontal ? height / width : width / height

    contentItem: GlossRect {
        implicitWidth: 12
        implicitHeight: 12
        radius: Math.min(width, height) / 2
        visible: control.size < 1.0
        skin: control.pressed ? Theme.skinButtonDown : control.hovered ? Theme.skinButtonHover : Theme.skinButton
    }

    background: Rectangle {
        implicitWidth: 16
        implicitHeight: 16
        radius: Math.min(width, height) / 2
        color: Theme.scrollTrack
        border.width: 1
        border.color: Theme.scrollTrackBorder
    }
}
