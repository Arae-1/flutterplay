// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

SettingsPage {
    title: i18nc("@title", "General")

    onResetConfirmed: AppSettings.resetGeneral()

    Kirigami.FormLayout {
        QQC2.Switch {
            objectName: "restoreQueueBox"
            Kirigami.FormData.label: i18nc("@label:switch", "Queue:")
            text: i18nc("@option:check", "Restore at start")
            checked: Player.restoreQueue
            onToggled: Player.restoreQueue = checked

            QQC2.ToolTip.text: i18nc("@info:tooltip", "Loads the queue that the server stores when the application starts. When this is off, the application starts with an empty queue.")
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        }
    }
}
