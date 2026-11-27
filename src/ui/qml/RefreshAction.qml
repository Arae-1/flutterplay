// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import org.kde.kirigami as Kirigami
import local.arae.flutterplay.app

Kirigami.Action {
    objectName: "refreshAction"
    icon.name: "view-refresh"
    text: i18nc("@action:button", "Refresh library")
    tooltip: Backend.offlineMode.offline ? i18nc("@info:tooltip", "Not available in offline mode") : i18nc("@info:tooltip", "Read the library from the server again")
    enabled: !Backend.syncing && !Backend.offlineMode.offline
    shortcut: AppShortcuts.refresh
    onTriggered: Backend.refresh(true)
}
