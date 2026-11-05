// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

/// The result of a search on the server: artists, albums, and songs, each in a section.
Kirigami.ScrollablePage {
    id: root

    readonly property bool empty: Search.artists.length === 0 && Search.albums.length === 0 && Search.songs.length === 0

    title: Search.query.length > 0 ? i18nc("@title %1 is the text of the search", "Search: %1", Search.query) : i18nc("@title", "Search")
    padding: 0

    PlayMenu {
        id: menu

        property var song

        onPlayRequested: Player.playSong(song)
        onPlayNextRequested: Player.playSongNext(song)
        onAddToQueueRequested: Player.addSongToQueue(song)
    }

    ColumnLayout {
        spacing: 0

        Kirigami.PlaceholderMessage {
            Layout.fillWidth: true
            Layout.margins: Kirigami.Units.gridUnit * 2
            visible: Search.state === Search.Idle || (Search.state === Search.Done && root.empty)
            text: Search.state === Search.Idle ? i18nc("@info:placeholder", "Type in the search field to find music") : i18nc("@info:placeholder", "No results")
            icon.name: "edit-find"
        }

        Kirigami.InlineMessage {
            Layout.fillWidth: true
            type: Kirigami.MessageType.Error
            visible: Search.state === Search.Failed
            text: Search.errorMessage
        }

        QQC2.BusyIndicator {
            Layout.alignment: Qt.AlignHCenter
            visible: Search.state === Search.Searching && root.empty
            running: visible
        }

        Kirigami.ListSectionHeader {
            Layout.fillWidth: true
            visible: Search.artists.length > 0
            label: i18nc("@title:group", "Artists")
        }
        Repeater {
            model: Search.artists

            delegate: QQC2.ItemDelegate {
                id: artistDelegate

                required property var modelData

                Layout.fillWidth: true
                onClicked: applicationWindow().pushPage("AlbumsPage", {
                    artistId: modelData.id,
                    title: modelData.name
                })

                contentItem: RowLayout {
                    spacing: Kirigami.Units.largeSpacing

                    CoverArt {
                        implicitWidth: Kirigami.Units.gridUnit * 2.5
                        coverArtId: artistDelegate.modelData.coverArtId
                        fallbackIcon: "view-media-artist"
                    }
                    QQC2.Label {
                        Layout.fillWidth: true
                        text: artistDelegate.modelData.name
                        elide: Text.ElideRight
                    }
                    QQC2.Label {
                        text: i18ncp("@info number of albums", "%1 album", "%1 albums", artistDelegate.modelData.albumCount)
                        opacity: 0.7
                    }
                }
            }
        }

        Kirigami.ListSectionHeader {
            Layout.fillWidth: true
            visible: Search.albums.length > 0
            label: i18nc("@title:group", "Albums")
        }
        Repeater {
            model: Search.albums

            delegate: QQC2.ItemDelegate {
                id: albumDelegate

                required property var modelData

                Layout.fillWidth: true
                onClicked: applicationWindow().pushPage("SongsPage", {
                    albumId: modelData.id,
                    title: modelData.name
                })

                contentItem: RowLayout {
                    spacing: Kirigami.Units.largeSpacing

                    CoverArt {
                        implicitWidth: Kirigami.Units.gridUnit * 2.5
                        coverArtId: albumDelegate.modelData.coverArtId
                    }
                    QQC2.Label {
                        Layout.fillWidth: true
                        Layout.preferredWidth: 3
                        text: albumDelegate.modelData.name
                        elide: Text.ElideRight
                    }
                    QQC2.Label {
                        Layout.fillWidth: true
                        Layout.preferredWidth: 2
                        text: albumDelegate.modelData.artistName
                        elide: Text.ElideRight
                        opacity: 0.7
                    }
                    QQC2.Label {
                        text: albumDelegate.modelData.year > 0 ? albumDelegate.modelData.year : ""
                        opacity: 0.7
                    }
                }
            }
        }

        Kirigami.ListSectionHeader {
            Layout.fillWidth: true
            visible: Search.songs.length > 0
            label: i18nc("@title:group", "Songs")
        }
        Repeater {
            model: Search.songs

            delegate: QQC2.ItemDelegate {
                id: songDelegate

                required property var modelData

                Layout.fillWidth: true
                // A click plays the song. The menu puts it into the queue instead.
                onClicked: Player.playSong(modelData)
                Keys.onMenuPressed: {
                    menu.song = modelData;
                    menu.popup();
                }

                TapHandler {
                    acceptedButtons: Qt.RightButton
                    onTapped: {
                        menu.song = songDelegate.modelData;
                        menu.popup();
                    }
                }

                contentItem: RowLayout {
                    spacing: Kirigami.Units.largeSpacing

                    CoverArt {
                        implicitWidth: Kirigami.Units.gridUnit * 2.5
                        coverArtId: songDelegate.modelData.coverArtId
                    }
                    QQC2.Label {
                        Layout.fillWidth: true
                        Layout.preferredWidth: 3
                        text: songDelegate.modelData.title
                        elide: Text.ElideRight
                    }
                    QQC2.Label {
                        Layout.fillWidth: true
                        Layout.preferredWidth: 2
                        text: i18nc("@item artist and album", "%1 — %2", songDelegate.modelData.artistName, songDelegate.modelData.albumName)
                        elide: Text.ElideRight
                        opacity: 0.7
                    }
                    QQC2.Label {
                        text: Backend.formatDuration(songDelegate.modelData.durationMs)
                        opacity: 0.7
                    }
                }
            }
        }
    }
}
