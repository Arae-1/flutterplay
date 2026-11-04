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

    title: i18nc("@title", "Albums")
    padding: 0
    actions: RefreshAction {}

    AlbumGrid {
        anchors.fill: parent
        artistId: root.artistId
        genre: root.genre
        starredOnly: root.starredOnly
        sort: root.artistId.length > 0 ? "year" : "name"
        onAlbumActivated: (albumId, albumName) => applicationWindow().pageStack.push(applicationWindow().pageComponent("SongsPage"), {
            albumId: albumId,
            title: albumName
        })
    }
}
