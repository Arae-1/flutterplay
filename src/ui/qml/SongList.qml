// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

ListView {
    id: root

    objectName: "songList"

    /// The width without the scroll bar. The scroll bar covers the right edge of the view.
    readonly property real contentAreaWidth: width - (QQC2.ScrollBar.vertical.visible ? QQC2.ScrollBar.vertical.width : 0)

    property string albumId
    property string playlistId
    property string genre
    property bool starredOnly: false
    /// Show the album name next to the artist. Off in the list of one album.
    property bool showAlbum: true
    property string sort
    // The changes of a playlist need the server.
    readonly property bool editablePlaylist: playlistId.length > 0 && !Backend.offlineMode.offline && (Playlists.revision >= 0) && Playlists.isOwned(playlistId)

    /// The list as Player.play() and the other functions of Player take it.
    readonly property var playList: ({
            albumId: albumId,
            playlistId: playlistId,
            genre: genre,
            starredOnly: starredOnly,
            sort: sort
        })

    /// Play the song in a row. The queue gets the songs of the list.
    function playRow(row: int): void {
        Player.play(playList, row);
    }

    clip: true
    keyNavigationEnabled: true
    activeFocusOnTab: true
    reuseItems: true

    Keys.onDeletePressed: event => {
        if (root.editablePlaylist && root.currentIndex >= 0) {
            Playlists.removeSongAt(root.playlistId, root.currentIndex);
            event.accepted = true;
        }
    }
    Keys.onUpPressed: event => {
        if (root.editablePlaylist && (event.modifiers & Qt.AltModifier) && root.currentIndex > 0) {
            const row = root.currentIndex;
            Playlists.moveSong(root.playlistId, row, row - 1);
            root.currentIndex = row - 1;
            event.accepted = true;
        } else {
            event.accepted = false;
        }
    }
    Keys.onDownPressed: event => {
        if (root.editablePlaylist && (event.modifiers & Qt.AltModifier) && root.currentIndex >= 0 && root.currentIndex + 1 < songs.totalCount) {
            const row = root.currentIndex;
            Playlists.moveSong(root.playlistId, row, row + 1);
            root.currentIndex = row + 1;
            event.accepted = true;
        } else {
            event.accepted = false;
        }
    }

    model: LibraryModel {
        id: songs
        library: Backend.library
        entity: "song"
        playableOnly: Backend.offlineMode.offline
        sort: root.sort
        albumId: root.albumId
        playlistId: root.playlistId
        genre: root.genre
        starredOnly: root.starredOnly
    }

    ScrollMemory {
        view: root
        key: `songs|${root.albumId}|${root.playlistId}|${root.genre}|${root.starredOnly}`
    }

    SongMenu {
        id: menu

        onPlayRequested: root.playRow(row)

        QQC2.MenuSeparator {
            visible: root.editablePlaylist
        }
        QQC2.MenuItem {
            objectName: "movePlaylistSongUpItem"
            visible: root.editablePlaylist
            enabled: menu.row > 0
            icon.name: "go-up"
            text: i18nc("@action:inmenu", "Move up")
            onTriggered: Playlists.moveSong(root.playlistId, menu.row, menu.row - 1)
        }
        QQC2.MenuItem {
            objectName: "movePlaylistSongDownItem"
            visible: root.editablePlaylist
            enabled: menu.row >= 0 && menu.row + 1 < songs.totalCount
            icon.name: "go-down"
            text: i18nc("@action:inmenu", "Move down")
            onTriggered: Playlists.moveSong(root.playlistId, menu.row, menu.row + 1)
        }
        QQC2.MenuItem {
            objectName: "removeFromPlaylistItem"
            visible: root.editablePlaylist
            icon.name: "list-remove"
            text: i18nc("@action:inmenu", "Remove from playlist")
            onTriggered: Playlists.removeSongAt(root.playlistId, menu.row)
        }
    }

    delegate: SongDelegate {
        id: delegate

        required property int index
        required property string id
        required property string title
        required property string artistName
        required property string albumName
        required property int trackNumber
        required property real durationMs
        required property bool starred

        /// The song of this row is the current song of the queue.
        readonly property bool isCurrentSong: Player.controller.hasSong && Player.controller.currentSong.id === id

        width: root.contentAreaWidth
        highlighted: ListView.isCurrentItem && root.activeFocus
        onClicked: root.currentIndex = index
        onActivated: root.playRow(index)
        onMenuRequested: {
            root.currentIndex = index;
            menu.openFor(songs.item(index), index);
        }

        contentItem: RowLayout {
            spacing: Kirigami.Units.largeSpacing

            Item {
                Layout.preferredWidth: Kirigami.Units.gridUnit * 2
                Layout.preferredHeight: Kirigami.Units.iconSizes.small
                visible: !root.playlistId || delegate.isCurrentSong

                Kirigami.Icon {
                    anchors.centerIn: parent
                    width: Kirigami.Units.iconSizes.small
                    height: width
                    visible: delegate.isCurrentSong
                    source: "media-playback-start"
                }
                QQC2.Label {
                    anchors.fill: parent
                    horizontalAlignment: Text.AlignRight
                    text: delegate.trackNumber > 0 ? delegate.trackNumber : ""
                    opacity: 0.7
                    visible: !delegate.isCurrentSong
                }
            }
            QQC2.Label {
                Layout.fillWidth: true
                Layout.preferredWidth: 3
                text: delegate.title
                elide: Text.ElideRight
            }
            QQC2.Label {
                Layout.fillWidth: true
                Layout.preferredWidth: 2
                text: root.showAlbum ? i18nc("@item artist and album", "%1 — %2", delegate.artistName, delegate.albumName) : delegate.artistName
                elide: Text.ElideRight
                opacity: 0.7
            }
            // One column for all rows, so the rows stay in line. The column is there only when the cache has pins.
            Item {
                visible: Offline.hasPins
                Layout.preferredWidth: Kirigami.Units.iconSizes.small
                Layout.preferredHeight: Kirigami.Units.iconSizes.small

                OfflineStateIcon {
                    objectName: "songOfflineIcon"
                    anchors.fill: parent
                    songId: delegate.id
                    itemState: Offline.revision >= 0 ? Offline.songState(delegate.id) : Offline.NotPinned
                }
            }
            FavoriteButton {
                item: songs.item(delegate.index)
                starred: delegate.starred
                revealed: delegate.hovered || delegate.highlighted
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
        visible: songs.totalCount === 0
        text: Backend.offlineMode.offline ? i18nc("@info:placeholder", "No songs are available offline") : i18nc("@info:placeholder", "No songs")
    }

    QQC2.ScrollBar.vertical: QQC2.ScrollBar {}
}
