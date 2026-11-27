// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The dialog that creates a playlist or renames an existing playlist.
Kirigami.Dialog {
    id: root

    property string mode: "empty"
    property var song
    property var list: ({})
    property var songIds: []
    property string playlistId

    function openEmpty(): void {
        mode = "empty";
        playlistNameField.text = "";
        playlistPublicCheck.checked = false;
        open();
    }

    function openForSong(targetSong: var): void {
        mode = "song";
        song = targetSong;
        playlistNameField.text = "";
        playlistPublicCheck.checked = false;
        open();
    }

    function openForList(targetList: var): void {
        mode = "list";
        list = targetList;
        playlistNameField.text = "";
        playlistPublicCheck.checked = false;
        open();
    }

    function openForQueue(): void {
        mode = "queue";
        playlistNameField.text = "";
        playlistPublicCheck.checked = false;
        open();
    }

    function openForIds(ids: var, initialName: string): void {
        mode = "ids";
        songIds = ids;
        playlistNameField.text = initialName ? initialName : "";
        playlistPublicCheck.checked = false;
        open();
    }

    function openRename(targetPlaylistId: string, currentName: string): void {
        mode = "rename";
        playlistId = targetPlaylistId;
        playlistNameField.text = currentName ? currentName : "";
        playlistPublicCheck.checked = false;
        open();
    }

    function confirm(): void {
        const name = playlistNameField.text.trim();
        if (name.length === 0) {
            return;
        }
        const isPublic = playlistPublicCheck.checked;
        if (mode === "rename") {
            Playlists.rename(playlistId, name);
        } else if (mode === "song") {
            Playlists.createPlaylistWithSong(name, isPublic, song);
        } else if (mode === "list") {
            Playlists.createPlaylistFromList(name, isPublic, list);
        } else if (mode === "queue") {
            Playlists.createPlaylistFromQueue(name, isPublic);
        } else if (mode === "ids") {
            Playlists.createPlaylist(name, isPublic, songIds);
        } else {
            Playlists.createPlaylist(name, isPublic);
        }
        close();
    }

    objectName: "newPlaylistDialog"
    title: mode === "rename" ? i18nc("@title:dialog", "Rename playlist") : i18nc("@title:dialog", "New playlist")
    preferredWidth: Kirigami.Units.gridUnit * 22
    standardButtons: Kirigami.Dialog.Cancel
    customFooterActions: [
        Kirigami.Action {
            id: confirmAction

            objectName: "playlistDialogConfirmAction"
            text: root.mode === "rename" ? i18nc("@action:button", "Rename") : i18nc("@action:button", "Create")
            icon.name: root.mode === "rename" ? "edit-rename" : "list-add"
            enabled: playlistNameField.text.trim().length > 0
            onTriggered: root.confirm()
        }
    ]
    onOpened: playlistNameField.forceActiveFocus()

    ColumnLayout {
        spacing: Kirigami.Units.largeSpacing

        QQC2.TextField {
            id: playlistNameField

            objectName: "playlistNameField"
            Layout.fillWidth: true
            placeholderText: i18nc("@info:placeholder", "Playlist name")
            maximumLength: 128
            onAccepted: {
                if (confirmAction.enabled) {
                    confirmAction.trigger();
                }
            }
        }

        QQC2.CheckBox {
            id: playlistPublicCheck

            objectName: "playlistPublicCheck"
            visible: root.mode !== "rename"
            text: i18nc("@option:check", "Share with other users")
        }
    }
}
