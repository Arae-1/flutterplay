// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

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
    header: SortBar {
        sortState: albumSort
    }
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
        Kirigami.Action {
            objectName: "playSimilarAction"
            visible: root.artistId.length > 0
            icon.name: "radio"
            text: i18nc("@action:button", "Play similar")
            enabled: !Backend.offlineMode.offline
            tooltip: enabled ? "" : i18nc("@info:tooltip", "Not available in offline mode")
            onTriggered: Player.playSimilar(root.artistId)
        },
        RefreshAction {}
    ]

    SortState {
        id: albumSort

        context: root.artistId.length > 0 ? "artistAlbums" : "albums"
    }

    AlbumGrid {
        id: grid

        anchors.fill: parent
        // The page of an artist starts with the image of the artist.
        header: root.artistId.length > 0 ? artistHeader : null
        artistId: root.artistId
        genre: root.genre
        starredOnly: root.starredOnly
        sort: albumSort.sort
        onAlbumActivated: (albumId, albumName) => Navigation.open("", albumId, "", albumName)
    }

    Component {
        id: artistHeader

        Item {
            width: grid.contentAreaWidth
            height: column.implicitHeight + Kirigami.Units.largeSpacing * 2

            ColumnLayout {
                id: column

                x: Kirigami.Units.largeSpacing
                y: Kirigami.Units.largeSpacing
                width: parent.width - Kirigami.Units.largeSpacing * 2
                spacing: Kirigami.Units.largeSpacing

                ArtistHeader {
                    Layout.fillWidth: true
                    artistId: root.artistId
                    artistName: root.title
                    fallbackCoverArtId: artistInfoSection.source.externalCoverId
                }
                ArtistInfoSection {
                    id: artistInfoSection

                    Layout.fillWidth: true
                    artistId: root.artistId
                }
            }
        }
    }
}
