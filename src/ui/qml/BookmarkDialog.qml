// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The dialog that saves a bookmark with an optional comment for the current song and position.
Kirigami.Dialog {
    id: root

    property string songId
    property string songTitle
    property string artistName
    property real positionMs: 0

    function openDialog(): void {
        if (Player.controller.hasSong && Player.controller.currentSong) {
            songId = Player.controller.currentSong.id;
            songTitle = Player.controller.currentSong.title;
            artistName = Player.controller.currentSong.artistName;
            positionMs = Player.controller.positionMs;
        } else {
            songId = "";
            songTitle = "";
            artistName = "";
            positionMs = 0;
        }
        commentField.text = "";
        open();
    }

    function confirm(): void {
        if (Backend.offlineMode.offline) {
            return;
        }
        if (songId.length > 0) {
            Bookmarks.createBookmark(songId, positionMs, commentField.text);
        } else if (Player.controller.hasSong) {
            Bookmarks.bookmarkCurrent(commentField.text);
        } else {
            return;
        }
        close();
    }

    objectName: "bookmarkDialog"
    title: i18nc("@title:dialog", "Bookmark position")
    preferredWidth: Kirigami.Units.gridUnit * 22
    standardButtons: Kirigami.Dialog.Cancel
    customFooterActions: [
        Kirigami.Action {
            id: saveAction

            objectName: "bookmarkSaveAction"
            text: i18nc("@action:button", "Save")
            icon.name: "bookmark-new"
            enabled: (root.songId.length > 0 || Player.controller.hasSong) && !Backend.offlineMode.offline
            onTriggered: root.confirm()
        }
    ]
    onOpened: commentField.forceActiveFocus()

    ColumnLayout {
        spacing: Kirigami.Units.smallSpacing

        QQC2.Label {
            objectName: "bookmarkDialogSongLabel"
            Layout.fillWidth: true
            visible: root.songTitle.length > 0
            text: root.artistName.length > 0 ? i18nc("@info song and artist", "%1 — %2", root.songTitle, root.artistName) : root.songTitle
            font.bold: true
            elide: Text.ElideRight
        }

        QQC2.Label {
            objectName: "bookmarkDialogPositionLabel"
            Layout.fillWidth: true
            text: i18nc("@info bookmark time position", "Position: %1", Backend.formatDuration(root.positionMs))
            opacity: 0.7
            elide: Text.ElideRight
        }

        QQC2.TextField {
            id: commentField

            objectName: "bookmarkCommentField"
            Layout.fillWidth: true
            Layout.topMargin: Kirigami.Units.smallSpacing
            placeholderText: i18nc("@info:placeholder", "Comment (optional)")
            maximumLength: 500
            onAccepted: {
                if (saveAction.enabled) {
                    saveAction.trigger();
                }
            }
        }
    }
}
