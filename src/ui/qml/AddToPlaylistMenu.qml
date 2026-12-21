// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import local.arae.flutterplay.app

/// A submenu that adds a song or a list of songs to a playlist.
QQC2.Menu {
    id: root

    property var song
    property var songIds: []
    property var list
    property string listKind: ""
    property var listIds: []
    readonly property bool isRadio: root.song !== undefined && root.song !== null && root.song.radio === true
    readonly property var editablePlaylists: Playlists.ownedPlaylists.filter(p => p.isSmart !== true)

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
        visible: root.editablePlaylists.length > 0
    }

    Repeater {
        model: root.editablePlaylists

        QQC2.MenuItem {
            required property var modelData

            objectName: "addToPlaylist_" + modelData.id
            text: modelData.name
            onTriggered: {
                if (root.song !== undefined && root.song !== null) {
                    Playlists.addSong(modelData.id, root.song);
                } else if (root.songIds.length > 0) {
                    Playlists.addSongs(modelData.id, root.songIds);
                } else if (root.listKind.length > 0 && root.listIds.length > 0) {
                    Playlists.addLists(modelData.id, root.listKind, root.listIds);
                } else {
                    Playlists.addList(modelData.id, root.list);
                }
            }
        }
    }
}
