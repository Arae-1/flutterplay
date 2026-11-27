// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

Kirigami.Page {
    title: i18nc("@title", "Favorites")
    padding: 0
    actions: RefreshAction {}

    header: ColumnLayout {
        spacing: 0

        QQC2.TabBar {
            id: tabs

            objectName: "favoritesTabs"
            Layout.fillWidth: true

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
        // The control shows the order of the list of the tab that is open.
        SortBar {
            Layout.fillWidth: true
            sortState: [albumSort, artistSort, songSort][tabs.currentIndex]
        }
    }

    SortState {
        id: albumSort

        context: "albums"
    }

    SortState {
        id: artistSort

        context: "artists"
    }

    SortState {
        id: songSort

        context: "songs"
    }

    StackLayout {
        anchors.fill: parent
        currentIndex: tabs.currentIndex

        AlbumGrid {
            starredOnly: true
            sort: albumSort.sort
            onAlbumActivated: (albumId, albumName) => Navigation.open("", albumId, "", albumName)
        }
        ArtistList {
            starredOnly: true
            sort: artistSort.sort
            onArtistActivated: (artistId, artistName) => Navigation.open(artistId, "", "", artistName)
        }
        SongList {
            starredOnly: true
            sort: songSort.sort
        }
    }
}
