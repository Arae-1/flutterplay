// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The handle on the edge of a column. The user drags it, or presses the arrow keys when it has the focus, to change the
/// width of the column. A double click sets the default width again. The width is saved in AppSettings under the name of the
/// divider.
///
/// The handle does not change the column. The column binds its width to "clamp(preferredWidth)", or to the default size
/// when "custom" is false. The column must not use its own width or the width of its content for "minimumWidth",
/// "maximumWidth" or "defaultWidth", because that would make a binding loop. Only the window and the font set them.
/// The size of the handle is the width of the strip that catches the pointer. The caller sets the position: the handle lies
/// over the edge of the column.
Item {
    id: root

    /// The name of the divider in the settings. Each divider has its own name.
    required property string settingName
    /// The name that screen readers read.
    required property string label
    /// The edge of the column at which the handle lies. A handle on the left edge makes the column wider when the user
    /// moves it to the left. A handle on the right edge makes the column wider when the user moves it to the right.
    property int edge: Qt.LeftEdge

    /// The width of the column now. Only the start of a drag and the keys read it.
    property real paneWidth: 0
    property real minimumWidth: 0
    /// The largest width. It wins over the minimum when the space is too small for the minimum.
    property real maximumWidth: Number.POSITIVE_INFINITY
    property real defaultWidth: 0

    /// The width that the user chose. It is not clamped, so the column returns to it when the space grows again.
    /// 0 means that the user chose no width, and the column has its default size. It starts with the saved width.
    /// The setting changes when the user ends a change, not at each step of a drag.
    property int preferredWidth: 0
    readonly property bool custom: preferredWidth > 0

    readonly property int keyStep: Kirigami.Units.gridUnit
    /// The sign of the change of the width when the pointer moves to the left.
    readonly property int growth: edge === Qt.LeftEdge ? 1 : -1

    /// The width inside the limits: at least the minimum, and at most the maximum.
    function clamp(wanted: real): int {
        return Math.round(Math.min(Math.max(wanted, minimumWidth), maximumWidth));
    }

    /// The width that the column has: the chosen width, or else the default width, inside the limits.
    readonly property int effectiveWidth: clamp(custom ? preferredWidth : defaultWidth)

    /// The user sets a width with the handle or the keys.
    function choose(wanted: real): void {
        preferredWidth = clamp(wanted);
    }

    function save(): void {
        AppSettings.setColumnWidth(settingName, preferredWidth);
    }

    /// The default width is not saved as a number, so a later change of the font size changes the default width too.
    function reset(): void {
        preferredWidth = 0;
        save();
    }

    Component.onCompleted: preferredWidth = AppSettings.columnWidth(settingName)

    objectName: "resizeHandle_" + settingName
    width: Kirigami.Units.smallSpacing * 2
    activeFocusOnTab: true
    Accessible.role: Accessible.Splitter
    Accessible.name: label

    // The line shows the handle when the pointer is over it, when the user drags it, and when it has the focus.
    Rectangle {
        anchors.left: root.edge === Qt.LeftEdge ? parent.left : undefined
        anchors.right: root.edge === Qt.RightEdge ? parent.right : undefined
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        width: Math.max(1, Kirigami.Units.devicePixelRatio)
        color: Kirigami.Theme.highlightColor
        visible: area.containsMouse || area.pressed || root.activeFocus
    }

    Keys.onLeftPressed: {
        root.choose(root.paneWidth + root.growth * root.keyStep);
        root.save();
    }
    Keys.onRightPressed: {
        root.choose(root.paneWidth - root.growth * root.keyStep);
        root.save();
    }

    MouseArea {
        id: area

        // The area is wider than the line, so the pointer hits it easily. It reaches a little over the edge.
        anchors.fill: parent
        anchors.leftMargin: -Kirigami.Units.smallSpacing
        anchors.rightMargin: -Kirigami.Units.smallSpacing
        hoverEnabled: true
        cursorShape: Qt.SplitHCursor
        preventStealing: true

        // The handle moves with the column, so the position is in the scene, and the start values stay fixed.
        property real startX: 0
        property real startWidth: 0
        property bool moved: false

        onPressed: mouse => {
            root.forceActiveFocus();
            startX = mapToItem(null, mouse.x, 0).x;
            startWidth = root.paneWidth;
            moved = false;
        }
        onPositionChanged: mouse => {
            if (pressed) {
                moved = true;
                root.choose(startWidth + root.growth * (startX - mapToItem(null, mouse.x, 0).x));
            }
        }
        onReleased: {
            if (moved) {
                root.save();
            }
        }
        onDoubleClicked: root.reset()
    }
}
