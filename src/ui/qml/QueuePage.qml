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
            icon.name: "edit-clear-list"
            text: i18nc("@action:button", "Clear queue")
            enabled: Player.queue.count > 0
            onTriggered: Player.queue.clear()
        }
    ]

    QueueList {
        anchors.fill: parent
    }
}
