// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

Kirigami.Page {
    title: i18nc("@title", "Server")

    Kirigami.PromptDialog {
        id: forgetDialog
        title: i18nc("@title:dialog", "Remove server")
        subtitle: i18nc("@info", "The saved password and the library cache are deleted.")
        standardButtons: Kirigami.Dialog.Cancel
        customFooterActions: [
            Kirigami.Action {
                text: i18nc("@action:button", "Remove")
                icon.name: "edit-delete"
                onTriggered: {
                    forgetDialog.close();
                    Backend.forgetServer();
                }
            }
        ]
    }

    ColumnLayout {
        anchors.horizontalCenter: parent.horizontalCenter
        width: Math.min(parent.width, Kirigami.Units.gridUnit * 28)
        spacing: Kirigami.Units.largeSpacing

        Kirigami.InlineMessage {
            Layout.fillWidth: true
            type: Kirigami.MessageType.Warning
            visible: Backend.usesPlainHttp
            text: i18nc("@info", "The connection to this server is not encrypted.")
        }

        Kirigami.FormLayout {
            Layout.fillWidth: true

            QQC2.Label {
                Kirigami.FormData.label: i18nc("@label", "Name:")
                text: Backend.serverName
            }
            QQC2.Label {
                Kirigami.FormData.label: i18nc("@label", "Address:")
                text: Backend.serverUrl
            }
            QQC2.Label {
                Kirigami.FormData.label: i18nc("@label", "User name:")
                text: Backend.userName
            }
            QQC2.Button {
                Kirigami.FormData.label: ""
                icon.name: "view-refresh"
                text: i18nc("@action:button", "Refresh library")
                enabled: !Backend.syncing
                onClicked: Backend.refresh(true)
            }
            QQC2.Button {
                icon.name: "network-connect"
                text: i18nc("@action:button", "Sign in again…")
                onClicked: Backend.signInAgain()
            }
            QQC2.Button {
                icon.name: "edit-delete"
                text: i18nc("@action:button", "Remove server…")
                onClicked: forgetDialog.open()
            }
        }
    }
}
