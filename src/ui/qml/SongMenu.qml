// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The menu of a song row in every list of songs. "Play next" and "Add to queue" act on the song.
/// "Play" depends on the list, so the list reacts to playRequested(). A list can add more items.
PlayMenu {
    id: root

    objectName: "songMenu"

    /// The song of the row that the menu is for, as a Song value.
    property var song
    /// The row of the song in its list.
    property int row: -1
    /// The item "Available offline" shows. A song of a group has no library data, so the queue hides the item in a group.
    property bool offlineItemVisible: true

    /// Open the menu for the song in a row.
    function openFor(song: var, row: int): void {
        root.song = song;
        root.row = row;
        popup();
    }

    canShuffle: false

    onPlayNextRequested: Player.playSongNext(song)
    onAddToQueueRequested: Player.addSongToQueue(song)

    NewPlaylistDialog {
        id: newPlaylistDialog
    }

    PlaySimilarMenuItem {
        itemId: root.song ? root.song.id : ""
        song: root.song
    }

    QQC2.MenuSeparator {}
    AddToPlaylistMenu {
        song: root.song
        onNewPlaylistRequested: newPlaylistDialog.openForSong(root.song)
    }
    FavoriteMenuItem {
        objectName: "favoriteMenuItem"
        item: root.song
    }
    QQC2.Menu {
        objectName: "ratingMenu"
        title: i18nc("@title:menu rating of a song", "Rating")
        enabled: root.song !== undefined && root.song !== null && root.song.radio !== true

        Repeater {
            model: [5, 4, 3, 2, 1]

            ModeMenuItem {
                required property int modelData

                objectName: "ratingMenuItem" + modelData
                active: root.song !== undefined && root.song.rating === modelData
                text: i18ncp("@action:inmenu", "%1 star", "%1 stars", modelData)
                onActivated: Annotations.setRating(root.song, modelData)
            }
        }
        QQC2.MenuSeparator {}
        QQC2.MenuItem {
            enabled: root.song !== undefined && root.song.rating > 0
            text: i18nc("@action:inmenu", "No rating")
            onTriggered: Annotations.setRating(root.song, 0)
        }
    }
    OfflineMenuItem {
        visible: root.offlineItemVisible && !(root.song !== undefined && root.song !== null && root.song.radio === true)
        kind: Offline.Song
        itemId: root.song ? root.song.id : ""
        itemName: root.song ? root.song.title : ""
    }
    QQC2.MenuItem {
        objectName: "saveToDownloadsMenuItem"
        visible: !(root.song !== undefined && root.song !== null && root.song.radio === true)
        icon.name: "download"
        text: i18nc("@action:inmenu", "Save to Downloads")
        enabled: root.song !== undefined && root.song !== null && root.song.id.length > 0 && !Backend.offlineMode.offline
        onTriggered: Offline.exportToDownloads(Offline.Song, root.song.id)

        QQC2.ToolTip.text: i18nc("@info:tooltip", "Not available in offline mode")
        QQC2.ToolTip.visible: hovered && !enabled && Backend.offlineMode.offline
        QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
    }
}
