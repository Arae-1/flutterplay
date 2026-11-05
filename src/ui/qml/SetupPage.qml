// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import Aero
import local.arae.araeplay.app

AppPage {
    id: root

    title: i18nc("@title", "Connect to server")
    padding: Theme.spacingLarge
    refreshable: false

    readonly property bool connecting: Backend.state === Backend.Connecting

    function connectNow(): void {
        if (!connecting) {
            Backend.connectToServer(nameField.text, addressField.text, userField.text, passwordField.text);
        }
    }

    QQC2.Dialog {
        id: plainHttpDialog

        parent: QQC2.Overlay.overlay
        width: 420
        title: i18nc("@title:dialog", "Connect without encryption?")
        onClosed: Backend.cancelPlainHttp()

        contentItem: QQC2.Label {
            text: i18nc("@info", "Other devices on the network can read the music and the login token.")
            wrapMode: Text.Wrap
        }

        footer: RowLayout {
            spacing: Theme.spacingMedium

            Item {
                Layout.fillWidth: true
            }
            QQC2.Button {
                text: i18nc("@action:button", "Cancel")
                onClicked: plainHttpDialog.close()
            }
            QQC2.Button {
                highlighted: true
                icon.name: "network-connect"
                text: i18nc("@action:button", "Connect")
                onClicked: {
                    Backend.confirmPlainHttp();
                    plainHttpDialog.close();
                }
            }
            Item {
                implicitWidth: Theme.spacingSmall
            }
        }
    }

    Connections {
        target: Backend
        function onPlainHttpConfirmationChanged(): void {
            if (Backend.awaitingPlainHttpConfirmation) {
                plainHttpDialog.open();
            }
        }
    }

    GlassPanel {
        anchors.centerIn: parent
        width: Math.min(parent.width, 480)
        height: form.implicitHeight + Theme.spacingLarge * 2
        topColor: Theme.cardTop
        bottomColor: Theme.cardBottom

        ColumnLayout {
            id: form
            anchors.fill: parent
            anchors.margins: Theme.spacingLarge
            spacing: Theme.spacingLarge

            Message {
                Layout.fillWidth: true
                kind: Message.Error
                visible: Backend.errorMessage.length > 0
                text: Backend.errorMessage
            }

            Message {
                Layout.fillWidth: true
                kind: Message.Warning
                visible: addressField.text.length > 0 && Backend.isPlainHttp(addressField.text)
                text: i18nc("@info", "This address does not use encryption. Other devices on the network can read the music and the login token.")
            }

            GridLayout {
                Layout.fillWidth: true
                columns: 2
                columnSpacing: Theme.spacingLarge
                rowSpacing: Theme.spacingMedium

                QQC2.Label {
                    text: i18nc("@label:textbox", "Name:")
                    Layout.alignment: Qt.AlignRight
                }
                QQC2.TextField {
                    id: nameField
                    Layout.fillWidth: true
                    text: Backend.profileName
                    enabled: !root.connecting
                    onAccepted: addressField.forceActiveFocus()
                }

                QQC2.Label {
                    text: i18nc("@label:textbox", "Server address:")
                    Layout.alignment: Qt.AlignRight
                }
                QQC2.TextField {
                    id: addressField
                    Layout.fillWidth: true
                    text: Backend.serverUrl
                    placeholderText: i18nc("@info:placeholder", "https://music.example.org")
                    inputMethodHints: Qt.ImhUrlCharactersOnly | Qt.ImhNoPredictiveText
                    enabled: !root.connecting
                    onAccepted: userField.forceActiveFocus()
                }

                QQC2.Label {
                    text: i18nc("@label:textbox", "User name:")
                    Layout.alignment: Qt.AlignRight
                }
                QQC2.TextField {
                    id: userField
                    Layout.fillWidth: true
                    text: Backend.userName
                    enabled: !root.connecting
                    onAccepted: passwordField.forceActiveFocus()
                }

                QQC2.Label {
                    text: i18nc("@label:textbox", "Password:")
                    Layout.alignment: Qt.AlignRight
                }
                QQC2.TextField {
                    id: passwordField
                    Layout.fillWidth: true
                    echoMode: TextInput.Password
                    enabled: !root.connecting
                    onAccepted: root.connectNow()
                }

                Item {
                    implicitWidth: 1
                }
                RowLayout {
                    spacing: Theme.spacingMedium

                    QQC2.Button {
                        highlighted: true
                        icon.name: "network-connect"
                        text: i18nc("@action:button", "Connect")
                        enabled: !root.connecting && addressField.text.length > 0 && userField.text.length > 0 && passwordField.text.length > 0
                        onClicked: root.connectNow()
                    }

                    QQC2.BusyIndicator {
                        running: root.connecting
                        visible: root.connecting
                    }
                }
            }
        }
    }
}
