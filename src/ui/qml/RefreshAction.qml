// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2
import local.arae.araeplay.app

QQC2.Action {
    property string tooltip: i18nc("@info:tooltip", "Read the library from the server again")

    icon.name: "view-refresh"
    text: i18nc("@action:button", "Refresh library")
    enabled: !Backend.syncing
    shortcut: StandardKey.Refresh
    onTriggered: Backend.refresh(true)
}
