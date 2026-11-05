// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import org.kde.kirigami as Kirigami
import local.arae.araeplay.app

Kirigami.Action {
    icon.name: "view-refresh"
    text: i18nc("@action:button", "Refresh library")
    tooltip: i18nc("@info:tooltip", "Read the library from the server again")
    enabled: !Backend.syncing
    shortcut: StandardKey.Refresh
    onTriggered: Backend.refresh(true)
}
