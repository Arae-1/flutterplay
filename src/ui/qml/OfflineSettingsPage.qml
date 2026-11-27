// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Dialogs
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The settings of the offline cache: the offline mode, the folder of the files, and the quality of new downloads.
SettingsPage {
    id: page

    /// The text of the last move that did not end clean. It is empty when there is nothing to tell.
    property string moveMessage
    property int moveMessageType: Kirigami.MessageType.Error

    /// The quality that a first choice of a format uses.
    readonly property int defaultBitRate: 192

    /// The name of an audio format for the list. An unknown key shows in upper case.
    function formatText(key: string): string {
        switch (key) {
        case "original":
            return i18nc("@item:inlistbox", "Original file");
        case "mp3":
            return i18nc("@item:inlistbox audio format", "MP3");
        case "opus":
            return i18nc("@item:inlistbox audio format", "Opus");
        case "aac":
            return i18nc("@item:inlistbox audio format", "AAC");
        default:
            return key.toUpperCase();
        }
    }

    resettable: false
    title: i18nc("@title", "Offline")
    Component.onCompleted: Offline.refreshFreeSpace()

    Connections {
        target: Offline

        function onMoveFinished(ok: bool, cancelled: bool, text: string): void {
            if (cancelled || (ok && text.length === 0)) {
                page.moveMessage = "";
                return;
            }
            page.moveMessage = text;
            page.moveMessageType = ok ? Kirigami.MessageType.Warning : Kirigami.MessageType.Error;
        }
    }

    FolderDialog {
        id: folderDialog

        title: i18nc("@title:window", "Choose the folder for offline files")
        // Each part of the path is encoded, so a name with "#", "%", or a space stays one path.
        currentFolder: "file://" + Offline.storageDirectory.split("/").map(encodeURIComponent).join("/")
        onAccepted: {
            const path = Offline.pathFromUrl(selectedFolder);
            if (path === Offline.storageDirectory && Offline.storageChosen) {
                return;
            }
            const problem = Offline.folderProblem(path);
            if (problem.length > 0) {
                page.moveMessage = problem;
                page.moveMessageType = Kirigami.MessageType.Error;
                return;
            }
            page.moveMessage = "";
            Offline.changeFolder(path);
        }
    }

    Kirigami.PromptDialog {
        id: redownloadDialog

        objectName: "redownloadDialog"
        title: i18nc("@title:dialog", "Download all again")
        subtitle: i18nc("@info", "Download all songs again that have another quality? The files stay available until the new files are ready.")
        standardButtons: Kirigami.Dialog.Cancel
        customFooterActions: [
            Kirigami.Action {
                objectName: "redownloadConfirmAction"
                text: i18nc("@action:button", "Download")
                icon.name: "download"
                onTriggered: {
                    redownloadDialog.close();
                    Offline.redownloadAll();
                }
            }
        ]
    }

    Kirigami.FormLayout {
        Kirigami.Heading {
            Kirigami.FormData.isSection: true
            level: 3
            text: i18nc("@title:group", "Mode")
        }

        // The tool tip sits on a wrapper, because a disabled box does not get the hover.
        Item {
            objectName: "workOfflineRow"
            readonly property string hint: Player.group.inGroup ? i18nc("@info:tooltip", "Not available while you are in a group") : ""

            implicitWidth: workOfflineBox.implicitWidth
            implicitHeight: workOfflineBox.implicitHeight

            HoverHandler {
                id: workOfflineHover
            }
            QQC2.CheckBox {
                id: workOfflineBox

                objectName: "workOfflineBox"
                text: i18nc("@option:check", "Work offline")
                enabled: !Player.group.inGroup
                checked: Backend.offlineMode.manualOffline
                onToggled: {
                    Backend.offlineMode.setManualOffline(checked);
                    // The box always shows the state of the mode. A refused change puts it back.
                    checked = Qt.binding(() => Backend.offlineMode.manualOffline);
                }
            }

            QQC2.ToolTip.text: hint
            QQC2.ToolTip.visible: workOfflineHover.hovered && hint.length > 0
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        }

        RowLayout {
            visible: Backend.offlineMode.state === OfflineMode.OfflineAutomatic
            spacing: Kirigami.Units.largeSpacing

            QQC2.Label {
                objectName: "offlineStateLabel"
                text: i18nc("@info:status", "Offline: the server cannot be reached")
                opacity: 0.7
            }
            QQC2.Button {
                objectName: "settingsGoOnlineButton"
                icon.name: "network-connect"
                text: Backend.offlineMode.probing ? i18nc("@action:button", "Connecting…") : i18nc("@action:button", "Go online")
                enabled: !Backend.offlineMode.probing
                onClicked: Backend.offlineMode.goOnline()
            }
        }

        Kirigami.Heading {
            Kirigami.FormData.isSection: true
            level: 3
            text: i18nc("@title:group", "Storage")
        }

        RowLayout {
            Kirigami.FormData.label: i18nc("@label", "Folder:")

            QQC2.Label {
                objectName: "settingsFolderLabel"
                Layout.fillWidth: true
                Layout.maximumWidth: Kirigami.Units.gridUnit * 22
                text: Offline.storageDirectory
                elide: Text.ElideMiddle

                HoverHandler {
                    id: folderHover
                }
                QQC2.ToolTip.text: Offline.storageDirectory
                QQC2.ToolTip.visible: folderHover.hovered
                QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            }
            QQC2.Button {
                objectName: "settingsFolderChangeButton"
                icon.name: "document-open-folder"
                text: i18nc("@action:button", "Change…")
                enabled: !Offline.moving
                onClicked: folderDialog.open()
            }
        }

        RowLayout {
            Kirigami.FormData.label: ""
            visible: Offline.moving
            spacing: Kirigami.Units.largeSpacing

            QQC2.ProgressBar {
                Layout.preferredWidth: Kirigami.Units.gridUnit * 10
                from: 0
                to: 1
                value: Offline.moveProgress
            }
            QQC2.Label {
                text: i18nc("@info:progress", "Moving files: %1 of %2", Offline.moveFilesDone, Offline.moveFilesTotal)
            }
            QQC2.Button {
                objectName: "settingsMoveCancelButton"
                text: i18nc("@action:button", "Cancel")
                onClicked: Offline.cancelMove()
            }
        }

        Kirigami.InlineMessage {
            objectName: "settingsMoveMessage"
            Kirigami.FormData.isSection: true
            Layout.fillWidth: true
            showCloseButton: true
            type: page.moveMessageType
            visible: page.moveMessage.length > 0
            text: page.moveMessage
            onVisibleChanged: {
                // The close button writes "visible" and ends the binding. The page then forgets the text and binds again.
                if (!visible && page.moveMessage.length > 0) {
                    page.moveMessage = "";
                }
                visible = Qt.binding(() => page.moveMessage.length > 0);
            }
        }

        QQC2.Label {
            objectName: "settingsUsedLabel"
            Kirigami.FormData.label: i18nc("@label", "Used space:")
            // The number of songs comes first, because the plural form follows the first number.
            text: i18ncp("@info size and number of songs", "%2 (%1 song)", "%2 (%1 songs)", Offline.readyCount, Offline.usedText)
        }

        QQC2.Label {
            objectName: "settingsFreeLabel"
            Kirigami.FormData.label: i18nc("@label", "Free space:")
            visible: Offline.freeText.length > 0
            text: Offline.freeText
        }

        Kirigami.Heading {
            Kirigami.FormData.isSection: true
            level: 3
            text: i18nc("@title:group", "Quality")
        }

        QQC2.ComboBox {
            objectName: "offlineFormatBox"
            Kirigami.FormData.label: i18nc("@label:listbox", "Format:")
            model: Offline.formats.map(key => page.formatText(key))
            currentIndex: Offline.formats.indexOf(Offline.format)
            onActivated: index => Offline.setQuality(Offline.formats[index], index === 0 ? 0 : (Offline.bitRate > 0 ? Offline.bitRate : page.defaultBitRate))
        }

        QQC2.ComboBox {
            objectName: "offlineBitRateBox"
            Kirigami.FormData.label: i18nc("@label:listbox", "Bit rate:")
            enabled: Offline.format !== "original"
            model: Offline.bitRates.map(rate => i18nc("@item:inlistbox", "%1 kbit/s", rate))
            currentIndex: Offline.bitRates.indexOf(Offline.bitRate > 0 ? Offline.bitRate : page.defaultBitRate)
            onActivated: index => Offline.setQuality(Offline.format, Offline.bitRates[index])
        }

        QQC2.Label {
            Kirigami.FormData.label: ""
            text: i18nc("@info", "Used for new downloads.")
            opacity: 0.7
        }

        QQC2.Button {
            objectName: "redownloadButton"
            Kirigami.FormData.label: ""
            icon.name: "view-refresh"
            text: i18nc("@action:button", "Download all again…")
            enabled: !Backend.offlineMode.offline && Offline.hasPins && !Offline.moving
            onClicked: redownloadDialog.open()

            QQC2.ToolTip.text: i18nc("@info:tooltip", "Not available in offline mode")
            QQC2.ToolTip.visible: hovered && Backend.offlineMode.offline
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        }
    }
}
