// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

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
    /// The sort order. An empty field gives the default order of the list.
    property sortSpec sort
    // The changes of a playlist need the server.
    // The rows of a playlist show the positions of the playlist only in its own order. In another order a row is not a position.
    readonly property bool editablePlaylist: playlistId.length > 0 && !Backend.offlineMode.offline && (Playlists.revision >= 0) && Playlists.isOwned(playlistId) && Playlists.isTracksEditable(playlistId)
        && sort.field === "order" && !sort.descending

    /// The list as Player.play() and the other functions of Player take it.
    readonly property var playList: ({
            albumId: albumId,
            playlistId: playlistId,
            genre: genre,
            starredOnly: starredOnly,
            sort: sort
        })

    /// The song that shows the mark. It is empty when no song is marked.
    property string markedSongId
    /// The song that the list still looks for. The list scrolls to it when the row is there.
    property string wantedSongId

    /// Play the song in a row. The queue gets the songs of the list.
    function playRow(row: int): void {
        Player.play(playList, row);
    }

    function selectedSongs(): var {
        const indices = selection.selectedIndices();
        const result = [];
        for (let i = 0; i < indices.length; ++i) {
            const s = songs.item(indices[i]);
            if (s) {
                result.push(s);
            }
        }
        return result;
    }

    function selectedSongIds(): var {
        const list = selectedSongs();
        const result = [];
        for (let i = 0; i < list.length; ++i) {
            if (list[i].id) {
                result.push(list[i].id);
            }
        }
        return result;
    }

    function selectedSongNames(): var {
        const list = selectedSongs();
        const result = [];
        for (let i = 0; i < list.length; ++i) {
            result.push(list[i].title ?? "");
        }
        return result;
    }

    function allSelectedStarred(): bool {
        const list = selectedSongs();
        if (list.length === 0) {
            return false;
        }
        for (let i = 0; i < list.length; ++i) {
            if (!list[i].starred) {
                return false;
            }
        }
        return true;
    }

    function allSelectedPinned(): bool {
        const ids = selectedSongIds();
        if (ids.length === 0) {
            return false;
        }
        for (let i = 0; i < ids.length; ++i) {
            if (!Offline.isPinned(Offline.Song, ids[i])) {
                return false;
            }
        }
        return true;
    }

    /// The row of a song among the rows that the list has, or -1.
    function rowOfSong(songId: string): int {
        for (let row = 0; row < count; ++row) {
            if (songs.item(row).id === songId) {
                return row;
            }
        }
        return -1;
    }

    /// Scroll to a song and mark it for a short time. The list may not have the row yet. It waits for the rows
    /// that the model loads, and it gives up when all rows are there and the song is not one of them.
    function reveal(songId: string): void {
        wantedSongId = songId;
        markedSongId = "";
        showWanted();
    }

    function showWanted(): void {
        if (wantedSongId.length === 0) {
            return;
        }
        const row = rowOfSong(wantedSongId);
        if (row >= 0) {
            // The scroll of an earlier visit must not move the list again.
            scrollMemory.pending = false;
            positionViewAtIndex(row, ListView.Center);
            currentIndex = row;
            markedSongId = wantedSongId;
            wantedSongId = "";
            markTimer.restart();
        } else if (songs.totalCount >= 0 && count >= songs.totalCount && !songs.loading) {
            wantedSongId = "";
        } else if (count > 0) {
            // The model loads the next rows when the view comes to the end of the rows that it has.
            positionViewAtEnd();
        }
    }

    onCountChanged: showWanted()
    // The view lays out its rows after the model gave them. A scroll to the end needs the new height of the content.
    onContentHeightChanged: showWanted()
    onSortChanged: {
        // A song that the list marks or looks for stays in view in the new order.
        if (markedSongId.length > 0) {
            wantedSongId = markedSongId;
        }
    }

    clip: true
    keyNavigationEnabled: true
    activeFocusOnTab: true
    reuseItems: true
    bottomMargin: selectionBar.visible ? selectionBar.height : 0

    SelectionModel {
        id: selection

        itemCount: root.count
        totalItemCount: root.model ? root.model.totalCount : root.count
        model: root.model
        idForIndex: i => {
            const s = root.model.item(i);
            return s ? s.id : "";
        }
        loadAll: () => root.model.loadAll()
    }

    Keys.onPressed: event => {
        if ((event.modifiers & Qt.ControlModifier) && event.key === Qt.Key_A) {
            selection.selectAll();
            event.accepted = true;
        }
    }
    Keys.onEscapePressed: event => {
        if (selection.hasSelection) {
            selection.clear();
            event.accepted = true;
        } else {
            event.accepted = false;
        }
    }
    Keys.onDeletePressed: event => {
        if (root.editablePlaylist && selection.hasSelection) {
            Playlists.removeSongsAt(root.playlistId, selection.selectedIndices());
            selection.clear();
            event.accepted = true;
        } else if (root.editablePlaylist && root.currentIndex >= 0) {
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

    Timer {
        id: markTimer

        interval: 2500
        onTriggered: root.markedSongId = ""
    }

    ScrollMemory {
        id: scrollMemory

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
        required property string artistId
        required property string artistName
        required property string albumId
        required property string albumName
        required property int trackNumber
        required property real durationMs
        required property bool starred

        /// The song of this row is the current song of the queue.
        readonly property bool isCurrentSong: Player.controller.hasSong && Player.controller.currentSong.id === id

        width: root.contentAreaWidth
        highlighted: (ListView.isCurrentItem && root.activeFocus) || (selection.revision >= 0 && selection.isSelected(index))
        onClicked: {
            root.currentIndex = index;
            selection.handleClick(index, Qt.application.keyboardModifiers);
        }
        onActivated: root.playRow(index)
        onMenuRequested: {
            root.currentIndex = index;
            if (!selection.isSelected(index)) {
                selection.clear();
            }
            menu.openFor(songs.item(index), index);
        }

        // The mark of a song that a link opened. It lies between the background of the row and its content. It fades out when the timer clears the id.
        Rectangle {
            anchors.fill: parent
            z: -0.5
            color: Kirigami.Theme.highlightColor
            opacity: root.markedSongId === delegate.id ? 0.35 : 0
            Behavior on opacity {
                NumberAnimation {
                    duration: Kirigami.Units.longDuration
                }
            }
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
            // In the list of one album the title would open the page that is already there.
            NameLink {
                objectName: "songTitleLink"
                Layout.fillWidth: true
                Layout.preferredWidth: 3
                text: delegate.title
                albumId: root.albumId.length === 0 ? delegate.albumId : ""
                songId: delegate.id
                pageTitle: delegate.albumName
            }
            NameLine {
                objectName: "songSourceLine"
                Layout.fillWidth: true
                Layout.preferredWidth: 2
                artistId: delegate.artistId
                artistName: delegate.artistName
                secondText: root.showAlbum ? delegate.albumName : ""
                albumId: delegate.albumId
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

    NewPlaylistDialog {
        id: batchNewPlaylistDialog
    }

    AddToPlaylistMenu {
        id: batchPlaylistMenu

        songIds: selection.revision >= 0 ? root.selectedSongIds() : []
        onNewPlaylistRequested: batchNewPlaylistDialog.openForIds(root.selectedSongIds(), "")
    }

    SelectionBar {
        id: selectionBar

        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        selection: selection

        QQC2.ToolButton {
            visible: root.editablePlaylist
            icon.name: "list-remove"
            text: i18nc("@action:button", "Remove")
            display: selectionBar.width > Kirigami.Units.gridUnit * 38 ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
            QQC2.ToolTip.text: i18nc("@info:tooltip", "Remove selected songs from playlist")
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: {
                Playlists.removeSongsAt(root.playlistId, selection.selectedIndices());
                selection.clear();
            }
        }
        QQC2.ToolButton {
            icon.name: Offline.revision >= 0 && selection.revision >= 0 && root.allSelectedPinned() ? "edit-delete" : "download"
            text: Offline.revision >= 0 && selection.revision >= 0 && root.allSelectedPinned() ? i18nc("@action:button", "Unpin") : i18nc("@action:button", "Pin offline")
            display: selectionBar.width > Kirigami.Units.gridUnit * 38 ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: Offline.setPinnedMany(Offline.Song, root.selectedSongIds(), root.selectedSongNames(), !root.allSelectedPinned())
        }
        QQC2.ToolButton {
            icon.name: selection.revision >= 0 && root.allSelectedStarred() ? "favorite" : "non-starred"
            text: selection.revision >= 0 && root.allSelectedStarred() ? i18nc("@action:button", "Unfavorite") : i18nc("@action:button", "Favorite")
            display: selectionBar.width > Kirigami.Units.gridUnit * 38 ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
            enabled: !Backend.offlineMode.offline
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: Annotations.setStarredMany(root.selectedSongs(), !root.allSelectedStarred())
        }
        QQC2.ToolButton {
            icon.name: "list-add"
            text: i18nc("@action:button", "Add to playlist")
            display: selectionBar.width > Kirigami.Units.gridUnit * 38 ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
            enabled: !Backend.offlineMode.offline
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: batchPlaylistMenu.popup(this, 0, -batchPlaylistMenu.implicitHeight)
        }
        QQC2.ToolButton {
            icon.name: "media-playlist-append"
            text: i18nc("@action:button", "Add to queue")
            display: selectionBar.width > Kirigami.Units.gridUnit * 38 ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: Player.addSongsToQueue(root.selectedSongs())
        }
        QQC2.ToolButton {
            icon.name: "media-skip-forward"
            text: i18nc("@action:button", "Play next")
            display: selectionBar.width > Kirigami.Units.gridUnit * 38 ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: Player.playSongsNext(root.selectedSongs())
        }
        QQC2.ToolButton {
            icon.name: "media-playback-start"
            text: i18nc("@action:button", "Play")
            display: selectionBar.width > Kirigami.Units.gridUnit * 38 ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onClicked: Player.playSongList(root.selectedSongs())
        }
    }
}
