// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Dialogs
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The dialog that reads a queue code or a queue file. It has three steps: the input of the code, the lookup of the songs, and the choice
/// of the place in the queue.
Kirigami.Dialog {
    id: root

    readonly property var sharing: Player.sharing
    readonly property bool inputStep: sharing.state === QueueSharing.Idle || sharing.state === QueueSharing.Failed
    readonly property bool resolvingStep: sharing.state === QueueSharing.Resolving
    readonly property bool readyStep: sharing.state === QueueSharing.Ready

    /// Put the songs in the queue, and close the dialog.
    function apply(mode: int): void {
        const message = sharing.apply(mode);
        if (message.length > 0) {
            applicationWindow().showPassiveNotification(message);
        }
        close();
    }

    objectName: "queueImportDialog"
    title: readyStep ? i18nc("@title:dialog", "Add songs to the queue") : i18nc("@title:dialog", "Load a queue")
    preferredWidth: Kirigami.Units.gridUnit * 26
    standardButtons: Kirigami.Dialog.Cancel
    customFooterActions: [
        Kirigami.Action {
            objectName: "queueLoadAction"
            text: i18nc("@action:button", "Load")
            icon.name: "document-open"
            visible: root.inputStep
            enabled: codeField.text.trim().length > 0
            onTriggered: root.sharing.load(codeField.text)
        },
        Kirigami.Action {
            objectName: "queueReplaceAction"
            text: i18nc("@action:button", "Replace the queue")
            icon.name: "edit-clear-list"
            visible: root.readyStep
            enabled: root.sharing.found > 0 && root.sharing.canReplace
            tooltip: root.sharing.canReplace ? "" : i18nc("@info:tooltip", "The host controls the queue of this group.")
            onTriggered: root.apply(QueueSharing.Replace)
        },
        Kirigami.Action {
            objectName: "queueAddNextAction"
            text: i18nc("@action:button", "Add next")
            icon.name: "media-skip-forward"
            visible: root.readyStep
            enabled: root.sharing.found > 0
            onTriggered: root.apply(QueueSharing.AddNext)
        },
        Kirigami.Action {
            objectName: "queueAddEndAction"
            text: i18nc("@action:button", "Add to end")
            icon.name: "list-add"
            visible: root.readyStep
            enabled: root.sharing.found > 0
            onTriggered: root.apply(QueueSharing.AddToEnd)
        }
    ]
    onAboutToShow: {
        sharing.reset();
        codeField.text = "";
    }
    onClosed: sharing.reset()

    FileDialog {
        id: openDialog

        title: i18nc("@title:window", "Open a queue file")
        nameFilters: [i18nc("@item:inlistbox file type filter", "Queue files (*.flutterplay-queue)"), i18nc("@item:inlistbox file type filter", "All files (*)")]
        onAccepted: root.sharing.loadFile(selectedFile)
    }

    NewPlaylistDialog {
        id: newPlaylistDialog
    }

    ColumnLayout {
        spacing: Kirigami.Units.largeSpacing

        Kirigami.InlineMessage {
            objectName: "queueImportError"
            Layout.fillWidth: true
            type: Kirigami.MessageType.Error
            visible: root.sharing.state === QueueSharing.Failed
            text: root.sharing.errorText
        }

        ColumnLayout {
            Layout.fillWidth: true
            visible: root.inputStep
            spacing: Kirigami.Units.smallSpacing

            QQC2.ScrollView {
                Layout.fillWidth: true
                Layout.preferredHeight: Kirigami.Units.gridUnit * 6

                QQC2.TextArea {
                    id: codeField

                    objectName: "queueCodeField"
                    placeholderText: i18nc("@info:placeholder", "Paste a queue code")
                    wrapMode: TextEdit.WrapAnywhere
                    font.family: Kirigami.Theme.fixedWidthFont.family
                    selectByMouse: true
                }
            }
            QQC2.Button {
                objectName: "queueOpenFileButton"
                Layout.alignment: Qt.AlignLeft
                icon.name: "document-open"
                text: i18nc("@action:button", "Open file…")
                onClicked: openDialog.open()
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            visible: root.resolvingStep
            spacing: Kirigami.Units.smallSpacing

            QQC2.Label {
                Layout.fillWidth: true
                text: i18nc("@info:progress", "Looking up the songs on the server…")
            }
            QQC2.ProgressBar {
                objectName: "queueImportProgress"
                Layout.fillWidth: true
                from: 0
                to: Math.max(1, root.sharing.total)
                value: root.sharing.resolved
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            visible: root.readyStep
            spacing: Kirigami.Units.smallSpacing

            QQC2.Label {
                objectName: "queueImportSummary"
                Layout.fillWidth: true
                text: root.sharing.found > 0 ? root.sharing.summaryText : i18nc("@info", "No song of this code is available on this server.")
                font.bold: true
                wrapMode: Text.Wrap
            }
            QQC2.Label {
                objectName: "queueImportMissing"
                Layout.fillWidth: true
                visible: root.sharing.found > 0 && root.sharing.missing > 0
                text: root.sharing.missingText
                wrapMode: Text.Wrap
                opacity: 0.7
            }
            QQC2.Button {
                objectName: "queueSaveAsPlaylistButton"
                Layout.alignment: Qt.AlignLeft
                visible: root.sharing.found > 0
                enabled: !Backend.offlineMode.offline
                icon.name: "list-add"
                text: i18nc("@action:button", "Save as new playlist…")
                onClicked: {
                    const ids = root.sharing.resolvedSongIds();
                    const name = root.sharing.importedName;
                    root.close();
                    newPlaylistDialog.openForIds(ids, name);
                }
            }
        }
    }
}
