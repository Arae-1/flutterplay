// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The offline state of an album on its cover: a small icon on a plate in the bottom right corner.
/// The parent is the cover. An album that is not stored shows nothing.
Rectangle {
    id: root

    /// A value of Offline.ItemState.
    property alias itemState: icon.itemState
    /// The object name of the icon, for the tests.
    property alias iconObjectName: icon.objectName

    visible: icon.shown
    anchors.right: parent.right
    anchors.bottom: parent.bottom
    anchors.margins: Kirigami.Units.smallSpacing
    width: icon.width + Kirigami.Units.smallSpacing * 2
    height: width
    radius: Kirigami.Units.cornerRadius
    color: Qt.alpha(Kirigami.Theme.backgroundColor, 0.85)

    OfflineStateIcon {
        id: icon

        anchors.centerIn: parent
    }
}
