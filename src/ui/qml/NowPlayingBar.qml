// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

/// The song that plays with its cover, the transport buttons, the play modes, the position, and the volume.
ColumnLayout {
    id: root

    readonly property var controller: Player.controller
    readonly property var song: controller.currentSong

    /// The bar is too narrow for the volume slider.
    readonly property bool narrow: width < Kirigami.Units.gridUnit * 40

    signal queueRequested
    signal artistRequested(string artistId, string artistName)
    signal albumRequested(string albumId, string albumName)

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
            spacing: Kirigami.Units.largeSpacing

            CoverArt {
                Layout.alignment: Qt.AlignVCenter
                implicitWidth: Kirigami.Units.gridUnit * (root.narrow ? 2.5 : 3.5)
                coverArtId: root.controller.hasSong ? root.song.coverArtId : ""
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 0

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing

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

                    // The title, and the artist and the album on a second line. A long text is cut at the end.
                    ColumnLayout {
                        Layout.fillWidth: true
                        // The text takes the room that the buttons leave. Its own length does not ask for room.
                        Layout.preferredWidth: 0
                        Layout.minimumWidth: Kirigami.Units.gridUnit * 3
                        Layout.leftMargin: Kirigami.Units.smallSpacing
                        spacing: 0

                        QQC2.Label {
                            Layout.fillWidth: true
                            text: root.controller.hasSong ? root.song.title : i18nc("@info:status", "Not playing")
                            font.bold: root.controller.hasSong
                            opacity: root.controller.hasSong ? 1 : 0.7
                            elide: Text.ElideRight
                        }
                        RowLayout {
                            Layout.fillWidth: true
                            visible: root.controller.hasSong
                            spacing: Kirigami.Units.smallSpacing

                            Kirigami.LinkButton {
                                Layout.fillWidth: true
                                Layout.minimumWidth: 0
                                Layout.maximumWidth: implicitWidth
                                visible: text.length > 0 && root.song.artistId.length > 0
                                text: root.controller.hasSong ? root.song.artistName : ""
                                elide: Text.ElideRight
                                onClicked: root.artistRequested(root.song.artistId, root.song.artistName)
                            }
                            QQC2.Label {
                                visible: albumLink.visible && root.song.artistName.length > 0
                                text: "·"
                                opacity: 0.7
                            }
                            Kirigami.LinkButton {
                                id: albumLink

                                Layout.fillWidth: true
                                Layout.minimumWidth: 0
                                Layout.maximumWidth: implicitWidth
                                visible: text.length > 0 && root.song.albumId.length > 0
                                text: root.controller.hasSong ? root.song.albumName : ""
                                elide: Text.ElideRight
                                onClicked: root.albumRequested(root.song.albumId, root.song.albumName)
                            }
                            Item {
                                Layout.fillWidth: true
                            }
                        }
                    }

                    ModeToggle {
                        visible: !root.narrow
                        active: Player.queue.repeat === PlayQueue.RepeatAll
                        icon.name: "media-playlist-repeat"
                        text: i18nc("@action:button", "Repeat all")
                        onActivated: Player.queue.repeat = active ? PlayQueue.RepeatOff : PlayQueue.RepeatAll
                    }
                    ModeToggle {
                        visible: !root.narrow
                        active: Player.queue.repeat === PlayQueue.RepeatOne
                        icon.name: "media-playlist-repeat-song"
                        text: Player.queue.modes.repeatCount === 1 ? i18nc("@action:button", "Repeat once") : i18ncp("@action:button", "Repeat %1 time", "Repeat %1 times", Player.queue.modes.repeatCount)
                        onActivated: Player.queue.repeat = active ? PlayQueue.RepeatOff : PlayQueue.RepeatOne
                    }
                    ModeToggle {
                        visible: !root.narrow
                        active: Player.queue.shuffle
                        icon.name: "media-playlist-shuffle"
                        text: i18nc("@action:button", "Shuffle")
                        onActivated: Player.queue.shuffle = !active
                    }
                    // The menu has the other modes. The narrow bar has no room for the three buttons, so the menu also has them.
                    PlaybackModeButton {
                        showToggles: root.narrow
                    }

                    Kirigami.Icon {
                        visible: !root.narrow
                        implicitWidth: Kirigami.Units.iconSizes.small
                        implicitHeight: implicitWidth
                        source: root.controller.volume === 0 ? "audio-volume-muted" : root.controller.volume < 34 ? "audio-volume-low" : root.controller.volume < 67 ? "audio-volume-medium" : "audio-volume-high"
                    }
                    QQC2.Slider {
                        visible: !root.narrow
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

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing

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
                }
            }
        }
    }
}
