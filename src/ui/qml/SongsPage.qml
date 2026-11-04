// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

/// A list of songs. The properties select the songs: one album, one playlist, one genre, or all.
Kirigami.Page {
    id: root

    property string albumId
    property string playlistId
    property string genre

    title: i18nc("@title", "Songs")
    padding: 0
    actions: RefreshAction {}

    SongList {
        anchors.fill: parent
        albumId: root.albumId
        playlistId: root.playlistId
        genre: root.genre
        showAlbum: root.albumId.length === 0
    }
}
