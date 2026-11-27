// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The checkable menu item that stores an album, a playlist, or a song in the offline cache.
/// The check mark shows the pin of the item itself. It does not show that the item is ready because another pin holds it.
QQC2.MenuItem {
    id: root

    /// Offline.Song, Offline.Album, or Offline.Playlist.
    property int kind
    property string itemId
    property string itemName

    readonly property bool pinned: Offline.revision >= 0 && itemId.length > 0 && Offline.isPinned(kind, itemId)

    objectName: "offlineMenuItem"
    checkable: true
    checked: pinned
    text: i18nc("@action:inmenu", "Available offline")
    // A new pin needs the server. A pin can go away in offline mode.
    enabled: itemId.length > 0 && (pinned || !Backend.offlineMode.offline)
    onTriggered: {
        Offline.setPinned(kind, itemId, itemName, !pinned);
        // The click wrote "checked" and ended the binding. The check mark must always show the state of the cache.
        checked = Qt.binding(() => root.pinned);
    }

    QQC2.ToolTip.text: i18nc("@info:tooltip", "Not available in offline mode")
    QQC2.ToolTip.visible: hovered && !enabled && Backend.offlineMode.offline
    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
}
