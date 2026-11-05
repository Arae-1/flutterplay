// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import Aero
import local.arae.araeplay.app

/// A grid of albums. The properties filter the albums, for example the albums of one artist.
AppPage {
    id: root

    property string artistId
    property string genre
    property bool starredOnly: false

    title: i18nc("@title", "Albums")

    // The buttons play the songs of an artist or a genre, in the order of their albums.
    barContent: PlayButtons {
        visible: root.artistId.length > 0 || root.genre.length > 0
        list: ({
                artistId: root.artistId,
                genre: root.genre,
                sort: "album"
            })
    }

    AlbumGrid {
        anchors.fill: parent
        artistId: root.artistId
        genre: root.genre
        starredOnly: root.starredOnly
        sort: root.artistId.length > 0 ? "year" : "name"
        onAlbumActivated: (albumId, albumName) => root.shell.pushPage("SongsPage", {
            albumId: albumId,
            title: albumName
        })
    }
}
