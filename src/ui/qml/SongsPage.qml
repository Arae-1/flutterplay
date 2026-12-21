// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// A list of songs. The properties select the songs: one album, one playlist, one genre, or all.
Kirigami.Page {
    id: root

    property string albumId
    property string playlistId
    property string genre
    /// A song that the page marks when it opens (a link to a song). See revealSong().
    property string revealSongId
    readonly property bool isPlaylist: playlistId.length > 0
    readonly property bool isOwnedPlaylist: isPlaylist && (Playlists.revision >= 0) && Playlists.isOwned(playlistId)
    readonly property var playlistInfo: isPlaylist && (Playlists.revision >= 0) ? Playlists.playlist(playlistId) : null
    readonly property bool isSmartPlaylist: playlistInfo !== null && playlistInfo !== undefined && playlistInfo.isSmart === true
    readonly property bool limited: albumId.length > 0 || playlistId.length > 0 || genre.length > 0
    readonly property var songList: ({
            albumId: albumId,
            playlistId: playlistId,
            genre: genre
        })

    title: i18nc("@title", "Songs")
    padding: 0
    header: ColumnLayout {
        spacing: 0

        QQC2.Label {
            Layout.fillWidth: true
            Layout.leftMargin: Kirigami.Units.largeSpacing
            Layout.rightMargin: Kirigami.Units.largeSpacing
            Layout.topMargin: Kirigami.Units.smallSpacing
            Layout.bottomMargin: Kirigami.Units.smallSpacing
            visible: root.isPlaylist && root.playlistInfo && root.playlistInfo.comment && root.playlistInfo.comment.length > 0
            text: root.playlistInfo && root.playlistInfo.comment ? root.playlistInfo.comment : ""
            opacity: 0.7
            elide: Text.ElideRight
        }

        SortBar {
            Layout.fillWidth: true
            sortState: songSort
        }
    }
    // Play, play next, and add are for a list with a limit. The list of all songs is too long for the queue.
    actions: [
        PlayAction {
            visible: root.limited
            mode: PlayAction.Mode.Play
            list: root.songList
        },
        // The random order is for every list. The list of all songs gives a random sample.
        PlayAction {
            mode: PlayAction.Mode.ShufflePlay
            list: root.songList
        },
        PlayAction {
            visible: root.limited
            mode: PlayAction.Mode.PlayNext
            list: root.songList
        },
        PlayAction {
            visible: root.limited
            mode: PlayAction.Mode.AddToQueue
            list: root.songList
        },
        OfflineAction {
            visible: root.albumId.length > 0 || root.isPlaylist
            kind: root.isPlaylist ? Offline.Playlist : Offline.Album
            itemId: root.isPlaylist ? root.playlistId : root.albumId
            itemName: root.title
        },
        Kirigami.Action {
            objectName: "saveToDownloadsAction"
            visible: root.albumId.length > 0 || root.isPlaylist
            icon.name: "download"
            text: i18nc("@action:button", "Save to Downloads")
            displayHint: Kirigami.DisplayHint.AlwaysHide
            enabled: !Backend.offlineMode.offline
            tooltip: Backend.offlineMode.offline ? i18nc("@info:tooltip", "Not available in offline mode") : ""
            onTriggered: Offline.exportToDownloads(root.isPlaylist ? Offline.Playlist : Offline.Album, root.isPlaylist ? root.playlistId : root.albumId)
        },
        Kirigami.Action {
            objectName: "copyPlaylistCodeAction"
            visible: root.isPlaylist
            icon.name: "edit-copy"
            text: i18nc("@action:button", "Copy playlist code")
            displayHint: Kirigami.DisplayHint.AlwaysHide
            onTriggered: Playlists.copyCode(root.playlistId)
        },
        Kirigami.Action {
            objectName: "editSmartPlaylistAction"
            visible: root.isOwnedPlaylist && root.isSmartPlaylist
            icon.name: "configure"
            text: i18nc("@action:button", "Edit rules…")
            displayHint: Kirigami.DisplayHint.AlwaysHide
            enabled: !Backend.offlineMode.offline
            tooltip: Backend.offlineMode.offline ? i18nc("@info:tooltip", "Not available in offline mode") : ""
            onTriggered: {
                const info = root.playlistInfo;
                smartPlaylistDialog.openEdit(
                    root.playlistId,
                    info ? info.name : root.title,
                    info && info.comment ? info.comment : "",
                    info ? info.isPublic === true : false,
                    info && info.rulesJson ? info.rulesJson : ""
                );
            }
        },
        Kirigami.Action {
            objectName: "renamePlaylistAction"
            visible: root.isOwnedPlaylist
            icon.name: "edit-rename"
            text: i18nc("@action:button", "Rename…")
            displayHint: Kirigami.DisplayHint.AlwaysHide
            enabled: !Backend.offlineMode.offline
            tooltip: Backend.offlineMode.offline ? i18nc("@info:tooltip", "Not available in offline mode") : ""
            onTriggered: newPlaylistDialog.openRename(root.playlistId, root.title)
        },
        Kirigami.Action {
            objectName: "deletePlaylistAction"
            visible: root.isOwnedPlaylist
            icon.name: "edit-delete"
            text: i18nc("@action:button", "Delete…")
            displayHint: Kirigami.DisplayHint.AlwaysHide
            enabled: !Backend.offlineMode.offline
            tooltip: Backend.offlineMode.offline ? i18nc("@info:tooltip", "Not available in offline mode") : ""
            onTriggered: deletePlaylistDialog.open()
        },
        RefreshAction {}
    ]

    /// Scroll to a song of the list and mark it for a short time.
    function revealSong(songId: string): void {
        songs.reveal(songId);
    }

    Component.onCompleted: {
        if (revealSongId.length > 0) {
            revealSong(revealSongId);
        }
    }

    NewPlaylistDialog {
        id: newPlaylistDialog
    }

    SmartPlaylistDialog {
        id: smartPlaylistDialog
    }

    Kirigami.PromptDialog {
        id: deletePlaylistDialog

        objectName: "deletePlaylistDialog"
        title: i18nc("@title:dialog", "Delete playlist")
        subtitle: i18nc("@info", "Delete the playlist “%1”?", root.title)
        standardButtons: Kirigami.Dialog.Cancel
        customFooterActions: [
            Kirigami.Action {
                objectName: "deletePlaylistConfirmAction"
                text: i18nc("@action:button", "Delete")
                icon.name: "edit-delete"
                onTriggered: {
                    deletePlaylistDialog.close();
                    Playlists.remove(root.playlistId);
                }
            }
        ]
    }

    Connections {
        target: Playlists

        function onPlaylistRenamed(id: string, name: string): void {
            if (id === root.playlistId) {
                root.title = name;
            }
        }

        function onSmartPlaylistUpdated(id: string, name: string): void {
            if (id === root.playlistId) {
                root.title = name;
            }
        }

        function onPlaylistDeleted(id: string): void {
            if (id === root.playlistId && applicationWindow() && applicationWindow().pageStack.depth > 1) {
                applicationWindow().pageStack.pop();
            }
        }
    }

    SortState {
        id: songSort

        context: root.isPlaylist ? "playlistSongs" : (root.albumId.length > 0 ? "albumSongs" : "songs")
    }

    SongList {
        id: songs

        anchors.fill: parent
        sort: songSort.sort
        albumId: root.albumId
        playlistId: root.playlistId
        genre: root.genre
        showAlbum: root.albumId.length === 0
    }
}
