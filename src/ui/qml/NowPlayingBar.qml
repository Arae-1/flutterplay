// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

/// The song that plays, the transport buttons, the position, and the volume.
ColumnLayout {
    id: root

    readonly property var controller: Player.controller
    readonly property var song: controller.currentSong

    signal queueRequested

    spacing: 0

    Kirigami.InlineMessage {
        Layout.fillWidth: true
        type: Kirigami.MessageType.Error
        visible: Player.errorMessage.length > 0
        text: Player.errorMessage
        actions: Kirigami.Action {
            text: i18nc("@action:button", "Dismiss")
            icon.name: "dialog-close"
            onTriggered: Player.dismissError()
        }
    }

    QQC2.ToolBar {
        Layout.fillWidth: true
        position: QQC2.ToolBar.Footer

        contentItem: RowLayout {
            spacing: Kirigami.Units.smallSpacing

            CoverArt {
                implicitWidth: Kirigami.Units.gridUnit * 2.5
                coverArtId: root.controller.hasSong ? root.song.coverArtId : ""
            }

            ColumnLayout {
                Layout.preferredWidth: Kirigami.Units.gridUnit * 12
                Layout.maximumWidth: Kirigami.Units.gridUnit * 16
                spacing: 0

                QQC2.Label {
                    Layout.fillWidth: true
                    text: root.controller.hasSong ? root.song.title : i18nc("@info:status", "Not playing")
                    font.bold: root.controller.hasSong
                    opacity: root.controller.hasSong ? 1 : 0.7
                    elide: Text.ElideRight
                }
                QQC2.Label {
                    Layout.fillWidth: true
                    visible: root.controller.hasSong
                    text: root.controller.hasSong ? root.song.artistName : ""
                    opacity: 0.7
                    elide: Text.ElideRight
                }
            }

            QQC2.ToolButton {
                icon.name: "media-skip-backward"
                enabled: root.controller.hasSong
                display: QQC2.AbstractButton.IconOnly
                text: i18nc("@action:button", "Previous")
                QQC2.ToolTip.text: text
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                onClicked: root.controller.previous()
            }
            QQC2.ToolButton {
                icon.name: root.controller.playing ? "media-playback-pause" : "media-playback-start"
                enabled: root.controller.hasSong
                display: QQC2.AbstractButton.IconOnly
                text: root.controller.playing ? i18nc("@action:button", "Pause") : i18nc("@action:button", "Play")
                QQC2.ToolTip.text: text
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                onClicked: root.controller.togglePlayPause()
            }
            QQC2.ToolButton {
                icon.name: "media-skip-forward"
                enabled: root.controller.hasNext
                display: QQC2.AbstractButton.IconOnly
                text: i18nc("@action:button", "Next")
                QQC2.ToolTip.text: text
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                onClicked: root.controller.next()
            }

            QQC2.Label {
                Layout.preferredWidth: positionMetrics.advanceWidth
                horizontalAlignment: Text.AlignRight
                text: Backend.formatDuration(root.controller.positionMs)
                opacity: 0.7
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
                opacity: 0.7
            }
            TextMetrics {
                id: positionMetrics
                text: "00:00:00"
            }

            Kirigami.Icon {
                implicitWidth: Kirigami.Units.iconSizes.small
                implicitHeight: implicitWidth
                source: root.controller.volume === 0 ? "audio-volume-muted" : root.controller.volume < 34 ? "audio-volume-low" : root.controller.volume < 67 ? "audio-volume-medium" : "audio-volume-high"
            }
            QQC2.Slider {
                Layout.preferredWidth: Kirigami.Units.gridUnit * 6
                from: 0
                to: 100
                stepSize: 1
                value: root.controller.volume
                onMoved: root.controller.volume = value
                QQC2.ToolTip.text: i18nc("@info:tooltip volume in percent", "Volume: %1%", Math.round(value))
                QQC2.ToolTip.visible: hovered || pressed
                QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            }

            QQC2.ToolButton {
                icon.name: "view-media-playlist"
                display: QQC2.AbstractButton.IconOnly
                text: i18nc("@action:button", "Queue")
                QQC2.ToolTip.text: text
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                onClicked: root.queueRequested()
            }
        }
    }
}
