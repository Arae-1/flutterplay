// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The song that plays with its cover and names, the buttons of the player, the position, and the volume.
/// From left to right: the cover, the three lines of text, the buttons (shuffle, repeat, and the play modes above
/// the previous, play, and next buttons), the heart, the seek bar, the volume, and the button of the queue.
/// All items except the cover have the same centre line.
ColumnLayout {
    id: root

    readonly property var controller: Player.controller
    readonly property var song: controller.currentSong
    /// The ids of the artist and the album of the song. A song of a group gets them from the server a short time after it starts.
    readonly property var links: Player.currentLinks
    /// The queue is in the side panel.
    readonly property bool queueShown: AppSettings.sidePanelVisible && (AppSettings.sidePanelModule === "queue" || AppSettings.sidePanelModule.length === 0)
    /// The width of the bar is too small for the album line and the seek bar in the first row.
    /// The album line goes and the seek bar moves to a row of its own.
    readonly property bool narrow: width < Kirigami.Units.gridUnit * 34
    /// The width of the bar is too small for the volume slider.
    readonly property bool compact: width < Kirigami.Units.gridUnit * 46
    /// The side of the cover: the height of the bar without the seek bar of a narrow bar.
    readonly property real coverSize: buttons.implicitHeight + 2 * Kirigami.Units.smallSpacing

    /// The user clicked the name of the group.
    signal groupRequested

    readonly property var group: Player.group
    /// The shuffle and the repeat mode that the bar shows: the ones of the group while the device is in a group.
    readonly property bool shuffleOn: group.inGroup ? group.shuffle : Player.queue.shuffle
    readonly property int repeatMode: group.inGroup ? group.repeat : Player.queue.repeat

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

        contentItem: Item {
            implicitWidth: barContent.implicitWidth
            implicitHeight: barContent.implicitHeight

            VisualiserView {
                objectName: "visualiserBarBackdrop"
                anchors.fill: parent
                visible: Visualiser.enabled && Visualiser.showInBottomBarBackdrop
                backdropMode: true
                interactive: false
            }

            ColumnLayout {
                id: barContent

                anchors.fill: parent
                spacing: 0

            RowLayout {
                Layout.fillWidth: true
                // The buttons have their own padding, so a small spacing gives a visible gap of about one grid unit.
                spacing: Kirigami.Units.smallSpacing

                CoverArt {
                    Layout.preferredWidth: root.coverSize
                    Layout.preferredHeight: root.coverSize
                    coverArtId: root.controller.hasSong ? root.song.coverArtKey : ""
                    fallbackIcon: root.controller.hasSong && root.song.radio ? "radio" : "media-optical-audio"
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
                        albumId: root.controller.hasSong ? root.links.albumId : ""
                        songId: root.controller.hasSong ? root.song.id : ""
                        pageTitle: root.controller.hasSong ? root.song.albumName : ""
                        font.bold: root.controller.hasSong
                        opacity: root.controller.hasSong ? 1 : 0.7
                    }
                    // The names show whenever the song has them. A name is a link when the id is known.
                    ScrollingText {
                        objectName: "barAlbum"
                        Layout.fillWidth: true
                        visible: !root.narrow && text.length > 0
                        albumId: root.links.albumId
                        text: root.controller.hasSong ? root.song.albumName : ""
                    }
                    ScrollingText {
                        objectName: "barArtist"
                        Layout.fillWidth: true
                        visible: text.length > 0
                        artistId: root.links.artistId
                        text: root.controller.hasSong ? root.song.artistName : ""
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
                        active: root.shuffleOn
                        enabled: root.group.canControl
                        icon.name: "media-playlist-shuffle"
                        text: active ? i18nc("@action:button", "Shuffle: on") : i18nc("@action:button", "Shuffle: off")
                        onActivated: Player.controller.setShuffle(!active)
                    }
                    // One button for the three repeat modes. Each press goes to the next mode: off, all, once.
                    ModeToggle {
                        active: root.repeatMode !== PlayQueue.RepeatOff
                        enabled: root.group.canControl
                        icon.name: root.repeatMode === PlayQueue.RepeatOne ? "media-playlist-repeat-song" : "media-playlist-repeat"
                        text: root.repeatMode === PlayQueue.RepeatAll ? i18nc("@action:button", "Repeat: all") : root.repeatMode === PlayQueue.RepeatOne ? (Player.queue.modes.repeatCount === 1 ? i18nc("@action:button", "Repeat: once") : i18ncp("@action:button", "Repeat: %1 time", "Repeat: %1 times", Player.queue.modes.repeatCount)) : i18nc("@action:button", "Repeat: off")
                        onActivated: Player.controller.setRepeat((root.repeatMode + 1) % 3)
                    }
                    PlaybackModeButton {}

                    TransportButtons {
                        Layout.columnSpan: 3
                    }
                }

                CurrentFavoriteButton {
                    objectName: "barFavoriteButton"
                    Layout.alignment: Qt.AlignVCenter
                }

                // The seek bar is in the middle of the cell. The strip of the visualiser is in the free space below the slider, so it adds
                // no width and no height to the bar. The narrow bar has no strip: its seek bar is in a row of its own.
                Item {
                    visible: !root.narrow
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.preferredWidth: Kirigami.Units.gridUnit * 12
                    Layout.minimumWidth: Kirigami.Units.gridUnit * 8
                    implicitHeight: seekBar.implicitHeight

                    SeekBar {
                        id: seekBar

                        objectName: "barSeekBar"
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                    }
                    VisualiserStrip {
                        objectName: "visualiserStrip"
                        allowed: !root.narrow
                        // The strip starts where the slider starts.
                        anchors.left: parent.left
                        anchors.leftMargin: seekBar.timeWidth + Kirigami.Units.smallSpacing
                        anchors.right: parent.right
                        anchors.rightMargin: seekBar.timeWidth + Kirigami.Units.smallSpacing
                        anchors.bottom: parent.bottom
                        anchors.bottomMargin: Kirigami.Units.smallSpacing
                        height: Math.min(Visualiser.stripHeight, Math.max(Kirigami.Units.gridUnit, Math.floor((parent.height - seekBar.height) / 2) - Kirigami.Units.smallSpacing))
                    }
                }

                // The name of the group, while the device is in a group. A click opens the page of the group.
                QQC2.ToolButton {
                    objectName: "groupChip"
                    visible: root.group.inGroup
                    Layout.alignment: Qt.AlignVCenter
                    Layout.maximumWidth: Kirigami.Units.gridUnit * 9
                    icon.name: "system-users"
                    display: root.narrow ? QQC2.AbstractButton.IconOnly : QQC2.AbstractButton.TextBesideIcon
                    text: root.group.reconnecting ? GroupText.reconnecting() : root.group.groupName
                    QQC2.ToolTip.text: i18nc("@info:tooltip %1 is the name of the group", "Listen together: %1", root.group.groupName)
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                    onClicked: root.groupRequested()
                }

                SpeedButton {
                    objectName: "barSpeed"
                    Layout.alignment: Qt.AlignVCenter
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
                    objectName: "volumeSlider"
                    visible: !root.narrow && !root.compact
                    Layout.alignment: Qt.AlignVCenter
                    Layout.preferredWidth: Kirigami.Units.gridUnit * 6
                    from: 0
                    to: 100
                    stepSize: 1
                    Kirigami.StyleHints.tickMarkStepSize: -1 // The style draws no tick marks. The slider keeps its step.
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
}
