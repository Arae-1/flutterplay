// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import Aero
import local.arae.araeplay.app

/// Shows the progress of the sync, or the reason that it failed.
ColumnLayout {
    spacing: Theme.spacingSmall

    Message {
        Layout.fillWidth: true
        kind: Message.Warning
        visible: Backend.state === Backend.Ready && Backend.errorMessage.length > 0
        text: Backend.errorMessage
    }

    Message {
        Layout.fillWidth: true
        kind: Message.Error
        visible: Backend.state === Backend.Ready && Backend.syncError.length > 0
        text: Backend.syncError

        QQC2.Button {
            visible: Backend.syncNeedsSignIn
            text: i18nc("@action:button", "Sign in again")
            icon.name: "network-connect"
            onClicked: Backend.signInAgain()
        }
        QQC2.Button {
            text: i18nc("@action:button", "Try again")
            icon.name: "view-refresh"
            onClicked: Backend.refresh()
        }
    }

    GlassPanel {
        Layout.fillWidth: true
        Layout.preferredHeight: 36
        visible: Backend.syncing
        topColor: Theme.barTop
        bottomColor: Theme.barBottom

        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: Theme.spacingLarge
            anchors.rightMargin: Theme.spacingLarge
            spacing: Theme.spacingMedium

            QQC2.BusyIndicator {
                running: Backend.syncing
                Layout.preferredWidth: Theme.iconSmall + 4
                Layout.preferredHeight: Theme.iconSmall + 4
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
