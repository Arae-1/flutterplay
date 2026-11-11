// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

/// The popup of the downloads: the state of the run, the problems, and the list of the pins. The parent is the button of the top bar.
QQC2.Popup {
    id: root

    /// The pin that the dialog of the removal names.
    property int removeKind
    property string removeItemId
    property string removeName

    /// Remove a pin. A song goes away at once. An album or a playlist asks first.
    function removePin(kind: int, itemId: string, name: string): void {
        if (kind === Offline.Song) {
            Offline.setPinned(kind, itemId, name, false);
            return;
        }
        removeKind = kind;
        removeItemId = itemId;
        removeName = name;
        removeDialog.open();
    }

    function openItem(kind: int, itemId: string, name: string): void {
        if (kind === Offline.Album) {
            applicationWindow().pushPage("SongsPage", {albumId: itemId, title: name});
        } else if (kind === Offline.Playlist) {
            applicationWindow().pushPage("SongsPage", {playlistId: itemId, title: name});
        } else {
            return;
        }
        close();
    }

    // Below the button, with the right edges in line. The margins keep the popup inside the window.
    y: parent.height
    x: parent.width - width
    width: Math.min(Kirigami.Units.gridUnit * 24, applicationWindow().width - Kirigami.Units.largeSpacing * 2)
    height: Math.min(implicitHeight, applicationWindow().height * 0.7)
    padding: 0
    margins: Kirigami.Units.largeSpacing
    modal: false
    focus: true
    // A press on the button must not close the popup: the click of the button then opens it again.
    closePolicy: QQC2.Popup.CloseOnEscape | QQC2.Popup.CloseOnPressOutsideParent
    onOpened: Offline.refreshFreeSpace()

    // The content exists only while the popup is open. A closed popup builds no rows and asks for no cover.
    contentItem: Loader {
        active: root.visible
        sourceComponent: content
    }

    Component {
        id: content

        ColumnLayout {
            spacing: 0

            readonly property bool statusShown: problem.visible || move.visible || run.visible || failures.visible

            // (a) The title row.
            RowLayout {
                Layout.fillWidth: true
                Layout.margins: Kirigami.Units.largeSpacing

                Kirigami.Heading {
                    level: 4
                    text: i18nc("@title", "Downloads")
                    elide: Text.ElideRight
                    Layout.fillWidth: true
                }
                QQC2.ToolButton {
                    objectName: "offlinePauseButton"
                    visible: Offline.waitingCount > 0
                    icon.name: Offline.paused ? "media-playback-start" : "media-playback-pause"
                    display: QQC2.AbstractButton.IconOnly
                    text: Offline.paused ? i18nc("@info:tooltip", "Resume the downloads") : i18nc("@info:tooltip", "Pause the downloads")
                    Accessible.name: text
                    onClicked: Offline.paused ? Offline.resume() : Offline.pause()

                    QQC2.ToolTip.text: text
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                }
                QQC2.ToolButton {
                    objectName: "offlineSettingsButton"
                    icon.name: "configure"
                    display: QQC2.AbstractButton.IconOnly
                    text: i18nc("@info:tooltip", "Offline settings")
                    Accessible.name: text
                    onClicked: {
                        root.close();
                        applicationWindow().openSettings("offline");
                    }

                    QQC2.ToolTip.text: text
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                }
            }

            Kirigami.Separator {
                Layout.fillWidth: true
            }

            // (b) A problem that stops all downloads.
            Kirigami.InlineMessage {
                id: problem

                objectName: "offlineProblemMessage"
                Layout.fillWidth: true
                type: Kirigami.MessageType.Error
                visible: Offline.problem !== Offline.NoProblem
                text: Offline.problemText
                actions: [
                    Kirigami.Action {
                        readonly property bool folder: Offline.problem === Offline.FolderMissing

                        icon.name: folder ? "document-open-folder" : "view-refresh"
                        text: folder ? i18nc("@action:button", "Choose folder…") : i18nc("@action:button", "Try again")
                        onTriggered: {
                            if (folder) {
                                root.close();
                                applicationWindow().openSettings("offline");
                            } else {
                                Offline.resume();
                            }
                        }
                    }
                ]
            }

            // (c) The move of the folder.
            RowLayout {
                id: move

                Layout.fillWidth: true
                Layout.margins: Kirigami.Units.largeSpacing
                visible: Offline.moving
                spacing: Kirigami.Units.largeSpacing

                QQC2.Label {
                    text: i18nc("@info:progress", "Moving files: %1 of %2", Offline.moveFilesDone, Offline.moveFilesTotal)
                    elide: Text.ElideRight
                }
                QQC2.ProgressBar {
                    Layout.fillWidth: true
                    from: 0
                    to: 1
                    value: Offline.moveProgress
                }
                QQC2.Button {
                    objectName: "offlineMoveCancelButton"
                    text: i18nc("@action:button", "Cancel")
                    onClicked: Offline.cancelMove()
                }
            }

            // (d) The run of the downloads.
            ColumnLayout {
                id: run

                Layout.fillWidth: true
                Layout.margins: Kirigami.Units.largeSpacing
                visible: Offline.waitingCount > 0 && !Offline.moving
                spacing: Kirigami.Units.smallSpacing

                QQC2.Label {
                    objectName: "offlineRunLabel"
                    Layout.fillWidth: true
                    elide: Text.ElideRight
                    text: {
                        if (Backend.offlineMode.offline) {
                            return i18nc("@info:status", "Downloads wait until the application is online");
                        }
                        if (Offline.paused) {
                            return i18ncp("@info:status", "Paused: %1 song waits", "Paused: %1 songs wait", Offline.waitingCount);
                        }
                        if (Offline.problem !== Offline.NoProblem) {
                            return i18ncp("@info:status", "%1 song waits", "%1 songs wait", Offline.waitingCount);
                        }
                        return i18nc("@info:progress", "Downloading %1 of %2", Math.min(Offline.batchDone + 1, Offline.batchTotal), Offline.batchTotal);
                    }
                }
                QQC2.ProgressBar {
                    objectName: "offlineRunProgress"
                    Layout.fillWidth: true
                    visible: !Backend.offlineMode.offline && !Offline.paused && Offline.problem === Offline.NoProblem
                    from: 0
                    to: 1
                    value: Math.max(0, Offline.progress)
                }
            }

            // (e) The failures.
            RowLayout {
                id: failures

                Layout.fillWidth: true
                Layout.margins: Kirigami.Units.largeSpacing
                visible: Offline.failedCount > 0
                spacing: Kirigami.Units.largeSpacing

                Kirigami.Icon {
                    source: "state-error"
                    implicitWidth: Kirigami.Units.iconSizes.small
                    implicitHeight: implicitWidth
                }
                QQC2.Label {
                    Layout.fillWidth: true
                    elide: Text.ElideRight
                    text: i18ncp("@info:status", "%1 download failed", "%1 downloads failed", Offline.failedCount)
                }
                QQC2.Button {
                    objectName: "offlineRetryButton"
                    icon.name: "view-refresh"
                    text: i18nc("@action:button", "Try again")
                    enabled: !Backend.offlineMode.offline
                    onClicked: Offline.retryFailed()
                }
            }

            Kirigami.Separator {
                Layout.fillWidth: true
                visible: parent.statusShown
            }

            // (f) The list of the pins.
            QQC2.ScrollView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.preferredHeight: pinList.count === 0 ? Kirigami.Units.gridUnit * 6 : Math.min(pinList.contentHeight, Kirigami.Units.gridUnit * 18)

                ListView {
                    id: pinList

                    objectName: "offlinePinList"
                    model: Offline.pins
                    clip: true
                    keyNavigationEnabled: true
                    activeFocusOnTab: true

                    delegate: QQC2.ItemDelegate {
                        id: delegate

                        required property int kind
                        required property string itemId
                        required property string name
                        required property string coverArtId
                        required property string detail
                        required property int itemState
                        required property int songCount
                        required property int playableCount
                        required property int pendingCount

                        objectName: "offlinePinRow"
                        width: ListView.view.width
                        // A song has nothing to open.
                        hoverEnabled: kind !== Offline.Song
                        highlighted: false
                        onClicked: root.openItem(kind, itemId, name)
                        Keys.onReturnPressed: clicked()
                        Keys.onEnterPressed: clicked()
                        Keys.onDeletePressed: root.removePin(kind, itemId, name)

                        contentItem: RowLayout {
                            spacing: Kirigami.Units.largeSpacing

                            CoverArt {
                                implicitWidth: Kirigami.Units.gridUnit * 2.5
                                coverArtId: delegate.coverArtId
                                fallbackIcon: delegate.kind === Offline.Playlist ? "view-media-playlist" : delegate.kind === Offline.Song ? "view-media-track" : "media-optical-audio"
                            }
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 0

                                QQC2.Label {
                                    Layout.fillWidth: true
                                    text: delegate.name
                                    elide: Text.ElideRight
                                }
                                QQC2.Label {
                                    Layout.fillWidth: true
                                    text: delegate.detail
                                    elide: Text.ElideRight
                                    opacity: 0.7
                                    font: Kirigami.Theme.smallFont
                                }
                                QQC2.ProgressBar {
                                    Layout.fillWidth: true
                                    visible: delegate.pendingCount > 0
                                    from: 0
                                    to: delegate.songCount
                                    value: delegate.playableCount
                                }
                            }
                            OfflineStateIcon {
                                itemState: delegate.itemState
                            }
                            QQC2.ToolButton {
                                objectName: "offlinePinRemoveButton"
                                icon.name: "list-remove"
                                display: QQC2.AbstractButton.IconOnly
                                text: i18nc("@info:tooltip", "Remove from offline")
                                Accessible.name: text
                                onClicked: root.removePin(delegate.kind, delegate.itemId, delegate.name)

                                QQC2.ToolTip.text: text
                                QQC2.ToolTip.visible: hovered
                                QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                            }
                        }
                    }

                    Kirigami.PlaceholderMessage {
                        anchors.centerIn: parent
                        width: parent.width - Kirigami.Units.largeSpacing * 4
                        visible: pinList.count === 0
                        text: i18nc("@info:placeholder", "Nothing is available offline")
                    }
                }
            }

            // (g) The footer.
            Kirigami.Separator {
                Layout.fillWidth: true
            }
            QQC2.Label {
                objectName: "offlineSpaceLabel"
                Layout.fillWidth: true
                Layout.margins: Kirigami.Units.largeSpacing
                opacity: 0.7
                elide: Text.ElideRight
                text: Offline.freeText.length > 0
                    ? i18nc("@info used and free disk space", "%1 used · %2 free", Offline.usedText, Offline.freeText)
                    : i18nc("@info used disk space", "%1 used", Offline.usedText)
            }
        }
    }

    // The dialog stays open when the popup closes, so the window is its parent.
    Kirigami.PromptDialog {
        id: removeDialog

        objectName: "offlineRemoveDialog"
        parent: applicationWindow().QQC2.Overlay.overlay
        title: i18nc("@title:dialog", "Remove from offline")
        subtitle: i18nc("@info", "Remove “%1” from offline? The downloaded files are deleted.", root.removeName)
        standardButtons: Kirigami.Dialog.Cancel
        customFooterActions: [
            Kirigami.Action {
                objectName: "offlineRemoveConfirmAction"
                text: i18nc("@action:button", "Remove")
                icon.name: "list-remove"
                onTriggered: {
                    removeDialog.close();
                    Offline.setPinned(root.removeKind, root.removeItemId, root.removeName, false);
                }
            }
        ]
    }
}
