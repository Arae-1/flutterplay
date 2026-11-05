// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import Aero
import local.arae.araeplay.app

AppPage {
    title: i18nc("@title", "Server")
    padding: Theme.spacingLarge
    refreshable: false

    QQC2.Dialog {
        id: forgetDialog

        parent: QQC2.Overlay.overlay
        width: 420
        title: i18nc("@title:dialog", "Remove server")

        contentItem: QQC2.Label {
            text: i18nc("@info", "The saved password and the library cache are deleted.")
            wrapMode: Text.Wrap
        }

        footer: RowLayout {
            spacing: Theme.spacingMedium

            Item {
                Layout.fillWidth: true
            }
            QQC2.Button {
                text: i18nc("@action:button", "Cancel")
                onClicked: forgetDialog.close()
            }
            QQC2.Button {
                highlighted: true
                icon.name: "edit-delete"
                text: i18nc("@action:button", "Remove")
                onClicked: {
                    forgetDialog.close();
                    Backend.forgetServer();
                }
            }
            Item {
                implicitWidth: Theme.spacingSmall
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
                kind: Message.Warning
                visible: Backend.usesPlainHttp
                text: i18nc("@info", "The connection to this server is not encrypted.")
            }

            GridLayout {
                Layout.fillWidth: true
                columns: 2
                columnSpacing: Theme.spacingLarge
                rowSpacing: Theme.spacingMedium

                QQC2.Label {
                    text: i18nc("@label", "Name:")
                    Layout.alignment: Qt.AlignRight
                }
                QQC2.Label {
                    Layout.fillWidth: true
                    text: Backend.serverName
                    elide: Text.ElideRight
                }

                QQC2.Label {
                    text: i18nc("@label", "Address:")
                    Layout.alignment: Qt.AlignRight
                }
                QQC2.Label {
                    Layout.fillWidth: true
                    text: Backend.serverUrl
                    elide: Text.ElideRight
                }

                QQC2.Label {
                    text: i18nc("@label", "User name:")
                    Layout.alignment: Qt.AlignRight
                }
                QQC2.Label {
                    Layout.fillWidth: true
                    text: Backend.userName
                    elide: Text.ElideRight
                }
            }

            RowLayout {
                Layout.alignment: Qt.AlignHCenter
                spacing: Theme.spacingMedium

                QQC2.Button {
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
}
