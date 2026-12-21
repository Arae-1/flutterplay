// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The menu of an album tile: the play actions, the playlists, the favorite item, and the offline pin.
PlayMenu {
    id: root

    objectName: "albumMenu"

    property string albumId
    /// The album as a value, for the favorite item.
    property var album

    /// Open the menu for an album. "album" is an Album value, for example from LibraryModel::item().
    function openFor(album: var): void {
        root.albumId = album.id;
        root.album = album;
        popup();
    }

    onPlayRequested: Player.play({albumId: albumId})
    onShufflePlayRequested: Player.shufflePlay({albumId: albumId})
    onPlayNextRequested: Player.playNext({albumId: albumId})
    onAddToQueueRequested: Player.addToQueue({albumId: albumId})

    NewPlaylistDialog {
        id: newPlaylistDialog
    }

    QQC2.MenuSeparator {}
    AddToPlaylistMenu {
        list: ({albumId: root.albumId})
        onNewPlaylistRequested: newPlaylistDialog.openForList({albumId: root.albumId})
    }
    FavoriteMenuItem {
        item: root.album
    }
    OfflineMenuItem {
        kind: Offline.Album
        itemId: root.albumId
        itemName: root.album ? root.album.name : ""
    }
    QQC2.MenuItem {
        objectName: "saveToDownloadsMenuItem"
        icon.name: "download"
        text: i18nc("@action:inmenu", "Save to Downloads")
        enabled: root.albumId.length > 0 && !Backend.offlineMode.offline
        onTriggered: Offline.exportToDownloads(Offline.Album, root.albumId)

        QQC2.ToolTip.text: i18nc("@info:tooltip", "Not available in offline mode")
        QQC2.ToolTip.visible: hovered && !enabled && Backend.offlineMode.offline
        QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
    }
}
