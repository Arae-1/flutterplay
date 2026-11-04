// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

Kirigami.Page {
    title: i18nc("@title", "Artists")
    padding: 0
    actions: RefreshAction {}

    ArtistList {
        anchors.fill: parent
        onArtistActivated: (artistId, artistName) => applicationWindow().pageStack.push(applicationWindow().pageComponent("AlbumsPage"), {
            artistId: artistId,
            title: artistName
        })
    }
}
