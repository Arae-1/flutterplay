// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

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

        QQC2.Switch {
            objectName: "artistImagesBox"
            Kirigami.FormData.label: i18nc("@label:switch", "Images:")
            text: i18nc("@option:check", "Show artist images")
            checked: AppSettings.artistImages
            onToggled: AppSettings.artistImages = checked

            QQC2.ToolTip.text: i18nc("@info:tooltip", "Navidrome may fetch the images from outside services.")
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        }

        QQC2.Switch {
            objectName: "artistInfoBox"
            Kirigami.FormData.label: i18nc("@label:switch", "Info:")
            text: i18nc("@option:check", "Show artist info")
            checked: AppSettings.artistInfo
            onToggled: AppSettings.artistInfo = checked

            QQC2.ToolTip.text: i18nc("@info:tooltip", "Navidrome may fetch the information from outside services.")
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        }

        QQC2.Switch {
            objectName: "dynamicThemeBox"
            Kirigami.FormData.label: i18nc("@label:switch", "Theme:")
            text: i18nc("@option:check", "Colours from cover art")
            checked: AppSettings.dynamicTheme
            onToggled: AppSettings.dynamicTheme = checked
        }

        // The tool tip sits on a wrapper, because a switch that is off does not get the hover.
        Item {
            objectName: "closeToTrayRow"
            readonly property string hint: Tray.available ? i18nc("@info:tooltip", "Closing the window hides it. The playback goes on.") : i18nc("@info:tooltip", "No system tray available")

            Kirigami.FormData.label: i18nc("@label:switch", "Window:")
            implicitWidth: closeToTrayBox.implicitWidth
            implicitHeight: closeToTrayBox.implicitHeight

            HoverHandler {
                id: closeToTrayHover
            }
            QQC2.Switch {
                id: closeToTrayBox

                objectName: "closeToTrayBox"
                text: i18nc("@option:check", "Close to tray")
                enabled: Tray.available
                checked: AppSettings.closeToTray
                onToggled: AppSettings.closeToTray = checked
            }

            QQC2.ToolTip.text: hint
            QQC2.ToolTip.visible: closeToTrayHover.hovered
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
        }
    }
}
