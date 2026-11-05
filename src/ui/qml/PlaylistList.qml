// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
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
        onShufflePlayRequested: Player.shufflePlay({playlistId: playlistId})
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
            Kirigami.Icon {
                source: "view-media-playlist"
                implicitWidth: Kirigami.Units.iconSizes.medium
                implicitHeight: implicitWidth
            }
            QQC2.Label {
                Layout.fillWidth: true
                text: delegate.name
                elide: Text.ElideRight
            }
            QQC2.Label {
                text: i18ncp("@info number of songs", "%1 song", "%1 songs", delegate.songCount)
                opacity: 0.7
            }
            QQC2.Label {
                text: Backend.formatDuration(delegate.durationMs)
                opacity: 0.7
            }
        }
    }

    Kirigami.PlaceholderMessage {
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.gridUnit * 4
        visible: playlists.totalCount === 0
        text: i18nc("@info:placeholder", "No playlists")
    }

    QQC2.ScrollBar.vertical: QQC2.ScrollBar {}
}
