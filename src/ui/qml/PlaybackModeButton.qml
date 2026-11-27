// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// A button of the bar that opens the menu of the play modes.
QQC2.ToolButton {
    id: root

    readonly property var modes: Player.queue.modes

    objectName: "playbackModeButton"

    icon.name: "media-playlist-normal"
    display: QQC2.AbstractButton.IconOnly
    text: i18nc("@action:button", "Playback mode")
    QQC2.ToolTip.text: SleepTimer.active ? text + "\n" + SleepTimer.statusText : text
    QQC2.ToolTip.visible: hovered && !menu.visible
    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
    onClicked: menu.popup(root, 0, -menu.implicitHeight)

    // The badge of an active sleep timer: the time that is left, or only the icon while the timer waits for the end of a song.
    Rectangle {
        objectName: "sleepTimerBadge"
        visible: SleepTimer.active
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.margins: Kirigami.Units.smallSpacing / 2
        width: badgeRow.implicitWidth + Kirigami.Units.smallSpacing
        height: badgeRow.implicitHeight
        radius: Kirigami.Units.cornerRadius
        color: Qt.alpha(Kirigami.Theme.backgroundColor, 0.85)

        Row {
            id: badgeRow

            anchors.centerIn: parent
            spacing: 0

            Kirigami.Icon {
                source: "chronometer"
                width: Kirigami.Units.iconSizes.small / 1.5
                height: width
                anchors.verticalCenter: parent.verticalCenter
            }
            QQC2.Label {
                objectName: "sleepTimerBadgeText"
                visible: text.length > 0
                text: SleepTimer.badgeText
                font: Kirigami.Theme.smallFont
            }
        }
    }

    SleepTimerDialog {
        id: sleepDialog
    }

    BookmarkDialog {
        id: bookmarkDialog
    }

    QQC2.Menu {
        id: menu

        ModeMenuItem {
            active: root.modes.stopAfterCurrent
            text: i18nc("@action:inmenu", "Stop after current song")
            onActivated: root.modes.stopAfterCurrent = !active
        }
        ModeMenuItem {
            active: root.modes.autoContinue
            text: i18nc("@action:inmenu", "Add similar songs at the end")
            onActivated: root.modes.autoContinue = !active
        }
        ModeMenuItem {
            objectName: "privateModeItem"
            active: Scrobbler.privateMode
            text: i18nc("@action:inmenu", "Private mode (no scrobbling)")
            onActivated: Scrobbler.privateMode = !active
        }
        QQC2.MenuSeparator {}

        QQC2.Menu {
            title: i18nc("@title:menu", "Shuffle mode")

            ModeMenuItem {
                active: root.modes.shuffleStyle === PlaybackModes.ShuffleRandom
                text: i18nc("@action:inmenu", "Random songs")
                onActivated: root.modes.shuffleStyle = PlaybackModes.ShuffleRandom
            }
            ModeMenuItem {
                active: root.modes.shuffleStyle === PlaybackModes.ShuffleByAlbum
                text: i18nc("@action:inmenu", "Random albums")
                onActivated: root.modes.shuffleStyle = PlaybackModes.ShuffleByAlbum
            }
            ModeMenuItem {
                active: root.modes.shuffleStyle === PlaybackModes.ShuffleWeighted
                text: i18nc("@action:inmenu", "Weighted by rating and plays")
                onActivated: root.modes.shuffleStyle = PlaybackModes.ShuffleWeighted
            }
        }
        QQC2.Menu {
            title: i18nc("@title:menu number of repeats of one song", "Repeat count")

            Repeater {
                model: [1, 2, 3, 5, 10]

                ModeMenuItem {
                    required property int modelData

                    active: root.modes.repeatCount === modelData
                    text: i18ncp("@action:inmenu", "%1 time", "%1 times", modelData)
                    onActivated: root.modes.repeatCount = modelData
                }
            }
        }
        QQC2.MenuSeparator {}
        SleepTimerMenu {
            onCustomRequested: sleepDialog.openDialog()
        }
        QQC2.MenuSeparator {}
        // The song that plays now is the seed of the queue.
        PlaySimilarMenuItem {
            itemId: Player.controller.hasSong ? Player.controller.currentSong.id : ""
            song: Player.controller.hasSong ? Player.controller.currentSong : undefined
        }
        QQC2.MenuItem {
            objectName: "bookmarkPositionItem"
            icon.name: "bookmark-new"
            text: i18nc("@action:inmenu", "Bookmark position…")
            enabled: Player.controller.hasSong && !Player.controller.currentSong.radio && !Backend.offlineMode.offline
            QQC2.ToolTip.text: i18nc("@info:tooltip", "Not available in offline mode")
            QQC2.ToolTip.visible: hovered && Backend.offlineMode.offline
            QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
            onTriggered: bookmarkDialog.openDialog()
        }
    }
}
