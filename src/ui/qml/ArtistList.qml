// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

ListView {
    id: root

    /// The width without the scroll bar. The scroll bar covers the right edge of the view.
    readonly property real contentAreaWidth: width - (QQC2.ScrollBar.vertical.visible ? QQC2.ScrollBar.vertical.width : 0)

    property bool starredOnly: false
    /// The sort order. An empty field gives the default order.
    property sortSpec sort

    signal artistActivated(string artistId, string artistName)

    clip: true
    keyNavigationEnabled: true
    activeFocusOnTab: true
    reuseItems: true

    model: LibraryModel {
        id: artists
        library: Backend.library
        entity: "artist"
        playableOnly: Backend.offlineMode.offline
        starredOnly: root.starredOnly
        sort: root.sort
    }

    ScrollMemory {
        view: root
        key: `artists|${root.starredOnly}`
    }

    NewPlaylistDialog {
        id: newPlaylistDialog
    }

    PlayMenu {
        id: menu

        objectName: "artistMenu"

        property string artistId
        /// The artist as a value, for the favorite item.
        property var artist

        // The songs of an artist play in the order of their albums.
        onPlayRequested: Player.play({artistId: artistId, sort: "album"})
        onShufflePlayRequested: Player.shufflePlay({artistId: artistId})
        onPlayNextRequested: Player.playNext({artistId: artistId, sort: "album"})
        onAddToQueueRequested: Player.addToQueue({artistId: artistId, sort: "album"})

        PlaySimilarMenuItem {
            itemId: menu.artistId
        }

        QQC2.MenuSeparator {}
        AddToPlaylistMenu {
            list: ({artistId: menu.artistId, sort: "album"})
            onNewPlaylistRequested: newPlaylistDialog.openForList({artistId: menu.artistId, sort: "album"})
        }
        FavoriteMenuItem {
            item: menu.artist
        }
    }

    delegate: QQC2.ItemDelegate {
        id: delegate

        required property int index
        required property string id
        required property string name
        required property int albumCount
        required property string coverArtId

        width: root.contentAreaWidth
        highlighted: ListView.isCurrentItem && root.activeFocus
        onClicked: {
            root.currentIndex = index;
            root.artistActivated(id, name);
        }
        Keys.onMenuPressed: {
            menu.artistId = id;
            menu.artist = artists.item(index);
            menu.popup();
        }

        TapHandler {
            acceptedButtons: Qt.RightButton
            onTapped: {
                root.currentIndex = delegate.index;
                menu.artistId = delegate.id;
                menu.artist = artists.item(delegate.index);
                menu.popup();
            }
        }

        contentItem: RowLayout {
            spacing: Kirigami.Units.largeSpacing

            ArtistImage {
                implicitWidth: Kirigami.Units.gridUnit * 2.5
                artistName: delegate.name
                artistCoverArtId: delegate.coverArtId
            }
            QQC2.Label {
                Layout.fillWidth: true
                text: delegate.name
                elide: Text.ElideRight
            }
            QQC2.Label {
                text: i18ncp("@info number of albums", "%1 album", "%1 albums", delegate.albumCount)
                opacity: 0.7
            }
        }
    }

    Kirigami.PlaceholderMessage {
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.gridUnit * 4
        visible: artists.totalCount === 0
        text: Backend.offlineMode.offline ? i18nc("@info:placeholder", "No artists are available offline") : i18nc("@info:placeholder", "No artists")
    }

    QQC2.ScrollBar.vertical: QQC2.ScrollBar {}
}
