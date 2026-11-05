// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Templates as T
import Aero

T.Dialog {
    id: control

    implicitWidth: Math.max(implicitBackgroundWidth + leftInset + rightInset,
                            implicitContentWidth + leftPadding + rightPadding,
                            implicitHeaderWidth,
                            implicitFooterWidth)
    implicitHeight: Math.max(implicitBackgroundHeight + topInset + bottomInset,
                             implicitContentHeight + topPadding + bottomPadding
                             + (implicitHeaderHeight > 0 ? implicitHeaderHeight + spacing : 0)
                             + (implicitFooterHeight > 0 ? implicitFooterHeight + spacing : 0))

    padding: Theme.spacingLarge
    spacing: Theme.spacingMedium
    modal: true
    anchors.centerIn: parent

    background: GlassPanel {
        topColor: Theme.tipTop
        bottomColor: Theme.tipBottom
        borderColor: Theme.tipBorder
    }

    header: Label {
        text: control.title
        visible: control.title.length > 0
        elide: Text.ElideRight
        font.bold: true
        padding: Theme.spacingLarge
        bottomPadding: 0
    }

    T.Overlay.modal: Rectangle {
        color: Theme.dim
    }
    T.Overlay.modeless: Rectangle {
        color: "transparent"
    }
}
