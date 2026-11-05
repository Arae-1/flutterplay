// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Templates as T
import Aero

T.Popup {
    id: control

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            implicitContentWidth + leftPadding + rightPadding)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             implicitContentHeight + topPadding + bottomPadding)

    padding: Theme.spacingLarge

    background: GlassPanel {
        topColor: Theme.tipTop
        bottomColor: Theme.tipBottom
        borderColor: Theme.tipBorder
    }

    T.Overlay.modal: Rectangle {
        color: Theme.dim
    }
    T.Overlay.modeless: Rectangle {
        color: "transparent"
    }
}
