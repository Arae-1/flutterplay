// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import Aero
import local.arae.araeplay.app

/// Buttons for a list of songs: play it, play it after the current song, or add it to the end of the queue.
/// The property "list" selects the songs. The keys are the ones of Player.play().
RowLayout {
    id: root

    property var list: ({})

    spacing: Theme.spacingSmall

    Repeater {
        model: [
            {icon: "media-playback-start", text: i18nc("@action:button", "Play"), mode: "play"},
            {icon: "go-next", text: i18nc("@action:button", "Play next"), mode: "next"},
            {icon: "media-playlist-append", text: i18nc("@action:button", "Add to queue"), mode: "append"}
        ]

        delegate: QQC2.ToolButton {
            required property var modelData

            icon.name: modelData.icon
            text: modelData.text
            display: QQC2.AbstractButton.IconOnly
            QQC2.ToolTip.text: text
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.delay: 500
            onClicked: {
                if (modelData.mode === "play") {
                    Player.play(root.list);
                } else if (modelData.mode === "next") {
                    Player.playNext(root.list);
                } else {
                    Player.addToQueue(root.list);
                }
            }
        }
    }
}
