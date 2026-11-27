// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Dialogs
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The dialog of the first pin. The user confirms the folder for the offline files, or chooses another folder.
/// Cancel, Escape, and a click outside drop the pin that waits.
Kirigami.Dialog {
    id: root

    /// The folder that the dialog shows.
    property string directory
    /// The user chose "Use this folder". The close of the dialog then does not drop the pin.
    property bool confirmed: false

    readonly property string problem: Offline.folderProblem(directory)

    title: i18nc("@title:dialog", "Offline storage")
    preferredWidth: Math.min(Kirigami.Units.gridUnit * 26, applicationWindow().width - Kirigami.Units.gridUnit * 2)
    standardButtons: Kirigami.Dialog.Cancel
    customFooterActions: [
        Kirigami.Action {
            objectName: "offlineFolderConfirmAction"
            text: i18nc("@action:button", "Use this folder")
            icon.name: "dialog-ok"
            enabled: root.problem.length === 0
            onTriggered: {
                root.confirmed = true;
                Offline.confirmFolder(root.directory);
                root.close();
            }
        }
    ]
    onOpened: {
        confirmed = false;
        directory = Offline.storageDirectory;
        Offline.refreshFreeSpace();
    }
    onClosed: {
        if (!confirmed) {
            Offline.cancelFolderChoice();
        }
    }

    FolderDialog {
        id: folderDialog

        title: i18nc("@title:window", "Choose the folder for offline files")
        // Each part of the path is encoded, so a name with "#", "%", or a space stays one path.
        currentFolder: "file://" + root.directory.split("/").map(encodeURIComponent).join("/")
        onAccepted: root.directory = Offline.pathFromUrl(selectedFolder)
    }

    ColumnLayout {
        spacing: Kirigami.Units.largeSpacing

        Kirigami.FormLayout {
            Layout.fillWidth: true

            RowLayout {
                Kirigami.FormData.label: i18nc("@label", "Folder:")
                Layout.fillWidth: true

                QQC2.Label {
                    objectName: "offlineFolderLabel"
                    Layout.fillWidth: true
                    text: root.directory
                    elide: Text.ElideMiddle

                    HoverHandler {
                        id: folderHover
                    }
                    QQC2.ToolTip.text: root.directory
                    QQC2.ToolTip.visible: folderHover.hovered
                    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                }
                QQC2.Button {
                    objectName: "offlineFolderChangeButton"
                    icon.name: "document-open-folder"
                    text: i18nc("@action:button", "Change…")
                    onClicked: folderDialog.open()
                }
            }
            QQC2.Label {
                objectName: "offlineFreeLabel"
                // The free space is known only for the folder in use.
                visible: Offline.freeText.length > 0 && root.directory === Offline.storageDirectory
                text: i18nc("@info free disk space", "%1 free", Offline.freeText)
                opacity: 0.7
            }
        }
        Kirigami.InlineMessage {
            objectName: "offlineFolderProblem"
            Layout.fillWidth: true
            type: Kirigami.MessageType.Error
            visible: root.problem.length > 0
            text: root.problem
        }
    }
}
