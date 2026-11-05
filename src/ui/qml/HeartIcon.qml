// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import org.kde.kirigami as Kirigami

/// The heart of a favorite. The full heart has the accent colour of the application. The empty heart has the colour of the text.
Item {
    id: root

    /// True for the full heart.
    property bool starred: false

    implicitWidth: Kirigami.Units.iconSizes.small
    implicitHeight: Kirigami.Units.iconSizes.small

    Image {
        // A button can make its content item larger. The heart keeps its size and stays in the centre.
        anchors.centerIn: parent
        width: root.implicitWidth
        height: root.implicitHeight
        sourceSize: Qt.size(width * Screen.devicePixelRatio, height * Screen.devicePixelRatio)
        source: Hearts.source(root.starred, root.starred ? Kirigami.Theme.highlightColor : Kirigami.Theme.textColor)
    }
}
