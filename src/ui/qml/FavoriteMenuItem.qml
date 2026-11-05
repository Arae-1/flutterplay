// SPDX-License-Identifier: GPL-3.0-or-later
import QtQuick
import QtQuick.Controls as QQC2

/// The item of a menu that adds an item to the favorites or takes it away.
QQC2.MenuItem {
    id: root

    /// A Song, Album, or Artist value. The item is invalid before the menu has opened for an item.
    property var item

    readonly property bool starred: root.item !== undefined && root.item !== null && root.item.starred === true

    enabled: root.item !== undefined && root.item !== null
    icon.source: root.starred ? "qrc:/icons/araeplay-favorite.svg" : "qrc:/icons/araeplay-unfavorite-symbolic.svg"
    text: root.starred ? i18nc("@action:inmenu", "Remove from favorites") : i18nc("@action:inmenu", "Add to favorites")
    onTriggered: Annotations.setStarred(root.item, !root.starred)
}
