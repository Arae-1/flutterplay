// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

/// A button of the bar that opens the menu of the play modes.
QQC2.ToolButton {
    id: root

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
            active: Player.queue.repeat === 1
            icon.name: "media-playlist-repeat"
            text: i18nc("@action:inmenu", "Repeat all")
            onActivated: Player.queue.repeat = active ? 0 : 1
        }
        ModeMenuItem {
            active: Player.queue.repeat === 2
            icon.name: "media-playlist-repeat-song"
            text: i18nc("@action:inmenu", "Repeat once")
            onActivated: Player.queue.repeat = active ? 0 : 2
        }
        ModeMenuItem {
            active: Player.queue.shuffle
            icon.name: "media-playlist-shuffle"
            text: i18nc("@action:inmenu", "Shuffle")
            onActivated: Player.queue.shuffle = !active
        }
    }
}
