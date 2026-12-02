// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The module of the side panel with the song that plays: a large cover, the names, and the details of the file.
PanelModule {
    moduleId: "nowplaying"
    title: i18nc("@title:tab side panel", "Now playing")
    iconName: "media-album-cover"
    component: Item {
        id: view

        readonly property bool hasSong: Player.controller.hasSong
        readonly property var song: Player.controller.currentSong

        QQC2.ScrollView {
            id: scroll

            anchors.fill: parent
            visible: view.hasSong
            // The content always leaves room for the vertical scroll bar. The style takes this room from "availableWidth"
            // only while the bar is visible, and the bar is visible only while the content is taller than the view.
            // The height of the content depends on its width (the cover is square). With "availableWidth" the width
            // and the bar would depend on each other, and near one height the layout would change at every frame.
            contentWidth: width - QQC2.ScrollBar.vertical.width

            ColumnLayout {
                objectName: "nowPlayingColumn"
                width: parent.width
                spacing: Kirigami.Units.largeSpacing

                CoverArt {
                    Layout.fillWidth: true
                    Layout.margins: Kirigami.Units.largeSpacing
                    Layout.preferredHeight: width - 2 * Kirigami.Units.largeSpacing
                    coverArtId: view.hasSong ? view.song.coverArtKey : ""
                }
                VisualiserView {
                    objectName: "nowPlayingVisualiser"
                    visible: Visualiser.enabled && Visualiser.showInNowPlaying
                    Layout.fillWidth: true
                    Layout.leftMargin: Kirigami.Units.largeSpacing
                    Layout.rightMargin: Kirigami.Units.largeSpacing
                    Layout.preferredHeight: Math.min(Math.max(Visualiser.stripHeight, Kirigami.Units.gridUnit * 2.5), Kirigami.Units.gridUnit * 5)
                    interactive: true
                }
                // The names are links. A song of a group has no ids until the library or the server has given them.
                NameLink {
                    objectName: "moduleTitle"
                    Layout.fillWidth: true
                    Layout.leftMargin: Kirigami.Units.largeSpacing
                    Layout.rightMargin: Kirigami.Units.largeSpacing
                    font.pointSize: Kirigami.Theme.defaultFont.pointSize * 1.2
                    font.weight: Font.DemiBold
                    wrapMode: Text.Wrap
                    text: view.hasSong ? view.song.title : ""
                    albumId: view.hasSong ? Player.currentLinks.albumId : ""
                    songId: view.hasSong ? view.song.id : ""
                    pageTitle: view.hasSong ? view.song.albumName : ""
                }
                NameLink {
                    objectName: "moduleArtist"
                    Layout.fillWidth: true
                    Layout.leftMargin: Kirigami.Units.largeSpacing
                    Layout.rightMargin: Kirigami.Units.largeSpacing
                    wrapMode: Text.Wrap
                    text: view.hasSong ? view.song.artistName : ""
                    artistId: Player.currentLinks.artistId
                }
                NameLink {
                    objectName: "moduleAlbum"
                    Layout.fillWidth: true
                    Layout.leftMargin: Kirigami.Units.largeSpacing
                    Layout.rightMargin: Kirigami.Units.largeSpacing
                    wrapMode: Text.Wrap
                    opacity: 0.7
                    text: view.hasSong ? view.song.albumName : ""
                    albumId: Player.currentLinks.albumId
                }
                // A flow, because the panel can be narrower than the heart and the stars side by side.
                Flow {
                    visible: view.hasSong && !view.song.radio
                    Layout.fillWidth: true
                    Layout.leftMargin: Kirigami.Units.largeSpacing
                    Layout.rightMargin: Kirigami.Units.largeSpacing
                    spacing: Kirigami.Units.largeSpacing

                    FavoriteButton {
                        objectName: "moduleFavoriteButton"
                        enabled: view.hasSong && !view.song.radio
                        item: view.song
                        starred: view.hasSong && view.song.starred
                    }
                    StarRating {
                        enabled: view.hasSong && !view.song.radio
                        song: view.song
                        rating: view.hasSong ? view.song.rating : 0
                    }
                }
                Kirigami.FormLayout {
                    Layout.fillWidth: true
                    Layout.leftMargin: Kirigami.Units.largeSpacing
                    Layout.rightMargin: Kirigami.Units.largeSpacing

                    QQC2.Label {
                        objectName: "streamSourceRow"
                        Kirigami.FormData.label: i18nc("@label stream sent by the server", "Source:")
                        visible: text.length > 0
                        text: view.hasSong ? StreamFormat.source(view.song) : ""
                    }
                    QQC2.Label {
                        objectName: "streamPlayingRow"
                        Kirigami.FormData.label: i18nc("@label stream that plays now", "Playing:")
                        visible: text.length > 0
                        text: StreamFormat.playing(Player.controller.streamInfo)

                        HoverHandler {
                            id: playingHover
                        }
                        QQC2.ToolTip.visible: playingHover.hovered
                        QQC2.ToolTip.text: i18nc("@info:tooltip", "The stream that the player receives now. A lower bit rate than the source means that the server converts the song.")
                        QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                    }
                    QQC2.Label {
                        Kirigami.FormData.label: i18nc("@label year of the album", "Year:")
                        visible: view.hasSong && view.song.year > 0
                        text: view.hasSong ? view.song.year : ""
                    }
                    QQC2.Label {
                        Kirigami.FormData.label: i18nc("@label music genre", "Genre:")
                        visible: text.length > 0
                        text: view.hasSong ? view.song.genre : ""
                    }
                }
            }
        }

        Kirigami.PlaceholderMessage {
            anchors.centerIn: parent
            width: parent.width - Kirigami.Units.gridUnit * 4
            visible: !view.hasSong
            text: i18nc("@info:placeholder", "Nothing is playing")
        }
    }
}
