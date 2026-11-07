// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

/// The module of the side panel with the play queue: a header with the switch for the clock times, the list, and a footer with the time that is left.
PanelModule {
    moduleId: "queue"
    title: i18nc("@title:tab side panel", "Queue")
    iconName: "view-media-playlist"
    component: ColumnLayout {
        spacing: 0

        QQC2.ToolBar {
            Layout.fillWidth: true
            position: QQC2.ToolBar.Header

            contentItem: RowLayout {
                QQC2.Label {
                    Layout.fillWidth: true
                    text: i18nc("@title queue list", "Queue")
                    font.bold: true
                    elide: Text.ElideRight
                }
                QQC2.ToolButton {
                    objectName: "queueClockToggle"
                    icon.name: "clock"
                    display: QQC2.AbstractButton.IconOnly
                    checkable: true
                    checked: AppSettings.queueClockTimes
                    onToggled: AppSettings.queueClockTimes = checked
                    text: i18nc("@action:button", "Show clock times")
                    QQC2.ToolTip.text: text
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                }
            }
        }
        QueueList {
            Layout.fillWidth: true
            Layout.fillHeight: true
            compact: true
        }
        QQC2.ToolBar {
            objectName: "queueFooter"
            Layout.fillWidth: true
            position: QQC2.ToolBar.Footer
            visible: Player.queue.count > 0

            contentItem: QQC2.Label {
                id: summary

                objectName: "queueSummary"

                // The label fills the width. Its text changes each second, and the width of the label does not depend on it.
                text: i18np("%1 song · %2 left", "%1 songs · %2 left", Player.queue.count, Player.schedule.remainingText)
                elide: Text.ElideRight
                opacity: 0.7

                HoverHandler {
                    id: summaryHover
                }
                QQC2.ToolTip.visible: summaryHover.hovered
                QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                QQC2.ToolTip.text: i18nc("@info:tooltip", "Total length: %1", Player.schedule.totalText)
            }
        }
    }
}
