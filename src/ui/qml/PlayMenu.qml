// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2

/// The menu of an item that can play: play it, play it after the current song, or add it to the end of the queue.
QQC2.Menu {
    id: root

    signal playRequested
    signal playNextRequested
    signal addToQueueRequested

    QQC2.MenuItem {
        icon.name: "media-playback-start"
        text: i18nc("@action:inmenu", "Play")
        onTriggered: root.playRequested()
    }
    QQC2.MenuItem {
        icon.name: "go-next"
        text: i18nc("@action:inmenu", "Play next")
        onTriggered: root.playNextRequested()
    }
    QQC2.MenuItem {
        icon.name: "media-playlist-append"
        text: i18nc("@action:inmenu", "Add to queue")
        onTriggered: root.addToQueueRequested()
    }
}
