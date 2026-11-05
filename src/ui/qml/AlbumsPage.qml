// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

/// A grid of albums. The properties filter the albums, for example the albums of one artist.
Kirigami.Page {
    id: root

    property string artistId
    property string genre
    property bool starredOnly: false
    readonly property var songList: ({
            artistId: artistId,
            genre: genre,
            sort: "album"
        })

    title: i18nc("@title", "Albums")
    padding: 0
    // The actions play the songs of an artist or a genre, in the order of their albums.
    actions: [
        PlayAction {
            visible: root.artistId.length > 0 || root.genre.length > 0
            mode: PlayAction.Mode.Play
            list: root.songList
        },
        PlayAction {
            visible: root.artistId.length > 0 || root.genre.length > 0
            mode: PlayAction.Mode.ShufflePlay
            list: root.songList
        },
        PlayAction {
            visible: root.artistId.length > 0 || root.genre.length > 0
            mode: PlayAction.Mode.PlayNext
            list: root.songList
        },
        PlayAction {
            visible: root.artistId.length > 0 || root.genre.length > 0
            mode: PlayAction.Mode.AddToQueue
            list: root.songList
        },
        RefreshAction {}
    ]

    AlbumGrid {
        anchors.fill: parent
        artistId: root.artistId
        genre: root.genre
        starredOnly: root.starredOnly
        sort: root.artistId.length > 0 ? "year" : "name"
        onAlbumActivated: (albumId, albumName) => applicationWindow().pushPage("SongsPage", {
            albumId: albumId,
            title: albumName
        })
    }
}
