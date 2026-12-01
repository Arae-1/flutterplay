// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// Shows the progress of the sync, or the reason that it failed.
ColumnLayout {
    spacing: 0

    Kirigami.InlineMessage {
        Layout.fillWidth: true
        type: Kirigami.MessageType.Warning
        visible: Backend.state === Backend.Ready && Backend.errorMessage.length > 0
        text: Backend.errorMessage
    }

    Kirigami.InlineMessage {
        Layout.fillWidth: true
        type: Kirigami.MessageType.Error
        visible: Backend.state === Backend.Ready && Backend.syncError.length > 0
        text: Backend.syncError
        actions: [
            Kirigami.Action {
                text: i18nc("@action:button", "Sign in again")
                icon.name: "network-connect"
                visible: Backend.syncNeedsSignIn
                onTriggered: Backend.signInAgain()
            },
            Kirigami.Action {
                text: i18nc("@action:button", "Try again")
                icon.name: "view-refresh"
                onTriggered: Backend.refresh(true)
            }
        ]
    }

    QQC2.ToolBar {
        Layout.fillWidth: true
        visible: Backend.syncing
        position: QQC2.ToolBar.Footer

        contentItem: RowLayout {
            spacing: Kirigami.Units.smallSpacing

            QQC2.BusyIndicator {
                running: Backend.syncing
                implicitHeight: Kirigami.Units.iconSizes.small
                implicitWidth: implicitHeight
            }
            QQC2.Label {
                text: Backend.syncStatus
                elide: Text.ElideRight
            }
            QQC2.ProgressBar {
                Layout.fillWidth: true
                from: 0
                to: 1
                value: Backend.syncProgress
                indeterminate: Backend.syncProgress < 0
            }
        }
    }
}
