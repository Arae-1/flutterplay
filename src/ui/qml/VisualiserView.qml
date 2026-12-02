// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// Reusable visualiser surface wrapping VisualiserItem with theme colours,
/// window-aware watcher lifecycle, reduced-motion binding, and optional style cycling.
Item {
    id: root

    property bool backdropMode: false
    property bool previewMode: false
    property int overrideStyle: -1
    property bool interactive: !backdropMode

    property color color: Kirigami.Theme.highlightColor
    property color secondaryColor: Kirigami.Theme.positiveTextColor
    property color tertiaryColor: Kirigami.Theme.neutralTextColor
    property color backgroundColor: Kirigami.Theme.backgroundColor

    readonly property alias canvas: canvas
    readonly property bool windowVisible: Window.window !== null && Window.window.visible && Window.window.visibility !== Window.Minimized

    clip: true
    activeFocusOnTab: root.interactive
    Accessible.ignored: true

    Keys.onSpacePressed: if (root.interactive) Visualiser.nextStyle()
    Keys.onReturnPressed: if (root.interactive) Visualiser.nextStyle()
    Keys.onEnterPressed: if (root.interactive) Visualiser.nextStyle()

    // A system with animations off gets a reduced frame rate.
    Binding {
        target: Visualiser
        property: "reducedMotion"
        value: Kirigami.Units.longDuration === 0
    }

    VisualiserItem {
        id: canvas

        anchors.fill: parent
        visible: root.visible && root.windowVisible
        source: Visualiser
        style: Visualiser.style
        overrideStyle: root.overrideStyle
        color: root.color
        secondaryColor: root.secondaryColor
        tertiaryColor: root.tertiaryColor
        backgroundColor: root.backgroundColor
        backdropMode: root.backdropMode
        previewMode: root.previewMode
    }

    TapHandler {
        enabled: root.interactive
        onTapped: Visualiser.nextStyle()
    }

    HoverHandler {
        id: hover

        enabled: root.interactive
        cursorShape: Qt.PointingHandCursor
    }

    Rectangle {
        anchors.fill: parent
        color: "transparent"
        radius: Kirigami.Units.cornerRadius
        border.width: root.interactive && root.activeFocus ? 1 : 0
        border.color: Kirigami.Theme.focusColor
    }

    QQC2.ToolTip.text: Visualiser.styleName
    QQC2.ToolTip.visible: root.interactive && (hover.hovered || root.activeFocus)
    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
}
