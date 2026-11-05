// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import Aero
import local.arae.araeplay.app

ListView {
    id: root

    /// The width without the scroll bar. The scroll bar covers the right edge of the view.
    readonly property real contentAreaWidth: width - (QQC2.ScrollBar.vertical.visible ? QQC2.ScrollBar.vertical.width : 0)

    property bool starredOnly: false

    signal artistActivated(string artistId, string artistName)

    clip: true
    keyNavigationEnabled: true
    activeFocusOnTab: true
    reuseItems: true

    model: LibraryModel {
        id: artists
        library: Backend.library
        entity: "artist"
        starredOnly: root.starredOnly
    }

    PlayMenu {
        id: menu

        property string artistId

        // The songs of an artist play in the order of their albums.
        onPlayRequested: Player.play({artistId: artistId, sort: "album"})
        onPlayNextRequested: Player.playNext({artistId: artistId, sort: "album"})
        onAddToQueueRequested: Player.addToQueue({artistId: artistId, sort: "album"})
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
            menu.popup();
        }

        TapHandler {
            acceptedButtons: Qt.RightButton
            onTapped: {
                root.currentIndex = delegate.index;
                menu.artistId = delegate.id;
                menu.popup();
            }
        }

        contentItem: RowLayout {
            spacing: Theme.spacingLarge

            CoverArt {
                implicitWidth: Theme.coverSmall
                coverArtId: delegate.coverArtId
                fallbackIcon: "view-media-artist"
            }
            QQC2.Label {
                Layout.fillWidth: true
                text: delegate.name
                elide: Text.ElideRight
            }
            QQC2.Label {
                text: i18ncp("@info number of albums", "%1 album", "%1 albums", delegate.albumCount)
                color: Theme.textMuted
            }
        }
    }

    Placeholder {
        anchors.centerIn: parent
        width: parent.width - Theme.sidebarWidth
        visible: artists.totalCount === 0
        text: i18nc("@info:placeholder", "No artists")
    }

    QQC2.ScrollBar.vertical: QQC2.ScrollBar {}
}
