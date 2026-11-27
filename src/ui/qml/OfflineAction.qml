// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The checkable action in the header of an album page or a playlist page. It stores the item in the offline cache.
Kirigami.Action {
    id: root

    /// Offline.Album or Offline.Playlist.
    property int kind
    property string itemId
    property string itemName

    readonly property bool pinned: Offline.revision >= 0 && itemId.length > 0 && Offline.isPinned(kind, itemId)

    objectName: "offlineAction"
    icon.name: "download"
    text: i18nc("@action:button", "Available offline")
    checkable: true
    checked: pinned
    // A new pin needs the server. A pin can go away in offline mode.
    enabled: itemId.length > 0 && (pinned || !Backend.offlineMode.offline)
    onTriggered: {
        Offline.setPinned(kind, itemId, itemName, !pinned);
        // The click wrote "checked" and ended the binding. The check mark must always show the state of the cache.
        checked = Qt.binding(() => root.pinned);
    }
}
