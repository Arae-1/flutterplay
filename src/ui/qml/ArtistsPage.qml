// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import local.arae.araeplay.app

AppPage {
    id: root

    title: i18nc("@title", "Artists")

    ArtistList {
        anchors.fill: parent
        onArtistActivated: (artistId, artistName) => root.shell.pushPage("AlbumsPage", {
            artistId: artistId,
            title: artistName
        })
    }
}
