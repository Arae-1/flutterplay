// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

SettingsPage {
    resettable: false
    title: i18nc("@title", "Library")

    readonly property bool hasSynced: Backend.lastSyncTime instanceof Date && !isNaN(Backend.lastSyncTime.getTime())

    Kirigami.FormLayout {
        QQC2.Label {
            objectName: "lastSyncLabel"
            Kirigami.FormData.label: i18nc("@label", "Last sync:")
            text: hasSynced ? Qt.formatDateTime(Backend.lastSyncTime, Locale.LongFormat) : i18nc("@info", "Never")
        }

        RowLayout {
            Kirigami.FormData.label: ""
            spacing: Kirigami.Units.smallSpacing

            QQC2.Button {
                objectName: "syncNowButton"
                icon.name: "view-refresh"
                text: i18nc("@action:button", "Sync now")
                enabled: !Backend.syncing && !Backend.offlineMode.offline
                onClicked: Backend.refresh(true)

                QQC2.ToolTip.text: i18nc("@info:tooltip", "Not available in offline mode")
                QQC2.ToolTip.visible: hovered && Backend.offlineMode.offline
                QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            }
            QQC2.Label {
                visible: Backend.syncing
                text: Backend.syncStatus
                opacity: 0.7
            }
        }

        Kirigami.InlineMessage {
            Kirigami.FormData.isSection: true
            Layout.fillWidth: true
            type: Kirigami.MessageType.Error
            visible: Backend.syncError.length > 0
            text: Backend.syncError
        }
    }
}
