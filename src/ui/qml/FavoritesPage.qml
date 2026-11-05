// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import Aero
import local.arae.araeplay.app

AppPage {
    id: root

    title: i18nc("@title", "Favorites")

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        QQC2.TabBar {
            id: tabs
            Layout.fillWidth: false
            Layout.margins: Theme.spacingSmall
            Layout.bottomMargin: 0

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
            Layout.fillWidth: true
            Layout.fillHeight: true
            currentIndex: tabs.currentIndex

            AlbumGrid {
                starredOnly: true
                onAlbumActivated: (albumId, albumName) => root.shell.pushPage("SongsPage", {
                    albumId: albumId,
                    title: albumName
                })
            }
            ArtistList {
                starredOnly: true
                onArtistActivated: (artistId, artistName) => root.shell.pushPage("AlbumsPage", {
                    artistId: artistId,
                    title: artistName
                })
            }
            SongList {
                starredOnly: true
            }
        }
    }
}
