// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

QQC2.ToolBar {
    position: QQC2.ToolBar.Footer

    contentItem: RowLayout {
        spacing: Kirigami.Units.smallSpacing

        QQC2.ToolButton {
            icon.name: "media-skip-backward"
            enabled: false
            display: QQC2.AbstractButton.IconOnly
            text: i18nc("@action:button", "Previous")
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
        }
        QQC2.ToolButton {
            icon.name: "media-playback-start"
            enabled: false
            display: QQC2.AbstractButton.IconOnly
            text: i18nc("@action:button", "Play")
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
        }
        QQC2.ToolButton {
            icon.name: "media-skip-forward"
            enabled: false
            display: QQC2.AbstractButton.IconOnly
            text: i18nc("@action:button", "Next")
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
        }
        QQC2.Label {
            Layout.fillWidth: true
            text: i18nc("@info:status", "Not playing")
            elide: Text.ElideRight
            opacity: 0.7
        }
    }
}
