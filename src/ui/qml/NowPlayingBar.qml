// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

/// The song that plays with its cover and names, the buttons of the player, the position, and the volume.
/// From left to right: the cover, the three lines of text, the buttons (shuffle, repeat, and the play modes above
/// the previous, play, and next buttons), the heart, the seek bar, the volume, and the button of the queue.
/// All items except the cover have the same centre line.
ColumnLayout {
    id: root

    readonly property var controller: Player.controller
    readonly property var song: controller.currentSong
    /// The queue is in the side panel.
    readonly property bool queueShown: AppSettings.sidePanelVisible && (AppSettings.sidePanelModule === "queue" || AppSettings.sidePanelModule.length === 0)
    /// The width of the bar is too small for the album line and the seek bar in the first row.
    /// The album line goes and the seek bar moves to a row of its own.
    readonly property bool narrow: width < Kirigami.Units.gridUnit * 34
    /// The width of the bar is too small for the volume slider.
    readonly property bool compact: width < Kirigami.Units.gridUnit * 46
    /// The side of the cover: the height of the bar without the seek bar of a narrow bar.
    readonly property real coverSize: buttons.implicitHeight + 2 * Kirigami.Units.smallSpacing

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

    Kirigami.InlineMessage {
        Layout.fillWidth: true
        type: Kirigami.MessageType.Error
        visible: Annotations.errorMessage.length > 0
        text: Annotations.errorMessage
        actions: Kirigami.Action {
            text: i18nc("@action:button", "Dismiss")
            icon.name: "dialog-close"
            onTriggered: Annotations.dismissError()
        }
    }

    QQC2.ToolBar {
        Layout.fillWidth: true
        position: QQC2.ToolBar.Footer
        // The cover touches the edges of the bar. The other items have their own margins.
        padding: 0

        contentItem: ColumnLayout {
            spacing: 0

            RowLayout {
                Layout.fillWidth: true
                // The buttons have their own padding, so a small spacing gives a visible gap of about one grid unit.
                spacing: Kirigami.Units.smallSpacing

                CoverArt {
                    Layout.preferredWidth: root.coverSize
                    Layout.preferredHeight: root.coverSize
                    coverArtId: root.controller.hasSong ? root.song.coverArtId : ""
                }

                // The track, the album, and the artist. The box has one fixed width, so the buttons never move when the song
                // changes. A line that is wider than the box scrolls. Only a narrow window makes the box smaller.
                ColumnLayout {
                    objectName: "barTextBox"
                    // The box takes at most its fixed width. Only a row that is too narrow makes it smaller, down to the minimum.
                    Layout.fillWidth: true
                    Layout.alignment: Qt.AlignVCenter
                    // The gap to the cover is the large spacing. The gap to the buttons is one grid unit. Both include the spacing of the row.
                    Layout.leftMargin: Kirigami.Units.largeSpacing - Kirigami.Units.smallSpacing
                    Layout.rightMargin: Kirigami.Units.gridUnit - Kirigami.Units.smallSpacing
                    Layout.preferredWidth: Kirigami.Units.gridUnit * 8.5
                    Layout.maximumWidth: Kirigami.Units.gridUnit * 8.5
                    Layout.minimumWidth: Kirigami.Units.gridUnit * 3
                    spacing: 0

                    ScrollingText {
                        objectName: "barTitle"
                        Layout.fillWidth: true
                        text: root.controller.hasSong ? root.song.title : i18nc("@info:status", "Not playing")
                        font.bold: root.controller.hasSong
                        opacity: root.controller.hasSong ? 1 : 0.7
                    }
                    ScrollingText {
                        Layout.fillWidth: true
                        visible: !root.narrow && text.length > 0 && root.song.albumId.length > 0
                        clickable: true
                        text: root.controller.hasSong ? root.song.albumName : ""
                        onClicked: root.albumRequested(root.song.albumId, root.song.albumName)
                    }
                    ScrollingText {
                        Layout.fillWidth: true
                        visible: text.length > 0 && root.song.artistId.length > 0
                        clickable: true
                        text: root.controller.hasSong ? root.song.artistName : ""
                        onClicked: root.artistRequested(root.song.artistId, root.song.artistName)
                    }
                }

                GridLayout {
                    id: buttons

                    objectName: "barButtons"
                    columns: 3
                    rowSpacing: 0
                    columnSpacing: 0
                    Layout.alignment: Qt.AlignVCenter

                    ModeToggle {
                        active: Player.queue.shuffle
                        icon.name: "media-playlist-shuffle"
                        text: active ? i18nc("@action:button", "Shuffle: on") : i18nc("@action:button", "Shuffle: off")
                        onActivated: Player.queue.shuffle = !active
                    }
                    // One button for the three repeat modes. Each press goes to the next mode: off, all, once.
                    ModeToggle {
                        active: Player.queue.repeat !== PlayQueue.RepeatOff
                        icon.name: Player.queue.repeat === PlayQueue.RepeatOne ? "media-playlist-repeat-song" : "media-playlist-repeat"
                        text: Player.queue.repeat === PlayQueue.RepeatAll ? i18nc("@action:button", "Repeat: all") : Player.queue.repeat === PlayQueue.RepeatOne ? (Player.queue.modes.repeatCount === 1 ? i18nc("@action:button", "Repeat: once") : i18ncp("@action:button", "Repeat: %1 time", "Repeat: %1 times", Player.queue.modes.repeatCount)) : i18nc("@action:button", "Repeat: off")
                        onActivated: Player.queue.repeat = (Player.queue.repeat + 1) % 3
                    }
                    PlaybackModeButton {}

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
                }

                FavoriteButton {
                    objectName: "barFavoriteButton"
                    Layout.alignment: Qt.AlignVCenter
                    visible: root.controller.hasSong
                    item: root.song
                    starred: root.controller.hasSong && root.song.starred
                }

                SeekBar {
                    visible: !root.narrow
                    Layout.alignment: Qt.AlignVCenter
                    Layout.fillWidth: true
                    Layout.preferredWidth: Kirigami.Units.gridUnit * 12
                    Layout.minimumWidth: Kirigami.Units.gridUnit * 8
                }

                // The icon is a button that mutes. A second press brings the volume back.
                QQC2.ToolButton {
                    id: muteButton

                    property int volumeBeforeMute: 50

                    visible: !root.narrow
                    Layout.alignment: Qt.AlignVCenter
                    icon.name: root.controller.volume === 0 ? "audio-volume-muted" : root.controller.volume < 34 ? "audio-volume-low" : root.controller.volume < 67 ? "audio-volume-medium" : "audio-volume-high"
                    display: QQC2.AbstractButton.IconOnly
                    text: root.controller.volume === 0 ? i18nc("@action:button", "Unmute") : i18nc("@action:button", "Mute")
                    QQC2.ToolTip.text: text
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                    onClicked: {
                        if (root.controller.volume === 0) {
                            root.controller.volume = volumeBeforeMute;
                        } else {
                            volumeBeforeMute = root.controller.volume;
                            root.controller.volume = 0;
                        }
                    }
                }
                QQC2.Slider {
                    visible: !root.narrow && !root.compact
                    Layout.alignment: Qt.AlignVCenter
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

                // The queue is in the side panel. The button opens the panel with the queue, and closes it again.
                ModeToggle {
                    Layout.alignment: Qt.AlignVCenter
                    Layout.rightMargin: Kirigami.Units.smallSpacing
                    active: root.queueShown
                    icon.name: "view-media-playlist"
                    text: i18nc("@action:button", "Queue")
                    onActivated: {
                        if (root.queueShown) {
                            AppSettings.sidePanelVisible = false;
                        } else {
                            AppSettings.sidePanelModule = "queue";
                            AppSettings.sidePanelVisible = true;
                        }
                    }
                }
            }

            SeekBar {
                visible: root.narrow
                Layout.fillWidth: true
                Layout.leftMargin: Kirigami.Units.smallSpacing
                Layout.rightMargin: Kirigami.Units.smallSpacing
                Layout.bottomMargin: Kirigami.Units.smallSpacing
            }
        }
    }
}
