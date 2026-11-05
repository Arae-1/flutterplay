// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import Aero
import local.arae.araeplay.app

/// The song that plays, the transport buttons, the position, and the volume.
ColumnLayout {
    id: root

    readonly property var controller: Player.controller
    readonly property var song: controller.currentSong

    signal queueRequested

    spacing: Theme.spacingSmall

    Message {
        Layout.fillWidth: true
        kind: Message.Error
        visible: Player.errorMessage.length > 0
        text: Player.errorMessage

        QQC2.ToolButton {
            icon.name: "window-close"
            display: QQC2.AbstractButton.IconOnly
            text: i18nc("@action:button", "Dismiss")
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: 500
            onClicked: Player.dismissError()
        }
    }

    GlassPanel {
        Layout.fillWidth: true
        implicitHeight: 72
        topColor: Theme.barTop
        bottomColor: Theme.barBottom

        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: Theme.spacingLarge
            anchors.rightMargin: Theme.spacingLarge
            spacing: Theme.spacingMedium

            CoverArt {
                implicitWidth: 48
                coverArtId: root.controller.hasSong ? root.song.coverArtId : ""
            }

            ColumnLayout {
                Layout.preferredWidth: 200
                Layout.maximumWidth: 260
                spacing: 0

                QQC2.Label {
                    Layout.fillWidth: true
                    text: root.controller.hasSong ? root.song.title : i18nc("@info:status", "Not playing")
                    font.bold: root.controller.hasSong
                    color: root.controller.hasSong ? Theme.text : Theme.textMuted
                    elide: Text.ElideRight
                }
                QQC2.Label {
                    Layout.fillWidth: true
                    visible: root.controller.hasSong
                    text: root.controller.hasSong ? root.song.artistName : ""
                    color: Theme.textMuted
                    elide: Text.ElideRight
                }
            }

            QQC2.RoundButton {
                icon.name: "media-skip-backward"
                enabled: root.controller.hasSong
                display: QQC2.AbstractButton.IconOnly
                text: i18nc("@action:button", "Previous")
                QQC2.ToolTip.text: text
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.delay: 500
                onClicked: root.controller.previous()
            }
            QQC2.RoundButton {
                highlighted: true
                icon.name: root.controller.playing ? "media-playback-pause" : "media-playback-start"
                enabled: root.controller.hasSong
                display: QQC2.AbstractButton.IconOnly
                text: root.controller.playing ? i18nc("@action:button", "Pause") : i18nc("@action:button", "Play")
                QQC2.ToolTip.text: text
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.delay: 500
                onClicked: root.controller.togglePlayPause()
            }
            QQC2.RoundButton {
                icon.name: "media-skip-forward"
                enabled: root.controller.hasNext
                display: QQC2.AbstractButton.IconOnly
                text: i18nc("@action:button", "Next")
                QQC2.ToolTip.text: text
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.delay: 500
                onClicked: root.controller.next()
            }

            QQC2.Label {
                Layout.preferredWidth: positionMetrics.advanceWidth
                horizontalAlignment: Text.AlignRight
                text: Backend.formatDuration(root.controller.positionMs)
                color: Theme.textMuted
            }
            QQC2.Slider {
                id: seekSlider
                Layout.fillWidth: true
                enabled: root.controller.hasSong
                from: 0
                to: Math.max(1, root.controller.durationMs)
                // The slider follows the player, except while the user drags it. The seek happens when the user lets go.
                onPressedChanged: {
                    if (!pressed) {
                        root.controller.seek(value);
                    }
                }
            }
            Binding {
                target: seekSlider
                property: "value"
                value: root.controller.positionMs
                when: !seekSlider.pressed
            }
            QQC2.Label {
                Layout.preferredWidth: positionMetrics.advanceWidth
                text: Backend.formatDuration(root.controller.durationMs)
                color: Theme.textMuted
            }
            TextMetrics {
                id: positionMetrics
                text: "00:00:00"
            }

            Glyph {
                name: root.controller.volume === 0 ? "audio-volume-muted" : root.controller.volume < 34 ? "audio-volume-low" : root.controller.volume < 67 ? "audio-volume-medium" : "audio-volume-high"
            }
            QQC2.Slider {
                Layout.preferredWidth: 110
                from: 0
                to: 100
                stepSize: 1
                value: root.controller.volume
                onMoved: root.controller.volume = value
                QQC2.ToolTip.text: i18nc("@info:tooltip volume in percent", "Volume: %1%", Math.round(value))
                QQC2.ToolTip.visible: hovered || pressed
                QQC2.ToolTip.delay: 500
            }

            QQC2.ToolButton {
                icon.name: "view-media-playlist"
                display: QQC2.AbstractButton.IconOnly
                text: i18nc("@action:button", "Queue")
                QQC2.ToolTip.text: text
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.delay: 500
                onClicked: root.queueRequested()
            }
        }
    }
}
