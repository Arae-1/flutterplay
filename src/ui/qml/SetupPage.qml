// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

Kirigami.Page {
    id: root

    title: i18nc("@title", "Connect to server")

    readonly property bool connecting: Backend.state === Backend.Connecting

    function connectNow(): void {
        if (!connecting) {
            Backend.connectToServer(nameField.text, addressField.text, userField.text, passwordField.text);
        }
    }

    Kirigami.PromptDialog {
        id: plainHttpDialog

        objectName: "plainHttpDialog"
        title: i18nc("@title:dialog", "Connect without encryption?")
        subtitle: i18nc("@info", "Other devices on the network can read the music and the login token.")
        standardButtons: Kirigami.Dialog.Cancel
        customFooterActions: [
            Kirigami.Action {
                text: i18nc("@action:button", "Connect")
                icon.name: "network-connect"
                onTriggered: {
                    Backend.confirmPlainHttp();
                    plainHttpDialog.close();
                }
            }
        ]
        onClosed: Backend.cancelPlainHttp()
    }

    Connections {
        target: Backend
        function onPlainHttpConfirmationChanged(): void {
            if (Backend.awaitingPlainHttpConfirmation) {
                plainHttpDialog.open();
            }
        }
    }

    ColumnLayout {
        anchors.horizontalCenter: parent.horizontalCenter
        width: Math.min(parent.width, Kirigami.Units.gridUnit * 28)
        spacing: Kirigami.Units.largeSpacing

        Kirigami.InlineMessage {
            Layout.fillWidth: true
            type: Kirigami.MessageType.Error
            visible: Backend.errorMessage.length > 0
            text: Backend.errorMessage
        }

        Kirigami.InlineMessage {
            Layout.fillWidth: true
            type: Kirigami.MessageType.Warning
            visible: addressField.text.length > 0 && Backend.isPlainHttp(addressField.text)
            text: i18nc("@info", "This address does not use encryption. Other devices on the network can read the music and the login token.")
        }

        Kirigami.FormLayout {
            Layout.fillWidth: true

            QQC2.TextField {
                id: nameField
                Kirigami.FormData.label: i18nc("@label:textbox", "Name:")
                Layout.fillWidth: true
                text: Backend.profileName
                enabled: !root.connecting
                onAccepted: addressField.forceActiveFocus()
            }

            QQC2.TextField {
                id: addressField
                Kirigami.FormData.label: i18nc("@label:textbox", "Server address:")
                Layout.fillWidth: true
                text: Backend.serverUrl
                placeholderText: i18nc("@info:placeholder", "https://music.example.org")
                inputMethodHints: Qt.ImhUrlCharactersOnly | Qt.ImhNoPredictiveText
                enabled: !root.connecting
                onAccepted: userField.forceActiveFocus()
            }

            QQC2.TextField {
                id: userField
                Kirigami.FormData.label: i18nc("@label:textbox", "User name:")
                Layout.fillWidth: true
                text: Backend.userName
                enabled: !root.connecting
                onAccepted: passwordField.forceActiveFocus()
            }

            QQC2.TextField {
                id: passwordField
                Kirigami.FormData.label: i18nc("@label:textbox", "Password:")
                Layout.fillWidth: true
                echoMode: TextInput.Password
                enabled: !root.connecting
                onAccepted: root.connectNow()
            }

            RowLayout {
                Kirigami.FormData.label: ""
                spacing: Kirigami.Units.smallSpacing

                QQC2.Button {
                    icon.name: "network-connect"
                    text: i18nc("@action:button", "Connect")
                    enabled: !root.connecting && addressField.text.length > 0 && userField.text.length > 0 && passwordField.text.length > 0
                    onClicked: root.connectNow()
                }

                QQC2.BusyIndicator {
                    running: root.connecting
                    visible: root.connecting
                    implicitHeight: Kirigami.Units.iconSizes.smallMedium
                    implicitWidth: implicitHeight
                }
            }
        }
    }
}
