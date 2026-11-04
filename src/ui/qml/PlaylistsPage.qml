// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

Kirigami.Page {
    title: i18nc("@title", "Playlists")
    padding: 0
    actions: RefreshAction {}

    PlaylistList {
        anchors.fill: parent
        onPlaylistActivated: (playlistId, playlistName) => applicationWindow().pageStack.push(applicationWindow().pageComponent("SongsPage"), {
            playlistId: playlistId,
            title: playlistName
        })
    }
}
