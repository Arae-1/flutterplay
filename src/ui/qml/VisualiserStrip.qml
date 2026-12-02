// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The strip of the visualiser in the player bar. A click, Space, or Enter goes to the next style.
/// The strip is decoration, so the screen reader skips it. The tool tip names the style.
QQC2.AbstractButton {
    id: root

    /// False when the place of the strip has no room for it, for example in a narrow bar.
    property bool allowed: true

    visible: Visualiser.enabled && Visualiser.showInBottomBarStrip && allowed
    implicitHeight: Math.min(Math.max(Visualiser.stripHeight, 18), 96)
    focusPolicy: Qt.StrongFocus
    hoverEnabled: true
    Accessible.ignored: true

    onClicked: Visualiser.nextStyle()
    Keys.onReturnPressed: Visualiser.nextStyle()
    Keys.onEnterPressed: Visualiser.nextStyle()

    contentItem: VisualiserView {
        interactive: false
    }

    background: Rectangle {
        color: "transparent"
        radius: Kirigami.Units.cornerRadius
        border.width: root.visualFocus ? 1 : 0
        border.color: Kirigami.Theme.focusColor
    }

    QQC2.ToolTip.text: Visualiser.styleName
    QQC2.ToolTip.visible: root.hovered || root.visualFocus
    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
}
