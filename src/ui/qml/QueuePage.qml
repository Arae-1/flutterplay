// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

/// The songs that play now and next.
Kirigami.Page {
    id: root

    title: i18nc("@title", "Queue")
    padding: 0

    actions: [
        Kirigami.Action {
            id: shuffleAction

            icon.name: "media-playlist-shuffle"
            text: i18nc("@action:button", "Shuffle")
            checkable: true
            onTriggered: Player.queue.shuffle = checked
        },
        Kirigami.Action {
            id: repeatAction

            // The repeat mode of the queue: 0 off, 1 all, 2 one song.
            icon.name: Player.queue.repeat === 2 ? "media-playlist-repeat-song" : "media-playlist-repeat"
            text: Player.queue.repeat === 0 ? i18nc("@action:button", "Repeat") : Player.queue.repeat === 1 ? i18nc("@action:button", "Repeat all") : i18nc("@action:button", "Repeat one")
            checkable: true
            onTriggered: Player.queue.repeat = (Player.queue.repeat + 1) % 3
        },
        Kirigami.Action {
            icon.name: "edit-clear-list"
            text: i18nc("@action:button", "Clear queue")
            enabled: Player.queue.count > 0
            onTriggered: Player.queue.clear()
        }
    ]

    // A click toggles "checked" and ends its binding. These bindings keep the buttons in step with the queue.
    Binding {
        target: shuffleAction
        property: "checked"
        value: Player.queue.shuffle
    }
    Binding {
        target: repeatAction
        property: "checked"
        value: Player.queue.repeat !== 0
    }

    QueueList {
        anchors.fill: parent
    }
}
