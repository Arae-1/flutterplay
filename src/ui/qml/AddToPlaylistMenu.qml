// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import local.arae.flutterplay.app

/// A submenu that adds a song or a list of songs to a playlist.
QQC2.Menu {
    id: root

    property var song
    property var list
    readonly property bool isRadio: root.song !== undefined && root.song !== null && root.song.radio === true

    objectName: "addToPlaylistMenu"
    title: i18nc("@title:menu", "Add to playlist")
    // A playlist is on the server.
    enabled: !Backend.offlineMode.offline && !isRadio

    signal newPlaylistRequested()

    QQC2.MenuItem {
        objectName: "addToNewPlaylistItem"
        icon.name: "list-add"
        text: i18nc("@action:inmenu", "New playlist…")
        onTriggered: root.newPlaylistRequested()
    }

    QQC2.MenuSeparator {
        visible: Playlists.ownedCount > 0
    }

    Repeater {
        model: Playlists.ownedPlaylists

        QQC2.MenuItem {
            required property var modelData

            objectName: "addToPlaylist_" + modelData.id
            text: modelData.name
            onTriggered: {
                if (root.song !== undefined) {
                    Playlists.addSong(modelData.id, root.song);
                } else {
                    Playlists.addList(modelData.id, root.list);
                }
            }
        }
    }
}
