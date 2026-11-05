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

    signal playlistActivated(string playlistId, string playlistName)

    clip: true
    keyNavigationEnabled: true
    activeFocusOnTab: true
    reuseItems: true

    model: LibraryModel {
        id: playlists
        library: Backend.library
        entity: "playlist"
    }

    PlayMenu {
        id: menu

        property string playlistId

        onPlayRequested: Player.play({playlistId: playlistId})
        onPlayNextRequested: Player.playNext({playlistId: playlistId})
        onAddToQueueRequested: Player.addToQueue({playlistId: playlistId})
    }

    delegate: QQC2.ItemDelegate {
        id: delegate

        required property int index
        required property string id
        required property string name
        required property int songCount
        required property real durationMs

        width: root.contentAreaWidth
        highlighted: ListView.isCurrentItem && root.activeFocus
        onClicked: {
            root.currentIndex = index;
            root.playlistActivated(id, name);
        }
        Keys.onMenuPressed: {
            menu.playlistId = id;
            menu.popup();
        }

        TapHandler {
            acceptedButtons: Qt.RightButton
            onTapped: {
                root.currentIndex = delegate.index;
                menu.playlistId = delegate.id;
                menu.popup();
            }
        }

        contentItem: RowLayout {
            Glyph {
                name: "view-media-playlist"
                size: Theme.iconMedium
            }
            QQC2.Label {
                Layout.fillWidth: true
                text: delegate.name
                elide: Text.ElideRight
            }
            QQC2.Label {
                text: i18ncp("@info number of songs", "%1 song", "%1 songs", delegate.songCount)
                color: Theme.textMuted
            }
            QQC2.Label {
                text: Backend.formatDuration(delegate.durationMs)
                color: Theme.textMuted
            }
        }
    }

    Placeholder {
        anchors.centerIn: parent
        width: parent.width - Theme.sidebarWidth
        visible: playlists.totalCount === 0
        text: i18nc("@info:placeholder", "No playlists")
    }

    QQC2.ScrollBar.vertical: QQC2.ScrollBar {}
}
