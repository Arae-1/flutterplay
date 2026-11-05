// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import local.arae.araeplay.app

AppPage {
    id: root

    title: i18nc("@title", "Playlists")

    PlaylistList {
        anchors.fill: parent
        onPlaylistActivated: (playlistId, playlistName) => root.shell.pushPage("SongsPage", {
            playlistId: playlistId,
            title: playlistName
        })
    }
}
