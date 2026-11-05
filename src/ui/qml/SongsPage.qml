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
    readonly property bool limited: albumId.length > 0 || playlistId.length > 0 || genre.length > 0
    readonly property var songList: ({
            albumId: albumId,
            playlistId: playlistId,
            genre: genre
        })

    title: i18nc("@title", "Songs")
    padding: 0
    // Play, play next, and add are for a list with a limit. The list of all songs is too long for the queue.
    actions: [
        PlayAction {
            visible: root.limited
            mode: PlayAction.Mode.Play
            list: root.songList
        },
        // The random order is for every list. The list of all songs gives a random sample.
        PlayAction {
            mode: PlayAction.Mode.ShufflePlay
            list: root.songList
        },
        PlayAction {
            visible: root.limited
            mode: PlayAction.Mode.PlayNext
            list: root.songList
        },
        PlayAction {
            visible: root.limited
            mode: PlayAction.Mode.AddToQueue
            list: root.songList
        },
        RefreshAction {}
    ]

    SongList {
        anchors.fill: parent
        albumId: root.albumId
        playlistId: root.playlistId
        genre: root.genre
        showAlbum: root.albumId.length === 0
    }
}
