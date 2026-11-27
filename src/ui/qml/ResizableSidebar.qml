// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// A sidebar on the left of a window. The user changes its width with a handle on the right edge. The sidebar without a
/// chosen width has the width of its content. A collapsed sidebar has no handle.
Kirigami.GlobalDrawer {
    id: root

    /// The name of the divider in the settings.
    required property string settingName
    /// The name of the handle for screen readers.
    required property string label

    /// The sidebar leaves this width of the window to the page at least. The width that the sidebar needs for itself wins
    /// when the window is too narrow.
    property real minimumPageWidth: Kirigami.Units.gridUnit * 20
    readonly property real windowWidth: applicationWindow()?.width ?? 0

    minimumSize: handle.minimumWidth
    maximumSize: handle.maximumWidth
    // The size of the drawer does not contain the padding of the drawer.
    preferredSize: handle.custom ? handle.effectiveWidth - leftPadding - rightPadding : -1

    // The handle of Kirigami (interactiveResizeEnabled) has no keys, no reset, and no saved width. This one does.
    ResizeHandle {
        id: handle

        parent: root.background.parent
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        anchors.right: parent.right
        z: 999
        visible: !root.collapsed
        settingName: root.settingName
        label: root.label
        edge: Qt.RightEdge
        paneWidth: root.width
        minimumWidth: Kirigami.Units.gridUnit * 8
        maximumWidth: Math.max(minimumWidth, root.windowWidth - root.minimumPageWidth)
    }
}
