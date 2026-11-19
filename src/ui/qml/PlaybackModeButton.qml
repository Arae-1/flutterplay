// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

/// A button of the bar that opens the menu of the play modes.
QQC2.ToolButton {
    id: root

    readonly property var modes: Player.queue.modes

    objectName: "playbackModeButton"

    icon.name: "media-playlist-normal"
    display: QQC2.AbstractButton.IconOnly
    text: i18nc("@action:button", "Playback mode")
    QQC2.ToolTip.text: text
    QQC2.ToolTip.visible: hovered && !menu.visible
    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
    onClicked: menu.popup(root, 0, -menu.implicitHeight)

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
        // The song that plays now is the seed of the queue.
        PlaySimilarMenuItem {
            itemId: Player.controller.hasSong ? Player.controller.currentSong.id : ""
            song: Player.controller.hasSong ? Player.controller.currentSong : undefined
        }
    }
}
