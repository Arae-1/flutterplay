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

    /// The colour of the base and of the tip of the shapes. The theme colour follows the colour scheme of the cover (the dynamic theme).
    readonly property color baseColour: Visualiser.colourMode === 1 ? Visualiser.customColour : Kirigami.Theme.highlightColor
    readonly property color tipColour: Visualiser.colourMode === 1 && Visualiser.gradient ? Visualiser.secondColour : baseColour
    /// The strip is on the screen: the visualiser is on, and the window is visible and not minimised.
    readonly property bool onScreen: Visualiser.enabled && allowed && Window.window !== null && Window.window.visible && Window.window.visibility !== Window.Minimized

    visible: Visualiser.enabled && allowed
    focusPolicy: Qt.StrongFocus
    hoverEnabled: true
    Accessible.ignored: true

    onClicked: Visualiser.nextStyle()
    Keys.onReturnPressed: Visualiser.nextStyle()
    Keys.onEnterPressed: Visualiser.nextStyle()

    Binding {
        target: Visualiser
        property: "watching"
        value: root.onScreen
    }
    // A system with animations off (the animation speed of the desktop) gets a slow picture.
    Binding {
        target: Visualiser
        property: "reducedMotion"
        value: Kirigami.Units.longDuration === 0
    }

    contentItem: VisualiserItem {
        source: Visualiser
        style: Visualiser.style
        color: Visualiser.readable(root.baseColour, Kirigami.Theme.backgroundColor)
        tipColor: Visualiser.readable(root.tipColour, Kirigami.Theme.backgroundColor)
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
