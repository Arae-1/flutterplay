// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

SettingsPage {
    id: page

    title: i18nc("@title", "HTTP API")

    onResetConfirmed: AppSettings.resetHttpApi()

    Kirigami.FormLayout {
        QQC2.Switch {
            objectName: "httpApiEnabledBox"
            Kirigami.FormData.label: i18nc("@label:switch", "Server:")
            text: i18nc("@option:check", "Enable local HTTP API")
            checked: AppSettings.httpApiEnabled
            onToggled: AppSettings.httpApiEnabled = checked
        }

        QQC2.Label {
            objectName: "httpApiStatusLabel"
            Kirigami.FormData.label: i18nc("@label", "Status:")
            visible: AppSettings.httpApiEnabled || HttpApi.running || HttpApi.lastError.length > 0
            text: HttpApi.running
                ? i18nc("@info:status", "Listening on http://%1", HttpApi.boundAddress)
                : (HttpApi.lastError.length > 0
                    ? i18nc("@info:status", "Error: %1", HttpApi.lastError)
                    : i18nc("@info:status", "Stopped"))
        }

        QQC2.Switch {
            objectName: "httpApiLanBox"
            Kirigami.FormData.label: i18nc("@label:switch", "Network:")
            text: i18nc("@option:check", "Allow LAN connections")
            checked: AppSettings.httpApiLan
            onToggled: AppSettings.httpApiLan = checked
        }

        QQC2.SpinBox {
            objectName: "httpApiPortBox"
            Kirigami.FormData.label: i18nc("@label:spinbox", "Port:")
            from: 1024
            to: 65535
            editable: true
            value: AppSettings.httpApiPort
            onValueModified: AppSettings.httpApiPort = value
        }

        QQC2.Switch {
            objectName: "httpApiCorsBox"
            Kirigami.FormData.label: i18nc("@label:switch", "CORS:")
            text: i18nc("@option:check", "Enable CORS headers")
            checked: AppSettings.httpApiCorsEnabled
            onToggled: AppSettings.httpApiCorsEnabled = checked
        }

        RowLayout {
            Kirigami.FormData.label: i18nc("@label:textbox", "Bearer token:")
            spacing: Kirigami.Units.smallSpacing

            QQC2.TextField {
                id: tokenField

                property bool showToken: false

                objectName: "httpApiTokenField"
                Layout.minimumWidth: Kirigami.Units.gridUnit * 18
                echoMode: showToken ? TextInput.Normal : TextInput.Password
                inputMethodHints: Qt.ImhNoPredictiveText | Qt.ImhSensitiveData
                text: AppSettings.httpApiToken
                onEditingFinished: AppSettings.httpApiToken = text
            }

            QQC2.ToolButton {
                objectName: "httpApiTokenToggleButton"
                icon.name: tokenField.showToken ? "view-hidden" : "view-visible"
                display: QQC2.AbstractButton.IconOnly
                text: tokenField.showToken
                    ? i18nc("@action:button", "Hide token")
                    : i18nc("@action:button", "Show token")
                onClicked: tokenField.showToken = !tokenField.showToken

                QQC2.ToolTip.text: text
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            }

            QQC2.Button {
                objectName: "httpApiTokenRegenerateButton"
                icon.name: "view-refresh"
                text: i18nc("@action:button", "Regenerate")
                onClicked: AppSettings.regenerateHttpApiToken()
            }
        }
    }
}
