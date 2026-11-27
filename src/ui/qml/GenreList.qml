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

    signal genreActivated(string genreName)

    clip: true
    keyNavigationEnabled: true
    activeFocusOnTab: true
    reuseItems: true

    model: LibraryModel {
        id: genres
        library: Backend.library
        entity: "genre"
        playableOnly: Backend.offlineMode.offline
    }

    ScrollMemory {
        view: root
        key: "genres"
    }

    NewPlaylistDialog {
        id: newPlaylistDialog
    }

    PlayMenu {
        id: menu

        property string genre

        // The songs of a genre play in the order of their albums.
        onPlayRequested: Player.play({genre: genre, sort: "album"})
        onShufflePlayRequested: Player.shufflePlay({genre: genre})
        onPlayNextRequested: Player.playNext({genre: genre, sort: "album"})
        onAddToQueueRequested: Player.addToQueue({genre: genre, sort: "album"})

        QQC2.MenuSeparator {}
        AddToPlaylistMenu {
            list: ({genre: menu.genre, sort: "album"})
            onNewPlaylistRequested: newPlaylistDialog.openForList({genre: menu.genre, sort: "album"})
        }
    }

    delegate: QQC2.ItemDelegate {
        id: delegate

        required property int index
        required property string name
        required property int albumCount
        required property int songCount

        width: root.contentAreaWidth
        highlighted: ListView.isCurrentItem && root.activeFocus
        onClicked: {
            root.currentIndex = index;
            root.genreActivated(name);
        }
        Keys.onMenuPressed: {
            menu.genre = name;
            menu.popup();
        }

        TapHandler {
            acceptedButtons: Qt.RightButton
            onTapped: {
                root.currentIndex = delegate.index;
                menu.genre = delegate.name;
                menu.popup();
            }
        }

        contentItem: RowLayout {
            QQC2.Label {
                Layout.fillWidth: true
                text: delegate.name
                elide: Text.ElideRight
            }
            QQC2.Label {
                text: i18ncp("@info number of albums", "%1 album", "%1 albums", delegate.albumCount)
                opacity: 0.7
            }
            QQC2.Label {
                text: i18ncp("@info number of songs", "%1 song", "%1 songs", delegate.songCount)
                opacity: 0.7
            }
        }
    }

    Kirigami.PlaceholderMessage {
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.gridUnit * 4
        visible: genres.totalCount === 0
        text: Backend.offlineMode.offline ? i18nc("@info:placeholder", "No genres are available offline") : i18nc("@info:placeholder", "No genres")
    }

    QQC2.ScrollBar.vertical: QQC2.ScrollBar {}
}
