// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Dialogs
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The module of the side panel with the play queue: a header with the menu for sharing the queue, the button that clears the queue, and the switch for the clock times, the list, and a footer with the time that is left.
PanelModule {
    moduleId: "queue"
    title: i18nc("@title:tab side panel", "Queue")
    iconName: "view-media-playlist"
    component: ColumnLayout {
        spacing: 0

        // A text field for the copy of the code. The text of a label cannot be copied to the clipboard.
        TextEdit {
            id: clipboardHelper

            visible: false
        }
        QueueImportDialog {
            id: importDialog
        }
        NewPlaylistDialog {
            id: newPlaylistDialog
        }
        FileDialog {
            id: saveDialog

            title: i18nc("@title:window", "Save the queue to a file")
            fileMode: FileDialog.SaveFile
            defaultSuffix: "flutterplay-queue"
            nameFilters: [i18nc("@item:inlistbox file type filter", "Queue files (*.flutterplay-queue)"), i18nc("@item:inlistbox file type filter", "All files (*)")]
            onAccepted: {
                if (Player.sharing.saveToFile(selectedFile)) {
                    applicationWindow().showPassiveNotification(i18nc("@info:status", "Queue saved"));
                }
            }
        }
        Connections {
            target: Player.sharing

            function onFailed(text: string): void {
                applicationWindow().showPassiveNotification(text);
            }
        }

        QQC2.ToolBar {
            Layout.fillWidth: true
            position: QQC2.ToolBar.Header

            contentItem: RowLayout {
                QQC2.Label {
                    Layout.fillWidth: true
                    text: i18nc("@title queue list", "Queue")
                    font.bold: true
                    elide: Text.ElideRight
                }
                QQC2.ToolButton {
                    objectName: "queueMenuButton"
                    icon.name: "application-menu"
                    display: QQC2.AbstractButton.IconOnly
                    text: i18nc("@action:button", "Share the queue")
                    QQC2.ToolTip.text: text
                    QQC2.ToolTip.visible: hovered && !shareMenu.visible
                    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                    onClicked: shareMenu.visible ? shareMenu.close() : shareMenu.popup(this, 0, height)

                    QQC2.Menu {
                        id: shareMenu

                        objectName: "queueShareMenu"

                        QQC2.MenuItem {
                            objectName: "queueCopyCodeItem"
                            icon.name: "edit-copy"
                            text: i18nc("@action:inmenu", "Copy queue code")
                            enabled: Player.queue.count > 0
                            QQC2.ToolTip.text: i18nc("@info:tooltip", "Copy a text that holds the songs of the queue. Other users can load it.")
                            QQC2.ToolTip.visible: hovered
                            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                            onTriggered: {
                                const code = Player.sharing.queueCode();
                                if (code.length > 0) {
                                    clipboardHelper.text = code;
                                    clipboardHelper.selectAll();
                                    clipboardHelper.copy();
                                    applicationWindow().showPassiveNotification(i18nc("@info:status", "Queue code copied"));
                                }
                            }
                        }
                        QQC2.MenuItem {
                            objectName: "queueSaveFileItem"
                            icon.name: "document-save"
                            text: i18nc("@action:inmenu", "Save queue to file…")
                            enabled: Player.queue.count > 0
                            QQC2.ToolTip.text: i18nc("@info:tooltip", "Save the queue code to a file. Use this for a long queue.")
                            QQC2.ToolTip.visible: hovered
                            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                            onTriggered: saveDialog.open()
                        }
                        QQC2.MenuItem {
                            objectName: "queueSavePlaylistItem"
                            icon.name: "list-add"
                            text: i18nc("@action:inmenu", "Save queue as playlist…")
                            enabled: Player.queue.count > 0 && !Backend.offlineMode.offline
                            QQC2.ToolTip.text: i18nc("@info:tooltip", "Not available in offline mode")
                            QQC2.ToolTip.visible: hovered && Backend.offlineMode.offline
                            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                            onTriggered: newPlaylistDialog.openForQueue()
                        }
                        QQC2.MenuSeparator {}
                        QQC2.MenuItem {
                            objectName: "queueLoadItem"
                            icon.name: "document-open"
                            text: i18nc("@action:inmenu", "Load queue code or file…")
                            // The lookup asks the server for each song that the cache does not have.
                            enabled: !Backend.offlineMode.offline
                            QQC2.ToolTip.text: Backend.offlineMode.offline ? i18nc("@info:tooltip", "Not available in offline mode") : i18nc("@info:tooltip", "Add the songs of a queue code or of a queue file")
                            QQC2.ToolTip.visible: hovered
                            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                            onTriggered: importDialog.open()
                        }
                    }
                }
                QQC2.ToolButton {
                    objectName: "queueClearButton"
                    icon.name: "edit-clear-all"
                    display: QQC2.AbstractButton.IconOnly
                    // A member cannot change the queue of a group in which the host controls.
                    enabled: Player.queue.count > 0 && Player.group.canControl
                    text: i18nc("@action:button", "Clear the queue")
                    QQC2.ToolTip.text: text
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                    onClicked: Player.group.inGroup ? Player.group.clear() : Player.queue.clear()
                }
                QQC2.ToolButton {
                    objectName: "queueClockToggle"
                    icon.name: "clock"
                    display: QQC2.AbstractButton.IconOnly
                    checkable: true
                    checked: AppSettings.queueClockTimes
                    onToggled: AppSettings.queueClockTimes = checked
                    text: i18nc("@action:button", "Show clock times")
                    QQC2.ToolTip.text: text
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                }
            }
        }
        QueueList {
            Layout.fillWidth: true
            Layout.fillHeight: true
            compact: true
        }
        QQC2.ToolBar {
            objectName: "queueFooter"
            Layout.fillWidth: true
            position: QQC2.ToolBar.Footer
            visible: Player.queue.count > 0

            contentItem: QQC2.Label {
                id: summary

                objectName: "queueSummary"

                // The label fills the width. Its text changes each second, and the width of the label does not depend on it.
                text: i18np("%1 song · %2 left", "%1 songs · %2 left", Player.queue.count, Player.schedule.remainingText)
                elide: Text.ElideRight
                opacity: 0.7

                HoverHandler {
                    id: summaryHover
                }
                QQC2.ToolTip.visible: summaryHover.hovered
                QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                QQC2.ToolTip.text: i18nc("@info:tooltip", "Total length: %1", Player.schedule.totalText)
            }
        }
    }
}
