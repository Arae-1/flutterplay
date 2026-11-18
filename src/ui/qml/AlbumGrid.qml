// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

/// The albums of the library as a grid of covers. The properties filter the albums.
GridView {
    id: root

    objectName: "albumGrid"

    property string artistId
    property string genre
    property bool starredOnly: false
    /// The sort order. An empty field gives the default order.
    property sortSpec sort

    /// The width without the scroll bar. The scroll bar covers the right edge of the view.
    readonly property real contentAreaWidth: width - (QQC2.ScrollBar.vertical.visible ? QQC2.ScrollBar.vertical.width : 0)
    readonly property int columns: Math.max(1, Math.floor(contentAreaWidth / (Kirigami.Units.gridUnit * 10)))

    signal albumActivated(string albumId, string albumName)

    cellWidth: Math.floor(contentAreaWidth / columns)
    cellHeight: cellWidth + Kirigami.Units.gridUnit * 3
    clip: true
    keyNavigationEnabled: true
    activeFocusOnTab: true
    reuseItems: true

    model: LibraryModel {
        id: albums
        library: Backend.library
        entity: "album"
        playableOnly: Backend.offlineMode.offline
        sort: root.sort
        artistId: root.artistId
        genre: root.genre
        starredOnly: root.starredOnly
    }

    // One notch of the wheel moves the grid by half a row of covers at the default setting of 3 lines.
    WheelScroll {
        target: root
        lineHeight: root.cellHeight / 6
    }

    ScrollMemory {
        view: root
        key: `albums|${root.artistId}|${root.genre}|${root.starredOnly}`
    }

    NewPlaylistDialog {
        id: newPlaylistDialog
    }

    PlayMenu {
        id: menu

        objectName: "albumMenu"

        property string albumId
        /// The album as a value, for the favorite item.
        property var album

        onPlayRequested: Player.play({albumId: albumId})
        onShufflePlayRequested: Player.shufflePlay({albumId: albumId})
        onPlayNextRequested: Player.playNext({albumId: albumId})
        onAddToQueueRequested: Player.addToQueue({albumId: albumId})

        QQC2.MenuSeparator {}
        AddToPlaylistMenu {
            list: ({albumId: menu.albumId})
            onNewPlaylistRequested: newPlaylistDialog.openForList({albumId: menu.albumId})
        }
        FavoriteMenuItem {
            item: menu.album
        }
        OfflineMenuItem {
            kind: Offline.Album
            itemId: menu.albumId
            itemName: menu.album ? menu.album.name : ""
        }
    }

    delegate: QQC2.ItemDelegate {
        id: delegate

        required property int index
        required property string id
        required property string name
        required property string artistId
        required property string artistName
        required property string coverArtId
        required property int year

        width: root.cellWidth
        height: root.cellHeight
        highlighted: GridView.isCurrentItem && root.activeFocus
        onClicked: {
            root.currentIndex = index;
            root.albumActivated(id, name);
        }
        Keys.onMenuPressed: {
            menu.albumId = id;
            menu.album = albums.item(index);
            menu.popup();
        }

        TapHandler {
            acceptedButtons: Qt.RightButton
            onTapped: {
                root.currentIndex = delegate.index;
                menu.albumId = delegate.id;
                menu.album = albums.item(delegate.index);
                menu.popup();
            }
        }

        contentItem: ColumnLayout {
            spacing: Kirigami.Units.smallSpacing

            CoverArt {
                Layout.fillWidth: true
                Layout.preferredHeight: width
                coverArtId: delegate.coverArtId

                OfflineBadge {
                    iconObjectName: "albumOfflineIcon"
                    itemState: Offline.revision >= 0 ? Offline.albumState(delegate.id) : Offline.NotPinned
                }
            }
            QQC2.Label {
                Layout.fillWidth: true
                text: delegate.name
                elide: Text.ElideRight
                font.weight: Font.DemiBold
            }
            // The tile opens the page of the album. The artist is a link, except on the page of that artist.
            NameLink {
                objectName: "albumArtistLink"
                Layout.fillWidth: true
                text: delegate.artistName
                artistId: delegate.artistId !== root.artistId ? delegate.artistId : ""
                opacity: 0.7
            }
        }

        QQC2.ToolTip.text: delegate.year > 0 ? i18nc("@info:tooltip album name, artist, year", "%1 — %2 (%3)", name, artistName, year) : i18nc("@info:tooltip album name, artist", "%1 — %2", name, artistName)
        QQC2.ToolTip.visible: hovered
        QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
    }

    Kirigami.PlaceholderMessage {
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.gridUnit * 4
        visible: albums.totalCount === 0
        text: Backend.offlineMode.offline ? i18nc("@info:placeholder", "No albums are available offline") : i18nc("@info:placeholder", "No albums")
    }

    QQC2.ScrollBar.vertical: QQC2.ScrollBar {}
}
