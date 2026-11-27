// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

/// The state of the offline mode, at the top of the window. It is there while the application is offline.
/// A manual choice stays until the user ends it. An automatic state ends when the server answers.
Kirigami.InlineMessage {
    id: root

    readonly property var mode: Backend.offlineMode
    /// The changes that wait for the server.
    readonly property int waiting: Backend.writeQueue ? Backend.writeQueue.pendingCount : 0
    readonly property string waitingText: waiting > 0 ? i18ncp("@info:status", "%1 change waits for the server.", "%1 changes wait for the server.", waiting) : ""

    objectName: "offlineBar"
    visible: Backend.state === Backend.Ready && mode.offline
    type: mode.manualOffline ? Kirigami.MessageType.Information : Kirigami.MessageType.Warning
    showCloseButton: false
    text: {
        const first = mode.manualOffline ? i18nc("@info:status", "Offline mode is on.") : i18nc("@info:status", "The server cannot be reached. The application is offline.");
        return waitingText.length > 0 ? first + " " + waitingText : first;
    }
    actions: [
        Kirigami.Action {
            objectName: "goOnlineAction"
            icon.name: "network-connect"
            text: root.mode.probing ? i18nc("@action:button", "Connecting…") : i18nc("@action:button", "Go online")
            enabled: !root.mode.probing
            onTriggered: root.mode.goOnline()
        }
    ]
}
