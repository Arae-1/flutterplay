// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

Kirigami.Page {
    title: i18nc("@title", "Favorites")
    padding: 0
    actions: RefreshAction {}

    header: QQC2.TabBar {
        id: tabs
        QQC2.TabButton {
            text: i18nc("@title:tab", "Albums")
        }
        QQC2.TabButton {
            text: i18nc("@title:tab", "Artists")
        }
        QQC2.TabButton {
            text: i18nc("@title:tab", "Songs")
        }
    }

    StackLayout {
        anchors.fill: parent
        currentIndex: tabs.currentIndex

        AlbumGrid {
            starredOnly: true
            onAlbumActivated: (albumId, albumName) => applicationWindow().pageStack.push(applicationWindow().pageComponent("SongsPage"), {
                albumId: albumId,
                title: albumName
            })
        }
        ArtistList {
            starredOnly: true
            onArtistActivated: (artistId, artistName) => applicationWindow().pageStack.push(applicationWindow().pageComponent("AlbumsPage"), {
                artistId: artistId,
                title: artistName
            })
        }
        SongList {
            starredOnly: true
        }
    }
}
