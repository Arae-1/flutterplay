// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import Aero

/// The transport buttons, the position, and the volume. No playback is connected yet, so all controls are off.
GlassPanel {
    id: root

    implicitHeight: 68
    topColor: Theme.barTop
    bottomColor: Theme.barBottom

    RowLayout {
        anchors.fill: parent
        anchors.leftMargin: Theme.spacingLarge
        anchors.rightMargin: Theme.spacingLarge
        spacing: Theme.spacingMedium

        QQC2.RoundButton {
            icon.name: "media-skip-backward"
            enabled: false
            display: QQC2.AbstractButton.IconOnly
            text: i18nc("@action:button", "Previous")
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
        }
        QQC2.RoundButton {
            highlighted: true
            icon.name: "media-playback-start"
            enabled: false
            display: QQC2.AbstractButton.IconOnly
            text: i18nc("@action:button", "Play")
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
        }
        QQC2.RoundButton {
            icon.name: "media-skip-forward"
            enabled: false
            display: QQC2.AbstractButton.IconOnly
            text: i18nc("@action:button", "Next")
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
        }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.leftMargin: Theme.spacingLarge
            spacing: 0

            QQC2.Label {
                Layout.fillWidth: true
                text: i18nc("@info:status", "Not playing")
                elide: Text.ElideRight
                color: Theme.textMuted
            }
            QQC2.Slider {
                Layout.fillWidth: true
                enabled: false
                from: 0
                to: 1
                value: 0
            }
        }

        Glyph {
            name: "audio-volume-high"
            opacity: 0.5
        }
        QQC2.Slider {
            Layout.preferredWidth: 110
            enabled: false
            from: 0
            to: 1
            value: 0.7
        }
    }
}
