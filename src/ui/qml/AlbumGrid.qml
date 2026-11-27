// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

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

    AlbumMenu {
        id: menu
    }

    delegate: AlbumTile {
        id: delegate

        required property int index
        required property string id
        required property string name
        required property string artistId
        required property string artistName
        required property string coverArtId
        required property int year

        albumId: id
        albumName: name
        albumArtistId: artistId
        albumArtistName: artistName
        albumCoverArtId: coverArtId
        albumYear: year
        pageArtistId: root.artistId
        width: root.cellWidth
        height: root.cellHeight
        highlighted: GridView.isCurrentItem && root.activeFocus
        onClicked: {
            root.currentIndex = index;
            root.albumActivated(id, name);
        }
        onMenuRequested: {
            root.currentIndex = index;
            menu.openFor(albums.item(index));
        }
    }

    Kirigami.PlaceholderMessage {
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.gridUnit * 4
        visible: albums.totalCount === 0
        text: Backend.offlineMode.offline ? i18nc("@info:placeholder", "No albums are available offline") : i18nc("@info:placeholder", "No albums")
    }

    QQC2.ScrollBar.vertical: QQC2.ScrollBar {}
}
